//! Headless benchmark runner: plays a round-robin of games between agents,
//! updates Elo, and persists each game's record (decisions + event log) for later
//! spectating, replay and analysis.

use cna_engine::{compass_scenario, default_scenario, GameState, Hex, Side};
use cna_models::{
    build_agent, run_streaming_team, run_streaming_with_memory, run_session_id, Agent, AgentConfig,
    MemoryAgent, MemoryClient, MemorySession, Participant, RecallMode,
};
use std::path::PathBuf;
use std::sync::Arc;

const DEFAULT_GAMES_PER_PAIR: usize = 1;
const DEFAULT_SEED: u64 = 42;

/// Where memory lives for a run and under which player ids.
#[derive(Debug, Clone)]
struct MemoryOptions {
    url: String,
    arm: RecallMode,
    player_prefix: String,
}

impl MemoryOptions {
    /// One brain per seat, named `<prefix><seat>`. The seat keeps its memory
    /// across games — that is what the paired comparison measures.
    fn seat(
        &self,
        seat: &str,
        side: Side,
        session: &str,
    ) -> (Arc<MemoryClient>, Arc<MemorySession>) {
        let client = Arc::new(MemoryClient::new(
            self.url.clone(),
            format!("{}{seat}", self.player_prefix),
            self.arm,
        ));
        let recorder = Arc::new(MemorySession::new(client.clone(), side, session));
        (client, recorder)
    }
}

#[derive(Debug)]
struct GameResult {
    winner: Option<Side>,
    turns: u32,
    illegal_allied: u32,
    illegal_axis: u32,
    /// Moves the engine re-routed to the offered path: the destination was legal,
    /// the step list was not.
    menu_snaps: u32,
    paths_computed: u32,
    record: cna_models::GameRecord,
}

async fn run_game(
    allied: Arc<dyn Agent>,
    axis: Arc<dyn Agent>,
    seed: u64,
    turns: Option<u32>,
    scenario_id: Option<&str>,
    compass: bool,
    memory: Option<&MemoryOptions>,
) -> GameResult {
    let mut scenario = pick_scenario(scenario_id, compass);
    if let Some(t) = turns {
        scenario.turn_horizon = t;
    }
    let state = GameState::new(scenario, seed);
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let session = run_session_id(&state.scenario_name, seed, started);
    let allied_seat = Participant::named(allied.name());
    let axis_seat = Participant::named(axis.name());

    let mut recorders: Vec<Arc<MemorySession>> = Vec::new();
    let (allied, axis) = match memory {
        Some(options) => {
            let (allied_client, allied_recorder) =
                options.seat(allied.name(), Side::Allied, &session);
            let (axis_client, axis_recorder) = options.seat(axis.name(), Side::Axis, &session);
            recorders.push(allied_recorder);
            recorders.push(axis_recorder);
            let allied: Arc<dyn Agent> =
                Arc::new(MemoryAgent::new(allied, allied_client, session.clone()));
            let axis: Arc<dyn Agent> =
                Arc::new(MemoryAgent::new(axis, axis_client, session.clone()));
            (allied, axis)
        }
        None => (allied, axis),
    };

    let result =
        run_streaming_with_memory(state, allied, axis, &recorders, |_ev, _st| {}, |_d| {}).await;
    let stats = result.stats.clone();
    let mut record = result.into_record(allied_seat, axis_seat);
    // The record names its own session: a replay of the same seed gets a new id,
    // so a demo or a probe cannot read the other game's week 19.
    record.session = Some(session.clone());
    GameResult {
        winner: stats.winner,
        turns: stats.turns,
        illegal_allied: stats.illegal_allied,
        illegal_axis: stats.illegal_axis,
        menu_snaps: stats.menu_snaps,
        paths_computed: stats.paths_computed,
        record,
    }
}

async fn run_team_game(
    team_a: [Arc<dyn Agent>; 5],
    team_b: [Arc<dyn Agent>; 5],
    seed: u64,
    turns: Option<u32>,
) -> GameResult {
    let mut scenario = default_scenario();
    if let Some(t) = turns {
        scenario.turn_horizon = t;
    }
    let state = GameState::new(scenario, seed);
    let allied_seat = Participant::named(format!("{} (team)", team_a[0].name()));
    let axis_seat = Participant::named(format!("{} (team)", team_b[0].name()));
    let result = run_streaming_team(state, team_a, team_b, |_ev, _st| {}, |_d| {}).await;
    let stats = result.stats.clone();
    let mut record = result.into_record(allied_seat, axis_seat);
    GameResult {
        winner: stats.winner,
        turns: stats.turns,
        illegal_allied: stats.illegal_allied,
        illegal_axis: stats.illegal_axis,
        menu_snaps: stats.menu_snaps,
        paths_computed: stats.paths_computed,
        record,
    }
}

fn expected(ra: f64, rb: f64) -> f64 {
    1.0 / (1.0 + 10f64.powf((rb - ra) / 400.0))
}

fn update_elo(ra: f64, rb: f64, score_a: f64, k: f64) -> (f64, f64) {
    let ea = expected(ra, rb);
    (ra + k * (score_a - ea), rb + k * (1.0 - score_a - (1.0 - ea)))
}

fn outcome_score(winner: Option<Side>) -> (f64, f64) {
    match winner {
        Some(Side::Allied) => (1.0, 0.0),
        Some(Side::Axis) => (0.0, 1.0),
        None => (0.5, 0.5),
    }
}

#[derive(Debug)]
struct Args {
    games: usize,
    seed: u64,
    config: Option<PathBuf>,
    turns: Option<u32>,
    teams: bool,
    compass: bool,
    /// A scenario id from `Scenario::by_id`; `--compass` is the shorthand for
    /// `--scenario compass-full`.
    scenario: Option<String>,
    /// Print what the scenario hands each side and exit: how a scenario is
    /// balanced is a fact about the setup, not something to infer from who won.
    balance: bool,
    memory_url: Option<String>,
    memory_arm: Option<RecallMode>,
    player_prefix: String,
    /// Where records are written. Arms run in parallel, so a shared `games/`
    /// directory is a race that loses whole games.
    out_dir: PathBuf,
}

fn parse_args() -> Args {
    let mut args = Args {
        games: DEFAULT_GAMES_PER_PAIR,
        seed: DEFAULT_SEED,
        config: None,
        turns: None,
        teams: false,
        compass: false,
        scenario: None,
        balance: false,
        memory_url: None,
        memory_arm: None,
        player_prefix: String::new(),
        out_dir: PathBuf::from("games"),
    };

    let mut rest = std::env::args().skip(1).peekable();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--games" => {
                if let Some(v) = rest.next() {
                    args.games = v.parse().unwrap_or(DEFAULT_GAMES_PER_PAIR);
                }
            }
            "--seed" => {
                if let Some(v) = rest.next() {
                    args.seed = v.parse().unwrap_or(DEFAULT_SEED);
                }
            }
            "--out" => {
                if let Some(v) = rest.next() {
                    args.out_dir = PathBuf::from(v);
                }
            }
            "--config" => {
                args.config = rest.next().map(PathBuf::from);
            }
            "--turns" => {
                args.turns = rest.next().and_then(|v| v.parse().ok());
            }
            "--teams" => {
                args.teams = true;
            }
            "--compass" => {
                args.compass = true;
            }
            "--scenario" => {
                args.scenario = rest.next();
            }
            "--balance" => {
                args.balance = true;
            }
            "--list-scenarios" => {
                for id in cna_engine::Scenario::ids() {
                    println!("{id}");
                }
                std::process::exit(0);
            }
            "--memory" => {
                args.memory_url = match rest.peek() {
                    Some(next) if !next.starts_with("--") => rest.next(),
                    _ => Some(cna_models::env::required("MEMORY_URL").unwrap_or_else(|error| {
                        eprintln!("--memory without a URL: {error}");
                        std::process::exit(2);
                    })),
                };
            }
            "--memory-arm" => {
                if let Some(v) = rest.next() {
                    match RecallMode::from_name(&v) {
                        Some(mode) => args.memory_arm = Some(mode),
                        None => eprintln!(
                            "unknown --memory-arm {v:?}; expected off|transcript|graph|both"
                        ),
                    }
                }
            }
            "--player-prefix" => {
                args.player_prefix = rest.next().unwrap_or_default();
            }
            _ => {}
        }
    }
    args
}

fn load_agents(config: Option<PathBuf>) -> Vec<Arc<dyn Agent>> {
    if let Some(path) = config {
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        let configs: Vec<AgentConfig> = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("invalid agent config {}: {e}", path.display()));
        configs.iter().map(|c| Arc::from(build_agent(c))).collect()
    } else {
        vec![
            Arc::from(build_agent(&AgentConfig::mock("mock-a"))),
            Arc::from(build_agent(&AgentConfig::mock("mock-b"))),
        ]
    }
}

/// The scenario to play: an id from the registry, or the two historical shortcuts.
fn pick_scenario(id: Option<&str>, compass: bool) -> cna_engine::Scenario {
    if let Some(id) = id {
        return cna_engine::Scenario::by_id(id).unwrap_or_else(|| {
            eprintln!(
                "unknown --scenario {id:?}; known: {}",
                cna_engine::Scenario::ids().join(", ")
            );
            std::process::exit(2);
        });
    }
    if compass {
        compass_scenario()
    } else {
        default_scenario()
    }
}

/// What the scenario hands each side, before any model touches it.
///
/// "The Axis wins every game" is only a result about the players if the setup does
/// not already decide it. This prints the setup: who holds the objectives, who has
/// the strength, and how far the attacker has to walk - so a scenario's bias is a
/// number in the log rather than an inference from the scoreboard.
fn print_balance(scenario: cna_engine::Scenario) {
    let name = scenario.name.clone();
    let id = scenario.id.clone();
    let horizon = scenario.turn_horizon;
    let (year, month) = (scenario.start_year, scenario.start_month);

    // Read the deployment, not the state a week later. The question this gate
    // asks is what the setup hands each side, and the opening supply phase is
    // not part of the setup: a unit parked off the road loses a strength point
    // before anyone moves, which is a fact about supply reach, not about odds.
    let mut count = [0usize; 2];
    let mut strength = [0u32; 2];
    let mut deployed: Vec<(Hex, Side)> = Vec::new();
    for spec in &scenario.units {
        let i = usize::from(spec.side == Side::Axis);
        count[i] += 1;
        strength[i] += u32::from(spec.strength);
        deployed.push((Hex::from_offset(spec.row, spec.col), spec.side));
    }

    let objectives = scenario.map.objectives.clone();
    let mut held = [0usize; 2];
    for &hex in &objectives {
        match deployed.iter().find(|(h, _)| *h == hex).map(|(_, s)| *s) {
            Some(Side::Allied) => held[0] += 1,
            Some(Side::Axis) => held[1] += 1,
            None => {}
        }
    }
    let allied_distance = objectives
        .iter()
        .filter(|&&hex| !deployed.iter().any(|(h, s)| *h == hex && *s == Side::Allied))
        .filter_map(|&hex| {
            deployed
                .iter()
                .filter(|(_, s)| *s == Side::Allied)
                .map(|(h, _)| h.distance(hex))
                .min()
        })
        .min()
        .unwrap_or(0);
    println!("scenario: {name} ({id}), horizon {horizon} turns from {year}-{month:02}");
    println!(
        "objectives: {} - Allied holds {}, Axis holds {}, unheld {}",
        objectives.len(),
        held[0],
        held[1],
        objectives.len() - held[0] - held[1]
    );
    println!(
        "forces: Allied {} units / {} strength, Axis {} units / {} strength",
        count[0], strength[0], count[1], strength[1]
    );
    println!(
        "the task: the Allies must take {} objective(s), the nearest {} hexes from one of their units; the Axis must not lose the {} it holds",
        objectives.len() - held[0],
        allied_distance,
        held[1]
    );
    // One machine-readable line, so a script can refuse to run a lopsided series.
    println!(
        "balance: id={id} allied_units={} allied_strength={} axis_units={} axis_strength={} objectives={} allied_holds={} axis_holds={} allied_task={}",
        count[0],
        strength[0],
        count[1],
        strength[1],
        objectives.len(),
        held[0],
        held[1],
        objectives.len() - held[0]
    );
}

#[tokio::main]
async fn main() {
    cna_models::env::load();
    let args = parse_args();
    let memory = args.memory_url.as_ref().map(|url| {
        Arc::new(MemoryOptions {
            url: url.clone(),
            arm: args.memory_arm.unwrap_or(RecallMode::Both),
            player_prefix: args.player_prefix.clone(),
        })
    });

    if args.balance {
        let mut scenario = pick_scenario(args.scenario.as_deref(), args.compass);
        if let Some(t) = args.turns {
            scenario.turn_horizon = t;
        }
        print_balance(scenario);
        return;
    }

    if args.teams {
        if memory.is_some() {
            eprintln!("[memory] --teams seats are not wired to memory; ignoring --memory");
        }
        // 5v5 smoke run: five mock roles per side.
        let team_a: [Arc<dyn Agent>; 5] = std::array::from_fn(|i| {
            Arc::from(build_agent(&AgentConfig::mock(&format!("mock-a-{i}"))))
        });
        let team_b: [Arc<dyn Agent>; 5] = std::array::from_fn(|i| {
            Arc::from(build_agent(&AgentConfig::mock(&format!("mock-b-{i}"))))
        });
        let r = run_team_game(team_a, team_b, args.seed, args.turns).await;
        println!(
            "5v5: winner={:?} turns={} illegal_allied={} illegal_axis={}",
            r.winner, r.turns, r.illegal_allied, r.illegal_axis
        );
        return;
    }

    let scenario_id = Arc::new(args.scenario.clone());
    let players = load_agents(args.config);

    if players.len() < 2 {
        eprintln!("need at least 2 agents");
        std::process::exit(1);
    }

    // Build the schedule and spawn all games concurrently.
    let mut schedule: Vec<(usize, usize, u64)> = Vec::new();
    let mut seed = args.seed;
    for i in 0..players.len() {
        for j in (i + 1)..players.len() {
            for g in 0..args.games {
                let (ai, bi) = if g % 2 == 0 { (i, j) } else { (j, i) };
                schedule.push((ai, bi, seed));
                seed = seed.wrapping_add(1);
            }
        }
    }

    let handles: Vec<_> = schedule
        .iter()
        .map(|&(ai, bi, s)| {
            let allied = players[ai].clone();
            let axis = players[bi].clone();
            let an = players[ai].name().to_string();
            let bn = players[bi].name().to_string();
            let memory = memory.clone();
            let scenario_id = scenario_id.clone();
            tokio::spawn(async move {
                let r = run_game(allied, axis, s, args.turns, scenario_id.as_deref(), args.compass, memory.as_deref()).await;
                (s, an, bn, r)
            })
        })
        .collect();

    // Apply Elo in schedule order (deterministic).
    let mut elo: Vec<f64> = vec![1500.0; players.len()];
    let k = 32.0;
    std::fs::create_dir_all("games").ok();

    for (idx, handle) in handles.into_iter().enumerate() {
        let (s, an, bn, r) = handle.await.expect("game task panicked");
        let (ai, bi, _) = schedule[idx];
        let (sa, _sb) = outcome_score(r.winner);
        let (na, nb) = update_elo(elo[ai], elo[bi], sa, k);
        elo[ai] = na;
        elo[bi] = nb;

        let record = r.record;
        cna_models::memory::post_league(args.memory_url.as_deref(), &record).await;
        let path = args.out_dir.join(format!("game_{s}.json"));
        std::fs::create_dir_all(&args.out_dir).ok();
        if let Ok(json) = serde_json::to_string_pretty(&record) {
            std::fs::write(&path, json).ok();
        }

        let winner = r
            .winner
            .map(|w| w.to_string())
            .unwrap_or_else(|| "draw".to_string());
        println!(
            "[{s:04}] {an:>12} vs {bn:<12} -> {winner:8} (turns {}, illegal {}/{}, snapped {}/{} -> elo {:.0}/{:.0})",
            r.turns, r.illegal_allied, r.illegal_axis, r.menu_snaps, r.paths_computed, elo[ai], elo[bi]
        );
    }

    // Final ranking.
    let mut rank: Vec<(usize, f64)> = (0..players.len()).map(|i| (i, elo[i])).collect();
    rank.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    println!("\n=== Elo ranking ===");
    for (i, (idx, rating)) in rank.iter().enumerate() {
        println!("{}. {:>12}  {:.0}", i + 1, players[*idx].name(), rating);
    }
}
