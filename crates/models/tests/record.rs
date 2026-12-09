//! Record v2 contract: a game must leave behind enough to (a) see what each player
//! did, (b) see what the rules refused, and (c) reproduce the final state from
//! `seed + decisions` alone.

use async_trait::async_trait;
use cna_engine::{default_scenario, Action, ActionError, Event, GameState, Hex, Observation, Side};
use cna_models::{run_streaming, Agent, ModelError, Participant, RECORD_VERSION};
use std::sync::Arc;

/// Submits a fixed script of plans, one per `act` call, then ends the turn.
struct Drain {
    name: String,
    plans: parking_lot::Mutex<Vec<Vec<Action>>>,
}

#[async_trait]
impl Agent for Drain {
    fn name(&self) -> &str {
        &self.name
    }

    async fn act(
        &self,
        _obs: &Observation,
        _feedback: Option<&ActionError>,
    ) -> Result<Vec<Action>, ModelError> {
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

fn scripted(name: &str, plans: Vec<Vec<Action>>) -> Arc<dyn Agent> {
    Arc::new(Drain {
        name: name.to_string(),
        plans: parking_lot::Mutex::new(plans),
    })
}

/// A move order naming a unit that does not exist — always refused.
fn bogus_move() -> Action {
    Action::Move {
        unit: cna_engine::UnitId::MAX,
        path: vec![Hex { q: 0, r: 0 }, Hex { q: 1, r: 0 }],
    }
}

async fn play(seed: u64) -> cna_models::GameRecord {
    // One turn is plenty: the assertions are about the transcript, not the campaign.
    let mut scenario = default_scenario();
    scenario.turn_horizon = 1;
    let state = GameState::new(scenario, seed);
    let allied = scripted(
        "refuser",
        // First plan: an illegal move then a legal pass. Second: end the turn.
        vec![vec![bogus_move(), Action::Pass], vec![Action::EndTurn]],
    );
    let axis = scripted("passer", vec![vec![Action::Pass], vec![Action::EndTurn]]);
    let result = run_streaming(state, allied, axis, |_events, _state| {}, |_d| {}).await;
    result.into_record(Participant::named("refuser"), Participant::named("passer"))
}

#[tokio::test]
async fn refusals_are_recorded_in_the_transcript_and_the_event_log() {
    let record = play(11).await;

    assert_eq!(record.version, RECORD_VERSION);
    assert!(record.is_v2());

    // The refused action appears in the event log, which v1 dropped entirely.
    let refusals: Vec<&Event> = record
        .events
        .iter()
        .filter(|e| matches!(e, Event::IllegalAction { .. }))
        .collect();
    assert_eq!(refusals.len(), 1, "one refusal expected: {refusals:?}");
    match refusals[0] {
        Event::IllegalAction {
            side, action, error, ..
        } => {
            assert_eq!(*side, Side::Allied);
            assert!(matches!(action, Action::Move { .. }), "action must survive");
            assert!(!error.is_empty(), "refusal must carry its reason");
        }
        other => panic!("not a refusal: {other:?}"),
    }

    // …and in the decision that submitted it, with the plan it came from.
    let allied_first = record
        .transcript(Side::Allied)
        .next()
        .expect("allied transcript");
    assert_eq!(allied_first.proposed.len(), 2);
    assert_eq!(allied_first.accepted.len(), 1, "the pass was legal");
    assert_eq!(allied_first.rejected.len(), 1);
    assert_eq!(
        allied_first.rejected[0].code.as_deref(),
        Some("UnknownUnit"),
        "refusal carries the engine's error code for grouping"
    );
    assert!(!allied_first.obs_hash.is_empty());
    assert_eq!(allied_first.obs_hash.len(), 16);
    assert!(allied_first.event_index <= record.events.len());
}

#[tokio::test]
async fn decisions_reproduce_the_final_state() {
    let first = play(11).await;
    let second = play(11).await;

    assert_eq!(
        first.final_state_hash, second.final_state_hash,
        "same seed + same decisions must land in the same state"
    );
    assert_eq!(
        serde_json::to_value(&first.decisions).unwrap(),
        serde_json::to_value(&second.decisions).unwrap(),
        "the transcript itself must be reproducible"
    );

    let other = play(12).await;
    assert_ne!(
        first.final_state_hash, other.final_state_hash,
        "a different seed must diverge, or the hash is not seeing state"
    );
}

#[tokio::test]
async fn every_accepted_action_is_counted_once() {
    let record = play(11).await;
    assert_eq!(
        record.accepted_actions(),
        record
            .decisions
            .iter()
            .map(|d| d.accepted.len())
            .sum::<usize>()
    );
    assert_eq!(record.rejected_actions(), 1);
    assert!(record.decisions.iter().all(|d| d.seq < record.decisions.len() as u64 + 1));
}
