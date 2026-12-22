//! Memory-client contract: what goes on the wire, how a recall query is phrased
//! from a real observation, and that the `off` arm makes no calls at all.
//!
//! Everything here is offline. The live round trip is `#[ignore]`d and needs
//! `MEMORY_URL` (or a server on the default `http://127.0.0.1:4321`).

use cna_engine::{compass_scenario, default_scenario, Action, Event, GameState, Hex, Side, VictoryReason};
use cna_models::memory::{
    AppendEventsRequest, EndSessionRequest, RecallRequest, SessionRequest,
};
use cna_models::{
    render_event, session_id, Agent, MemoryAgent, MemoryClient, MemoryEvent, MemorySession,
    RecallMode, RecallQuery,
};
use std::sync::Arc;

/// A port nothing listens on: a call that *is* attempted fails, so `Ok` proves
/// the client stayed offline.
const UNREACHABLE: &str = "http://127.0.0.1:1";

#[test]
fn recall_request_body_matches_the_api() {
    let entities = vec!["unit/7".to_string(), "hex/10,4".to_string()];
    let request = RecallRequest {
        query: "turn 3 Axis 7th Armoured",
        entities: &entities,
        limit: 6,
        mode: RecallMode::Both,
        session: None,
    };
    let body = serde_json::to_value(&request).expect("serialize recall body");

    assert_eq!(body["query"], "turn 3 Axis 7th Armoured");
    assert_eq!(body["entities"][0], "unit/7");
    assert_eq!(body["entities"][1], "hex/10,4");
    assert_eq!(body["limit"], 6);
    assert_eq!(body["mode"], "both");
    // Recall spans every game the player has played, so it names no session.
    assert!(body.get("session").is_none());
}

#[test]
fn recall_modes_serialize_to_the_api_values() {
    assert_eq!(serde_json::to_value(RecallMode::Off).unwrap(), "off");
    assert_eq!(
        serde_json::to_value(RecallMode::Transcript).unwrap(),
        "transcript"
    );
    assert_eq!(serde_json::to_value(RecallMode::Graph).unwrap(), "graph");
    assert_eq!(serde_json::to_value(RecallMode::Both).unwrap(), "both");
    assert_eq!(RecallMode::from_name("both"), Some(RecallMode::Both));
    assert_eq!(RecallMode::from_name("off"), Some(RecallMode::Off));
    assert_eq!(RecallMode::from_name("everything"), None);
}

#[test]
fn session_and_end_bodies_carry_the_contract_fields() {
    let session = serde_json::to_value(SessionRequest {
        id: "operation-compass-reduced--42",
        scenario: "Operation Compass (reduced)",
        seed: 42,
    })
    .unwrap();
    assert_eq!(session["id"], "operation-compass-reduced--42");
    assert_eq!(session["scenario"], "Operation Compass (reduced)");
    assert_eq!(session["seed"], 42);

    let end = serde_json::to_value(EndSessionRequest {
        session: "operation-compass-reduced--42",
        outcome: "Allied victory",
        turns: 12,
    })
    .unwrap();
    assert_eq!(end["session"], "operation-compass-reduced--42");
    assert_eq!(end["outcome"], "Allied victory");
    assert_eq!(end["turns"], 12);
}

#[test]
fn events_serialize_seq_turn_and_side_and_omit_absent_optionals() {
    let event = MemoryEvent {
        seq: Some(4),
        kind: "refusal".to_string(),
        turn: Some(3),
        side: Some("Axis".to_string()),
        text: "Game-Turn 3, Axis: a move by unit 5 to hex(2,7) was refused".to_string(),
    };
    let body = serde_json::to_value(AppendEventsRequest {
        session: "s--1",
        events: &[event],
    })
    .unwrap();
    assert_eq!(body["session"], "s--1");
    assert_eq!(body["events"][0]["seq"], 4);
    assert_eq!(body["events"][0]["kind"], "refusal");
    assert_eq!(body["events"][0]["turn"], 3);
    assert_eq!(body["events"][0]["side"], "Axis");
    assert!(body["events"][0]["text"].as_str().unwrap().contains("refused"));

    // Absent fields are omitted so the server can assign its own.
    let bare = MemoryEvent {
        seq: None,
        kind: "turn".to_string(),
        turn: None,
        side: None,
        text: "Game-Turn 1: the Allied turn begins".to_string(),
    };
    let body = serde_json::to_value(&bare).unwrap();
    assert!(body.get("seq").is_none());
    assert!(body.get("turn").is_none());
    assert!(body.get("side").is_none());
}

#[test]
fn session_id_is_the_scenario_slug_and_seed() {
    assert_eq!(
        session_id("Operation Compass (reduced)", 42),
        "operation-compass-reduced--42"
    );
    assert_eq!(session_id("Tunisia", 7), "tunisia--7");
}

#[test]
fn recall_query_names_the_turn_the_acting_side_and_the_observations_units() {
    let state = GameState::new(compass_scenario(), 42);
    let obs = state.observation(Side::Allied);
    let query = RecallQuery::from_observation(&obs);

    assert!(
        query
            .query
            .starts_with(&format!("turn {} {}", obs.turn, obs.active)),
        "query should open with the turn and acting side, got {:?}",
        query.query
    );

    // Names quoted are the ones the agent can actually see in this observation.
    let named = obs
        .units
        .iter()
        .take(6)
        .filter(|u| !u.name.trim().is_empty())
        .count();
    assert!(named > 0, "compass observation should name units");
    for unit in obs.units.iter().take(6) {
        assert!(
            query.query.contains(unit.name.trim()),
            "query {:?} is missing unit {}",
            query.query,
            unit.name
        );
    }
    // At most six names are quoted, however many units are in view.
    if obs.units.len() > 6 {
        assert!(
            !query.query.contains(obs.units[6].name.trim()),
            "query {:?} quoted a seventh unit",
            query.query
        );
    }

    // Entity keys are what the graph is indexed by: unit id and its hex.
    let own = obs
        .units
        .iter()
        .find(|u| u.side == Side::Allied && u.hex.is_some())
        .expect("an allied unit with a hex");
    let hex = own.hex.unwrap();
    assert!(query.entities.contains(&format!("unit/{}", own.id)));
    assert!(query
        .entities
        .contains(&format!("hex/{},{}", hex.q, hex.r)));
    assert!(query.entities.len() <= 12);
    assert!(query.entities.iter().all(|key| key.starts_with("unit/") || key.starts_with("hex/")));
}

#[test]
fn render_event_captures_turns_refusals_and_the_outcome_only() {
    let turn = render_event(&Event::TurnStart {
        turn: 3,
        side: Side::Axis,
    })
    .expect("turn boundaries are captured");
    assert_eq!(turn.kind, "turn");
    assert_eq!(turn.turn, Some(3));
    assert_eq!(turn.side.as_deref(), Some("Axis"));
    assert!(turn.text.contains("Game-Turn 3"));

    let refusal = render_event(&Event::IllegalAction {
        turn: 3,
        side: Side::Axis,
        action: Action::Move {
            unit: 5,
            path: vec![Hex::new(2, 7), Hex::new(2, 8)],
        },
        error: "OutOfFuel: no fuel for the move".to_string(),
    })
    .expect("refusals are captured");
    assert_eq!(refusal.kind, "refusal");
    assert!(refusal.text.contains("unit 5"));
    assert!(refusal.text.contains("hex(2,8)"));
    assert!(refusal.text.contains("no fuel"));

    let elimination = render_event(&Event::Elimination {
        turn: 4,
        unit: 9,
        name: "7th Armoured".to_string(),
        side: Side::Allied,
    })
    .expect("eliminations are captured");
    assert_eq!(elimination.kind, "elimination");
    assert!(elimination.text.contains("7th Armoured"));

    let victory = render_event(&Event::Victory {
        turn: 12,
        side: Side::Allied,
        reason: VictoryReason::Elimination,
    })
    .expect("victory is captured");
    assert_eq!(victory.kind, "victory");
    assert_eq!(victory.turn, Some(12));

    let over = render_event(&Event::GameOver {
        outcome: cna_engine::Outcome {
            winner: Some(Side::Axis),
            reason: VictoryReason::ObjectiveControl,
            allied_score: 2,
            axis_score: 5,
            grade: None,
        },
    })
    .expect("the outcome is captured");
    assert_eq!(over.kind, "gameOver");
    assert!(over.text.contains("Axis"));

    // Everything else is left on the floor: the transcript is not a replay log.
    assert!(render_event(&Event::Move {
        turn: 1,
        unit: 1,
        from: Hex::new(1, 1),
        to: Hex::new(1, 2),
        mp_spent: 1,
        fuel_spent: 1,
    })
    .is_none());
}

#[tokio::test]
async fn mode_off_never_calls_the_service() {
    let client = MemoryClient::new(UNREACHABLE, "off-player", RecallMode::Off);
    let state = GameState::new(default_scenario(), 7);
    let obs = state.observation(Side::Allied);

    let recall = client
        .recall(&RecallQuery::from_observation(&obs), 6, None)
        .await
        .expect("off must not attempt a call");
    assert!(recall.block.is_empty());
    assert!(recall.pointers.is_empty());
}

#[tokio::test]
async fn off_session_records_and_closes_without_a_call() {
    let client = Arc::new(MemoryClient::new(UNREACHABLE, "off-player", RecallMode::Off));
    let recorder = MemorySession::new(client, Side::Allied, session_id("Off Game", 1));
    let state = GameState::new(default_scenario(), 1);

    recorder.start(&state.scenario_name, state.seed).await;
    recorder.observe(
        &Event::TurnStart {
            turn: 1,
            side: Side::Allied,
        },
        &state,
    );
    recorder.flush().await;
    recorder.finish("draw", 1).await;
    assert_eq!(recorder.side(), Side::Allied);
}

#[tokio::test]
async fn off_agent_plans_without_memory() {
    let client = Arc::new(MemoryClient::new(UNREACHABLE, "off-player", RecallMode::Off));
    let inner: Arc<dyn Agent> = Arc::new(cna_models::mock::MockAgent::new("mock-a".to_string()));
    let agent = MemoryAgent::new(inner, client, "off-session");
    let state = GameState::new(default_scenario(), 3);
    let obs = state.observation(Side::Allied);

    let plan = agent
        .act_with_context(&obs, None, None)
        .await
        .expect("off memory must not fail a plan");
    assert!(!plan.is_empty());
}

#[tokio::test]
#[ignore = "needs a live memory server; set MEMORY_URL"]
async fn live_session_round_trip() {
    let url = std::env::var("MEMORY_URL").unwrap_or_else(|_| "http://127.0.0.1:4321".to_string());
    // A fresh player and session per run keeps the assertions exact.
    let player = format!("harness-test-{}", std::process::id());
    let client = MemoryClient::new(url, player, RecallMode::Both);

    let health = client.health().await.expect("health");
    assert!(health.ok, "service reported not ok");

    let session = session_id(&format!("harness test {}", std::process::id()), 42);
    let opened = client
        .start_session(&session, "harness test", 42)
        .await
        .expect("open session");
    assert_eq!(opened, session);

    let events = vec![
        MemoryEvent {
            seq: Some(0),
            kind: "turn".to_string(),
            turn: Some(1),
            side: Some("Allied".to_string()),
            text: "Game-Turn 1: the Allied turn begins".to_string(),
        },
        MemoryEvent {
            seq: Some(1),
            kind: "refusal".to_string(),
            turn: Some(1),
            side: Some("Axis".to_string()),
            text: "Game-Turn 1, Axis: a move by unit 3 to hex(4,5) was refused — OutOfFuel: no fuel"
                .to_string(),
        },
    ];
    assert_eq!(
        client.append_events(&session, &events).await.expect("append"),
        2
    );
    // Retrying the same (session, seq) is a no-op, so a flush may be repeated.
    assert_eq!(
        client.append_events(&session, &events).await.expect("re-append"),
        0
    );

    let recall = client
        .recall(
            &RecallQuery {
                query: "refused Axis".to_string(),
                entities: Vec::new(),
            },
            6,
            Some(&session),
        )
        .await
        .expect("recall");
    assert!(
        recall.block.contains("refused"),
        "expected the refusal to be recalled, got {:?}",
        recall.block
    );
    // The service labels pointers `kind` / `citation`; both spell the contract's
    // `label` / `session`, so either shape has to deserialize.
    assert!(!recall.pointers.is_empty(), "a non-empty block cites sources");
    assert!(recall
        .pointers
        .iter()
        .all(|pointer| !pointer.text.is_empty() && pointer.label.is_some()));

    // Reflect is gated: with no model configured it writes nothing and says so.
    let reflection = client.reflect(&session, "Axis refused").await.expect("reflect");
    assert!(
        reflection.written.is_some() || reflection.reusable == Some(false),
        "reflect should report what it did"
    );

    client
        .end_session(&session, "draw", 1)
        .await
        .expect("end session");
}
