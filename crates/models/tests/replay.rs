//! Replay contract: a record re-simulates to the same game, frames mark the log,
//! and a tampered record is refused rather than obeyed.

use async_trait::async_trait;
use cna_engine::{default_scenario, Action, ActionError, GameState, Hex, Observation, Side};
use cna_models::{run_streaming, Agent, ModelError, Participant};

struct Scripted {
    name: String,
    plans: parking_lot::Mutex<Vec<Vec<Action>>>,
}

#[async_trait]
impl Agent for Scripted {
    fn name(&self) -> &str {
        &self.name
    }

    async fn act(&self, _obs: &Observation, _feedback: Option<&ActionError>) -> Result<Vec<Action>, ModelError> {
        let mut plans = self.plans.lock();
        if plans.is_empty() {
            return Ok(vec![Action::EndTurn]);
        }
        Ok(plans.remove(0))
    }

    async fn chat(&self, _system: &str, _user: &str) -> Result<String, ModelError> {
        Ok(String::new())
    }
}

fn scripted(name: &str, plans: Vec<Vec<Action>>) -> std::sync::Arc<dyn Agent> {
    std::sync::Arc::new(Scripted {
        name: name.to_string(),
        plans: parking_lot::Mutex::new(plans),
    })
}

fn bogus_move() -> Action {
    Action::Move {
        unit: cna_engine::UnitId::MAX,
        path: vec![Hex { q: 0, r: 0 }, Hex { q: 1, r: 0 }],
    }
}

async fn play(seed: u64) -> cna_models::GameRecord {
    let mut scenario = default_scenario();
    scenario.turn_horizon = 1;
    let state = GameState::new(scenario, seed);
    let allied = scripted(
        "refuser",
        vec![vec![bogus_move(), Action::Pass], vec![Action::EndTurn]],
    );
    let axis = scripted("passer", vec![vec![Action::Pass], vec![Action::EndTurn]]);
    let result = run_streaming(state, allied, axis, |_e, _s| {}, |_d| {}).await;
    result.into_record(Participant::named("refuser"), Participant::named("passer"))
}

// ---- replay -------------------------------------------------------------

#[tokio::test]
async fn a_record_replays_to_the_same_game() {
    let record = play(11).await;
    let replayed = cna_models::replay(&record, |_frame| {}).expect("replay must succeed");

    assert_eq!(
        replayed.events.len(),
        record.events.len(),
        "regenerated log must match the stored one"
    );
    assert_eq!(
        serde_json::to_value(&replayed.events).unwrap(),
        serde_json::to_value(&record.events).unwrap(),
        "event streams must match element for element"
    );
    assert_eq!(
        replayed.state.digest(),
        cna_models::replay(&record, |_| {}).unwrap().state.digest()
    );
}

#[tokio::test]
async fn frames_mark_the_opening_position_and_each_decision() {
    let record = play(11).await;
    let mut frames = 0usize;
    let mut first_seq = None;
    let mut last_index = 0usize;
    cna_models::replay(&record, |frame| {
        if frames == 0 {
            first_seq = Some(frame.decision_seq);
            assert_eq!(frame.event_index, 0);
        }
        assert!(
            frame.event_index >= last_index,
            "frames must advance through the log"
        );
        last_index = frame.event_index;
        frames += 1;
    })
    .unwrap();

    assert_eq!(first_seq, Some(None), "the first frame is the opening position");
    assert_eq!(frames, record.decisions.len() + 1);
    assert_eq!(last_index, record.events.len());
}

#[tokio::test]
async fn a_tampered_record_is_refused() {
    // The final-state digest is the record's own seal.
    let mut record = play(11).await;
    record.final_state_hash = Some("0000000000000000".to_string());
    match cna_models::replay(&record, |_| {}) {
        Err(cna_models::ReplayError::Divergence { .. }) => {}
        other => panic!("expected divergence, got {other:?}"),
    }

    // A rewritten action is caught by the engine, not silently obeyed.
    let mut record = play(11).await;
    record.decisions[0].accepted = vec![bogus_move()];
    match cna_models::replay(&record, |_| {}) {
        Err(cna_models::ReplayError::ActionRejected { .. })
        | Err(cna_models::ReplayError::EventCount { .. }) => {}
        other => panic!("expected the replay to refuse the tampered action, got {other:?}"),
    }

    // A record without decisions cannot be replayed at all.
    let mut record = play(11).await;
    record.version = 1;
    assert!(matches!(
        cna_models::replay(&record, |_| {}),
        Err(cna_models::ReplayError::TooOld { .. })
    ));
}

#[tokio::test]
async fn supply_and_truck_orders_replay_and_stand_into_the_next_week() {
    let mut scenario = default_scenario();
    scenario.turn_horizon = 2;
    let state = GameState::new(scenario, 7);
    let mut ids: Vec<u16> = state
        .units
        .values()
        .filter(|u| u.side == Side::Allied && !u.eliminated())
        .map(|u| u.id)
        .collect();
    ids.sort_unstable();
    let truck = Action::TruckOrder {
        assignments: vec![cna_engine::TruckAssignment {
            unit: Some(ids[0]),
            route: None,
            points: 1,
        }],
    };
    let allied = scripted(
        "ordered",
        vec![vec![Action::SupplyOrder { units: ids }, truck, Action::EndTurn]],
    );
    let axis = scripted("passer", vec![vec![Action::EndTurn]]);
    let result = run_streaming(state, allied, axis, |_e, _s| {}, |_d| {}).await;
    let record = result.into_record(Participant::named("ordered"), Participant::named("passer"));
    assert!(record.events.iter().any(|event| matches!(
        event,
        cna_engine::Event::SupplyOrder { side: Side::Allied, .. }
    )));
    assert!(record.events.iter().any(|event| matches!(
        event,
        cna_engine::Event::TruckOrder { side: Side::Allied, .. }
    )));
    let replayed = cna_models::replay(&record, |_| {}).expect("supply and truck orders replay");
    assert_eq!(
        serde_json::to_value(&replayed.events).unwrap(),
        serde_json::to_value(&record.events).unwrap()
    );
}

#[tokio::test]
async fn moving_last_hands_over_at_once_and_replays() {
    let mut scenario = default_scenario();
    scenario.turn_horizon = 1;
    let state = GameState::new(scenario, 11);
    let holder = state.active;
    // The rest of the plan is the enemy's board once the holder moves last.
    let last = vec![Action::DeclareInitiative { move_first: false }, Action::EndTurn];
    let agent = |side: Side| {
        scripted("s", if side == holder { vec![last.clone()] } else { vec![] })
    };
    let result = run_streaming(state, agent(Side::Allied), agent(Side::Axis), |_, _| {}, |_| {}).await;
    let record = result.into_record(Participant::named("a"), Participant::named("b"));

    assert_eq!(record.decisions[0].side, holder);
    assert_eq!(record.decisions[0].accepted.len(), 1, "nothing after the handover");
    assert!(record.decisions[0].rejected.is_empty());
    assert_eq!(record.decisions[1].side, holder.other());
    cna_models::replay(&record, |_| {}).expect("replay must succeed");
}

#[tokio::test]
async fn a_game_with_loss_allocations_replays() {
    let mock = |name: &str| -> std::sync::Arc<dyn Agent> {
        std::sync::Arc::new(cna_models::mock::MockAgent::new(name.to_string()))
    };
    let mut allocations = 0;
    for seed in 0..20 {
        let mut scenario = default_scenario();
        scenario.turn_horizon = 8;
        let state = GameState::new(scenario, seed);
        let result = run_streaming(state, mock("allied"), mock("axis"), |_e, _s| {}, |_d| {}).await;
        let record = result.into_record(Participant::named("allied"), Participant::named("axis"));
        allocations += record
            .decisions
            .iter()
            .flat_map(|d| &d.accepted)
            .filter(|a| matches!(a, Action::AllocateLosses { .. }))
            .count();
        cna_models::replay(&record, |_| {}).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        if allocations > 0 {
            return;
        }
    }
    panic!("no mock game reached a choice of losses");
}
