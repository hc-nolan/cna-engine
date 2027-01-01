//! HTTP client for the memory service (`memory/docs/api.md`), the prompt-context
//! wrapper around an [`Agent`], and the per-player session recorder the game loop
//! feeds.
//!
//! Memory is an advantage, never a dependency: every call here is fallible, and a
//! failure logs one warning and leaves the run with no memory rather than
//! stopping it. Nothing in this module touches engine state — memory only changes
//! what an agent is told before it decides.

use crate::clock::TurnClock;
use crate::{Agent, ModelError};
use async_trait::async_trait;
use cna_engine::{Action, ActionError, Event, GameState, Hex, Observation, Side, UnitId};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde::de::DeserializeOwned;
use std::sync::Arc;
use std::time::Duration;

/// Retrieval arm recall serves. `Off` never calls the service, so an
/// observation-only baseline is bit-identical to a run with no memory at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RecallMode {
    Off,
    Transcript,
    Graph,
    Both,
}

impl RecallMode {
    pub fn name(self) -> &'static str {
        match self {
            RecallMode::Off => "off",
            RecallMode::Transcript => "transcript",
            RecallMode::Graph => "graph",
            RecallMode::Both => "both",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "off" => Some(RecallMode::Off),
            "transcript" => Some(RecallMode::Transcript),
            "graph" => Some(RecallMode::Graph),
            "both" => Some(RecallMode::Both),
            _ => None,
        }
    }

    pub fn enabled(self) -> bool {
        self != RecallMode::Off
    }
}

/// How many pointers a recall asks for (the service's own default).
pub const RECALL_LIMIT: usize = 6;

/// How long a recall may take before the turn continues without memory.
const RECALL_TIMEOUT: Duration = Duration::from_secs(10);

/// One line of the transcript: a turn, a refusal, an elimination, the outcome.
/// `seq` is per session and monotonic; the server assigns one when it is absent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryEvent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    pub text: String,
}

/// One citation behind a recall block.
///
/// The published contract names the fields `label` / `session` / `via`; the
/// service as built returns `kind` / `citation`. Both spellings deserialize.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryPointer {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, alias = "kind")]
    pub label: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default, alias = "citation")]
    pub session: Option<String>,
    #[serde(default)]
    pub seq: Option<u32>,
    #[serde(default)]
    pub score: f32,
    #[serde(default)]
    pub via: Option<String>,
}

/// What the player knows that bears on a situation. `block` is the only field a
/// consumer has to use; it is empty when nothing was found.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RecallResponse {
    #[serde(default)]
    pub block: String,
    #[serde(default)]
    pub pointers: Vec<MemoryPointer>,
    #[serde(default, alias = "approxTokens")]
    pub tokens: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct HealthResponse {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub players: Vec<String>,
    #[serde(default)]
    pub embedder: Option<String>,
    #[serde(default)]
    pub llm: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct WrittenCounts {
    #[serde(default)]
    pub procedures: u32,
    #[serde(default)]
    pub doctrines: u32,
    #[serde(default)]
    pub facts: u32,
}

/// Result of the gated post-game extraction.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ReflectResponse {
    #[serde(default)]
    pub reusable: Option<bool>,
    #[serde(default)]
    pub wrote: Option<bool>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default)]
    pub skipped: Option<String>,
    #[serde(default)]
    pub written: Option<WrittenCounts>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionRequest<'a> {
    pub id: &'a str,
    pub scenario: &'a str,
    pub seed: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppendEventsRequest<'a> {
    pub session: &'a str,
    pub events: &'a [MemoryEvent],
}

#[derive(Debug, Clone, Serialize)]
pub struct RecallRequest<'a> {
    pub query: &'a str,
    pub entities: &'a [String],
    pub limit: usize,
    pub mode: RecallMode,
    /// Which game this question is about. Continuity means "what happened in
    /// *this* game": a turn number alone collides with every earlier game's week
    /// 19, so events are scoped while knowledge (facts, procedures) stays global.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<&'a str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReflectRequest<'a> {
    pub session: &'a str,
    pub outcome: &'a str,
}

#[derive(Debug, Clone, Serialize)]
pub struct EndSessionRequest<'a> {
    pub session: &'a str,
    pub outcome: &'a str,
    pub turns: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct SessionResponse {
    #[serde(default)]
    session: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct AppendResponse {
    #[serde(default)]
    written: usize,
}

/// One player's brain, reached over HTTP.
pub struct MemoryClient {
    base_url: String,
    player: String,
    mode: RecallMode,
    http: reqwest::Client,
    tally: Mutex<RecallTally>,
}

/// How often this player's memory was consulted and how often it answered. A
/// null ablation result means nothing if the recall block was empty every turn,
/// so the counts travel in the record.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct RecallTally {
    pub calls: u64,
    /// Calls that came back with something to say.
    pub blocks: u64,
    /// Total characters of recalled text the model was shown.
    pub chars: u64,
}

impl MemoryClient {
    pub fn new(base_url: impl Into<String>, player: impl Into<String>, mode: RecallMode) -> Self {
        MemoryClient {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            player: player.into(),
            mode,
            http: reqwest::Client::new(),
            tally: Mutex::new(RecallTally::default()),
        }
    }

    pub fn tally(&self) -> RecallTally {
        *self.tally.lock()
    }

    pub fn player_name(&self) -> &str {
        &self.player
    }

    pub fn player(&self) -> &str {
        &self.player
    }

    pub fn mode(&self) -> RecallMode {
        self.mode
    }

    /// Liveness of the service and the models it is configured with.
    pub async fn health(&self) -> Result<HealthResponse, ModelError> {
        get_json(&self.http, &format!("{}/health", self.base_url)).await
    }

    /// Open (or resume) the session that identifies this game. Returns its id.
    pub async fn start_session(
        &self,
        id: &str,
        scenario: &str,
        seed: u64,
    ) -> Result<String, ModelError> {
        let body = SessionRequest { id, scenario, seed };
        let response: SessionResponse =
            post_json(&self.http, &self.player_url("session"), &body).await?;
        Ok(if response.session.is_empty() {
            id.to_string()
        } else {
            response.session
        })
    }

    /// Append events to the transcript. Returns how many were newly stored, so a
    /// retried flush is visible as `0`.
    pub async fn append_events(
        &self,
        session: &str,
        events: &[MemoryEvent],
    ) -> Result<usize, ModelError> {
        let body = AppendEventsRequest { session, events };
        let response: AppendResponse =
            post_json(&self.http, &self.player_url("events"), &body).await?;
        Ok(response.written)
    }

    /// One episode: what a stretch of play was about, and which units and hexes it
    /// involved. Episodes are what make entity-anchored recall possible at all —
    /// without them the graph has no connection to the board.
    pub async fn write_episode(
        &self,
        session: &str,
        episode: &MemoryEpisode,
    ) -> Result<(), ModelError> {
        #[derive(serde::Serialize)]
        struct Body<'a> {
            session: &'a str,
            id: &'a str,
            kind: &'a str,
            seq: Option<u64>,
            turn: u32,
            text: &'a str,
            entities: &'a [String],
        }
        let body = Body {
            session,
            id: &episode.id,
            kind: "turn",
            seq: episode.seq,
            turn: episode.turn,
            text: &episode.text,
            entities: &episode.entities,
        };
        let _: serde_json::Value = post_json(&self.http, &self.player_url("episode"), &body).await?;
        Ok(())
    }

    /// What this player knows that bears on `query`. The request deliberately
    /// carries no `session`: recall is about everything this player has played,
    /// and the service scopes transcript search to the session it is given.
    /// With [`RecallMode::Off`] this returns an empty response without touching
    /// the network.
    pub async fn recall(
        &self,
        query: &RecallQuery,
        limit: usize,
        session: Option<&str>,
    ) -> Result<RecallResponse, ModelError> {
        if !self.mode.enabled() {
            return Ok(RecallResponse::default());
        }
        let body = RecallRequest {
            query: &query.query,
            entities: &query.entities,
            limit,
            mode: self.mode,
            session: session,
        };
        let response: RecallResponse = post_json(&self.http, &self.player_url("recall"), &body).await?;
        let mut tally = self.tally.lock();
        tally.calls += 1;
        if !response.block.trim().is_empty() {
            tally.blocks += 1;
            tally.chars += response.block.chars().count() as u64;
        }
        Ok(response)
    }

    /// Gated post-game extraction: did anything reusable happen?
    pub async fn reflect(
        &self,
        session: &str,
        outcome: &str,
    ) -> Result<ReflectResponse, ModelError> {
        let body = ReflectRequest { session, outcome };
        post_json(&self.http, &self.player_url("reflect"), &body).await
    }

    /// Close a session with its outcome and turn count.
    pub async fn end_session(
        &self,
        session: &str,
        outcome: &str,
        turns: u32,
    ) -> Result<(), ModelError> {
        let body = EndSessionRequest {
            session,
            outcome,
            turns,
        };
        let _: serde_json::Value = post_json(&self.http, &self.player_url("end"), &body).await?;
        Ok(())
    }

    /// Remove everything stored about one session.
    pub async fn forget_session(&self, session: &str) -> Result<(), ModelError> {
        let body = serde_json::json!({ "session": session });
        let _: serde_json::Value = post_json(&self.http, &self.player_url("forget"), &body).await?;
        Ok(())
    }

    fn player_url(&self, path: &str) -> String {
        format!(
            "{}/v1/{}/{}",
            self.base_url,
            encode_segment(&self.player),
            path
        )
    }
}

async fn post_json<B, T>(http: &reqwest::Client, url: &str, body: &B) -> Result<T, ModelError>
where
    B: Serialize + ?Sized,
    T: DeserializeOwned,
{
    let response = http
        .post(url)
        .json(body)
        .send()
        .await
        .map_err(|e| ModelError::Http(e.to_string()))?;
    read_json(response).await
}

async fn get_json<T: DeserializeOwned>(http: &reqwest::Client, url: &str) -> Result<T, ModelError> {
    let response = http
        .get(url)
        .send()
        .await
        .map_err(|e| ModelError::Http(e.to_string()))?;
    read_json(response).await
}

async fn read_json<T: DeserializeOwned>(response: reqwest::Response) -> Result<T, ModelError> {
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|e| ModelError::Http(e.to_string()))?;
    if !status.is_success() {
        return Err(ModelError::Api(format!("{status}: {text}")));
    }
    serde_json::from_str(&text).map_err(|e| ModelError::Parse(format!("{e}: {text}")))
}

/// A recall request phrased from one observation: a short keyword query plus the
/// entity keys the graph is indexed by (`unit/<id>`, `hex/<q>,<r>`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecallQuery {
    pub query: String,
    pub entities: Vec<String>,
}

/// Names from the observation a query may mention.
const QUERY_NAMES: usize = 6;
/// Entity keys a query may name, so a request stays small.
const QUERY_ENTITIES: usize = 12;

impl RecallQuery {
    pub fn from_observation(obs: &Observation) -> Self {
        // Own units come first in the observation, so the names quoted are the
        // ones the agent is actually looking at.
        let mut names: Vec<&str> = Vec::new();
        let own = obs.units.iter().map(|u| (u.id, &u.name, u.hex));
        let enemy = obs.enemy.iter().map(|u| (u.id, &u.name, Some(u.hex)));
        let counters: Vec<_> = own.chain(enemy).collect();
        for &(_, name, _) in &counters {
            if names.len() == QUERY_NAMES {
                break;
            }
            let name = name.trim();
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
        for depot in &obs.depots {
            if names.len() == QUERY_NAMES {
                break;
            }
            let name = depot.name.trim();
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }

        let mut query = format!("turn {} {}", obs.turn, obs.active);
        for name in names {
            query.push(' ');
            query.push_str(name);
        }

        let mut entities = Vec::new();
        for &(id, _, hex) in &counters {
            push_entity(&mut entities, format!("unit/{id}"));
            if let Some(hex) = hex {
                push_entity(&mut entities, render_entity_hex(hex));
            }
        }
        for depot in &obs.depots {
            push_entity(&mut entities, render_entity_hex(depot.hex));
        }
        for objective in &obs.objectives {
            push_entity(&mut entities, render_entity_hex(objective.hex));
        }

        RecallQuery { query, entities }
    }
}

fn push_entity(entities: &mut Vec<String>, key: String) {
    if entities.len() < QUERY_ENTITIES && !entities.contains(&key) {
        entities.push(key);
    }
}

fn render_entity_hex(hex: Hex) -> String {
    format!("hex/{},{}", hex.q, hex.r)
}

/// The session id the harness uses for a game: `<scenario-slug>--<seed>`.
pub fn session_id(scenario: &str, seed: u64) -> String {
    format!("{}--{seed}", slug(scenario))
}

/// A session id that cannot collide with an earlier run of the same scenario and
/// seed. Replaying seed 7 twice used to give both games the id
/// `italian-campaign-full-map--7`, so "which player remembers this game" had two
/// answers and a probe could read the other game's week 19.
pub fn run_session_id(scenario: &str, seed: u64, started_ms: u128) -> String {
    format!("{}-{:x}", session_id(scenario, seed), started_ms as u64 & 0xffffff)
}

fn slug(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// Percent-encode a player id for use as one path segment, so a `--player-prefix`
/// holding a space or a slash still addresses one player.
fn encode_segment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Render an engine event into the transcript line the memory service stores.
/// Only events worth remembering are captured — turn boundaries, refusals,
/// eliminations and the outcome — so a game writes ~2 lines per turn.
pub fn render_event(event: &Event) -> Option<MemoryEvent> {
    let (kind, turn, side, text) = match event {
        Event::TurnStart { turn, side } => (
            "turn",
            Some(*turn),
            Some(side.to_string()),
            format!("Game-Turn {turn}: the {side} turn begins"),
        ),
        Event::IllegalAction {
            turn,
            side,
            action,
            error,
        } => (
            "refusal",
            Some(*turn),
            Some(side.to_string()),
            format!(
                "Game-Turn {turn}, {side}: {} was refused — {error}",
                render_action(action)
            ),
        ),
        Event::Elimination {
            turn,
            unit,
            name,
            side,
        } => (
            "elimination",
            Some(*turn),
            Some(side.to_string()),
            format!("Game-Turn {turn}: {name} (unit {unit}, {side}) was eliminated"),
        ),
        Event::Withdrawal {
            turn,
            unit,
            name,
            side,
        } => (
            "withdrawal",
            Some(*turn),
            Some(side.to_string()),
            format!("Game-Turn {turn}: {name} (unit {unit}, {side}) was withdrawn from the theatre"),
        ),
        Event::DepotCaptured {
            turn,
            hex,
            name,
            side,
        } => (
            "depot-captured",
            Some(*turn),
            Some(side.to_string()),
            format!("Game-Turn {turn}: {side} captured the depot {name} at {}", render_hex(*hex)),
        ),
        Event::Victory { turn, side, reason } => (
            "victory",
            Some(*turn),
            Some(side.to_string()),
            format!("Game-Turn {turn}: {side} wins by {}", render_reason(*reason)),
        ),
        // Logistics is the game: what a formation had, and what a week of desert
        // took away, is the evidence a procedure about fuel is built from.
        Event::Supply {
            turn,
            side,
            unit,
            name,
            status,
            reason,
            demand,
            by_truck,
            missing,
        } => {
            let mut text = format!("Game-Turn {turn}: {name} (unit {unit}) is {status}");
            if *by_truck {
                text.push_str(" by truck");
            }
            if let Some(reason) = reason {
                let short: Vec<String> = missing.iter().map(ToString::to_string).collect();
                text.push_str(&format!(" ({reason}, needed {demand} supply points"));
                if !short.is_empty() {
                    text.push_str(&format!(", short of {}", short.join(" and ")));
                }
                text.push(')');
            }
            ("supply", Some(*turn), Some(side.to_string()), text)
        }
        Event::SupplyOrder {
            turn,
            side,
            units,
        } => (
            "supply-order",
            Some(*turn),
            Some(side.to_string()),
            format!("Game-Turn {turn}: {side} supply order priority {units:?}"),
        ),
        Event::TruckOrder {
            turn,
            side,
            assignments,
        } => (
            "truck-order",
            Some(*turn),
            Some(side.to_string()),
            format!(
                "Game-Turn {turn}: {side} truck assignments {}",
                render_truck_assignments(assignments)
            ),
        ),
        Event::DumpBuilt {
            turn,
            side,
            hex,
            capacity,
        } => (
            "dump-built",
            Some(*turn),
            Some(side.to_string()),
            format!(
                "Game-Turn {turn}: {side} built a forward supply dump at {} (capacity {capacity})",
                render_hex(*hex)
            ),
        ),
        Event::DumpStocked {
            turn,
            side,
            from,
            to,
            amount,
            stock,
            resource,
        } => (
            "dump-stocked",
            Some(*turn),
            Some(side.to_string()),
            format!(
                "Game-Turn {turn}: {side} moved {amount} {resource} points from {} to the forward dump at {} ({stock} in dump)",
                render_hex(*from),
                render_hex(*to)
            ),
        ),
        Event::DumpStock {
            turn,
            side,
            hex,
            stock,
        } => (
            "dump-stock",
            Some(*turn),
            Some(side.to_string()),
            format!(
                "Game-Turn {turn}: {side} forward dump at {} holds {stock} points",
                render_hex(*hex)
            ),
        ),
        Event::DumpLost {
            turn,
            side,
            by,
            hex,
            stock,
        } => (
            "dump-lost",
            Some(*turn),
            Some(side.to_string()),
            format!(
                "Game-Turn {turn}: {by} overran {side}'s forward dump at {} and destroyed {stock}",
                render_hex(*hex)
            ),
        ),
        Event::SupplyCost {
            turn,
            side,
            unit,
            name,
            strength_lost,
        } => (
            "supply-cost",
            Some(*turn),
            Some(side.to_string()),
            format!(
                "Game-Turn {turn}: {name} (unit {unit}) went short: lost {strength_lost} strength"
            ),
        ),
        Event::Convoy {
            turn,
            tons,
            mix,
        } => (
            "convoy",
            Some(*turn),
            None,
            format!("Game-Turn {turn}: a convoy delivered {tons} tons to Axis ports, {}", mix.as_ref().map_or_else(|| "nothing ordered, so nothing sailed".to_string(), render_mix)),
        ),
        Event::ConvoyOrder { turn, mix } => (
            "convoy-order",
            Some(*turn),
            Some(Side::Axis.to_string()),
            format!("Game-Turn {turn}: Axis ordered coming convoys loaded {}", render_mix(mix)),
        ),
        Event::Evaporation {
            turn,
            side,
            subject,
            amount,
            rate_percent,
        } => (
            "evaporation",
            Some(*turn),
            Some(side.to_string()),
            format!("Game-Turn {turn}: {subject} lost {amount} fuel to evaporation ({rate_percent}%)"),
        ),
        Event::Attack {
            turn,
            attacker,
            defender,
            odds_numerator,
            odds_denominator,
            result,
            attacker_losses,
            attackers,
            defenders,
            ..
        } => (
            "attack",
            Some(*turn),
            None,
            format!(
                // Only the attacker's side keeps this line, so it carries its losses alone (§3.62).
                "Game-Turn {turn}: {} attacked {} at {odds_numerator}:{odds_denominator} -> {result} (own losses {})",
                render_units(*attacker, attackers),
                render_units(*defender, defenders),
                attacker_losses.unwrap_or(0)
            ),
        ),
        Event::Retreat {
            turn,
            unit,
            from,
            to,
        } => (
            "retreat",
            Some(*turn),
            None,
            format!(
                "Game-Turn {turn}: unit {unit} retreated {} -> {}",
                render_hex(*from),
                render_hex(*to)
            ),
        ),
        Event::Pasta {
            turn,
            unit,
            name,
            note,
        } => (
            "pasta",
            Some(*turn),
            None,
            format!("Game-Turn {turn}: {name} (unit {unit}) — {note}"),
        ),
        Event::GameOver { outcome } => (
            "gameOver",
            None,
            outcome.winner.map(|winner| winner.to_string()),
            match outcome.winner {
                Some(winner) => format!(
                    "Game over: {winner} wins by {} ({}-{})",
                    render_reason(outcome.reason),
                    outcome.allied_score,
                    outcome.axis_score
                ),
                None => format!(
                    "Game over: draw by {} ({}-{})",
                    render_reason(outcome.reason),
                    outcome.allied_score,
                    outcome.axis_score
                ),
            },
        ),
        _ => return None,
    };
    Some(MemoryEvent {
        seq: None,
        kind: kind.to_string(),
        turn,
        side,
        text,
    })
}

/// The units and hexes an event is about, as entity keys the service anchors on.
///
/// Deliberately coarse: `unit/18` and `hex/28,140` are the two things a wargame
/// player actually refers to, and they are what recall starts from before it has
/// learned anything about them.
fn entities_of(event: &Event) -> Vec<String> {
    fn unit(id: UnitId) -> String {
        format!("unit/{id}")
    }
    fn hex(h: Hex) -> String {
        format!("hex/{},{}", h.q, h.r)
    }
    let mut out: Vec<String> = Vec::new();
    match event {
        Event::Move { unit: u, from, to, .. } => out.extend([unit(*u), hex(*from), hex(*to)]),
        Event::Attack { attacker, defender, attackers, defenders, .. } => {
            out.extend([unit(*attacker), unit(*defender)]);
            out.extend(attackers.iter().chain(defenders).map(|u| unit(*u)));
        }
        Event::AirCombat { attacker, defender, .. } => {
            out.extend([unit(*attacker), unit(*defender)]);
        }
        Event::Retreat { unit: u, from, to, .. } => out.extend([unit(*u), hex(*from), hex(*to)]),
        Event::DepotCaptured { hex: h, .. } | Event::DumpBuilt { hex: h, .. } => out.push(hex(*h)),
        Event::DumpStock { hex: h, .. } | Event::DumpLost { hex: h, .. } => out.push(hex(*h)),
        Event::DumpStocked { from, to, .. } => out.extend([hex(*from), hex(*to)]),
        Event::Elimination { unit: u, .. }
        | Event::Withdrawal { unit: u, .. }
        | Event::Supply { unit: u, .. }
        | Event::SupplyCost { unit: u, .. }
        | Event::Pasta { unit: u, .. } => out.push(unit(*u)),
        Event::SupplyOrder { units, .. } => out.extend(units.iter().map(|u| unit(*u))),
        Event::TruckOrder { assignments, .. } => {
            for assignment in assignments {
                if let Some(u) = assignment.unit {
                    out.push(unit(u));
                }
                if let Some(route) = assignment.route {
                    out.push(hex(route));
                }
            }
        }
        Event::AirRecon { squadron, target, .. } => out.extend([unit(*squadron), hex(*target)]),
        Event::Bomb { squadron, target, .. } => out.extend([unit(*squadron), hex(*target)]),
        Event::AirSupport { squadron, target, .. } => out.extend([unit(*squadron), hex(*target)]),
        Event::Reinforcement { unit: u, hex: h, .. } => out.extend([unit(*u), hex(*h)]),
        Event::Detached { parent, child, .. } => out.extend([unit(*parent), unit(*child)]),
        Event::IllegalAction { action, .. } => match action {
            Action::Move { unit: u, path } => {
                out.push(unit(*u));
                if let Some(last) = path.last() {
                    out.push(hex(*last));
                }
            }
            Action::Attack { attacker, target, .. } => {
                out.extend([unit(*attacker), unit(*target)]);
            }
            Action::Assault { assaults } => {
                for assault in assaults {
                    out.push(hex(assault.hex));
                    out.extend(assault.attackers.iter().map(|c| unit(c.unit)));
                }
            }
            Action::AirRecon { squadron, target } | Action::Bomb { squadron, target } => {
                out.extend([unit(*squadron), hex(*target)]);
            }
            Action::SupplyOrder { units } => {
                out.extend(units.iter().map(|u| unit(*u)));
            }
            Action::TruckOrder { assignments } => {
                for assignment in assignments {
                    if let Some(u) = assignment.unit {
                        out.push(unit(u));
                    }
                    if let Some(route) = assignment.route {
                        out.push(hex(route));
                    }
                }
            }
            Action::BuildDump { unit: u } => out.push(unit(*u)),
            Action::StockDump { from, to, .. } => out.extend([hex(*from), hex(*to)]),
            _ => {}
        },
        _ => {}
    }
    out.sort();
    out.dedup();
    out
}

fn render_action(action: &Action) -> String {
    match action {
        Action::SetPlan { unit, goal, note } => match note {
            Some(note) => format!("a plan for unit {unit} to reach {} ({note})", render_hex(*goal)),
            None => format!("a plan for unit {unit} to reach {}", render_hex(*goal)),
        },
        Action::SupplyOrder { units } => {
            format!("a supply order with priority {units:?}")
        }
        Action::TruckOrder { assignments } => {
            format!(
                "a truck order with assignments {}",
                render_truck_assignments(assignments)
            )
        }
        Action::BuildDump { unit } => {
            format!("a forward supply dump built by unit {unit}")
        }
        Action::ConvoyOrder { mix } => {
            format!("a convoy order for {}", render_mix(mix))
        }
        Action::StockDump {
            from,
            to,
            points,
            resource,
        } => format!(
            "a dump transfer of {points} {resource} points from {} to {}",
            render_hex(*from),
            render_hex(*to)
        ),
        Action::Move { unit, path } => match path.last() {
            Some(hex) => format!("a move by unit {unit} to {}", render_hex(*hex)),
            None => format!("a move by unit {unit} with no path"),
        },
        Action::Attack {
            attacker,
            target,
            air_support,
        } => {
            if air_support.is_empty() {
                format!("an attack by unit {attacker} on unit {target}")
            } else {
                format!(
                    "an attack by unit {attacker} on unit {target} with air support {air_support:?}"
                )
            }
        }
        Action::Assault { assaults } => assaults
            .iter()
            .map(|a| {
                let units: Vec<UnitId> = a.attackers.iter().map(|c| c.unit).collect();
                format!("an assault by units {units:?} on {}", render_hex(a.hex))
            })
            .collect::<Vec<_>>()
            .join(" and "),
        Action::AllocateLosses { losses } => {
            let parts: Vec<String> = losses
                .iter()
                .map(|l| format!("{} TOE from unit {}", l.toe, l.unit))
                .collect();
            format!("taking losses of {}", parts.join(", "))
        }
        Action::AirRecon { squadron, target } => format!(
            "air recon by squadron {squadron} over {}",
            render_hex(*target)
        ),
        Action::Bomb { squadron, target } => format!(
            "a bombing mission by squadron {squadron} on {}",
            render_hex(*target)
        ),
        Action::DeclareInitiative { move_first } => format!(
            "choosing to move {} this stage",
            if *move_first { "first" } else { "last" }
        ),
        Action::Pass => "a pass".to_string(),
        Action::EndTurn | Action::ForceEndTurn => "ending the turn".to_string(),
    }
}

/// "unit 3", or "units 3, 4" where an event lists several.
fn render_units(first: UnitId, all: &[UnitId]) -> String {
    if all.len() < 2 {
        return format!("unit {first}");
    }
    let ids: Vec<String> = all.iter().map(UnitId::to_string).collect();
    format!("units {}", ids.join(", "))
}

fn render_hex(hex: Hex) -> String {
    format!("hex({},{})", hex.q, hex.r)
}

fn render_mix(mix: &cna_engine::supply::ConvoyMix) -> String {
    format!(
        "{}% ammo, {}% fuel and {}% stores",
        mix.ammo_percent, mix.fuel_percent, mix.stores_percent
    )
}

fn render_truck_assignments(assignments: &[cna_engine::TruckAssignment]) -> String {
    let parts: Vec<String> = assignments
        .iter()
        .map(|assignment| {
            let target = match (assignment.unit, assignment.route) {
                (Some(unit), None) => format!("unit {unit}"),
                (None, Some(route)) => format!("route from {}", render_hex(route)),
                _ => "invalid target".to_string(),
            };
            format!("{target} x{}", assignment.points)
        })
        .collect();
    if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join(", ")
    }
}

fn render_reason(reason: cna_engine::VictoryReason) -> &'static str {
    match reason {
        cna_engine::VictoryReason::Elimination => "elimination",
        cna_engine::VictoryReason::ObjectiveControl => "objective control",
        cna_engine::VictoryReason::Draw => "a draw",
        cna_engine::VictoryReason::Points => "victory points",
        cna_engine::VictoryReason::Conditions => "the scenario's victory conditions",
        cna_engine::VictoryReason::Automatic => "automatic victory",
    }
}

/// Whether an engine event belongs in this side's own transcript. Events that
/// name a unit go to the unit's owner; the public frame of the game (start,
/// convoys, the result) goes to both. Fog of war is why: one player's brain must
/// not learn the other's orders.
fn event_belongs_to(event: &Event, side: Side, state: &GameState) -> bool {
    fn owned_by(unit: UnitId, side: Side, state: &GameState) -> bool {
        state
            .units
            .get(&unit)
            .map(|u| u.side == side)
            .unwrap_or(true)
    }
    match event {
        Event::GameStart { .. }
        | Event::Victory { .. }
        | Event::GameOver { .. }
        | Event::InitiativeDeclared { .. } => true,
        // Whoever lost the port or dump knows it as well as whoever took it.
        Event::DepotCaptured { .. } | Event::DumpLost { .. } => true,
        // Tonnage delivered is Axis logistics, and the Allied player does not get
        // to read the enemy's supply columns for free.
        Event::Convoy { .. } | Event::ConvoyOrder { .. } => side == Side::Axis,
        Event::TurnStart { side: s, .. }
        | Event::TurnEnd { side: s, .. }
        | Event::PhaseStart { side: s, .. }
        | Event::Supply { side: s, .. }
        | Event::SupplyOrder { side: s, .. }
        | Event::TruckOrder { side: s, .. }
        | Event::SupplyCost { side: s, .. }
        | Event::DumpBuilt { side: s, .. }
        | Event::DumpStocked { side: s, .. }
        | Event::DumpStock { side: s, .. }
        | Event::Evaporation { side: s, .. }
        | Event::Elimination { side: s, .. }
        | Event::Withdrawal { side: s, .. }
        | Event::Reinforcement { side: s, .. }
        | Event::IllegalAction { side: s, .. } => *s == side,
        Event::Detached { parent, .. } => owned_by(*parent, side, state),
        Event::Move { unit, .. } | Event::Retreat { unit, .. } | Event::Pasta { unit, .. } => {
            owned_by(*unit, side, state)
        }
        Event::Attack { attacker, .. } | Event::AirCombat { attacker, .. } => {
            owned_by(*attacker, side, state)
        }
        Event::AirSupport { squadron, .. }
        | Event::AirRecon { squadron, .. }
        | Event::Bomb { squadron, .. } => owned_by(*squadron, side, state),
    }
}

/// One player's memory for one game: buffers the transcript lines a side writes,
/// then flushes them in a single request at each turn boundary so the service
/// never sits in front of a decision.
pub struct MemorySession {
    client: Arc<MemoryClient>,
    side: Side,
    session: String,
    state: Mutex<SessionState>,
    reflection: Mutex<Option<ReflectionStats>>,
}

/// What one player's memory did in one game: consulted how often, answered how
/// often, and what the post-game extraction wrote.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerMemory {
    pub side: Side,
    pub player: String,
    pub mode: String,
    #[serde(flatten)]
    pub recall: RecallTally,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reflection: Option<ReflectionStats>,
}

#[derive(Default)]
struct SessionState {
    next_seq: u64,
    buffer: Vec<MemoryEvent>,
    /// Unit and hex anchors seen this turn, for the episode written at the flush.
    entities: std::collections::BTreeSet<String>,
    /// The turn's arithmetic, accumulated as its events arrive. An episode that
    /// says "a convoy arrived" cannot answer "how much tonnage came ashore".
    digest: TurnDigest,
}

/// A week's numbers. Every field is something a later question can ask about, and
/// every field is lost the moment it is summarised into prose.
#[derive(Default)]
struct TurnDigest {
    convoy_tons: u32,
    fuel_burned: u32,
    attacks: u32,
    refusals: std::collections::BTreeMap<String, u32>,
    evaporated: std::collections::BTreeMap<String, u32>,
    out_of_supply: std::collections::BTreeMap<String, u32>,
    shortage_reasons: std::collections::BTreeMap<String, u32>,
    shortage_units: Vec<String>,
    supply_strength_lost: u32,
    trucks_used: u32,
    dumps_lost: u32,
    dump_supply_lost: u32,
    pasta: u32,
    eliminated: Vec<String>,
}

impl TurnDigest {
    fn observe(&mut self, event: &Event) {
        use Event::*;
        match event {
            Convoy { tons, .. } => self.convoy_tons += tons,
            Move { fuel_spent, .. } => self.fuel_burned += *fuel_spent as u32,
            Attack { .. } => self.attacks += 1,
            IllegalAction { error, .. } => {
                let code = error.split(':').next().unwrap_or("Unknown").to_string();
                *self.refusals.entry(code).or_default() += 1;
            }
            Evaporation { side, amount, .. } => {
                *self.evaporated.entry(side.to_string()).or_default() += amount;
            }
            Supply { by_truck: true, .. } => self.trucks_used += 1,
            Supply {
                side,
                name,
                status,
                reason,
                ..
            } if status == "outOfSupply" => {
                *self.out_of_supply.entry(side.to_string()).or_default() += 1;
                if let Some(reason) = reason {
                    *self
                        .shortage_reasons
                        .entry(reason.key().to_string())
                        .or_default() += 1;
                }
                self.shortage_units.push(format!(
                    "{name} ({})",
                    reason.map(|r| r.key()).unwrap_or("unknown")
                ));
            }
            SupplyCost {
                strength_lost,
                ..
            } => {
                self.supply_strength_lost += strength_lost;
            }
            DumpLost { stock, .. } => {
                self.dumps_lost += 1;
                self.dump_supply_lost += stock.total();
            }
            Pasta { .. } => self.pasta += 1,
            Elimination { name, .. } => self.eliminated.push(name.clone()),
            _ => {}
        }
    }

    /// One dense line, facts first, rendered exactly as the importer renders it so
    /// a played game and an imported one are answerable the same way.
    fn render(&self, turn: u32) -> String {
        fn tally(label: &str, counts: &std::collections::BTreeMap<String, u32>, unit: &str) -> String {
            if counts.is_empty() {
                return format!("{label} none");
            }
            let total: u32 = counts.values().sum();
            let parts: Vec<String> = counts.iter().map(|(k, n)| format!("{k} {n}")).collect();
            format!("{label} {total} ({}) {unit}", parts.join(", "))
        }
        let mut parts = Vec::new();
        if self.convoy_tons > 0 {
            parts.push(format!("convoy {} t", self.convoy_tons));
        }
        parts.push(tally("refusals", &self.refusals, "orders"));
        parts.push(format!("attacks {}", self.attacks));
        if self.fuel_burned > 0 {
            parts.push(format!("fuel burned on the move {}", self.fuel_burned));
        }
        if !self.evaporated.is_empty() {
            parts.push(tally("evaporated", &self.evaporated, "fuel"));
        }
        if !self.out_of_supply.is_empty() {
            parts.push(tally("out of supply", &self.out_of_supply, "unit-reports"));
            parts.push(tally("shortage reasons", &self.shortage_reasons, "reports"));
            if !self.shortage_units.is_empty() {
                parts.push(format!("shortages {}", self.shortage_units.join(", ")));
            }
        }
        if self.supply_strength_lost > 0 {
            parts.push(format!(
                "supply cost strength {}",
                self.supply_strength_lost
            ));
        }
        if self.trucks_used > 0 {
            parts.push(format!("trucks used {}", self.trucks_used));
        }
        if self.dumps_lost > 0 {
            parts.push(format!(
                "forward dumps lost {} (supply {})",
                self.dumps_lost, self.dump_supply_lost
            ));
        }
        if self.pasta > 0 {
            parts.push(format!("pasta water {}", self.pasta));
        }
        if !self.eliminated.is_empty() {
            parts.push(format!("eliminated {}", self.eliminated.join(", ")));
        }
        format!("Game-Turn {turn}: {}.", parts.join("; "))
    }
}

/// A turn's anchors and a line about what happened in it.
#[derive(Debug, Clone)]
pub struct MemoryEpisode {
    pub id: String,
    pub seq: Option<u64>,
    /// The Game-Turn this episode covers. Stored as its own property because
    /// "what happened in week 19" turns on a number, and a number is exactly what
    /// an embedding flattens: the right week scores 0.70 against its own question
    /// and the wrong week 0.64, so cosine alone lands on an arbitrary turn.
    pub turn: u32,
    pub text: String,
    pub entities: Vec<String>,
}

impl MemorySession {
    pub fn new(client: Arc<MemoryClient>, side: Side, session: impl Into<String>) -> Self {
        MemorySession {
            client,
            side,
            session: session.into(),
            state: Mutex::new(SessionState::default()),
            reflection: Mutex::new(None),
        }
    }

    /// This player's memory activity for the record.
    pub fn report(&self) -> PlayerMemory {
        PlayerMemory {
            side: self.side,
            player: self.client.player_name().to_string(),
            mode: self.client.mode().name().to_string(),
            recall: self.client.tally(),
            reflection: self.reflection.lock().clone(),
        }
    }

    pub fn side(&self) -> Side {
        self.side
    }

    fn enabled(&self) -> bool {
        self.client.mode().enabled()
    }

    /// Open the session for this game.
    pub async fn start(&self, scenario: &str, seed: u64) {
        if !self.enabled() {
            return;
        }
        if let Err(e) = self
            .client
            .start_session(&self.session, scenario, seed)
            .await
        {
            warn(self.client.player(), "start session", &e);
        }
    }

    /// Buffer one engine event if it is this side's to remember.
    pub fn observe(&self, event: &Event, state: &GameState) {
        if !self.enabled() || !event_belongs_to(event, self.side, state) {
            return;
        }
        let Some(mut row) = render_event(event) else {
            return;
        };
        let anchors = entities_of(event);
        let mut st = self.state.lock();
        row.seq = Some(st.next_seq);
        st.next_seq += 1;
        st.buffer.push(row);
        st.entities.extend(anchors);
        // A dump overrun is in both sides' transcripts, but the weekly numbers
        // count only the side that actually lost the dump.
        if !matches!(event, Event::DumpLost { side, .. } if *side != self.side) {
            st.digest.observe(event);
        }
    }

    /// Send everything buffered so far in one request. A failed flush drops the
    /// batch: the transcript is an aid, not a record of truth.
    pub async fn flush(&self) {
        if !self.enabled() {
            return;
        }
        let (pending, entities, digest) = {
            let mut st = self.state.lock();
            if st.buffer.is_empty() {
                return;
            }
            (
                std::mem::take(&mut st.buffer),
                std::mem::take(&mut st.entities),
                std::mem::take(&mut st.digest),
            )
        };
        if let Err(e) = self.client.append_events(&self.session, &pending).await {
            warn(self.client.player(), "append events", &e);
            return;
        }
        // One episode per turn, anchored to the units and hexes it was about. The
        // service's episodes are what entity recall traverses; the transcript line
        // alone leaves the graph unable to say what a turn concerned.
        let turn = pending.first().and_then(|row| row.turn).unwrap_or(0);
        let prefix = format!("Game-Turn {turn}: ");
        let summary = pending
            .iter()
            .take(4)
            .map(|row| row.text.trim_start_matches(&prefix).to_string())
            .collect::<Vec<_>>()
            .join(" · ");
        // The numbers lead; the narrative follows. A question about week 19 can
        // only be answered if the tonnage survived the summarising.
        let arithmetic = digest.render(turn);
        let episode = MemoryEpisode {
            id: format!("{}/t{turn}", self.session),
            seq: pending.first().and_then(|row| row.seq),
            turn,
            text: if summary.is_empty() {
                arithmetic
            } else {
                format!("{arithmetic} {summary}")
            },
            entities: entities.into_iter().collect(),
        };
        if let Err(e) = self.client.write_episode(&self.session, &episode).await {
            warn(self.client.player(), "write episode", &e);
        }
    }

    /// Drop what was buffered and have the service forget this game.
    pub async fn discard(&self) {
        if !self.enabled() {
            return;
        }
        *self.state.lock() = SessionState::default();
        if self.client.forget_session(&self.session).await.is_ok() {
            return;
        }
        // Once more: a failure here leaves a cancelled game in the player's memory.
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        if let Err(e) = self.client.forget_session(&self.session).await {
            warn(self.client.player(), "forget session", &e);
        }
    }

    /// Flush the last turn and close the session with its outcome.
    pub async fn finish(&self, outcome: &str, turns: u32) -> ReflectionStats {
        let mut stats = ReflectionStats::default();
        if !self.enabled() {
            return stats;
        }
        self.flush().await;
        if let Err(e) = self.client.end_session(&self.session, outcome, turns).await {
            warn(self.client.player(), "end session", &e);
            return stats;
        }
        // Gated extraction: once per game, ask whether anything reusable happened.
        // Without this the "graph" arm only ever had per-turn episodes, so it could
        // not compound a lesson across games and every arm measured the same thing.
        if !self.distils() {
            self.set_reflection(&stats);
            return stats;
        }
        match self.client.reflect(&self.session, outcome).await {
            Ok(response) => {
                stats.asked = true;
                stats.reusable = response.reusable.unwrap_or(false);
                stats.skipped = response.skipped.or(response.why);
                if let Some(written) = response.written {
                    stats.procedures = written.procedures;
                    stats.doctrines = written.doctrines;
                    stats.facts = written.facts;
                }
            }
            Err(e) => {
                warn(self.client.player(), "reflect", &e);
                stats.skipped = Some(e.to_string());
            }
        }
        self.set_reflection(&stats);
        stats
    }

    fn set_reflection(&self, stats: &ReflectionStats) {
        *self.reflection.lock() = Some(stats.clone());
    }

    /// Whether this arm keeps distilled knowledge, as opposed to raw transcripts.
    fn distils(&self) -> bool {
        matches!(self.client.mode, RecallMode::Graph | RecallMode::Both)
    }
}

/// What the post-game reflection did, kept for the record so a run can show that
/// memory was actually asked and actually answered.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReflectionStats {
    /// The service was asked to reflect at all.
    pub asked: bool,
    /// It judged the game to contain something reusable.
    pub reusable: bool,
    pub procedures: u32,
    pub doctrines: u32,
    pub facts: u32,
    /// Why nothing was written, when nothing was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped: Option<String>,
}

/// The outcome line a finished game writes into its session.
pub fn outcome_text(winner: Option<Side>) -> String {
    match winner {
        Some(side) => format!("{side} victory"),
        None => "draw".to_string(),
    }
}

/// What the post-game extraction is told. A bare "Axis victory" gives the model
/// nothing to explain, and it answers "nothing reusable happened" - so the
/// refusal histogram travels with the outcome. The service still decides what,
/// if anything, is worth keeping.
/// Supply shortages and their cost, for the post-game outcome line.
#[derive(Default)]
pub struct SupplySummary {
    pub shortages: Vec<(String, u32)>,
    pub strength_lost: u32,
    pub trucks_used: u32,
    pub dumps_lost: u32,
    pub dump_supply_lost: u32,
}

pub fn outcome_summary(
    winner: Option<Side>,
    turns: u32,
    submissions: usize,
    accepted: usize,
    refused: &[(String, u32)],
    by_type: &[(String, u32)],
    supply: &SupplySummary,
) -> String {
    let mut line = format!(
        "{} after {turns} turns. {submissions} submissions, {accepted} orders accepted, {} refused.",
        outcome_text(winner),
        refused.iter().map(|(_, n)| n).sum::<u32>()
    );
    if !refused.is_empty() {
        let codes: Vec<String> = refused
            .iter()
            .map(|(code, n)| format!("{code} {n}"))
            .collect();
        line.push_str(&format!(" Refused by code: {}.", codes.join(", ")));
    }
    if !by_type.is_empty() {
        let kinds: Vec<String> = by_type
            .iter()
            .map(|(kind, n)| format!("{kind} {n}"))
            .collect();
        line.push_str(&format!(" Orders submitted: {}.", kinds.join(", ")));
    }
    if !supply.shortages.is_empty() {
        let reasons: Vec<String> = supply
            .shortages
            .iter()
            .map(|(reason, n)| format!("{reason} {n}"))
            .collect();
        line.push_str(&format!(" Supply shortages: {}.", reasons.join(", ")));
    }
    if supply.strength_lost > 0 {
        line.push_str(&format!(
            " Supply cost: {} strength.",
            supply.strength_lost
        ));
    }
    if supply.trucks_used > 0 {
        line.push_str(&format!(" Trucks used: {}.", supply.trucks_used));
    }
    if supply.dumps_lost > 0 || supply.dump_supply_lost > 0 {
        line.push_str(&format!(
            " Forward dumps lost: {} ({} supply points).",
            supply.dumps_lost, supply.dump_supply_lost
        ));
    }
    line
}

/// Wraps a seat's agent so every plan is preceded by a recall against that
/// player's own brain. The recalled block is the only thing memory changes: the
/// observation, the engine and the record are untouched.
pub struct MemoryAgent {
    inner: Arc<dyn Agent>,
    client: Arc<MemoryClient>,
    session: String,
}

impl MemoryAgent {
    pub fn new(inner: Arc<dyn Agent>, client: Arc<MemoryClient>, session: impl Into<String>) -> Self {
        MemoryAgent {
            inner,
            client,
            session: session.into(),
        }
    }

    async fn recall_for(&self, obs: &Observation) -> Option<String> {
        let query = RecallQuery::from_observation(obs);
        match self.client.recall(&query, RECALL_LIMIT, Some(&self.session)).await {
            Ok(recall) if !recall.block.trim().is_empty() => Some(recall.block),
            Ok(_) => None,
            Err(e) => {
                warn(self.client.player(), "recall", &e);
                None
            }
        }
    }

    async fn recall_for_bounded(&self, obs: &Observation) -> Option<String> {
        match tokio::time::timeout(RECALL_TIMEOUT, self.recall_for(obs)).await {
            Ok(block) => block,
            Err(_) => {
                warn(
                    self.client.player(),
                    "recall",
                    &ModelError::Timeout("memory recall timed out".to_string()),
                );
                None
            }
        }
    }
}

#[async_trait]
impl Agent for MemoryAgent {
    fn name(&self) -> &str {
        self.inner.name()
    }

    async fn act(
        &self,
        obs: &Observation,
        feedback: Option<&ActionError>,
    ) -> Result<Vec<Action>, ModelError> {
        self.act_with_context(obs, feedback, None).await
    }

    async fn act_with_context(
        &self,
        obs: &Observation,
        feedback: Option<&ActionError>,
        _context: Option<&str>,
    ) -> Result<Vec<Action>, ModelError> {
        let block = self.recall_for_bounded(obs).await;
        self.inner
            .act_with_context(obs, feedback, block.as_deref())
            .await
    }

    async fn act_with_clock(
        &self,
        obs: &Observation,
        feedback: Option<&ActionError>,
        _context: Option<&str>,
        clock: TurnClock,
    ) -> Result<Vec<Action>, ModelError> {
        clock.pause();
        let block = self.recall_for_bounded(obs).await;
        clock.resume();
        self.inner
            .act_with_clock(obs, feedback, block.as_deref(), clock)
            .await
    }

    async fn chat(&self, system: &str, user: &str) -> Result<String, ModelError> {
        self.inner.chat(system, user).await
    }
}

fn warn(player: &str, operation: &str, error: &ModelError) {
    eprintln!("[memory:{player}] {operation} failed: {error} — continuing without memory");
}

#[cfg(test)]
mod anchor_tests {
    use super::*;
    use cna_engine::{Action, Event, Hex};

    #[test]
    fn a_move_anchors_its_unit_and_both_ends() {
        let event = Event::Move {
            turn: 3,
            unit: 7,
            from: Hex::new(10, 20),
            to: Hex::new(11, 20),
            mp_spent: 1,
            fuel_spent: 1,
        };
        assert_eq!(
            entities_of(&event),
            vec!["hex/10,20".to_string(), "hex/11,20".to_string(), "unit/7".to_string()]
        );
    }

    #[test]
    fn a_refusal_anchors_what_was_attempted() {
        // The refusals are where the lessons are, so the anchors have to survive a
        // rejected action as well as an applied one.
        let event = Event::IllegalAction {
            turn: 12,
            side: Side::Allied,
            action: Action::Move {
                unit: 20,
                path: vec![Hex::new(28, 140), Hex::new(28, 139)],
            },
            error: "ImpassableHex: hex is impassable".to_string(),
        };
        assert_eq!(
            entities_of(&event),
            vec!["hex/28,139".to_string(), "unit/20".to_string()]
        );
    }
}

/// Post a finished game to the league store, so the tournament is a graph and
/// not a folder of JSON. Best effort: a leaderboard is not worth losing a game
/// record over, and the record is already on disk by the time this runs.
pub async fn post_league(memory_url: Option<&str>, record: &crate::GameRecord) {
    let Some(base) = memory_url else {
        return;
    };
    let mut players = Vec::new();
    for memory in &record.memory {
        let won = match (record.winner, memory.side) {
            (None, _) => "draw",
            (Some(winner), side) if winner == side => "win",
            _ => "loss",
        };
        let learned = memory
            .reflection
            .as_ref()
            .map(|r| r.procedures + r.doctrines + r.facts)
            .unwrap_or(0);
        let seat = match memory.side {
            Side::Allied => &record.allied.name,
            Side::Axis => &record.axis.name,
        };
        players.push(serde_json::json!({
            "player": memory.player,
            "model": seat,
            "side": memory.side.to_string(),
            "result": won,
            "orders": record
                .decisions
                .iter()
                .filter(|d| d.side == memory.side)
                .map(|d| d.accepted.len())
                .sum::<usize>(),
            "refused": record
                .decisions
                .iter()
                .filter(|d| d.side == memory.side)
                .map(|d| d.rejected.len())
                .sum::<usize>(),
            "mode": memory.mode,
            "recalls": memory.recall.calls,
            "blocks": memory.recall.blocks,
            "learned": learned,
        }));
    }
    if players.is_empty() {
        return;
    }
    let body = serde_json::json!({
        "id": format!("{}-{}-{}", record.scenario_id, record.seed, record.turns),
        "scenario_id": record.scenario_id,
        "scenario": record.scenario,
        "seed": record.seed,
        "turns": record.turns,
        "horizon": record.horizon,
        "winner": record.winner.map(|w| w.to_string()),
        "players": players,
    });
    let url = format!("{}/v1/league/result", base.trim_end_matches('/'));
    if let Ok(response) = reqwest::Client::new().post(&url).json(&body).send().await {
        if !response.status().is_success() {
            eprintln!("[league] post failed: {}", response.status());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cna_engine::supply::Stock;
    use cna_engine::SupplyShortageReason;

    #[test]
    fn turn_digest_keeps_shortage_reasons_units_and_costs() {
        let mut digest = TurnDigest::default();
        digest.observe(&Event::Supply {
            turn: 3,
            side: Side::Allied,
            unit: 7,
            name: "7th Armoured".to_string(),
            status: "outOfSupply".to_string(),
            reason: Some(SupplyShortageReason::NoOrder),
            demand: 5,
            by_truck: false,
            missing: Vec::new(),
        });
        digest.observe(&Event::SupplyCost {
            turn: 3,
            side: Side::Allied,
            unit: 7,
            name: "7th Armoured".to_string(),
            strength_lost: 1,
        });
        let line = digest.render(3);
        assert!(line.contains("shortage reasons 1 (noOrder 1)"), "{line}");
        assert!(line.contains("shortages 7th Armoured (noOrder)"), "{line}");
        assert!(line.contains("supply cost strength 1"), "{line}");
    }

    #[test]
    fn outcome_summary_includes_shortages_and_their_cost() {
        let line = outcome_summary(
            Some(Side::Axis),
            12,
            10,
            8,
            &[("OutOfFuel".to_string(), 1)],
            &[("move".to_string(), 4)],
            &SupplySummary {
                shortages: vec![("noOrder".to_string(), 2), ("noStock".to_string(), 1)],
                strength_lost: 2,
                trucks_used: 4,
                dumps_lost: 0,
                dump_supply_lost: 0,
            },
        );
        assert!(
            line.contains("Supply shortages: noOrder 2, noStock 1."),
            "{line}"
        );
        assert!(line.contains("Supply cost: 2 strength."), "{line}");
        assert!(line.contains("Trucks used: 4."), "{line}");
    }

    #[test]
    fn supply_events_render_their_reason_and_demand() {
        let event = Event::Supply {
            turn: 2,
            side: Side::Axis,
            unit: 4,
            name: "Ariete".to_string(),
            status: "outOfSupply".to_string(),
            reason: Some(SupplyShortageReason::NoTrucks),
            demand: 4,
            by_truck: false,
            missing: Vec::new(),
        };
        let row = render_event(&event).expect("rendered");
        assert!(row.text.contains("Ariete"), "{}", row.text);
        assert!(row.text.contains("no trucks"), "{}", row.text);
        assert!(row.text.contains("needed 4 supply points"), "{}", row.text);
    }

    #[test]
    fn turn_digest_counts_forward_dump_losses() {
        let mut digest = TurnDigest::default();
        digest.observe(&Event::DumpLost {
            turn: 3,
            side: Side::Axis,
            by: Side::Allied,
            hex: Hex { q: 2, r: 14 },
            stock: Stock { stores: 12, ..Stock::default() },
        });
        let line = digest.render(3);
        assert!(line.contains("forward dumps lost 1 (supply 12)"), "{line}");

        let event = Event::DumpLost {
            turn: 3,
            side: Side::Axis,
            by: Side::Allied,
            hex: Hex { q: 2, r: 14 },
            stock: Stock { stores: 12, ..Stock::default() },
        };
        let row = render_event(&event).expect("rendered");
        assert!(row.text.contains("overran Axis's forward dump"), "{}", row.text);
        assert!(row.text.contains("destroyed 0 ammo, 0 fuel, 12 stores, 0 water"), "{}", row.text);
    }

    #[test]
    fn turn_digest_counts_truck_deliveries_and_renders_truck_orders() {
        let mut digest = TurnDigest::default();
        digest.observe(&Event::Supply {
            turn: 3,
            side: Side::Allied,
            unit: 7,
            name: "7th Armoured".to_string(),
            status: "inSupply".to_string(),
            reason: None,
            demand: 0,
            by_truck: true,
            missing: Vec::new(),
        });
        let line = digest.render(3);
        assert!(line.contains("trucks used 1"), "{line}");

        let event = Event::TruckOrder {
            turn: 3,
            side: Side::Allied,
            assignments: vec![
                cna_engine::TruckAssignment {
                    unit: Some(3),
                    route: None,
                    points: 1,
                },
                cna_engine::TruckAssignment {
                    unit: None,
                    route: Some(Hex { q: 2, r: 14 }),
                    points: 2,
                },
            ],
        };
        let row = render_event(&event).expect("rendered");
        assert!(row.text.contains("unit 3 x1"), "{}", row.text);
        assert!(row.text.contains("route from hex(2,14) x2"), "{}", row.text);
    }
}
