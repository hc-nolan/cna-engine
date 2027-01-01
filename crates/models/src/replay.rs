//! Replaying a recorded game: re-simulate `seed + decisions` through the engine.
//!
//! This is what makes a record more than a log. Because the engine is
//! deterministic and a record holds the actions each side actually got applied
//! ([`Decision::accepted`]), a replay re-derives the whole game — every event,
//! every intermediate board — instead of folding events in the browser. It also
//! proves the record: the regenerated event stream is compared with the stored
//! one, each stored refusal is re-checked against the rules, and the final state
//! digest must match.
//!
//! Refusals that came from a policy layer above the engine (a staff role acting
//! outside its command) are re-emitted but not re-validated: the engine never saw
//! them, so it cannot reproduce the reason.

use crate::record::{stable_hash, Decision, GameRecord};
use cna_engine::{Action, Event, GameState, Scenario};

/// Why a record could not be replayed.
#[derive(Debug, thiserror::Error)]
pub enum ReplayError {
    #[error("record is version {found}; replay needs version {needed} or later (it has no decisions)")]
    TooOld { found: u32, needed: u32 },
    #[error("unknown scenario id {0:?} (known: {1:?})")]
    UnknownScenario(String, &'static [&'static str]),
    #[error("decision {seq} (turn {turn}): recorded action {action:?} is no longer legal: {error}")]
    ActionRejected {
        seq: u64,
        turn: u32,
        action: Action,
        error: String,
    },
    #[error("decision {seq}: recorded refusal of {action:?} is now accepted — the rules changed under this record")]
    RefusalAccepted { seq: u64, action: Action },
    #[error("decision {seq}: refusal reason changed (recorded {recorded}, replay {replayed})")]
    RefusalChanged {
        seq: u64,
        recorded: String,
        replayed: String,
    },
    #[error("replay produced {replayed} events, the record holds {recorded} — the log is not reproducible")]
    EventCount { recorded: usize, replayed: usize },
    #[error("replay ended in state {replayed}, the record says {recorded}")]
    Divergence { recorded: String, replayed: String },
}

/// One point in the replay: the board after `event_index` events.
pub struct Frame<'a> {
    /// Index into [`GameRecord::events`] (and the replayed log) this frame sits at.
    pub event_index: usize,
    /// The decision that just completed, or `None` for the opening position.
    pub decision_seq: Option<u64>,
    pub state: &'a GameState,
}

/// A replayed game.
#[derive(Debug)]
pub struct Replay {
    pub state: GameState,
    /// The regenerated event log, in emission order.
    pub events: Vec<Event>,
    /// Index of the first event produced by each decision, parallel to
    /// [`GameRecord::decisions`].
    pub decision_events: Vec<usize>,
}

impl Replay {
    /// The opening position, as a fresh game from the record's seed.
    pub fn initial(record: &GameRecord) -> Result<GameState, ReplayError> {
        Ok(GameState::new(scenario_for(record)?, record.seed))
    }
}

/// The stable scenario id for a record written before `scenario_id` existed,
/// when only the display name was stored.
pub fn old_scenario_id(name: &str) -> Option<&'static str> {
    match name {
        "Operation Compass (reduced)" => Some("compass"),
        "Italian Campaign (full map)" => Some("compass-full"),
        _ => None,
    }
}

fn scenario_for(record: &GameRecord) -> Result<Scenario, ReplayError> {
    let id = if record.scenario_id.is_empty() {
        // Records written before `scenario_id` existed: fall back to the name.
        old_scenario_id(&record.scenario).ok_or_else(|| {
            ReplayError::UnknownScenario(record.scenario.clone(), Scenario::ids())
        })?
    } else {
        record.scenario_id.as_str()
    };
    let mut scenario = Scenario::by_id(id)
        .ok_or_else(|| ReplayError::UnknownScenario(id.to_string(), Scenario::ids()))?;
    // A record may have been truncated (a benchmark run with `--turns`); replaying
    // it at the scenario's own length would run past the victory the record ended on.
    scenario.turn_horizon = record.horizon;
    Ok(scenario)
}

/// Re-simulate a record, calling `on_frame` with the opening position and again
/// after each decision.
pub fn replay(
    record: &GameRecord,
    mut on_frame: impl FnMut(&Frame<'_>),
) -> Result<Replay, ReplayError> {
    if !record.is_v2() {
        return Err(ReplayError::TooOld {
            found: record.version,
            needed: crate::record::RECORD_VERSION,
        });
    }

    let mut state = Replay::initial(record)?;
    let mut events: Vec<Event> = Vec::new();
    let mut decision_events = Vec::with_capacity(record.decisions.len());

    on_frame(&Frame {
        event_index: 0,
        decision_seq: None,
        state: &state,
    });

    for decision in &record.decisions {
        decision_events.push(events.len());
        apply_decision(&mut state, decision, &mut events)?;
        on_frame(&Frame {
            event_index: events.len(),
            decision_seq: Some(decision.seq),
            state: &state,
        });
    }

    if events.len() != record.events.len() {
        return Err(ReplayError::EventCount {
            recorded: record.events.len(),
            replayed: events.len(),
        });
    }

    if let Some(recorded) = &record.final_state_hash {
        let replayed = stable_hash(state.digest().as_bytes());
        if &replayed != recorded {
            return Err(ReplayError::Divergence {
                recorded: recorded.clone(),
                replayed,
            });
        }
    }

    Ok(Replay {
        state,
        events,
        decision_events,
    })
}

/// Apply one decision's accepted actions, then re-check its refusals.
fn apply_decision(
    state: &mut GameState,
    decision: &Decision,
    events: &mut Vec<Event>,
) -> Result<(), ReplayError> {
    for action in &decision.accepted {
        let produced = state
            .apply(decision.side, action)
            .map_err(|e| ReplayError::ActionRejected {
                seq: decision.seq,
                turn: decision.turn,
                action: action.clone(),
                error: e.to_string(),
            })?;
        events.extend(produced);
    }

    for refused in &decision.rejected {
        // Policy-layer refusals never reached the engine; re-emit and move on.
        // Nor can an order refused before a battle be tried again while the
        // battle it led to waits on losses.
        let waiting = state.loss_request().is_some()
            && !matches!(refused.action, cna_engine::Action::AllocateLosses { .. });
        if waiting || refused.code.as_deref() == Some("NotControlled") {
            events.push(Event::IllegalAction {
                turn: state.turn,
                side: decision.side,
                action: refused.action.clone(),
                error: refused.error.clone(),
            });
            continue;
        }
        let before = state.log.events.len();
        match state.apply(decision.side, &refused.action) {
            Ok(_) => {
                return Err(ReplayError::RefusalAccepted {
                    seq: decision.seq,
                    action: refused.action.clone(),
                })
            }
            Err(e) => {
                let replayed = format!("{:?}", e.code);
                if let Some(recorded) = &refused.code {
                    if recorded != &replayed {
                        return Err(ReplayError::RefusalChanged {
                            seq: decision.seq,
                            recorded: recorded.clone(),
                            replayed,
                        });
                    }
                }
                // The engine logs the refusal on the state; take it into the replay log.
                events.extend(state.log.events.get(before..).unwrap_or_default().iter().cloned());
            }
        }
    }

    Ok(())
}
