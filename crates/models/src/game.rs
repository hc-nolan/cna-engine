//! Shared game-driving loop: runs an engine [`GameState`] against two [`Agent`]s,
//! streaming every emitted event batch through a callback and recording what each
//! player actually submitted. Used by both the headless benchmark and the
//! live-spectate server so the rules-of-play stay in one place.

use crate::clock::TurnClock;
use crate::memory::{outcome_summary, MemorySession, SupplySummary};
use crate::record::{obs_hash, stable_hash, Decision, GameRecord, Participant, RejectedAction};
use crate::record::RECORD_VERSION;
use crate::{Agent, ModelError};
use cna_engine::{Action, ActionError, ActionErrorKind, Event, GameState, Observation, Phase, Role, Side, UnitId};
use std::sync::Arc;
use std::time::Duration;

/// A pause point in the game loop. The driver calls this before every plan
/// submission; a live server uses it to wait for the viewer between turns,
/// stages or individual submissions, while an autonomous run passes none.
#[async_trait::async_trait]
pub trait TurnGate: Send + Sync {
    async fn before_plan(&self, turn: u32, stage: u8);

    /// Resolves once the game has been cancelled. The driver drops whatever it
    /// is waiting for, a model call included.
    async fn cancelled(&self) {
        std::future::pending::<()>().await
    }

    /// The driver has left the game loop. Returns whether the game was
    /// cancelled; a cancellation that arrives after this is too late.
    fn close(&self) -> bool {
        false
    }
}

/// `future`'s answer, or `None` if the game was cancelled first. A cancelled
/// game never polls `future`, so no new call starts.
async fn unless_cancelled<T>(
    gate: &Option<Arc<dyn TurnGate>>,
    future: impl std::future::Future<Output = T>,
) -> Option<T> {
    let Some(gate) = gate else {
        return Some(future.await);
    };
    tokio::select! {
        biased;
        _ = gate.cancelled() => None,
        output = future => Some(output),
    }
}

/// Max plan submissions per side per turn (a plan is a batch of actions).
pub const MAX_PLANS_PER_TURN: usize = 40;

#[derive(Debug, Clone)]
pub struct GameStats {
    pub winner: Option<Side>,
    pub turns: u32,
    pub illegal_allied: u32,
    pub illegal_axis: u32,
    /// Moves whose destination was legal but whose step list was not: the engine
    /// supplied the offered path. High means the model is choosing well and
    /// plotting badly, which is a different problem from choosing badly.
    pub menu_snaps: u32,
    /// Moves the engine plotted itself, because the destination was not one of the
    /// six offered but was reachable this week.
    pub paths_computed: u32,
}

/// "This unit can reach: (31,80), (30,79), ..." — the answer a refused move needs.
///
/// Computed from the live state, not the observation: a plan moves several units in
/// sequence, so the menu the model was given can be stale by the time one order in
/// it is refused.
fn reachable_hint(state: &GameState, unit: UnitId) -> Option<String> {
    let mut destinations: Vec<String> = state
        .move_options(unit)
        .iter()
        .take(12)
        .map(|option| format!("({},{})", option.to.q, option.to.r))
        .collect();
    if destinations.is_empty() {
        return None;
    }
    destinations.dedup();
    Some(format!(
        "Reachable destinations for unit {unit} this week: {}. Send one of those as \"to\".",
        destinations.join(", ")
    ))
}

/// Honour the destination, not the step list.
///
/// A model that says "unit 6 goes to hex X" has made a decision; the list of
/// intermediate hexes is arithmetic it cannot do without a map, and it is the
/// top refusal at every scale. So: use the offered path when the destination is
/// on the menu, otherwise ask the engine to plot one. A destination that cannot
/// be reached is still refused, because that is a real answer about the rules.
fn resolve_move(
    state: &GameState,
    obs: &Observation,
    action: &Action,
    menu_snaps: &mut u32,
    paths_computed: &mut u32,
) -> Action {
    let Action::Move { unit, path } = action else {
        return action.clone();
    };
    let Some(destination) = path.last().copied() else {
        return action.clone();
    };
    // Always plot from the live board. A plan is a batch: the first move can put a
    // unit where the third one was heading, and a menu path computed before the
    // batch starts then fails with "path must start at the unit's current hex" -
    // an error about arithmetic that hides an error about the plan.
    if let Some(route) = state.path_to(*unit, destination) {
        if &route != path {
            match obs
                .moves
                .iter()
                .find(|entry| entry.unit == *unit)
                .and_then(|entry| entry.options.iter().find(|option| option.path.last() == Some(&destination)))
            {
                Some(_) => *menu_snaps += 1,
                None => *paths_computed += 1,
            }
            return Action::Move { unit: *unit, path: route };
        }
        return action.clone();
    }
    // The unit cannot move at all this week (engaged, dry, no movement). Leave the
    // order as written so the engine answers with the real reason.
    action.clone()
}

/// Everything a finished game leaves behind: the scoreboard, the transcript, the
/// event log, and the final state (so a caller can hash or snapshot it).
#[derive(Debug)]
pub struct RunResult {
    pub stats: GameStats,
    pub decisions: Vec<Decision>,
    pub events: Vec<Event>,
    pub state: GameState,
    /// Per-player memory activity, empty when no player had memory on.
    pub memory: Vec<crate::memory::PlayerMemory>,
    /// The game was stopped before it ended.
    pub cancelled: bool,
}

impl RunResult {
    /// Package this game as a persistable record.
    pub fn into_record(self, allied: Participant, axis: Participant) -> GameRecord {
        let final_state_hash = Some(stable_hash(self.state.digest().as_bytes()));
        GameRecord {
            version: RECORD_VERSION,
            engine: format!("{}:{}", env!("CARGO_PKG_VERSION"), self.state.scenario_id),
            scenario_id: self.state.scenario_id.clone(),
            scenario: self.state.scenario_name.clone(),
            seed: self.state.seed,
            horizon: self.state.turn_horizon,
            turn_time_limit_secs: None,
            allied,
            axis,
            winner: self.stats.winner,
            turns: self.stats.turns,
            illegal_allied: self.stats.illegal_allied,
            illegal_axis: self.stats.illegal_axis,
            decisions: self.decisions,
            events: self.events,
            session: None,
            final_state_hash,
            memory: self.memory,
            usage: None,
            cancelled: self.cancelled,
        }
    }
}

/// Accumulates the record while forwarding events and decisions to the caller.
struct Sink<F, G> {
    on_events: F,
    on_decision: G,
    pub events: Vec<Event>,
    pub decisions: Vec<Decision>,
}

impl<F, G> Sink<F, G>
where
    F: FnMut(&[Event], &GameState),
    G: FnMut(&Decision),
{
    fn new(on_events: F, on_decision: G) -> Self {
        Sink {
            on_events,
            on_decision,
            events: Vec::new(),
            decisions: Vec::new(),
        }
    }

    fn events(&mut self, events: Vec<Event>, state: &GameState) {
        if events.is_empty() {
            return;
        }
        let start = self.events.len();
        self.events.extend(events);
        (self.on_events)(&self.events[start..], state);
    }

    fn decision(&mut self, decision: Decision) {
        (self.on_decision)(&decision);
        self.decisions.push(decision);
    }

    /// Forward the refusal the engine just logged. `apply` returns `Err` without
    /// handing back events, so the `IllegalAction` it appended to the state log is
    /// rescued here; the early-return paths (game over, not your turn) log nothing
    /// and are synthesised instead. Either way the record holds the refusal.
    fn refusal(
        &mut self,
        state: &GameState,
        log_before: usize,
        side: Side,
        action: &Action,
        error: &ActionError,
    ) {
        let logged = state.log.events.len() > log_before;
        let events = if logged {
            state.log.events[log_before..].to_vec()
        } else {
            vec![Event::IllegalAction {
                turn: state.turn,
                side,
                action: action.clone(),
                error: error.to_string(),
            }]
        };
        self.events(events, state);
    }
}

/// Where a submission was made — captured before the plan is applied, since the
/// plan itself can roll the turn over.
struct Submission {
    seq: u64,
    turn: u32,
    stage: u8,
    phase: Phase,
    side: Side,
    role: Option<Role>,
    event_index: usize,
    obs_hash: String,
    feedback: Option<String>,
    implicit: bool,
}

impl Submission {
    fn at(state: &GameState, side: Side, role: Option<Role>, seq: u64, event_index: usize) -> Self {
        Submission {
            seq,
            turn: state.turn,
            stage: state.stage,
            phase: state.phase,
            side,
            role,
            event_index,
            obs_hash: String::new(),
            feedback: None,
            implicit: false,
        }
    }

    fn decision(
        self,
        proposed: Vec<Action>,
        accepted: Vec<Action>,
        rejected: Vec<RejectedAction>,
        ended_turn: bool,
        model_error: Option<String>,
    ) -> Decision {
        Decision {
            seq: self.seq,
            turn: self.turn,
            stage: self.stage,
            phase: self.phase,
            side: self.side,
            role: self.role,
            event_index: self.event_index,
            obs_hash: self.obs_hash,
            feedback: self.feedback,
            proposed,
            accepted,
            rejected,
            ended_turn,
            implicit: self.implicit,
            forced: false,
            model_error,
        }
    }
}

fn refused(action: &Action, error: &ActionError) -> RejectedAction {
    RejectedAction {
        action: action.clone(),
        error: error.to_string(),
        code: Some(format!("{:?}", error.code)),
    }
}

/// Drive the game to completion, calling `on_events` with each batch of events
/// the engine emits and `on_decision` with each plan a player submitted.
pub async fn run_streaming(
    state: GameState,
    allied: Arc<dyn Agent>,
    axis: Arc<dyn Agent>,
    on_events: impl FnMut(&[Event], &GameState),
    on_decision: impl FnMut(&Decision),
) -> RunResult {
    run_streaming_with_memory(state, allied, axis, &[], on_events, on_decision).await
}

/// Drive the game to completion while capturing each player's own transcript for
/// the memory service. The recorders are fed from the event stream and flushed
/// once per game-turn, so no append ever sits inside a decision.
pub async fn run_streaming_with_memory(
    state: GameState,
    allied: Arc<dyn Agent>,
    axis: Arc<dyn Agent>,
    memory: &[Arc<MemorySession>],
    on_events: impl FnMut(&[Event], &GameState),
    on_decision: impl FnMut(&Decision),
) -> RunResult {
    run_streaming_with_control(state, allied, axis, memory, None, on_events, on_decision).await
}

/// The same driver with a pause gate before every plan submission. A gate is
/// how the live spectator steps through a game without a second rules loop.
pub async fn run_streaming_with_control(
    state: GameState,
    allied: Arc<dyn Agent>,
    axis: Arc<dyn Agent>,
    memory: &[Arc<MemorySession>],
    gate: Option<Arc<dyn TurnGate>>,
    on_events: impl FnMut(&[Event], &GameState),
    on_decision: impl FnMut(&Decision),
) -> RunResult {
    run_streaming_with_time_limit(
        state,
        allied,
        axis,
        memory,
        gate,
        None,
        on_events,
        on_decision,
    )
    .await
}

/// The same driver with a thinking-time budget for each side's turn.
#[allow(clippy::too_many_arguments)]
pub async fn run_streaming_with_time_limit(
    mut state: GameState,
    allied: Arc<dyn Agent>,
    axis: Arc<dyn Agent>,
    memory: &[Arc<MemorySession>],
    gate: Option<Arc<dyn TurnGate>>,
    turn_time_limit: Option<Duration>,
    mut on_events: impl FnMut(&[Event], &GameState),
    on_decision: impl FnMut(&Decision),
) -> RunResult {
    for recorder in memory {
        recorder.start(&state.scenario_name, state.seed).await;
    }
    let mut sink = Sink::new(
        move |events: &[Event], state: &GameState| {
            for recorder in memory {
                for event in events {
                    recorder.observe(event, state);
                }
            }
            on_events(events, state);
        },
        on_decision,
    );
    let mut memory_turn = state.turn;
    let mut illegal_allied = 0u32;
    let mut illegal_axis = 0u32;
    let mut menu_snaps = 0u32;
    let mut paths_computed = 0u32;
    let mut seq = 0u64;

    'game: while !state.is_over() {
        let side = state.active;
        let agent: &dyn Agent = if side == Side::Allied {
            allied.as_ref()
        } else {
            axis.as_ref()
        };

        let clock = TurnClock::new(turn_time_limit);
        let mut plans = 0usize;
        let mut feedback: Option<ActionError> = None;
        let mut owed_prompts = 0;

        loop {
            if plans >= MAX_PLANS_PER_TURN || state.is_over() {
                break;
            }

            if let Some(gate) = &gate {
                clock.pause();
                let allowed = unless_cancelled(
                    &Some(gate.clone()),
                    gate.before_plan(state.turn, state.stage),
                )
                .await;
                clock.resume();
                if allowed.is_none() {
                    break 'game;
                }
            }

            let obs = state.observation(side);
            let at = Submission {
                obs_hash: obs_hash(&obs),
                feedback: feedback.as_ref().map(|e| e.to_string()),
                ..Submission::at(&state, side, None, seq, sink.events.len())
            };

            // A gateway can answer 200 with an empty plan: a reasoning model that
            // ran out of budget, or one that decided nothing was worth doing. That
            // is a lost turn, not a decision, so ask once more before recording it
            // - over 111 turns a flaky gateway otherwise fills the record with
            // endTurns and the game measures nothing.
            let clock_for_call = clock.clone();
            let asked = unless_cancelled(&gate, async {
                let attempt = agent
                    .act_with_clock(&obs, feedback.as_ref(), None, clock_for_call.clone())
                    .await;
                let nudge = match &attempt {
                    // An empty array under load is the gateway shedding work, not the
                    // model declining: back off before asking again.
                    Ok(plan) if plan.is_empty() && !clock_for_call.expired() => EMPTY_PLAN_NUDGE,
                    // Malformed JSON is the same kind of accident - a note with a raw
                    // newline in it, a truncated array - and the same cure: ask once
                    // more, saying what was wrong, instead of losing the turn.
                    Err(e) if e.is_parse_error() && !clock_for_call.expired() => {
                        MALFORMED_PLAN_NUDGE
                    }
                    _ => return attempt,
                };
                clock_for_call.pause();
                tokio::time::sleep(Duration::from_millis(1500)).await;
                clock_for_call.resume();
                agent
                    .act_with_clock(&obs, feedback.as_ref(), Some(nudge), clock_for_call.clone())
                    .await
            })
            .await;
            let Some(attempt) = asked else { break 'game };
            let forced_plan = clock_for_call.take_forced_plan();
            let plan = match attempt {
                Ok(p) if !p.is_empty() => p,
                Ok(_) => {
                    eprintln!("[{}] empty plan twice; ending the turn", agent.name());
                    sink.decision(at.decision(Vec::new(), Vec::new(), Vec::new(), true, Some("empty plan".to_string())));
                    seq += 1;
                    break;
                }
                Err(e) => {
                    eprintln!("[{}] model error: {e}", agent.name());
                    sink.decision(at.decision(
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                        false,
                        Some(model_error_text(&e)),
                    ));
                    seq += 1;
                    break;
                }
            };

            let mut accepted = Vec::new();
            let mut rejected = Vec::new();
            let mut first_error: Option<ActionError> = None;
            let mut ended = false;
            let mut acted = false;
            let mut interrupted = false;

            for action in &plan {
                // Only the runner may force a turn closed.
                let action = match action {
                    Action::ForceEndTurn => &Action::EndTurn,
                    other => other,
                };
                // The model chooses the destination; the engine knows the route.
                // A path through terrain the model could not read is the top refusal
                // at every scale, and it says nothing about the model's intent -
                // which hex it wants is the decision, the step list is arithmetic.
                let action = &resolve_move(&state, &obs, action, &mut menu_snaps, &mut paths_computed);
                let log_before = state.log.events.len();
                match state.apply(side, action) {
                    Ok(events) => {
                        acted = true;
                        accepted.push(action.clone());
                        sink.events(events, &state);
                        // A choice of losses cuts the batch short: the rest
                        // was written without knowing the result.
                        if state.loss_request().is_some() {
                            interrupted = true;
                            break;
                        }
                        // Declaring to move last hands the board over at once.
                        if matches!(action, Action::EndTurn)
                            || state.is_over()
                            || state.active != side
                        {
                            ended = true;
                            break;
                        }
                    }
                    Err(e) => {
                        if side == Side::Allied {
                            illegal_allied += 1;
                        } else {
                            illegal_axis += 1;
                        }
                        rejected.push(refused(action, &e));
                        sink.refusal(&state, log_before, side, action, &e);
                        if first_error.is_none() {
                            first_error = Some(e);
                        }
                    }
                }
            }

            plans += 1;
            // Remember the refused action before the decision consumes the list: the
            // next prompt explains what this unit could have reached instead.
            let refused_action = rejected.last().map(|row| row.action.clone());
            let mut decision = at.decision(plan, accepted, rejected, ended, None);
            decision.forced = forced_plan;
            sink.decision(decision);
            seq += 1;
            while let Some(request) = state.loss_request().cloned() {
                let loser: &dyn Agent = if request.side == Side::Allied {
                    allied.as_ref()
                } else {
                    axis.as_ref()
                };
                let obs = state.observation(request.side);
                // The decision has its own time limit, and the turn's stops.
                clock.pause();
                let answered = unless_cancelled(
                    &gate,
                    settle_losses(
                        &mut sink,
                        &mut state,
                        loser,
                        obs,
                        None,
                        turn_time_limit,
                        &mut seq,
                    ),
                )
                .await;
                clock.resume();
                let Some(illegal) = answered else { break 'game };
                if request.side == Side::Allied {
                    illegal_allied += illegal;
                } else {
                    illegal_axis += illegal;
                }
            }
            // A refusal code is a diagnosis without a prescription. When a move is
            // refused, say which hexes this unit could have reached instead: the
            // model cannot read the map, and "ImpassableHex" tells it nothing about
            // where to go next.
            feedback = first_error.clone().map(|error| match &refused_action {
                Some(action) => match (action, error.code) {
                    (Action::Move { unit, .. }, code)
                        if matches!(
                            code,
                            ActionErrorKind::ImpassableHex
                                | ActionErrorKind::PathDiscontinuous
                                | ActionErrorKind::NotAdjacent
                                | ActionErrorKind::InvalidTarget
                                | ActionErrorKind::UnknownHex
                        ) =>
                    {
                        match reachable_hint(&state, *unit) {
                            Some(hint) => ActionError {
                                code: error.code,
                                message: format!("{} {hint}", error.message),
                            },
                            None => error,
                        }
                    }
                    _ => error,
                },
                None => error,
            });
            // A refusal for attacks still owed is put back to the player, twice
            // at most, before the runner closes the turn and its units retreat.
            let owes = first_error
                .as_ref()
                .is_some_and(|e| e.code == ActionErrorKind::MustAttack);
            owed_prompts += u32::from(owes && !acted);
            let ask_again = owes && owed_prompts <= 2;
            if ended || (!acted && !ask_again && !interrupted) || state.is_over() || clock.expired() {
                break;
            }
        }

        // If the agent never ended its turn (step cap), force it.
        if !state.is_over() && state.active == side {
            force_end_turn(&mut sink, &mut state, side, seq);
            seq += 1;
        }

        // Not once the game is over: nothing may be awaited between the last
        // move and closing the gate, or a finished game could still be cancelled.
        if state.turn != memory_turn && !state.is_over() {
            for recorder in memory {
                recorder.flush().await;
            }
            memory_turn = state.turn;
        }
    }

    // Closed even when the game is over, so the control takes no more cancels.
    let cancelled = gate.as_ref().is_some_and(|gate| gate.close()) && !state.is_over();
    if cancelled {
        // A cancelled game is not something a player remembers.
        for recorder in memory {
            recorder.discard().await;
        }
    } else {
        for recorder in memory {
            let outcome = summarise(
                &sink.decisions,
                &sink.events,
                state.winner,
                state.turn,
                recorder.side(),
            );
            recorder.flush().await;
            recorder.finish(&outcome, state.turn).await;
        }
    }

    RunResult {
        cancelled,
        stats: GameStats {
            winner: state.winner,
            turns: state.turn,
            illegal_allied,
            illegal_axis,
            menu_snaps,
            paths_computed,
        },
        decisions: sink.decisions,
        events: sink.events,
        state,
        memory: memory.iter().map(|recorder| recorder.report()).collect(),
    }
}

/// Ask a player for the losses the engine is waiting on (§15.83). A player that
/// gives no valid answer in two tries has them shared in proportion, so a game
/// cannot stall. Returns the refused answers.
async fn settle_losses<F, G>(
    sink: &mut Sink<F, G>,
    state: &mut GameState,
    agent: &dyn Agent,
    obs: Observation,
    role: Option<Role>,
    time_limit: Option<Duration>,
    seq: &mut u64,
) -> u32
where
    F: FnMut(&[Event], &GameState),
    G: FnMut(&Decision),
{
    let Some(request) = state.loss_request().cloned() else {
        return 0;
    };
    let side = request.side;
    let clock = TurnClock::new(time_limit);
    let mut feedback: Option<ActionError> = None;
    let mut illegal = 0;
    for _ in 0..2 {
        if clock.expired() {
            break;
        }
        let at = Submission {
            obs_hash: obs_hash(&obs),
            feedback: feedback.as_ref().map(|e| e.to_string()),
            ..Submission::at(state, side, role, *seq, sink.events.len())
        };
        let answer = agent
            .act_with_clock(&obs, feedback.as_ref(), None, clock.clone())
            .await;
        let plan = match answer {
            Ok(plan) => plan,
            Err(e) => {
                eprintln!("[{}] model error: {e}", agent.name());
                sink.decision(at.decision(
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    false,
                    Some(model_error_text(&e)),
                ));
                *seq += 1;
                continue;
            }
        };
        let Some(action) = plan
            .iter()
            .find(|a| matches!(a, Action::AllocateLosses { .. }))
            .cloned()
        else {
            feedback = Some(ActionError::new(
                ActionErrorKind::InvalidTarget,
                "answer `loss_request` with one allocateLosses action",
            ));
            continue;
        };
        let log_before = state.log.events.len();
        match state.apply(side, &action) {
            Ok(events) => {
                sink.events(events, state);
                sink.decision(at.decision(plan, vec![action], Vec::new(), false, None));
                *seq += 1;
                return illegal;
            }
            Err(e) => {
                illegal += 1;
                sink.refusal(state, log_before, side, &action, &e);
                sink.decision(at.decision(plan, Vec::new(), vec![refused(&action, &e)], false, None));
                *seq += 1;
                feedback = Some(e);
            }
        }
    }
    let at = Submission {
        implicit: true,
        ..Submission::at(state, side, role, *seq, sink.events.len())
    };
    let action = Action::AllocateLosses {
        losses: request.proportional(),
    };
    let events = state
        .apply(side, &action)
        .expect("the proportional allocation is valid");
    sink.events(events, state);
    sink.decision(at.decision(vec![action.clone()], vec![action], Vec::new(), false, None));
    *seq += 1;
    illegal
}

/// The action's name as a model sees it, for the refusal histogram.
fn action_type(action: &cna_engine::Action) -> String {
    match action {
        cna_engine::Action::Move { .. } => "move",
        cna_engine::Action::Attack { .. } => "attack",
        cna_engine::Action::Assault { .. } => "assault",
        cna_engine::Action::AllocateLosses { .. } => "allocateLosses",
        cna_engine::Action::AirRecon { .. } => "airRecon",
        cna_engine::Action::Bomb { .. } => "bomb",
        cna_engine::Action::SetPlan { .. } => "plan",
        cna_engine::Action::SupplyOrder { .. } => "supplyOrder",
        cna_engine::Action::TruckOrder { .. } => "truckOrder",
        cna_engine::Action::BuildDump { .. } => "buildDump",
        cna_engine::Action::StockDump { .. } => "stockDump",
        cna_engine::Action::ConvoyOrder { .. } => "convoyOrder",
        cna_engine::Action::DeclareInitiative { .. } => "declareInitiative",
        cna_engine::Action::Pass { .. } => "pass",
        cna_engine::Action::EndTurn { .. } | cna_engine::Action::ForceEndTurn => "endTurn",
    }
    .to_string()
}

/// The line the post-game extraction reasons over: outcome plus the refusal
/// histogram, which is the only evidence in the game of a mistake worth learning.
fn summarise(
    decisions: &[Decision],
    events: &[Event],
    winner: Option<Side>,
    turns: u32,
    side: Side,
) -> String {
    let mut refusals: std::collections::BTreeMap<String, u32> = Default::default();
    let mut kinds: std::collections::BTreeMap<String, u32> = Default::default();
    let mut accepted = 0usize;
    for decision in decisions {
        if decision.side != side {
            continue;
        }
        accepted += decision.accepted.len();
        for rejected in &decision.rejected {
            let code = rejected.code.clone().unwrap_or_else(|| "Unknown".to_string());
            *refusals.entry(code).or_default() += 1;
        }
        for action in &decision.proposed {
            *kinds.entry(action_type(action)).or_default() += 1;
        }
    }
    let mut shortages: std::collections::BTreeMap<String, u32> = Default::default();
    let mut strength_lost_to_supply = 0u32;
    let mut trucks_used = 0u32;
    let mut dumps_lost = 0u32;
    let mut dump_supply_lost = 0u32;
    for event in events {
        match event {
            Event::Supply {
                side: event_side,
                by_truck: true,
                ..
            } if *event_side == side => {
                trucks_used += 1;
            }
            Event::Supply {
                side: event_side,
                status,
                reason,
                ..
            } if *event_side == side && status == "outOfSupply" => {
                let key = reason
                    .map(|reason| reason.key().to_string())
                    .unwrap_or_else(|| "unknown".to_string());
                *shortages.entry(key).or_default() += 1;
            }
            Event::SupplyCost {
                side: event_side,
                strength_lost,
                ..
            } if *event_side == side => {
                strength_lost_to_supply += strength_lost;
            }
            Event::DumpLost {
                side: event_side,
                stock,
                ..
            } if *event_side == side => {
                dumps_lost += 1;
                dump_supply_lost += stock.total();
            }
            _ => {}
        }
    }
    let refused: Vec<(String, u32)> = refusals.into_iter().collect();
    let by_type: Vec<(String, u32)> = kinds.into_iter().collect();
    let supply = SupplySummary {
        shortages: shortages.into_iter().collect(),
        strength_lost: strength_lost_to_supply,
        trucks_used,
        dumps_lost,
        dump_supply_lost,
    };
    outcome_summary(
        winner,
        turns,
        decisions.iter().filter(|d| d.side == side).count(),
        accepted,
        &refused,
        &by_type,
        &supply,
    )
}

/// Appended when the reply could not be parsed as a plan at all.
const MALFORMED_PLAN_NUDGE: &str = "Your previous reply was not valid JSON and the turn was not taken. \
Return only a JSON array of action objects, ending with {\"type\":\"endTurn\"}. Keep every `note` \
on one line with no unescaped quotes or newlines.";

/// Appended to the prompt when a model answered with an empty plan.
const EMPTY_PLAN_NUDGE: &str = "Your previous reply was an empty JSON array and the turn was not taken. \
Return 3 to 8 actions as a JSON array, ending with {\"type\":\"endTurn\"}; include a \
supplyOrder or truckOrder alongside them when your supply orders change. Use the move menu rather than \
inventing paths.";

/// The five staff roles in play order.
pub const ROLES: [Role; 5] = [
    Role::CinC,
    Role::Logistics,
    Role::Air,
    Role::FrontLine,
    Role::RearArea,
];

/// Close a turn the agent left open, recording it as an implicit decision.
fn force_end_turn<F, G>(sink: &mut Sink<F, G>, state: &mut GameState, side: Side, seq: u64)
where
    F: FnMut(&[Event], &GameState),
    G: FnMut(&Decision),
{
    let at = Submission {
        implicit: true,
        ..Submission::at(state, side, None, seq, sink.events.len())
    };
    let log_before = state.log.events.len();
    // With attacks still owed, only the forced form closes the turn (§10.36).
    let end = match state.validate(side, &Action::EndTurn) {
        Ok(()) => Action::EndTurn,
        Err(_) => Action::ForceEndTurn,
    };
    match state.apply(side, &end) {
        Ok(events) => {
            sink.events(events, state);
            sink.decision(at.decision(
                vec![end.clone()],
                vec![end],
                Vec::new(),
                true,
                None,
            ));
        }
        Err(e) => {
            sink.refusal(state, log_before, side, &end, &e);
            sink.decision(at.decision(
                vec![end.clone()],
                Vec::new(),
                vec![refused(&end, &e)],
                false,
                None,
            ));
        }
    }
}

fn model_error_text(error: &ModelError) -> String {
    error.to_string()
}

/// The units a role *commands* in an action (attacker + air support, the moving
/// unit, or the sortieing squadron); the target is an enemy and is not counted.
fn controlled_units(action: &Action) -> Vec<UnitId> {
    match action {
        Action::Move { unit, .. } => vec![*unit],
        Action::Attack {
            attacker,
            air_support,
            ..
        } => {
            let mut v = vec![*attacker];
            v.extend_from_slice(air_support);
            v
        }
        Action::Assault { assaults } => assaults
            .iter()
            .flat_map(|a| {
                a.attackers
                    .iter()
                    .map(|c| c.unit)
                    .chain(a.air_support.iter().copied())
            })
            .collect(),
        Action::AirRecon { squadron, .. } | Action::Bomb { squadron, .. } => vec![*squadron],
        Action::SetPlan { unit, .. } => vec![*unit],
        Action::BuildDump { unit } => vec![*unit],
        // Supply, truck and dump stock orders are side-level standing orders,
        // checked by role in the team loop (only the CinC may send them).
        Action::SupplyOrder { .. }
        | Action::TruckOrder { .. }
        | Action::StockDump { .. }
        | Action::ConvoyOrder { .. }
        // The engine only accepts the units it asked about.
        | Action::AllocateLosses { .. } => {
            vec![]
        }
        Action::DeclareInitiative { .. }
        | Action::Pass
        | Action::EndTurn
        | Action::ForceEndTurn => vec![],
    }
}

/// Drive the game with a five-agent team per side (5v5), one agent per role.
/// Each role sees only its controlled units plus visible enemies, and may not
/// act with units outside its command (such actions count as illegal).
pub async fn run_streaming_team(
    mut state: GameState,
    allied: [Arc<dyn Agent>; 5],
    axis: [Arc<dyn Agent>; 5],
    on_events: impl FnMut(&[Event], &GameState),
    on_decision: impl FnMut(&Decision),
) -> RunResult {
    let mut sink = Sink::new(on_events, on_decision);
    let mut illegal_allied = 0u32;
    let mut illegal_axis = 0u32;
    // The team game runs five agents per side, so this counter is only here to keep
    // the shared struct honest; snapping is done by the single-agent loop.
    let menu_snaps = 0u32;
    let paths_computed = 0u32;
    let mut seq = 0u64;

    while !state.is_over() {
        let side = state.active;
        let team = if side == Side::Allied { &allied } else { &axis };

        let mut plans = 0usize;
        'turn: loop {
            if plans >= MAX_PLANS_PER_TURN || state.is_over() {
                break;
            }
            let mut acted = false;
            for (i, &role) in ROLES.iter().enumerate() {
                if state.is_over() {
                    break 'turn;
                }
                let agent = team[i].as_ref();
                let obs = state.role_observation(role, side);
                let at = Submission {
                    obs_hash: obs_hash(&obs),
                    ..Submission::at(&state, side, Some(role), seq, sink.events.len())
                };
                let plan = match agent.act_with_context(&obs, None, None).await {
                    Ok(p) => p,
                    Err(e) => {
                        eprintln!("[{}] model error: {e}", agent.name());
                        sink.decision(at.decision(
                            Vec::new(),
                            Vec::new(),
                            Vec::new(),
                            false,
                            Some(model_error_text(&e)),
                        ));
                        seq += 1;
                        continue;
                    }
                };

                let mut accepted = Vec::new();
                let mut rejected = Vec::new();
                let mut ended = false;
                let mut interrupted = false;

                for action in &plan {
                    if state.is_over() {
                        break;
                    }
                    let action = match action {
                        Action::ForceEndTurn => &Action::EndTurn,
                        other => other,
                    };
                    // Role-control check: a role may only command its own units;
                    // the side's standing supply order belongs to the CinC alone.
                    let controls = if matches!(
                        action,
                        Action::SupplyOrder { .. }
                            | Action::TruckOrder { .. }
                            | Action::StockDump { .. }
                            | Action::ConvoyOrder { .. }
                            | Action::DeclareInitiative { .. }
                    ) {
                        role.sets_supply_order()
                    } else {
                        controlled_units(action).iter().all(|&u| {
                            state
                                .units
                                .get(&u)
                                .map(|unit| role.controls(unit))
                                .unwrap_or(false)
                        })
                    };
                    if !controls {
                        if side == Side::Allied {
                            illegal_allied += 1;
                        } else {
                            illegal_axis += 1;
                        }
                        let error = if matches!(action, Action::SupplyOrder { .. }) {
                            "only the CinC may set the supply order".to_string()
                        } else if matches!(action, Action::TruckOrder { .. }) {
                            "only the CinC may set the truck order".to_string()
                        } else if matches!(action, Action::StockDump { .. }) {
                            "only the CinC may stock a dump".to_string()
                        } else if matches!(action, Action::ConvoyOrder { .. }) {
                            "only the CinC may order convoys".to_string()
                        } else if matches!(action, Action::DeclareInitiative { .. }) {
                            "only the CinC may declare the initiative".to_string()
                        } else {
                            format!("not {role:?}'s to command")
                        };
                        let refusal = RejectedAction {
                            action: action.clone(),
                            error: error.clone(),
                            code: Some("NotControlled".to_string()),
                        };
                        sink.events(
                            vec![Event::IllegalAction {
                                turn: state.turn,
                                side,
                                action: action.clone(),
                                error,
                            }],
                            &state,
                        );
                        rejected.push(refusal);
                        continue;
                    }
                    let log_before = state.log.events.len();
                    match state.apply(side, action) {
                        Ok(events) => {
                            acted = true;
                            accepted.push(action.clone());
                            sink.events(events, &state);
                            if state.loss_request().is_some() {
                                interrupted = true;
                                break;
                            }
                            if matches!(action, Action::EndTurn) || state.active != side {
                                ended = true;
                                break;
                            }
                        }
                        Err(e) => {
                            if side == Side::Allied {
                                illegal_allied += 1;
                            } else {
                                illegal_axis += 1;
                            }
                            rejected.push(refused(action, &e));
                            sink.refusal(&state, log_before, side, action, &e);
                        }
                    }
                }
                sink.decision(at.decision(plan, accepted, rejected, ended, None));
                seq += 1;
                // The CinC of the side concerned allocates its losses.
                while let Some(request) = state.loss_request().cloned() {
                    let team = if request.side == Side::Allied { &allied } else { &axis };
                    let obs = state.role_observation(Role::CinC, request.side);
                    let illegal = settle_losses(
                        &mut sink,
                        &mut state,
                        team[0].as_ref(),
                        obs,
                        Some(Role::CinC),
                        None,
                        &mut seq,
                    )
                    .await;
                    if request.side == Side::Allied {
                        illegal_allied += illegal;
                    } else {
                        illegal_axis += illegal;
                    }
                }
                if interrupted {
                    // The roles left this round see the result.
                    continue;
                }
                if ended {
                    break 'turn;
                }
            }
            plans += 1;
            if !acted {
                break; // no role acted; avoid a livelock
            }
        }

        if !state.is_over() && state.active == side {
            force_end_turn(&mut sink, &mut state, side, seq);
        }
        seq += 1;
    }

    RunResult {
        cancelled: false,
        stats: GameStats {
            winner: state.winner,
            turns: state.turn,
            illegal_allied,
            illegal_axis,
            menu_snaps,
            paths_computed,
        },
        decisions: sink.decisions,
        events: sink.events,
        state,
        memory: Vec::new(),
    }
}
