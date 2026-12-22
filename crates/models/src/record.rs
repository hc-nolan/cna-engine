//! Game record v2 — what the players *did*, not only what the engine resolved.
//!
//! Upstream persisted `{seed, allied, axis, winner, turns, illegal_*, events}`.
//! That is enough to watch a game and not enough to replay one: the plan an agent
//! submitted, the actions the rules refused, and the observation it saw were all
//! discarded. A v2 record keeps all three, so it can be
//!
//! * re-simulated deterministically from `seed` + [`GameRecord::decisions`],
//! * seeks to any index in [`GameRecord::events`] without folding events in a
//!   browser,
//! * read as a per-player transcript: `(obs_hash, proposed, accepted, rejected,
//!   outcome)` is the unit a memory layer retrieves on.
//!
//! Records are versioned rather than forward-compatible: a v1 file still loads
//! (it simply has no decisions), but anything that re-simulates insists on v2.

use crate::adapter::AgentConfig;
use cna_engine::{Action, Event, Observation, Phase, Role, Side};
use serde::{Deserialize, Serialize};

/// The record layout this build writes.
pub const RECORD_VERSION: u32 = 2;

/// One seat at the table: the agent's name and, when it has one, its config.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Participant {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<AgentConfig>,
}

impl Participant {
    pub fn named(name: impl Into<String>) -> Self {
        Participant {
            name: name.into(),
            config: None,
        }
    }

    pub fn from_config(config: &AgentConfig) -> Self {
        // Never persist credentials: a record is written to disk and may be served.
        let mut config = config.clone();
        config.api_key = None;
        // Custom headers often carry gateway tokens (authorization, x-api-key),
        // so the record keeps none of them.
        config.headers.clear();
        config.base_url = config.base_url.as_deref().and_then(public_base_url);
        Participant {
            name: config.name.clone(),
            config: Some(config),
        }
    }
}

/// Keep a gateway URL useful for reading a record without carrying credentials
/// or signed query strings into the file (`https://user:pass@host/v1?key=…`).
fn public_base_url(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let host = authority.rsplit('@').next().unwrap_or(authority);
    if host.is_empty() {
        return None;
    }
    let path = rest[authority_end..].split(['?', '#']).next().unwrap_or("");
    Some(format!("{scheme}://{host}{path}"))
}

/// An action the rules refused, and why. `code` is the [`cna_engine::ActionErrorKind`]
/// discriminant so a memory layer can group refusals without parsing prose.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RejectedAction {
    pub action: Action,
    pub error: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// One plan submission: what the player saw, what it proposed, what survived validation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Decision {
    /// Submission counter for the whole game, starting at 0.
    pub seq: u64,
    pub turn: u32,
    pub stage: u8,
    pub phase: Phase,
    pub side: Side,
    /// Set in five-agent play, where each submission comes from one staff role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
    /// Index into [`GameRecord::events`] of the first event this decision produced,
    /// so the record can be sliced by decision without re-deriving turn boundaries.
    pub event_index: usize,
    /// Identity of the observation the player saw (see [`obs_hash`]).
    pub obs_hash: String,
    /// The validation error this player was shown before submitting, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback: Option<String>,
    /// The plan as submitted, in the order the player wanted it applied.
    pub proposed: Vec<Action>,
    /// The subset the rules accepted, in application order. Replaying a record
    /// means applying exactly these, in order.
    pub accepted: Vec<Action>,
    /// The subset the rules refused, with the reason.
    pub rejected: Vec<RejectedAction>,
    /// Whether this submission ended the side's turn.
    pub ended_turn: bool,
    /// True for an `EndTurn` the driver issued because the agent never did.
    #[serde(default)]
    pub implicit: bool,
    /// Set when the model failed to produce a plan at all (transport/parse error).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_error: Option<String>,
}

/// A complete game: enough to replay, seek and analyse it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameRecord {
    pub version: u32,
    /// `crate-version:scenario` at write time. A replay that disagrees with this
    /// is not expected to reproduce the game.
    pub engine: String,
    /// Stable scenario id (`cna_engine::Scenario::id`), not the display name: a
    /// renaming must not orphan existing records.
    #[serde(default)]
    pub scenario_id: String,
    pub scenario: String,
    pub seed: u64,
    pub horizon: u32,
    pub allied: Participant,
    pub axis: Participant,
    pub winner: Option<Side>,
    pub turns: u32,
    pub illegal_allied: u32,
    pub illegal_axis: u32,
    pub decisions: Vec<Decision>,
    pub events: Vec<Event>,
    /// The memory session this game was played under. Replaying a seed must not
    /// collide with the earlier run, so the id carries a run stamp and the record
    /// is where it is written down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// Hash of the final state, so a replay can prove it landed in the same place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_state_hash: Option<String>,
    /// What each player's memory was asked, what it answered, and what the
    /// post-game extraction wrote. Without it a null ablation is unreadable: an
    /// empty recall block every turn looks exactly like a useless memory.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub memory: Vec<crate::memory::PlayerMemory>,
    /// What each player's model calls used. Absent when nobody counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<crate::usage::GameUsage>,
}

impl GameRecord {
    pub fn is_v2(&self) -> bool {
        self.version >= RECORD_VERSION
    }

    pub fn accepted_actions(&self) -> usize {
        self.decisions.iter().map(|d| d.accepted.len()).sum()
    }

    pub fn rejected_actions(&self) -> usize {
        self.decisions.iter().map(|d| d.rejected.len()).sum()
    }

    /// The decisions made by one side, in order — one player's transcript.
    pub fn transcript(&self, side: Side) -> impl Iterator<Item = &Decision> {
        self.decisions.iter().filter(move |d| d.side == side)
    }
}

/// Identity hash for an observation: FNV-1a 64 over its JSON, hex encoded.
///
/// This is a retrieval key, not a cryptographic digest — do not use it to prove
/// anything to anyone. It is stable across runs on the same build, which is all a
/// transcript needs.
pub fn obs_hash(obs: &Observation) -> String {
    match serde_json::to_vec(obs) {
        Ok(bytes) => stable_hash(&bytes),
        // An unhashable observation is a bug, not a hash failure: name it as one.
        Err(_) => "unhashable".to_string(),
    }
}

/// Hash arbitrary bytes with FNV-1a 64, hex encoded. See [`obs_hash`] on strength.
pub fn stable_hash(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_hash_is_stable_and_distinguishing() {
        assert_eq!(stable_hash(b"abc"), stable_hash(b"abc"));
        assert_ne!(stable_hash(b"abc"), stable_hash(b"abd"));
        assert_eq!(stable_hash(b"").len(), 16);
    }

    #[test]
    fn a_participant_record_drops_keys_headers_and_url_secrets() {
        let mut config = AgentConfig::mock("smoke");
        config.api_key = Some("sk-secret".into());
        config.headers.insert("authorization".into(), "Bearer secret".into());
        config.base_url = Some("https://user:secret@gw.example/v1?api_key=secret#frag".into());
        let participant = Participant::from_config(&config);
        let saved = serde_json::to_string(&participant).unwrap();
        assert!(!saved.contains("secret"));
        assert!(!saved.contains("authorization"));
        assert_eq!(
            participant.config.unwrap().base_url.as_deref(),
            Some("https://gw.example/v1")
        );
    }
}
