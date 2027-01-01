//! Live-spectate server: runs games headlessly and streams their event log and
//! state over WebSocket; also replays completed games and serves the React UI.

mod tournament;

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::StatusCode,
    response::{Html, IntoResponse, Response},
    routing::{delete, get, post, put},
    Json, Router,
};
use cna_engine::{
    campaign_scenario, default_scenario, fog::DepotView, Event, GameState, Hex, Map, Scenario, Side,
    Unit,
};
use cna_models::{
    build_agent, build_watched_agent, fetch_model_listing, old_scenario_id, run_session_id,
    run_streaming_with_time_limit, Agent, AgentConfig, Decision, GameUsage, MemoryAgent, MemoryClient,
    MemorySession, Meter, Participant, Provider, RecallMode, Thought, TurnGate, Watcher,
};
use cna_models::memory::post_league;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use tokio::sync::{broadcast, mpsc, watch, Notify};
use tower_http::services::{ServeDir, ServeFile};
use tournament::{Entrant, GameStatus, Tournament};

const EVENT_PACE_MS: u64 = 20;
/// Continuous Play still pauses a beat at stage and week boundaries, so a fast
/// model (or the mock) cannot finish the campaign before a viewer sees it turn.
const PLAY_STAGE_MS: u64 = 100;
const PLAY_TURN_MS: u64 = 400;

// ---- WS protocol ----

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum WsMessage {
    Snapshot {
        scenario: String,
        horizon: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        turn_time_limit_secs: Option<u64>,
        map: Map,
        objectives: Vec<Hex>,
        depots: Vec<DepotView>,
        allied: String,
        axis: String,
        turn: u32,
        stage: u8,
        active: Side,
        winner: Option<Side>,
        game_over: bool,
        units: Vec<Unit>,
    },
    Events {
        events: Vec<cna_engine::Event>,
        /// Index of the first event in this message within the game's full event
        /// list. Live messages carry it so a spectator joining mid-game can drop
        /// events already sent in its `history` snapshot; replays omit it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        start: Option<usize>,
    },
    State {
        units: Vec<Unit>,
        turn: u32,
        stage: u8,
        active: Side,
        winner: Option<Side>,
        game_over: bool,
    },
    Done {
        winner: Option<Side>,
        turns: u32,
        illegal_allied: u32,
        illegal_axis: u32,
        cancelled: bool,
    },
    /// The live driver is waiting at the start of a week, a stage, or before an
    /// individual plan submission depending on how the viewer stepped.
    Control {
        turn: u32,
        stage: u8,
        waiting: bool,
        running: bool,
        finished: bool,
        cancelled: bool,
    },
    /// One player's submitted plan, streamed live so the broadcast can show what
    /// each side is doing without waiting for the record to be written.
    Decision {
        decision: Decision,
    },
    /// A spectator joining a live game mid-run: what has already happened, so
    /// the broadcast is complete rather than starting from an empty record.
    History {
        events: Vec<Event>,
        decisions: Vec<Decision>,
    },
    /// A piece of what a model is thinking or answering, as it arrives.
    Thought {
        seq: u64,
        side: Side,
        turn: u32,
        part: ThoughtPart,
    },
    /// The latest model calls so far, for a spectator joining a live game.
    Transcript {
        calls: Vec<ModelCall>,
    },
    /// What each side's model calls have used so far.
    Usage(GameUsage),
    Error {
        message: String,
    },
}

// ---- app state ----

// ---- players: a model config plus the brain that remembers its past games ----

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PlayerDef {
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider: Option<Provider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider_id: Option<String>,
    model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_key_file: Option<String>,
    #[serde(default)]
    temperature: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    json_mode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    headers: std::collections::HashMap<String, String>,
    /// Memory player id whose prior games this player remembers. Omit for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    memory: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    memory_mode: Option<String>,
}

/// A saved provider profile (endpoint + credentials) that players can reference.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProviderProfile {
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    provider: Provider,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_key_file: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    headers: std::collections::HashMap<String, String>,
}

impl ProviderProfile {
    fn resolved_api_key(&self) -> Result<Option<String>, String> {
        if let Some(key) = trimmed(self.api_key.clone()) {
            return Ok(Some(key));
        }
        if let Some(file) = &self.api_key_file {
            let path = expand_home(file);
            let key = std::fs::read_to_string(&path)
                .map_err(|e| format!("provider {}: cannot read {}: {e}", self.id, path.display()))?
                .trim()
                .to_string();
            return Ok((!key.is_empty()).then_some(key));
        }
        Ok(None)
    }
}

impl PlayerDef {
    fn display_name(&self) -> String {
        self.name.clone().unwrap_or_else(|| self.id.clone())
    }

    fn memory_mode(&self) -> RecallMode {
        self.memory_mode
            .as_deref()
            .and_then(RecallMode::from_name)
            .unwrap_or(RecallMode::Both)
    }

    fn inline_api_key(&self) -> Result<Option<String>, String> {
        if let Some(key) = trimmed(self.api_key.clone()) {
            return Ok(Some(key));
        }
        if let Some(file) = &self.api_key_file {
            let path = expand_home(file);
            let key = std::fs::read_to_string(&path)
                .map_err(|e| format!("player {}: cannot read {}: {e}", self.id, path.display()))?
                .trim()
                .to_string();
            return Ok((!key.is_empty()).then_some(key));
        }
        Ok(None)
    }

    fn agent_config(&self) -> Result<AgentConfig, String> {
        let mut headers;
        let (provider, base_url, api_key) = if let Some(provider_id) =
            trimmed(self.provider_id.clone())
        {
            let providers = load_providers()?;
            let profile = providers
                .into_iter()
                .find(|profile| profile.id == provider_id)
                .ok_or_else(|| {
                    format!("player {}: unknown provider profile {provider_id}", self.id)
                })?;
            headers = profile.headers.clone();
            let api_key = if self.api_key.is_some() || self.api_key_file.is_some() {
                self.inline_api_key()?
            } else {
                profile.resolved_api_key()?
            };
            (
                profile.provider,
                self.base_url.clone().or(profile.base_url),
                api_key,
            )
        } else {
            headers = std::collections::HashMap::new();
            let provider = self
                .provider
                .ok_or_else(|| format!("player {}: provider is required", self.id))?;
            (provider, self.base_url.clone(), self.inline_api_key()?)
        };
        headers.extend(self.headers.clone());
        Ok(AgentConfig {
            provider,
            name: self.display_name(),
            model: self.model.clone(),
            base_url,
            api_key,
            temperature: self.temperature,
            max_tokens: self.max_tokens,
            json_mode: self.json_mode,
            reasoning_effort: self.reasoning_effort.clone(),
            headers,
        })
    }

    fn from_agent(config: AgentConfig) -> Self {
        PlayerDef {
            id: config.name.clone(),
            name: Some(config.name),
            provider: Some(config.provider),
            provider_id: None,
            model: config.model,
            base_url: config.base_url,
            api_key: config.api_key,
            api_key_file: None,
            temperature: config.temperature,
            max_tokens: config.max_tokens,
            json_mode: config.json_mode,
            reasoning_effort: config.reasoning_effort,
            headers: config.headers,
            memory: None,
            memory_mode: None,
        }
    }
}

fn expand_home(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(path)
}

fn legacy_agent_configs() -> Vec<AgentConfig> {
    let path = std::env::var("AGENTS_CONFIG").unwrap_or_else(|_| "agents.json".to_string());
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(configs) = serde_json::from_str::<Vec<AgentConfig>>(&text) {
            if !configs.is_empty() {
                return configs;
            }
        }
    }
    Vec::new()
}

fn players_config_path() -> (PathBuf, bool) {
    match std::env::var("PLAYERS_CONFIG") {
        Ok(path) if !path.trim().is_empty() => (PathBuf::from(path), true),
        _ => (PathBuf::from("players.json"), false),
    }
}

fn providers_config_path() -> PathBuf {
    if let Ok(path) = std::env::var("PROVIDERS_CONFIG") {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }
    let (players_path, _) = players_config_path();
    match players_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join("providers.json"),
        _ => PathBuf::from("providers.json"),
    }
}

fn load_providers() -> Result<Vec<ProviderProfile>, String> {
    let path = providers_config_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<Vec<ProviderProfile>>(&text)
            .map_err(|e| format!("providers {} is not valid JSON: {e}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("cannot read providers {}: {error}", path.display())),
    }
}

fn write_providers(providers: &[ProviderProfile]) -> Result<(), String> {
    let path = providers_config_path();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create provider directory {}: {e}", parent.display()))?;
        }
    }
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "providers.json".into());
    let tmp = path.with_file_name(format!(".{file_name}.{}.tmp", std::process::id()));
    let mut text = serde_json::to_string_pretty(providers).map_err(|e| e.to_string())?;
    text.push('\n');
    let mut options = std::fs::OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let write_result = (|| -> Result<(), String> {
        let mut file = options
            .open(&tmp)
            .map_err(|e| format!("cannot write providers {}: {e}", tmp.display()))?;
        file.write_all(text.as_bytes())
            .map_err(|e| format!("cannot write providers {}: {e}", tmp.display()))?;
        file.sync_all().ok();
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&tmp);
        return Err(error);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &path)
        .map_err(|e| format!("cannot replace providers {}: {e}", path.display()))
}

fn normalize_provider(profile: &mut ProviderProfile, reject_disk_fields: bool) -> Result<(), String> {
    profile.id = profile.id.trim().to_string();
    if !safe_name(&profile.id) {
        return Err("provider id must be 1-80 letters, digits, '-', '_' or '.', with no '..'".into());
    }
    profile.name = trimmed(profile.name.take());
    profile.base_url = trimmed(profile.base_url.take());
    if let Some(url) = &profile.base_url {
        if !http_base_url(url) {
            return Err("base_url must be an http(s) URL without credentials".into());
        }
    }
    profile.api_key = trimmed(profile.api_key.take());
    profile.api_key_file = trimmed(profile.api_key_file.take());
    if reject_disk_fields && profile.api_key_file.is_some() {
        return Err("api_key_file is only accepted by editing the providers file on disk".into());
    }
    profile
        .headers
        .retain(|key, value| !key.trim().is_empty() && !value.trim().is_empty());
    if reject_disk_fields && !profile.headers.is_empty() {
        return Err("custom headers are only accepted by editing the providers file on disk".into());
    }
    Ok(())
}

fn provider_json(profile: &ProviderProfile) -> Value {
    json!({
        "id": profile.id,
        "name": profile.name,
        "provider": profile.provider,
        "base_url": profile.base_url,
        "has_api_key": profile.api_key.is_some() || profile.api_key_file.is_some(),
    })
}

fn games_dir() -> PathBuf {
    match std::env::var("CNA_GAMES_DIR") {
        Ok(path) if !path.trim().is_empty() => PathBuf::from(path),
        _ => PathBuf::from("games"),
    }
}

/// Load selectable players from `players.json` (or `PLAYERS_CONFIG`); fall back
/// to the old two-seat `agents.json`, then to mock seats so the UI still opens.
/// When `PLAYERS_CONFIG` is set, that path is authoritative: a missing or empty
/// roster means no players (the prod stack starts empty so you build your own).
fn load_players() -> Vec<PlayerDef> {
    let (path, explicit) = players_config_path();
    let path_text = path.display().to_string();
    if let Ok(text) = std::fs::read_to_string(&path) {
        match serde_json::from_str::<Vec<PlayerDef>>(&text) {
            Ok(players) => return players,
            Err(e) => eprintln!("[players] could not read {path_text}: {e}"),
        }
    } else if explicit {
        eprintln!("[players] {path_text} does not exist yet; starting with an empty roster");
    }
    if explicit {
        return Vec::new();
    }
    let mut configs = legacy_agent_configs();
    if configs.is_empty() {
        configs = vec![AgentConfig::mock("mock-a"), AgentConfig::mock("mock-b")];
    }
    configs.into_iter().map(PlayerDef::from_agent).collect()
}

/// Roster used by mutations: unlike the read fallback it never invents legacy or
/// mock entries, and it refuses to rewrite an existing file that fails to parse
/// (which could hold credentials).
fn load_players_for_write() -> Result<Vec<PlayerDef>, String> {
    let (path, _) = players_config_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<Vec<PlayerDef>>(&text)
            .map_err(|e| format!("roster {} is not valid JSON: {e}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("cannot read roster {}: {error}", path.display())),
    }
}

fn safe_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 80
        && !value.starts_with('.')
        && !value.contains("..")
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn trimmed(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn http_base_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return false;
    }
    if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let rest = value.split_once("://").map(|(_, rest)| rest).unwrap_or("");
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    !authority.is_empty() && !authority.contains('@')
}

fn normalize_player(player: &mut PlayerDef) -> Result<(), String> {
    player.id = player.id.trim().to_string();
    if !safe_name(&player.id) {
        return Err("player id must be 1-80 letters, digits, '-', '_' or '.', with no '..'".into());
    }
    player.name = trimmed(player.name.take());
    player.provider_id = trimmed(player.provider_id.take());
    if let Some(provider_id) = &player.provider_id {
        if !safe_name(provider_id) {
            return Err(
                "provider_id must be 1-80 letters, digits, '-', '_' or '.', with no '..'".into(),
            );
        }
    }
    if player.provider.is_none() && player.provider_id.is_none() {
        return Err("provider or provider_id is required".into());
    }
    player.model = player.model.trim().to_string();
    if player.model.is_empty() {
        if player.provider == Some(Provider::Mock) {
            player.model = "mock".into();
        } else {
            return Err("model is required".into());
        }
    }
    if !player.temperature.is_finite() {
        return Err("temperature must be a finite number".into());
    }
    player.base_url = trimmed(player.base_url.take());
    if let Some(url) = &player.base_url {
        if !http_base_url(url) {
            return Err("base_url must be an http(s) URL without credentials".into());
        }
    }
    player.api_key = trimmed(player.api_key.take());
    player.api_key_file = trimmed(player.api_key_file.take());
    if player.api_key_file.is_some() {
        return Err("api_key_file is only accepted by editing the roster file on disk".into());
    }
    player.reasoning_effort = trimmed(player.reasoning_effort.take());
    player.memory = trimmed(player.memory.take());
    if let Some(memory) = &player.memory {
        if !safe_name(memory) {
            return Err("memory name must be 1-80 letters, digits, '-', '_' or '.', with no '..'".into());
        }
        let mode = trimmed(player.memory_mode.take())
            .unwrap_or_else(|| "both".into())
            .to_ascii_lowercase();
        if RecallMode::from_name(&mode).is_none() {
            return Err("memory_mode must be one of off, transcript, graph or both".into());
        }
        player.memory_mode = Some(mode);
    } else {
        player.memory_mode = None;
    }
    player
        .headers
        .retain(|key, value| !key.trim().is_empty() && !value.trim().is_empty());
    if !player.headers.is_empty() {
        return Err("custom headers are only accepted by editing the roster file on disk".into());
    }
    Ok(())
}

fn write_players(players: &[PlayerDef]) -> Result<(), String> {
    let (path, _) = players_config_path();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create roster directory {}: {e}", parent.display()))?;
        }
    }
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "players.json".into());
    let tmp = path.with_file_name(format!(".{file_name}.{}.tmp", std::process::id()));
    let mut text = serde_json::to_string_pretty(players).map_err(|e| e.to_string())?;
    text.push('\n');
    let mut options = std::fs::OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let write_result = (|| -> Result<(), String> {
        let mut file = options
            .open(&tmp)
            .map_err(|e| format!("cannot write roster {}: {e}", tmp.display()))?;
        file.write_all(text.as_bytes())
            .map_err(|e| format!("cannot write roster {}: {e}", tmp.display()))?;
        file.sync_all().ok();
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&tmp);
        return Err(error);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &path)
        .map_err(|e| format!("cannot replace roster {}: {e}", path.display()))
}

fn memory_url() -> Option<String> {
    cna_models::env::optional("MEMORY_URL")
}

/// Build one seat's agent, wrapping it in the player's memory when configured.
fn build_seated_agent(
    player: &PlayerDef,
    side: Side,
    session: &str,
    memory_url: Option<&str>,
    recorders: &mut Vec<Arc<MemorySession>>,
    thoughts: &mpsc::UnboundedSender<(Side, Thought)>,
    meter: &Arc<Meter>,
) -> Result<(Arc<dyn Agent>, AgentConfig), String> {
    let config = player.agent_config()?;
    let thoughts = thoughts.clone();
    let meter = meter.clone();
    let watcher: Watcher = Arc::new(move |thought| {
        // Counted here and not in the relay, so the record has the last call.
        if let Thought::Done { usage, ms } = &thought {
            meter.add(side, *usage, *ms);
        }
        let _ = thoughts.send((side, thought));
    });
    let inner: Arc<dyn Agent> = Arc::from(build_watched_agent(&config, Some(watcher)));
    if let Some(memory_player) = player.memory.as_deref() {
        let mode = player.memory_mode();
        if mode.enabled() {
            let memory_url = memory_url.ok_or_else(|| {
                format!("{memory_player} plays with memory, but MEMORY_URL is not set; add it to .env (see .env.example)")
            })?;
            let client = Arc::new(MemoryClient::new(memory_url, memory_player, mode));
            recorders.push(Arc::new(MemorySession::new(
                client.clone(),
                side,
                session,
            )));
            let agent: Arc<dyn Agent> = Arc::new(MemoryAgent::new(inner, client, session));
            return Ok((agent, config));
        }
    }
    Ok((inner, config))
}

// ---- live game control ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum StepSize {
    Week,
    Stage,
    Decision,
}

impl Default for StepSize {
    fn default() -> Self {
        StepSize::Week
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct ControlStatus {
    turn: u32,
    stage: u8,
    waiting: bool,
    running: bool,
    finished: bool,
    cancelled: bool,
}

#[derive(Clone)]
struct StepRequest {
    size: StepSize,
    turn: u32,
    stage: u8,
}

struct ControlInner {
    running: bool,
    finished: bool,
    waiting: Option<(u32, u8)>,
    last: (u32, u8),
    step: Option<StepRequest>,
    last_status: Option<ControlStatus>,
    /// The driver has left its loop, so there is nothing left to cancel.
    closed: bool,
}

/// The pause gate a live driver asks before every plan submission. Only this
/// task decides whether the next week, stage or plan runs.
struct GameControl {
    inner: Mutex<ControlInner>,
    notify: Notify,
    cancel: watch::Sender<bool>,
    out: mpsc::UnboundedSender<WsMessage>,
}

impl GameControl {
    fn new(out: mpsc::UnboundedSender<WsMessage>) -> Self {
        GameControl {
            inner: Mutex::new(ControlInner {
                running: false,
                finished: false,
                waiting: Some((1, 1)),
                last: (1, 1),
                step: None,
                last_status: None,
                closed: false,
            }),
            notify: Notify::new(),
            cancel: watch::Sender::new(false),
            out,
        }
    }

    fn status_from(&self, inner: &ControlInner) -> ControlStatus {
        let (turn, stage) = inner.waiting.unwrap_or(inner.last);
        ControlStatus {
            turn,
            stage,
            waiting: inner.waiting.is_some(),
            running: inner.running,
            finished: inner.finished,
            cancelled: *self.cancel.borrow(),
        }
    }

    fn status(&self) -> ControlStatus {
        self.status_from(&self.inner.lock())
    }

    fn broadcast_status(&self) {
        let mut inner = self.inner.lock();
        let status = self.status_from(&inner);
        if inner.last_status.as_ref() == Some(&status) {
            return;
        }
        inner.last_status = Some(status.clone());
        let _ = self.out.send(WsMessage::Control {
            turn: status.turn,
            stage: status.stage,
            waiting: status.waiting,
            running: status.running,
            finished: status.finished,
            cancelled: status.cancelled,
        });
    }

    /// Stop the game for good. False once it has already played out.
    fn cancel(&self) -> bool {
        let mut inner = self.inner.lock();
        if *self.cancel.borrow() {
            return true;
        }
        if inner.closed || inner.finished {
            return false;
        }
        self.cancel.send_replace(true);
        inner.running = false;
        inner.step = None;
        inner.waiting = None;
        drop(inner);
        self.broadcast_status();
        true
    }

    fn play(&self) {
        let mut inner = self.inner.lock();
        inner.running = true;
        inner.step = None;
        inner.waiting = None;
        drop(inner);
        self.broadcast_status();
        self.notify.notify_one();
    }

    fn pause(&self) {
        let mut inner = self.inner.lock();
        inner.running = false;
        inner.step = None;
        drop(inner);
        self.broadcast_status();
    }

    fn step(&self, size: StepSize) {
        let mut inner = self.inner.lock();
        inner.running = false;
        let (turn, stage) = inner.waiting.unwrap_or(inner.last);
        inner.step = Some(StepRequest { size, turn, stage });
        drop(inner);
        self.broadcast_status();
        self.notify.notify_one();
    }

    fn finish(&self) {
        let mut inner = self.inner.lock();
        inner.finished = true;
        inner.running = false;
        inner.step = None;
        inner.waiting = None;
        drop(inner);
        self.broadcast_status();
    }
}

#[async_trait::async_trait]
impl TurnGate for GameControl {
    async fn cancelled(&self) {
        // The sender lives as long as this control, so this only returns once
        // the flag is set.
        let _ = self.cancel.subscribe().wait_for(|cancelled| *cancelled).await;
    }

    fn close(&self) -> bool {
        let mut inner = self.inner.lock();
        inner.closed = true;
        *self.cancel.borrow()
    }

    async fn before_plan(&self, turn: u32, stage: u8) {
        let point = (turn, stage);
        loop {
            let notified = self.notify.notified();
            let (allow, pace_ms) = {
                let mut inner = self.inner.lock();
                let previous = inner.last;
                inner.last = point;
                if inner.finished {
                    (true, 0)
                } else if inner.running {
                    inner.waiting = None;
                    let pace = if previous.0 != turn {
                        PLAY_TURN_MS
                    } else if previous.1 != stage {
                        PLAY_STAGE_MS
                    } else {
                        0
                    };
                    (true, pace)
                } else if let Some(request) = inner.step.clone() {
                    match request.size {
                        StepSize::Decision => {
                            inner.step = None;
                            inner.waiting = None;
                            (true, 0)
                        }
                        StepSize::Week => {
                            if request.turn != turn {
                                inner.step = None;
                                inner.waiting = Some(point);
                                (false, 0)
                            } else {
                                inner.waiting = None;
                                (true, 0)
                            }
                        }
                        StepSize::Stage => {
                            if request.turn != turn || request.stage != stage {
                                inner.step = None;
                                inner.waiting = Some(point);
                                (false, 0)
                            } else {
                                inner.waiting = None;
                                (true, 0)
                            }
                        }
                    }
                } else {
                    inner.waiting = Some(point);
                    (false, 0)
                }
            };
            self.broadcast_status();
            if pace_ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(pace_ms)).await;
            }
            if allow {
                return;
            }
            // We hold no lock while parked, so play/step/pause from an HTTP
            // handler can wake this checkpoint.
            notified.await;
        }
    }
}

struct GameEntry {
    #[allow(dead_code)]
    id: u64,
    allied: String,
    axis: String,
    scenario_id: String,
    scenario: String,
    horizon: u32,
    tx: broadcast::Sender<WsMessage>,
    snapshot: WsMessage,
    latest: Mutex<Option<WsMessage>>,
    history: Mutex<(Vec<Event>, Vec<Decision>)>,
    control: Arc<GameControl>,
    transcript: Mutex<Transcript>,
    meter: Arc<Meter>,
}

/// What the models were asked and answered lately, for the live page.
#[derive(Default)]
struct Transcript {
    calls: Vec<ModelCall>,
    /// The number of the last part added, so a spectator who joins mid-answer
    /// gets every part once.
    seq: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct ModelCall {
    side: Side,
    turn: u32,
    parts: Vec<ThoughtPart>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct ThoughtPart {
    kind: ThoughtKind,
    text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum ThoughtKind {
    /// A new call. The text is what the request added to the observation.
    Asked,
    Thinking,
    Reply,
    Retrying,
    Forced,
    Failed,
}

/// Calls kept for each side, for a spectator who joins later.
const TRANSCRIPT_CALLS: usize = 8;
/// Tokens arrive far faster than a page needs to redraw.
const THOUGHT_PACE_MS: u64 = 150;

impl Transcript {
    /// Add a batch of thoughts, joining neighbours of one kind, and return the
    /// messages that bring a spectator up to date.
    fn add(&mut self, batch: impl IntoIterator<Item = (Side, Thought)>) -> Vec<WsMessage> {
        let mut joined: Vec<(Side, u32, ThoughtPart)> = Vec::new();
        for (side, thought) in batch {
            let (turn, kind, text) = match thought {
                Thought::Asked { turn, prompt } => (turn, ThoughtKind::Asked, prompt),
                Thought::Thinking(text) => (0, ThoughtKind::Thinking, text),
                Thought::Reply(text) => (0, ThoughtKind::Reply, text),
                Thought::Retrying(text) => (0, ThoughtKind::Retrying, text),
                Thought::Forced(text) => (0, ThoughtKind::Forced, text),
                Thought::Failed(text) => (0, ThoughtKind::Failed, text),
                Thought::Done { .. } => continue,
            };
            match joined.last_mut() {
                Some((last_side, _, last))
                    if *last_side == side
                        && last.kind == kind
                        && matches!(kind, ThoughtKind::Thinking | ThoughtKind::Reply) =>
                {
                    last.text.push_str(&text)
                }
                _ => joined.push((side, turn, ThoughtPart { kind, text })),
            }
        }
        let mut messages = Vec::new();
        for (side, turn, part) in joined {
            if part.kind == ThoughtKind::Asked {
                if self.calls.iter().filter(|c| c.side == side).count() == TRANSCRIPT_CALLS {
                    let oldest = self.calls.iter().position(|c| c.side == side);
                    self.calls.remove(oldest.unwrap_or(0));
                }
                self.calls.push(ModelCall { side, turn, parts: Vec::new() });
            }
            let Some(call) = self.calls.iter_mut().rev().find(|c| c.side == side) else {
                continue;
            };
            match call.parts.last_mut() {
                Some(last) if last.kind == part.kind => last.text.push_str(&part.text),
                _ => call.parts.push(part.clone()),
            }
            self.seq += 1;
            messages.push(WsMessage::Thought { seq: self.seq, side, turn: call.turn, part });
        }
        messages
    }
}

/// Pass the models' thoughts to the spectators, a few times a second. They skip
/// the paced event queue: a plan's text comes before the moves it orders.
async fn relay_thoughts(entry: Arc<GameEntry>, mut rx: mpsc::UnboundedReceiver<(Side, Thought)>) {
    let mut batch = Vec::new();
    while rx.recv_many(&mut batch, 4096).await > 0 {
        let counted = batch.iter().any(|(_, t)| matches!(t, Thought::Done { .. }));
        {
            let mut transcript = entry.transcript.lock();
            for message in transcript.add(batch.drain(..)) {
                let _ = entry.tx.send(message);
            }
        }
        if counted {
            let usage = entry.meter.usage();
            let _ = entry.tx.send(WsMessage::Usage(usage));
        }
        tokio::time::sleep(std::time::Duration::from_millis(THOUGHT_PACE_MS)).await;
    }
}

#[derive(Clone)]
struct AppState {
    games: Arc<Mutex<HashMap<u64, Arc<GameEntry>>>>,
    next_id: Arc<AtomicU64>,
    roster_lock: Arc<Mutex<()>>,
    provider_lock: Arc<Mutex<()>>,
    replay_cache: ReplayCache,
    tournaments: Arc<Mutex<Vec<Tournament>>>,
    /// Tournaments with a runner task, and whether it was told to stop.
    runners: Arc<Mutex<HashMap<u64, Runner>>>,
}

/// Replay facts by file name, kept while the file's time and size are unchanged:
/// a record is megabytes and the list is asked for often.
type ReplayCache = Arc<Mutex<HashMap<String, (std::time::SystemTime, u64, Value)>>>;

fn depots_of(map: &Map) -> Vec<DepotView> {
    depots_of_with(map, |h| {
        map.get(h)
            .and_then(|m| m.site.as_ref())
            .and_then(|s| s.depot())
            .map(|(side, _, _)| side)
    })
}

fn depots_of_with(map: &Map, owner: impl Fn(Hex) -> Option<Side>) -> Vec<DepotView> {
    let mut out = Vec::new();
    for &h in &map.depots {
        if let (Some(side), Some((_, name, capacity))) = (
            owner(h),
            map.get(h).and_then(|m| m.site.as_ref()).and_then(|s| s.depot()),
        ) {
            out.push(DepotView {
                hex: h,
                name: name.to_string(),
                side,
                capacity: Some(capacity),
                forward: false,
            });
        }
    }
    out
}

fn depots_of_state(state: &GameState) -> Vec<DepotView> {
    let mut out = Vec::new();
    for &h in &state.map.depots {
        if let (Some(side), Some((_, name, _))) = (
            state.depot_owner(h),
            state
                .map
                .get(h)
                .and_then(|m| m.site.as_ref())
                .and_then(|s| s.depot()),
        ) {
            out.push(DepotView {
                hex: h,
                name: name.to_string(),
                side,
                capacity: Some(state.depot_limit(h)),
                forward: false,
            });
        }
    }
    for (hex, side) in state.forward_dumps() {
        out.push(DepotView {
            hex,
            name: "Forward dump".to_string(),
            side,
            capacity: Some(state.depot_limit(hex)),
            forward: true,
        });
    }
    out
}

fn snapshot(
    state: &GameState,
    allied: &str,
    axis: &str,
    turn_time_limit_secs: Option<u64>,
) -> WsMessage {
    WsMessage::Snapshot {
        scenario: state.scenario_name.clone(),
        horizon: state.turn_horizon,
        turn_time_limit_secs,
        map: state.map.clone(),
        objectives: state.map.objectives.clone(),
        depots: depots_of_state(state),
        allied: allied.to_string(),
        axis: axis.to_string(),
        turn: state.turn,
        stage: state.stage,
        active: state.active,
        winner: state.winner,
        game_over: state.game_over,
        units: state.units.values().cloned().collect(),
    }
}

fn state_view(state: &GameState) -> WsMessage {
    WsMessage::State {
        units: state.units.values().cloned().collect(),
        turn: state.turn,
        stage: state.stage,
        active: state.active,
        winner: state.winner,
        game_over: state.game_over,
    }
}

fn to_text(msg: &WsMessage) -> Message {
    Message::Text(serde_json::to_string(msg).unwrap().into())
}

/// Seat name from a v1 record (`"allied": "name"`) or a v2 one (`{"name": …}`).
fn seat_name(value: &Value) -> String {
    value
        .get("name")
        .and_then(Value::as_str)
        .or_else(|| value.as_str())
        .unwrap_or("?")
        .to_string()
}

fn build_analyst() -> Arc<dyn Agent> {
    let config = load_players()
        .first()
        .and_then(|player| player.agent_config().ok())
        .unwrap_or_else(|| AgentConfig::mock("analyst"));
    Arc::from(build_agent(&config))
}

// ---- handlers ----

async fn health() -> Json<Value> {
    Json(json!({ "ok": true }))
}

async fn analyze(Path(file): Path<String>) -> Response {
    let Some(path) = replay_path(&file) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "bad replay id" })),
        )
            .into_response();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "replay not found" })),
        )
            .into_response();
    };
    let Ok(record): Result<Value, _> = serde_json::from_str(&text) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid replay" })),
        )
            .into_response();
    };

    let events: Vec<Event> = record["events"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| serde_json::from_value(e.clone()).ok())
                .collect()
        })
        .unwrap_or_default();

    let summary = cna_analyzer::summarize(&events);
    let analyst = build_analyst();
    let narrative = match cna_analyzer::narrate(&summary, analyst.as_ref()).await {
        Ok(n) => n,
        Err(e) => format!("(narrative unavailable: {e})"),
    };

    Json(json!({
        "allied": seat_name(&record["allied"]),
        "axis": seat_name(&record["axis"]),
        "summary": summary,
        "narrative": narrative,
    }))
    .into_response()
}

fn game_error(status: StatusCode, message: impl Into<String>) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": message.into() })))
}

/// The scenarios the engine offers, for setup pickers and for labelling games.
fn scenario_summaries() -> &'static Vec<Value> {
    static SUMMARIES: OnceLock<Vec<Value>> = OnceLock::new();
    SUMMARIES.get_or_init(|| {
        Scenario::ids()
            .iter()
            .filter_map(|id| Scenario::by_id(id))
            .map(|scenario| {
                json!({
                    "id": scenario.id,
                    "name": scenario.name,
                    "turns": scenario.turn_horizon,
                    "start_year": scenario.start_year,
                    "start_month": scenario.start_month,
                })
            })
            .collect()
    })
}

fn scenario_summary(id: &str) -> Option<&'static Value> {
    scenario_summaries()
        .iter()
        .find(|scenario| scenario["id"].as_str() == Some(id))
}

fn resolve_scenario(id: Option<&str>) -> Result<Scenario, String> {
    let id = id
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .unwrap_or("campaign");
    Scenario::by_id(id).ok_or_else(|| {
        format!(
            "unknown scenario: {id}; known: {}",
            Scenario::ids().join(", ")
        )
    })
}

/// A record's stable scenario id, including records written before the id was stored.
fn record_scenario_id(record: &Value) -> String {
    if let Some(id) = record["scenario_id"]
        .as_str()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        return id.to_string();
    }
    record["scenario"]
        .as_str()
        .and_then(old_scenario_id)
        .unwrap_or("")
        .to_string()
}

async fn list_scenarios() -> Json<Value> {
    Json(json!({ "scenarios": scenario_summaries() }))
}

#[derive(Debug, Deserialize, Default)]
struct StartGameRequest {
    allied: Option<String>,
    axis: Option<String>,
    turns: Option<u32>,
    seed: Option<u64>,
    scenario: Option<String>,
    turn_time_limit_secs: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct StepGameRequest {
    #[serde(default)]
    size: StepSize,
}

/// The selectable players and what their memories hold.
async fn list_players() -> Json<Value> {
    let players = load_players();
    let url = memory_url().unwrap_or_default();
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(1200))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    let online = http
        .get(format!("{}/health", url.trim_end_matches('/')))
        .send()
        .await
        .map(|response| response.status().is_success())
        .unwrap_or(false);
    let mut out = Vec::new();
    let provider_profiles = load_providers().unwrap_or_default();
    for player in players {
        let profile = player
            .provider_id
            .as_ref()
            .and_then(|id| provider_profiles.iter().find(|profile| &profile.id == id));
        let provider = profile.map(|profile| profile.provider).or(player.provider);
        let provider_name = profile
            .and_then(|profile| profile.name.clone())
            .or_else(|| profile.map(|profile| profile.id.clone()));
        let has_api_key = player.api_key.is_some()
            || player.api_key_file.is_some()
            || profile
                .map(|profile| profile.api_key.is_some() || profile.api_key_file.is_some())
                .unwrap_or(false);
        let memory = match &player.memory {
            Some(memory_player) => {
                let mode = player.memory_mode();
                let mut games = None;
                if online {
                    let endpoint = format!(
                        "{}/v1/{}/sessions",
                        url.trim_end_matches('/'),
                        memory_player
                    );
                    if let Ok(response) = http.get(endpoint).send().await {
                        if response.status().is_success() {
                            if let Ok(body) = response.json::<Value>().await {
                                games = body["sessions"].as_array().map(|sessions| sessions.len());
                            }
                        }
                    }
                }
                json!({
                    "player": memory_player,
                    "mode": mode.name(),
                    "reachable": online,
                    "games": games,
                })
            }
            None => Value::Null,
        };
        out.push(json!({
            "id": player.id,
            "name": player.display_name(),
            "provider": provider,
            "provider_id": player.provider_id,
            "provider_name": provider_name,
            "model": player.model,
            "thinking": {
                "reasoning_effort": player.reasoning_effort,
                "temperature": player.temperature,
                "max_tokens": player.max_tokens,
                "json_mode": player.json_mode,
            },
            "memory": memory,
            "has_api_key": has_api_key,
        }));
    }
    Json(json!({
        "players": out,
        "memory_service": { "url": url, "reachable": online },
    }))
}

async fn start_game(
    State(app): State<AppState>,
    Json(request): Json<StartGameRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let players = load_players();
    let pick = |id: &Option<String>, default_index: usize| -> Result<PlayerDef, (StatusCode, Json<Value>)> {
        if let Some(id) = id {
            return players.iter().find(|p| p.id == *id).cloned().ok_or_else(|| {
                game_error(StatusCode::BAD_REQUEST, format!("unknown player: {id}"))
            });
        }
        players
            .get(default_index)
            .or_else(|| players.first())
            .cloned()
            .ok_or_else(|| game_error(StatusCode::BAD_REQUEST, "no players configured"))
    };
    let allied_def = pick(&request.allied, 0)?;
    let axis_def = pick(&request.axis, 1)?;
    if allied_def.id == axis_def.id {
        return Err(game_error(
            StatusCode::BAD_REQUEST,
            "pick two different players for the two sides",
        ));
    }
    let launched = launch_game(
        &app,
        &allied_def,
        &axis_def,
        request.seed,
        request.turns,
        request.scenario.as_deref(),
        request.turn_time_limit_secs,
    )
    .map_err(|error| game_error(StatusCode::BAD_REQUEST, error))?;
    Ok(Json(launched.body))
}

struct LaunchedGame {
    id: u64,
    control: Arc<GameControl>,
    /// Ends once the game's record is on disk; true if it was cancelled.
    task: tokio::task::JoinHandle<bool>,
    body: Value,
}

/// Seat two players and start their game, paused at week 1.
fn launch_game(
    app: &AppState,
    allied_def: &PlayerDef,
    axis_def: &PlayerDef,
    seed: Option<u64>,
    turns: Option<u32>,
    scenario_id: Option<&str>,
    turn_time_limit_secs: Option<u64>,
) -> Result<LaunchedGame, String> {
    let turn_time_limit_secs = turn_time_limit_secs.filter(|&secs| secs > 0);
    let turn_time_limit = turn_time_limit_secs.map(std::time::Duration::from_secs);
    let mut scenario = resolve_scenario(scenario_id)?;
    if let Some(turns) = turns {
        scenario.turn_horizon = turns;
    }
    let id = app.next_id.fetch_add(1, Ordering::SeqCst);
    let seed = seed.unwrap_or_else(|| id.wrapping_add(1000));
    let state = GameState::new(scenario, seed);
    let started_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let scenario_id = state.scenario_id.clone();
    let scenario_name = state.scenario_name.clone();
    let horizon = state.turn_horizon;
    let session = run_session_id(&state.scenario_name, seed, started_ms);
    let memory_url = memory_url();
    let mut recorders: Vec<Arc<MemorySession>> = Vec::new();
    let (thought_tx, thought_rx) = mpsc::unbounded_channel();
    let meter = Arc::new(Meter::default());
    let (allied, allied_cfg) =
        build_seated_agent(allied_def, Side::Allied, &session, memory_url.as_deref(), &mut recorders, &thought_tx, &meter)?;
    let (axis, axis_cfg) =
        build_seated_agent(axis_def, Side::Axis, &session, memory_url.as_deref(), &mut recorders, &thought_tx, &meter)?;
    let allied_name = allied_cfg.name.clone();
    let axis_name = axis_cfg.name.clone();
    let allied_seat = Participant::from_config(&allied_cfg);
    let axis_seat = Participant::from_config(&axis_cfg);

    let snap = snapshot(&state, &allied_name, &axis_name, turn_time_limit_secs);
    let (tx, _rx) = broadcast::channel::<WsMessage>(512);
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<WsMessage>();
    let control = Arc::new(GameControl::new(ev_tx.clone()));
    let entry = Arc::new(GameEntry {
        id,
        allied: allied_name.clone(),
        axis: axis_name.clone(),
        scenario_id: scenario_id.clone(),
        scenario: scenario_name.clone(),
        horizon,
        tx: tx.clone(),
        snapshot: snap,
        latest: Mutex::new(None),
        history: Mutex::new((Vec::new(), Vec::new())),
        control: control.clone(),
        transcript: Mutex::new(Transcript::default()),
        meter: meter.clone(),
    });
    // The agents hold the only senders, so this ends with the game.
    drop(thought_tx);
    tokio::spawn(relay_thoughts(entry.clone(), thought_rx));
    app.games.lock().insert(id, entry.clone());

    // Paced event fan-out: driver -> mpsc -> (delay) -> broadcast. Control
    // messages travel the same queue, so a "waiting" status lands after the
    // week's events have been drawn, never ahead of them.
    let btx = tx.clone();
    tokio::spawn(async move {
        while let Some(msg) = ev_rx.recv().await {
            let done = matches!(msg, WsMessage::Done { .. });
            let _ = btx.send(msg);
            tokio::time::sleep(std::time::Duration::from_millis(EVENT_PACE_MS)).await;
            if done {
                break;
            }
        }
    });

    let entry_for_task = entry.clone();
    let entry_for_decisions = entry.clone();
    let ev_events = ev_tx.clone();
    let ev_decisions = ev_tx.clone();
    let ev_done = ev_tx.clone();
    let used_memory = !recorders.is_empty();
    let session_id = session.clone();
    let task_control = control.clone();
    let task = tokio::spawn(async move {
        let control = task_control;
        tokio::join!(
            meter.learn_price(Side::Allied, &allied_cfg),
            meter.learn_price(Side::Axis, &axis_cfg),
        );
        let gate: Option<Arc<dyn TurnGate>> = Some(control.clone() as Arc<dyn TurnGate>);
        let result = run_streaming_with_time_limit(
            state,
            allied,
            axis,
            &recorders,
            gate,
            turn_time_limit,
            |events, st| {
                let start = {
                    let mut history = entry_for_task.history.lock();
                    let start = history.0.len();
                    history.0.extend(events.iter().cloned());
                    start
                };
                let _ = ev_events.send(WsMessage::Events {
                    events: events.to_vec(),
                    start: Some(start),
                });
                let sv = state_view(st);
                *entry_for_task.latest.lock() = Some(sv.clone());
                let _ = ev_events.send(sv);
            },
            |decision| {
                entry_for_decisions.history.lock().1.push(decision.clone());
                let _ = ev_decisions.send(WsMessage::Decision {
                    decision: decision.clone(),
                });
            },
        )
        .await;
        control.finish();
        let stats = result.stats.clone();

        // Persist the finished game, so a live game is watchable again later.
        let mut record = result.into_record(allied_seat, axis_seat);
        record.session = Some(session_id);
        record.turn_time_limit_secs = turn_time_limit_secs;
        if meter.counted() {
            record.usage = Some(meter.usage());
        }
        if let Ok(json) = serde_json::to_string_pretty(&record) {
            let dir = games_dir();
            std::fs::create_dir_all(&dir).ok();
            if let Err(e) = std::fs::write(dir.join(format!("live_{id}.json")), json) {
                eprintln!("[game {id}] could not persist record: {e}");
            }
        }

        let _ = ev_done.send(WsMessage::Done {
            winner: stats.winner,
            turns: stats.turns,
            illegal_allied: stats.illegal_allied,
            illegal_axis: stats.illegal_axis,
            cancelled: record.cancelled,
        });
        if used_memory && !record.cancelled {
            post_league(memory_url.as_deref(), &record).await;
        }
        record.cancelled
    });

    Ok(LaunchedGame {
        id,
        control,
        task,
        body: json!({
            "id": id,
            "scenario_id": scenario_id,
            "scenario": scenario_name,
            "horizon": horizon,
            "session": session,
        }),
    })
}

// ---- tournaments ----

/// What a tournament's runner has been asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Runner {
    Playing,
    /// Start no more games.
    Finishing,
    /// Start no more games, and the live ones are being cancelled.
    Cancelling,
}

fn tournaments_dir() -> PathBuf {
    games_dir().join("tournaments")
}

#[derive(Debug, Deserialize)]
struct CreateTournamentRequest {
    players: Vec<String>,
    both_sides: bool,
    keep_memory: bool,
    scenario: Option<String>,
    turn_time_limit_secs: Option<u64>,
}

/// One tournament for the UI: its games, plus the week each live one has reached.
fn tournament_json(app: &AppState, tournament: &Tournament) -> Value {
    let mut out = json!(tournament);
    let games = app.games.lock();
    for (index, game) in tournament.games.iter().enumerate() {
        let entry = game.game_id.and_then(|id| games.get(&id));
        if let (GameStatus::Live, Some(entry)) = (game.status, entry) {
            out["games"][index]["turns"] = json!(entry.control.status().turn);
        }
    }
    drop(games);
    let runner = app.runners.lock().get(&tournament.id).copied();
    out["running"] = json!(runner.is_some());
    out["stopping"] = json!(runner.is_some_and(|r| r != Runner::Playing));
    out["finished"] = json!(tournament.finished());
    if let Some(scenario) = scenario_summary(&tournament.scenario_id) {
        out["scenario"] = scenario["name"].clone();
        out["horizon"] = scenario["turns"].clone();
    } else if let Some(scenario) = Scenario::by_id(&tournament.scenario_id) {
        out["scenario"] = json!(scenario.name);
        out["horizon"] = json!(scenario.turn_horizon);
    }
    out
}

async fn list_tournaments(State(app): State<AppState>) -> Json<Value> {
    let tournaments = app.tournaments.lock().clone();
    let list: Vec<Value> = tournaments
        .iter()
        .map(|tournament| tournament_json(&app, tournament))
        .collect();
    Json(json!(list))
}

async fn create_tournament(
    State(app): State<AppState>,
    Json(request): Json<CreateTournamentRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let bad = |message: String| game_error(StatusCode::BAD_REQUEST, message);
    let roster = load_players();
    let mut seen = HashSet::new();
    let mut players = Vec::new();
    for id in &request.players {
        if !seen.insert(id.clone()) {
            return Err(bad(format!("player {id} is listed twice")));
        }
        let player = roster
            .iter()
            .find(|player| player.id == *id)
            .ok_or_else(|| bad(format!("unknown player: {id}")))?;
        players.push(Entrant {
            id: player.id.clone(),
            name: player.display_name(),
            model: player.model.clone(),
            memory: player
                .memory
                .as_ref()
                .filter(|_| player.memory_mode().enabled())
                .map(|_| player.memory_mode().name().to_string()),
        });
    }
    if players.len() < 2 {
        return Err(bad("pick at least 2 players".to_string()));
    }
    let scenario = resolve_scenario(request.scenario.as_deref()).map_err(bad)?;
    let scenario_id = scenario.id;
    let created_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let tournament = {
        let mut tournaments = app.tournaments.lock();
        let id = tournaments.last().map_or(1, |last| last.id + 1);
        claim_runner(&app, id)?;
        let tournament = Tournament {
            id,
            name: format!("Round robin {id}"),
            created_ms,
            scenario_id,
            both_sides: request.both_sides,
            keep_memory: request.keep_memory,
            turn_time_limit_secs: request.turn_time_limit_secs.filter(|&secs| secs > 0),
            games: tournament::schedule(players.len(), request.both_sides),
            players,
        };
        if let Err(error) = tournament.save(&tournaments_dir()) {
            app.runners.lock().remove(&id);
            return Err(game_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("could not save the tournament: {error}"),
            ));
        }
        tournaments.push(tournament.clone());
        tournament
    };
    tokio::spawn(run_tournament(app.clone(), tournament.id));
    Ok(Json(tournament_json(&app, &tournament)))
}

/// One tournament runs at a time, so two of them never share a player.
fn claim_runner(app: &AppState, id: u64) -> Result<(), (StatusCode, Json<Value>)> {
    let mut runners = app.runners.lock();
    if !runners.is_empty() {
        return Err(game_error(
            StatusCode::CONFLICT,
            "another tournament is still running",
        ));
    }
    runners.insert(id, Runner::Playing);
    Ok(())
}

/// Start no more games. The ones being played finish and count.
async fn stop_tournament(
    Path(id): Path<u64>,
    State(app): State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    match app.runners.lock().get_mut(&id) {
        Some(runner) => {
            if *runner == Runner::Playing {
                *runner = Runner::Finishing;
            }
            Ok(Json(json!({ "ok": true })))
        }
        None => Err(game_error(StatusCode::CONFLICT, "that tournament is not running")),
    }
}

/// Start no more games and cancel the ones being played. Their pairings are
/// queued again, so resuming plays them from the start.
async fn cancel_tournament(
    Path(id): Path<u64>,
    State(app): State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    // Set before reading the live games: the runner does the reverse, so a game
    // it is launching right now is cancelled by one of us.
    match app.runners.lock().get_mut(&id) {
        Some(runner) => *runner = Runner::Cancelling,
        None => return Err(game_error(StatusCode::CONFLICT, "that tournament is not running")),
    }
    let live: Vec<u64> = app
        .tournaments
        .lock()
        .iter()
        .filter(|t| t.id == id)
        .flat_map(|t| &t.games)
        .filter(|game| game.status == GameStatus::Live)
        .filter_map(|game| game.game_id)
        .collect();
    let games = app.games.lock();
    for entry in live.iter().filter_map(|game| games.get(game)) {
        entry.control.cancel();
    }
    Ok(Json(json!({ "ok": true })))
}

async fn resume_tournament(
    Path(id): Path<u64>,
    State(app): State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    // Told to stop but still finishing its games: just carry on.
    if let Some(runner) = app.runners.lock().get_mut(&id) {
        *runner = Runner::Playing;
        return Ok(Json(json!({ "ok": true })));
    }
    match app.tournaments.lock().iter().find(|t| t.id == id) {
        None => return Err(game_error(StatusCode::NOT_FOUND, "no such tournament")),
        Some(t) if t.finished() => {
            return Err(game_error(StatusCode::CONFLICT, "that tournament is finished"))
        }
        Some(_) => {}
    }
    claim_runner(&app, id)?;
    tokio::spawn(run_tournament(app.clone(), id));
    Ok(Json(json!({ "ok": true })))
}

/// Change one tournament and write it down.
fn update_tournament<T>(
    app: &AppState,
    id: u64,
    change: impl FnOnce(&mut Tournament) -> T,
) -> Option<T> {
    let mut tournaments = app.tournaments.lock();
    let tournament = tournaments.iter_mut().find(|t| t.id == id)?;
    let out = change(tournament);
    if let Err(error) = tournament.save(&tournaments_dir()) {
        eprintln!("[tournament {id}] could not save: {error}");
    }
    Some(out)
}

async fn run_tournament(app: AppState, id: u64) {
    let mut playing = tokio::task::JoinSet::new();
    loop {
        // Fill every free slot, unless the viewer asked to stop.
        while app.runners.lock().get(&id) == Some(&Runner::Playing) {
            let picked = update_tournament(&app, id, |t| {
                let index = t.next_game()?;
                t.games[index].status = GameStatus::Live;
                Some((index, t.clone()))
            })
            .flatten();
            let Some((index, tournament)) = picked else { break };
            match launch_pairing(&app, &tournament, index) {
                Ok(game) => {
                    update_tournament(&app, id, |t| t.games[index].game_id = Some(game.id));
                    if app.runners.lock().get(&id) == Some(&Runner::Cancelling) {
                        game.control.cancel();
                    } else {
                        game.control.play();
                    }
                    playing.spawn(async move { (index, game.id, game.task.await) });
                }
                Err(error) => {
                    update_tournament(&app, id, |t| {
                        t.games[index].status = GameStatus::Failed;
                        t.games[index].error = Some(error);
                    });
                }
            }
        }
        let Some(finished) = playing.join_next().await else {
            // Nothing is being played. Leave only if a resume did not just
            // clear the stop flag: checked and removed under one lock.
            let more = app
                .tournaments
                .lock()
                .iter()
                .any(|t| t.id == id && t.next_game().is_some());
            let mut runners = app.runners.lock();
            if more && runners.get(&id) == Some(&Runner::Playing) {
                continue;
            }
            runners.remove(&id);
            return;
        };
        let Ok((index, game_id, ended)) = finished else { continue };
        if matches!(ended, Ok(true)) {
            update_tournament(&app, id, |t| t.requeue(index));
            continue;
        }
        let file = format!("live_{game_id}.json");
        let facts = ended.is_ok().then(|| replay_facts(&app.replay_cache, &file)).flatten();
        update_tournament(&app, id, |t| {
            let game = &mut t.games[index];
            let Some(facts) = facts else {
                game.status = GameStatus::Failed;
                game.error = Some("the game ended without a record".to_string());
                return;
            };
            game.status = GameStatus::Done;
            game.winner = serde_json::from_value(facts["winner"].clone()).unwrap_or(None);
            game.axis_score = facts["axis_score"].as_i64().unwrap_or(0);
            game.allied_score = facts["allied_score"].as_i64().unwrap_or(0);
            game.turns = facts["turns"].as_u64().unwrap_or(0);
            game.file = Some(file);
        });
    }
}

fn launch_pairing(
    app: &AppState,
    tournament: &Tournament,
    index: usize,
) -> Result<LaunchedGame, String> {
    let roster = load_players();
    let seat = |player: usize| -> Result<PlayerDef, String> {
        let id = &tournament.players[player].id;
        let mut def = roster
            .iter()
            .find(|def| def.id == *id)
            .cloned()
            .ok_or_else(|| format!("player {id} is no longer on the roster"))?;
        def.memory = def.memory.map(|memory| tournament.memory_for(&memory));
        Ok(def)
    };
    let pairing = &tournament.games[index];
    launch_game(
        app,
        &seat(pairing.allied)?,
        &seat(pairing.axis)?,
        None,
        None,
        Some(&tournament.scenario_id),
        tournament.turn_time_limit_secs,
    )
}

async fn create_player(
    State(app): State<AppState>,
    Json(mut player): Json<PlayerDef>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    normalize_player(&mut player).map_err(|e| game_error(StatusCode::BAD_REQUEST, e))?;
    if let Some(provider_id) = &player.provider_id {
        let providers = load_providers()
            .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
        if !providers.iter().any(|profile| &profile.id == provider_id) {
            return Err(game_error(
                StatusCode::BAD_REQUEST,
                format!("unknown provider profile: {provider_id}"),
            ));
        }
    }
    let _guard = app.roster_lock.lock();
    let mut players = load_players_for_write()
        .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if players.iter().any(|existing| existing.id == player.id) {
        return Err(game_error(
            StatusCode::CONFLICT,
            format!("player {} already exists", player.id),
        ));
    }
    // Results are kept by name, so two players can't share one.
    let shown = |p: &PlayerDef| p.name.clone().unwrap_or_else(|| p.id.clone());
    let name = shown(&player);
    if players.iter().any(|existing| shown(existing) == name) {
        return Err(game_error(
            StatusCode::CONFLICT,
            format!("there is already a player called {name}"),
        ));
    }
    let id = player.id.clone();
    players.push(player);
    write_players(&players)
        .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(json!({ "ok": true, "id": id })))
}

async fn delete_player(
    Path(id): Path<String>,
    State(app): State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let _guard = app.roster_lock.lock();
    let mut players = load_players_for_write()
        .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let before = players.len();
    players.retain(|player| player.id != id);
    if players.len() == before {
        return Err(game_error(
            StatusCode::NOT_FOUND,
            format!("player {id} not found"),
        ));
    }
    write_players(&players)
        .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(json!({ "ok": true, "id": id })))
}

async fn list_providers() -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let providers = load_providers()
        .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let out: Vec<Value> = providers.iter().map(provider_json).collect();
    Ok(Json(json!({ "providers": out })))
}

async fn create_provider(
    State(app): State<AppState>,
    Json(mut profile): Json<ProviderProfile>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    normalize_provider(&mut profile, true)
        .map_err(|e| game_error(StatusCode::BAD_REQUEST, e))?;
    let _guard = app.provider_lock.lock();
    let mut providers = load_providers()
        .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if providers.iter().any(|existing| existing.id == profile.id) {
        return Err(game_error(
            StatusCode::CONFLICT,
            format!("provider {} already exists", profile.id),
        ));
    }
    providers.push(profile.clone());
    write_providers(&providers)
        .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(json!({ "provider": provider_json(&profile) })))
}

async fn update_provider(
    Path(id): Path<String>,
    State(app): State<AppState>,
    Json(patch): Json<ProviderProfile>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !patch.id.trim().is_empty() && patch.id.trim() != id {
        return Err(game_error(
            StatusCode::BAD_REQUEST,
            "provider id cannot be changed",
        ));
    }
    if patch.api_key_file.is_some() {
        return Err(game_error(
            StatusCode::BAD_REQUEST,
            "api_key_file is only accepted by editing the providers file on disk",
        ));
    }
    if !patch.headers.is_empty() {
        return Err(game_error(
            StatusCode::BAD_REQUEST,
            "custom headers are only accepted by editing the providers file on disk",
        ));
    }
    let _guard = app.provider_lock.lock();
    let mut providers = load_providers()
        .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let idx = providers
        .iter()
        .position(|existing| existing.id == id)
        .ok_or_else(|| game_error(StatusCode::NOT_FOUND, format!("provider {id} not found")))?;
    let existing = providers[idx].clone();
    let new_key = trimmed(patch.api_key);
    let replaced_key = new_key.is_some();
    let mut updated = ProviderProfile {
        id: id.clone(),
        name: trimmed(patch.name),
        provider: patch.provider,
        base_url: trimmed(patch.base_url),
        api_key: if replaced_key { new_key } else { existing.api_key },
        api_key_file: if replaced_key { None } else { existing.api_key_file },
        headers: existing.headers,
    };
    normalize_provider(&mut updated, false)
        .map_err(|e| game_error(StatusCode::BAD_REQUEST, e))?;
    providers[idx] = updated.clone();
    write_providers(&providers)
        .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(json!({ "provider": provider_json(&updated) })))
}

async fn delete_provider(
    Path(id): Path<String>,
    State(app): State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let _guard = app.provider_lock.lock();
    let players = load_players_for_write()
        .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let users: Vec<String> = players
        .iter()
        .filter(|player| player.provider_id.as_deref() == Some(id.as_str()))
        .map(|player| player.id.clone())
        .collect();
    if !users.is_empty() {
        return Err(game_error(
            StatusCode::CONFLICT,
            format!("provider {id} is used by players: {}", users.join(", ")),
        ));
    }
    let mut providers = load_providers()
        .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let before = providers.len();
    providers.retain(|provider| provider.id != id);
    if providers.len() == before {
        return Err(game_error(
            StatusCode::NOT_FOUND,
            format!("provider {id} not found"),
        ));
    }
    write_providers(&providers)
        .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(json!({ "ok": true, "id": id })))
}

#[derive(Debug, Deserialize)]
struct ModelsRequest {
    #[serde(default)]
    provider_id: Option<String>,
    #[serde(default)]
    provider: Option<Provider>,
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    api_key: Option<String>,
}

fn env_api_key(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn snippet(text: &str) -> String {
    let cut: String = text.chars().take(300).collect();
    if text.chars().count() > 300 {
        format!("{cut}…")
    } else {
        cut
    }
}

fn model_ids(value: &Value) -> Vec<String> {
    let list = value
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| value.get("models").and_then(Value::as_array))
        .or_else(|| value.as_array());
    let mut ids = Vec::new();
    if let Some(list) = list {
        for item in list {
            let id = item
                .as_str()
                .map(str::to_string)
                .or_else(|| item.get("id").and_then(Value::as_str).map(str::to_string))
                .or_else(|| item.get("name").and_then(Value::as_str).map(str::to_string));
            if let Some(id) = id {
                let id = id.trim();
                if !id.is_empty() {
                    ids.push(id.to_string());
                }
            }
        }
    }
    ids.sort();
    ids.dedup();
    ids
}

async fn fetch_openai_models(
    profile: &ProviderProfile,
    api_key: Option<&str>,
) -> Result<Vec<String>, String> {
    let listing =
        fetch_model_listing(profile.base_url.as_deref(), &profile.headers, api_key, 20).await?;
    let models = model_ids(&listing);
    if models.is_empty() {
        return Err("provider returned no models".into());
    }
    Ok(models)
}

async fn fetch_anthropic_models(
    profile: &ProviderProfile,
    api_key: Option<&str>,
) -> Result<Vec<String>, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let mut models = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..20 {
        let mut request = client
            .get("https://api.anthropic.com/v1/models")
            .query(&[("limit", "1000")]);
        if let Some(after) = &after {
            request = request.query(&[("after_id", after)]);
        }
        if let Some(key) = api_key.filter(|key| !key.trim().is_empty()) {
            request = request.header("x-api-key", key);
        }
        request = request.header("anthropic-version", "2023-06-01");
        for (name, value) in &profile.headers {
            request = request.header(name.as_str(), value.as_str());
        }
        let response = request
            .send()
            .await
            .map_err(|e| format!("could not reach anthropic models endpoint: {e}"))?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|e| format!("could not read anthropic models endpoint: {e}"))?;
        if !status.is_success() {
            return Err(format!("provider returned {status}: {}", snippet(&text)));
        }
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| format!("provider returned invalid JSON: {e}"))?;
        models.extend(model_ids(&value));
        if value["has_more"].as_bool().unwrap_or(false) {
            match value["last_id"].as_str() {
                Some(last) if !last.is_empty() => after = Some(last.to_string()),
                _ => break,
            }
        } else {
            break;
        }
    }
    models.sort();
    models.dedup();
    if models.is_empty() {
        return Err("provider returned no models".into());
    }
    Ok(models)
}

async fn provider_models(
    Json(request): Json<ModelsRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let mut profile = if let Some(id) = trimmed(request.provider_id) {
        let providers = load_providers()
            .map_err(|e| game_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
        providers
            .into_iter()
            .find(|provider| provider.id == id)
            .ok_or_else(|| {
                game_error(
                    StatusCode::NOT_FOUND,
                    format!("unknown provider profile: {id}"),
                )
            })?
    } else {
        let provider = request
            .provider
            .ok_or_else(|| game_error(StatusCode::BAD_REQUEST, "provider is required"))?;
        ProviderProfile {
            id: "catalog".into(),
            name: None,
            provider,
            base_url: None,
            api_key: None,
            api_key_file: None,
            headers: Default::default(),
        }
    };
    if let Some(provider) = request.provider {
        profile.provider = provider;
    }
    if let Some(url) = trimmed(request.base_url) {
        if !http_base_url(&url) {
            return Err(game_error(
                StatusCode::BAD_REQUEST,
                "base_url must be an http(s) URL without credentials",
            ));
        }
        profile.base_url = Some(url);
    }
    if let Some(key) = trimmed(request.api_key) {
        profile.api_key = Some(key);
        profile.api_key_file = None;
    }
    let models = match profile.provider {
        Provider::Mock => vec!["mock".to_string()],
        Provider::Anthropic => {
            let key = profile
                .resolved_api_key()
                .map_err(|e| game_error(StatusCode::BAD_REQUEST, e))?
                .or_else(|| env_api_key("ANTHROPIC_API_KEY"));
            fetch_anthropic_models(&profile, key.as_deref())
                .await
                .map_err(|e| game_error(StatusCode::BAD_GATEWAY, e))?
        }
        Provider::OpenAi | Provider::OpenAiCompatible => {
            let key = profile
                .resolved_api_key()
                .map_err(|e| game_error(StatusCode::BAD_REQUEST, e))?
                .or_else(|| env_api_key("OPENAI_API_KEY"));
            fetch_openai_models(&profile, key.as_deref())
                .await
                .map_err(|e| game_error(StatusCode::BAD_GATEWAY, e))?
        }
    };
    Ok(Json(json!({ "models": models })))
}

async fn list_games(State(app): State<AppState>) -> Json<Value> {
    let games = app.games.lock();
    let list: Vec<Value> = games
        .values()
        .map(|g| {
            let status = g.control.status();
            json!({
                "id": g.id,
                "allied": g.allied,
                "axis": g.axis,
                "scenario_id": g.scenario_id,
                "scenario": g.scenario,
                "horizon": g.horizon,
                "turn": status.turn,
                "stage": status.stage,
                "waiting": status.waiting,
                "running": status.running,
                "finished": status.finished,
                "cancelled": status.cancelled,
            })
        })
        .collect();
    Json(json!(list))
}

async fn play_game(Path(id): Path<u64>, State(app): State<AppState>) -> Response {
    let entry = app.games.lock().get(&id).cloned();
    match entry {
        Some(entry) => {
            entry.control.play();
            Json(json!({ "ok": true })).into_response()
        }
        None => game_error(StatusCode::NOT_FOUND, format!("game {id} not found")).into_response(),
    }
}

async fn pause_game(Path(id): Path<u64>, State(app): State<AppState>) -> Response {
    let entry = app.games.lock().get(&id).cloned();
    match entry {
        Some(entry) => {
            entry.control.pause();
            Json(json!({ "ok": true })).into_response()
        }
        None => game_error(StatusCode::NOT_FOUND, format!("game {id} not found")).into_response(),
    }
}

/// End a game now, running or paused. Its record is kept, marked cancelled.
async fn cancel_game(Path(id): Path<u64>, State(app): State<AppState>) -> Response {
    let entry = app.games.lock().get(&id).cloned();
    match entry {
        Some(entry) if entry.control.cancel() => Json(json!({ "ok": true })).into_response(),
        Some(_) => game_error(StatusCode::CONFLICT, format!("game {id} has already finished")).into_response(),
        None => game_error(StatusCode::NOT_FOUND, format!("game {id} not found")).into_response(),
    }
}

async fn step_game(
    Path(id): Path<u64>,
    State(app): State<AppState>,
    Json(request): Json<StepGameRequest>,
) -> Response {
    let entry = app.games.lock().get(&id).cloned();
    match entry {
        Some(entry) => {
            entry.control.step(request.size);
            Json(json!({ "ok": true })).into_response()
        }
        None => game_error(StatusCode::NOT_FOUND, format!("game {id} not found")).into_response(),
    }
}

async fn spectate_ws(
    ws: WebSocketUpgrade,
    State(app): State<AppState>,
    Path(id): Path<u64>,
) -> Response {
    ws.on_upgrade(move |mut socket| async move {
        let entry = app.games.lock().get(&id).cloned();
        match entry {
            Some(entry) => serve_game(socket, entry).await,
            None => {
                let msg = to_text(&WsMessage::Error {
                    message: format!("game {id} not found"),
                });
                let _ = socket.send(msg).await;
            }
        }
    })
}

async fn serve_game(mut socket: WebSocket, entry: Arc<GameEntry>) {
    // Subscribe before sending the snapshot so an update between the snapshot
    // and the loop is queued rather than lost.
    let mut rx = entry.tx.subscribe();
    if socket.send(to_text(&entry.snapshot)).await.is_err() {
        return;
    }
    let latest = entry.latest.lock().clone();
    if let Some(latest) = latest {
        if socket.send(to_text(&latest)).await.is_err() {
            return;
        }
    }
    let (events, decisions, history_events, history_decisions) = {
        let history = entry.history.lock();
        (history.0.clone(), history.1.clone(), history.0.len(), history.1.len())
    };
    if !events.is_empty() || !decisions.is_empty() {
        let history = WsMessage::History { events, decisions };
        if socket.send(to_text(&history)).await.is_err() {
            return;
        }
    }
    let status = entry.control.status();
    let control = WsMessage::Control {
        turn: status.turn,
        stage: status.stage,
        waiting: status.waiting,
        running: status.running,
        finished: status.finished,
        cancelled: status.cancelled,
    };
    if socket.send(to_text(&control)).await.is_err() {
        return;
    }
    let (calls, seen_thoughts) = {
        let transcript = entry.transcript.lock();
        (transcript.calls.clone(), transcript.seq)
    };
    if !calls.is_empty() {
        let transcript = WsMessage::Transcript { calls };
        if socket.send(to_text(&transcript)).await.is_err() {
            return;
        }
    }
    let usage = entry.meter.usage();
    if socket.send(to_text(&WsMessage::Usage(usage))).await.is_err() {
        return;
    }
    while let Ok(mut msg) = rx.recv().await {
        // The paced fan-out may still hold messages whose events/decisions were
        // already in `history`; drop those so a mid-game spectator never applies
        // the same move, loss or refusal twice.
        match &mut msg {
            WsMessage::Events { events, start } => {
                let first = start.unwrap_or(history_events);
                if first < history_events {
                    let skip = history_events - first;
                    if skip >= events.len() {
                        continue;
                    }
                    events.drain(0..skip);
                    *start = Some(history_events);
                }
            }
            WsMessage::Thought { seq, .. } if *seq <= seen_thoughts => continue,
            WsMessage::Decision { decision } => {
                if (decision.seq as usize) < history_decisions {
                    continue;
                }
            }
            _ => {}
        }
        if socket.send(to_text(&msg)).await.is_err() {
            return;
        }
    }
}

// ---- replay ----

/// A replay id is a name in `games/`, never a path. Anything with a separator, a
/// parent hop or a leading dot is refused before the filesystem sees it, so a
/// recording cannot be used to read a file the server never meant to publish.
fn replay_path(file: &str) -> Option<PathBuf> {
    let bad = file.is_empty()
        || file.len() > 200
        || file.starts_with('.')
        || file.contains('/')
        || file.contains('\\')
        || file.contains("..");
    if bad {
        return None;
    }
    Some(games_dir().join(file))
}

/// The record itself, for a client that narrates a replay.
///
/// The WebSocket stream carries engine events and unit state; the refusals, the
/// orders behind them and what was accepted live in `decisions`, which only the
/// file has. One fetch of the record beside the stream is enough to write a
/// scoreboard, a commentary and the plans on the board — no second protocol.
async fn replay_record(Path(file): Path<String>) -> Response {
    let Some(path) = replay_path(&file) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "bad replay id" })),
        )
            .into_response();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "replay not found" })),
        )
            .into_response();
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(record) => Json(record).into_response(),
        Err(_) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid replay" })),
        )
            .into_response(),
    }
}

/// What a list of finished games shows about one record, without its events.
fn record_facts(record: &Value) -> Value {
    let outcome = record["events"]
        .as_array()
        .and_then(|events| events.iter().rev().find(|event| event["type"] == "gameOver"))
        .map(|event| event["outcome"].clone())
        .unwrap_or(Value::Null);
    let seat = |key: &str, side: &str| {
        let memory = record["memory"]
            .as_array()
            .and_then(|all| all.iter().find(|memory| memory["side"] == side))
            .map(|memory| memory["mode"].clone())
            .unwrap_or(Value::Null);
        json!({
            "name": seat_name(&record[key]),
            "model": record[key]["config"]["model"],
            "memory": memory,
            "usage": record["usage"][key],
        })
    };
    let orders = |side: &str| -> usize {
        let count = |value: &Value| value.as_array().map_or(0, Vec::len);
        record["decisions"].as_array().map_or(0, |decisions| {
            decisions
                .iter()
                .filter(|decision| decision["side"] == side)
                .map(|decision| count(&decision["accepted"]) + count(&decision["rejected"]))
                .sum()
        })
    };
    json!({
        "allied": seat("allied", "Allied"),
        "axis": seat("axis", "Axis"),
        "scenario_id": record_scenario_id(record),
        "scenario": record["scenario"].as_str().map(str::to_string).unwrap_or_else(|| {
            Scenario::by_id(&record_scenario_id(record))
                .map(|scenario| scenario.name)
                .unwrap_or_default()
        }),
        "winner": record["winner"],
        "cancelled": record["cancelled"].as_bool().unwrap_or(false),
        "reason": outcome["reason"],
        "allied_score": outcome["allied_score"].as_i64().unwrap_or(0),
        "axis_score": outcome["axis_score"].as_i64().unwrap_or(0),
        "turns": record["turns"],
        "horizon": record["horizon"],
        "illegal_allied": record["illegal_allied"],
        "illegal_axis": record["illegal_axis"],
        "orders_allied": orders("Allied"),
        "orders_axis": orders("Axis"),
    })
}

fn replay_facts(cache: &ReplayCache, file: &str) -> Option<Value> {
    let path = replay_path(file)?;
    let meta = std::fs::metadata(&path).ok()?;
    let modified = meta.modified().ok()?;
    if let Some((time, size, facts)) = cache.lock().get(file) {
        if *time == modified && *size == meta.len() {
            return Some(facts.clone());
        }
    }
    let record: Value = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
    let mut facts = record_facts(&record);
    facts["file"] = json!(file);
    facts["finished_ms"] = json!(modified
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0));
    cache
        .lock()
        .insert(file.to_string(), (modified, meta.len(), facts.clone()));
    Some(facts)
}

/// Finished games, oldest first: the order ratings are worked out in.
async fn list_replays(State(app): State<AppState>) -> Json<Value> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(games_dir()) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".json") {
                out.extend(replay_facts(&app.replay_cache, &name));
            }
        }
    }
    out.sort_by_key(|facts| facts["finished_ms"].as_u64());
    Json(json!(out))
}

/// The board a record was played on, as it stood before week 1.
fn replay_snapshot(record: &Value) -> WsMessage {
    // Reconstruct the scenario the record was played on: replaying a campaign
    // over the 12-turn demo map draws the wrong theatre, the wrong objectives and
    // the wrong names, and a scoreboard built on it would be arithmetic about a
    // game that was never played.
    let scenario = Scenario::by_id(&record_scenario_id(record)).unwrap_or_else(default_scenario);
    WsMessage::Snapshot {
        scenario: scenario.name.clone(),
        turn_time_limit_secs: record["turn_time_limit_secs"].as_u64(),
        // The record's own horizon, when it has one: a scenario's default can be
        // overridden at play time (`--turns 111`), and the replay's week counter
        // is about the game that was played, not the scenario's average.
        horizon: record["horizon"]
            .as_u64()
            .map(|h| h as u32)
            .unwrap_or(scenario.turn_horizon),
        map: scenario.map.clone(),
        objectives: scenario.map.objectives.clone(),
        depots: depots_of(&scenario.map),
        allied: seat_name(&record["allied"]),
        axis: seat_name(&record["axis"]),
        turn: 0,
        stage: 1,
        active: Side::Allied,
        winner: None,
        game_over: false,
        units: scenario.initial_units(),
    }
}

#[derive(Deserialize)]
struct BoardQuery {
    file: Option<String>,
}

/// The opening board: of a saved record with `?file=`, otherwise of the campaign
/// a new game would start. Pages that draw the map without a live stream use it.
async fn board(Query(query): Query<BoardQuery>) -> Response {
    let Some(file) = query.file else {
        let scenario = campaign_scenario();
        let state = GameState::new(scenario, 0);
        return Json(json!(snapshot(&state, "", "", None))).into_response();
    };
    let record = replay_path(&file)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    match record {
        Some(record) => Json(json!(replay_snapshot(&record))).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "replay not found"})),
        )
            .into_response(),
    }
}

async fn replay_ws(
    ws: WebSocketUpgrade,
    Path(file): Path<String>,
) -> Response {
    ws.on_upgrade(move |socket| async move { serve_replay(socket, file).await })
}

async fn serve_replay(mut socket: WebSocket, file: String) {
    let Some(path) = replay_path(&file) else {
        let msg = to_text(&WsMessage::Error {
            message: format!("bad replay id: {file}"),
        });
        let _ = socket.send(msg).await;
        return;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        let msg = to_text(&WsMessage::Error {
            message: format!("replay {file} not found"),
        });
        let _ = socket.send(msg).await;
        return;
    };
    let Ok(record): Result<Value, _> = serde_json::from_str(&text) else {
        let msg = to_text(&WsMessage::Error {
            message: "invalid replay file".to_string(),
        });
        let _ = socket.send(msg).await;
        return;
    };

    let snap = replay_snapshot(&record);
    if socket.send(to_text(&snap)).await.is_err() {
        return;
    }

    if let Some(events) = record["events"].as_array() {
        for ev in events {
            if let Ok(parsed) = serde_json::from_value::<cna_engine::Event>(ev.clone()) {
                let msg = to_text(&WsMessage::Events {
                    events: vec![parsed],
                    start: None,
                });
                if socket.send(msg).await.is_err() {
                    return;
                }
            }
        }
    }

    let winner: Option<Side> = record["winner"]
        .as_str()
        .and_then(|s| serde_json::from_value(Value::String(s.to_string())).ok());
    let done = to_text(&WsMessage::Done {
        winner,
        turns: record["turns"].as_u64().unwrap_or(0) as u32,
        illegal_allied: record["illegal_allied"].as_u64().unwrap_or(0) as u32,
        illegal_axis: record["illegal_axis"].as_u64().unwrap_or(0) as u32,
        cancelled: record["cancelled"].as_bool().unwrap_or(false),
    });
    let _ = socket.send(done).await;
}

// ---- static UI ----

async fn index() -> impl IntoResponse {
    match std::fs::read_to_string("web/dist/index.html") {
        Ok(html) => Html(html).into_response(),
        Err(_) => (
            StatusCode::OK,
            Html(
                "<h1>CNA AI Benchmark</h1><p>Web UI not built. Run <code>cd web && pnpm build</code>.</p>"
                    .to_string(),
            ),
        )
            .into_response(),
    }
}

fn next_game_id_in(dir: &std::path::Path) -> u64 {
    let mut highest = 0u64;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if let Some(n) = name
                .strip_prefix("live_")
                .and_then(|rest| rest.strip_suffix(".json"))
                .and_then(|n| n.parse::<u64>().ok())
            {
                highest = highest.max(n);
            }
        }
    }
    highest.saturating_add(1)
}

#[tokio::main]
async fn main() {
    cna_models::env::load();
    let addr = cna_models::env::required("CNA_ADDR").unwrap_or_else(|error| {
        eprintln!("{error}");
        std::process::exit(2);
    });
    let app_state = AppState {
        games: Arc::new(Mutex::new(HashMap::new())),
        next_id: Arc::new(AtomicU64::new(next_game_id_in(&games_dir()))),
        roster_lock: Arc::new(Mutex::new(())),
        provider_lock: Arc::new(Mutex::new(())),
        replay_cache: Arc::new(Mutex::new(HashMap::new())),
        tournaments: Arc::new(Mutex::new(tournament::load_all(&tournaments_dir()))),
        runners: Arc::new(Mutex::new(HashMap::new())),
    };

    let app = Router::new()
        .route("/", get(index))
        .route("/api/health", get(health))
        .route("/api/players", get(list_players).post(create_player))
        .route("/api/players/:id", delete(delete_player))
        .route("/api/providers", get(list_providers).post(create_provider))
        .route(
            "/api/providers/:id",
            put(update_provider).delete(delete_provider),
        )
        .route("/api/provider/models", post(provider_models))
        .route("/api/games", get(list_games).post(start_game))
        .route("/api/scenarios", get(list_scenarios))
        .route("/api/games/:id/play", post(play_game))
        .route("/api/games/:id/pause", post(pause_game))
        .route("/api/games/:id/step", post(step_game))
        .route("/api/games/:id/cancel", post(cancel_game))
        .route("/api/tournaments", get(list_tournaments).post(create_tournament))
        .route("/api/tournaments/:id/stop", post(stop_tournament))
        .route("/api/tournaments/:id/cancel", post(cancel_tournament))
        .route("/api/tournaments/:id/resume", post(resume_tournament))
        .route("/api/board", get(board))
        .route("/api/replays", get(list_replays))
        .route("/api/replay/:file", get(replay_record))
        .route("/api/analyze/:file", get(analyze))
        .route("/ws/spectate/:id", get(spectate_ws))
        .route("/ws/replay/:file", get(replay_ws))
        .nest_service("/assets", ServeDir::new("web/dist/assets"))
        .fallback_service(ServeFile::new("web/dist/index.html"))
        .with_state(app_state);

    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    println!("CNA server listening on http://{addr}");
    axum::serve(listener, app).await.unwrap();
}

#[cfg(test)]
mod tests {
    use super::{
        next_game_id_in, normalize_player, record_facts, replay_path, resolve_scenario, GameControl,
        PlayerDef, Side, StepSize,
    };
    use cna_models::{Thought, TurnGate};
    use std::sync::Arc;
    use std::time::Duration;

    fn parsed(value: serde_json::Value) -> Result<PlayerDef, String> {
        let mut player: PlayerDef = serde_json::from_value(value).unwrap();
        normalize_player(&mut player)?;
        Ok(player)
    }

    #[test]
    fn a_constructed_player_is_trimmed_and_gets_a_default_model_or_memory_mode() {
        let player = parsed(serde_json::json!({
            "id": "  smoke-a  ",
            "name": "  Smoke A  ",
            "provider": "Mock",
            "model": "  ",
            "temperature": 0.0,
            "memory": "  smoke-memory  ",
            "memory_mode": "GRAPH"
        }))
        .unwrap();
        assert_eq!(player.id, "smoke-a");
        assert_eq!(player.name.as_deref(), Some("Smoke A"));
        assert_eq!(player.model, "mock");
        assert_eq!(player.memory.as_deref(), Some("smoke-memory"));
        assert_eq!(player.memory_mode.as_deref(), Some("graph"));
    }

    #[test]
    fn a_constructed_player_rejects_bad_ids_models_and_memory_modes() {
        for value in [
            serde_json::json!({ "id": "../escape", "provider": "Mock", "model": "mock" }),
            serde_json::json!({ "id": "missing-model", "provider": "OpenAiCompatible", "model": " " }),
            serde_json::json!({
                "id": "bad-memory",
                "provider": "Mock",
                "model": "mock",
                "memory": "ok",
                "memory_mode": "everything"
            }),
            serde_json::json!({
                "id": "key-file",
                "provider": "OpenAiCompatible",
                "model": "m",
                "api_key_file": "/etc/passwd"
            }),
            serde_json::json!({
                "id": "headers",
                "provider": "OpenAiCompatible",
                "model": "m",
                "headers": { "authorization": "Bearer x" }
            }),
            serde_json::json!({
                "id": "bad-url",
                "provider": "OpenAiCompatible",
                "model": "m",
                "base_url": "https://user:pass@gw.example/v1"
            }),
        ] {
            assert!(parsed(value).is_err());
        }
    }

    #[test]
    fn persisted_live_ids_continue_after_the_highest_file() {
        let dir = std::env::temp_dir().join(format!("cna-live-ids-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("live_1.json"), "{}").unwrap();
        std::fs::write(dir.join("live_7.json"), "{}").unwrap();
        std::fs::write(dir.join("other.json"), "{}").unwrap();
        assert_eq!(next_game_id_in(&dir), 8);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn a_week_step_runs_to_the_next_turn_then_parks() {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let control = Arc::new(GameControl::new(tx));
        let gate = control.clone();
        let task = tokio::spawn(async move {
            gate.before_plan(1, 1).await;
            gate.before_plan(1, 2).await;
            gate.before_plan(1, 3).await;
            gate.before_plan(2, 1).await;
        });
        control.step(StepSize::Week);
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let status = control.status();
                if status.waiting && status.turn == 2 && status.stage == 1 {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(!task.is_finished());
        task.abort();
    }

    #[tokio::test]
    async fn a_decision_step_advances_exactly_one_checkpoint() {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let control = Arc::new(GameControl::new(tx));
        let gate = control.clone();
        let task = tokio::spawn(async move {
            gate.before_plan(1, 1).await;
            gate.before_plan(1, 2).await;
        });
        control.step(StepSize::Decision);
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let status = control.status();
                if status.waiting && status.turn == 1 && status.stage == 2 {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(!task.is_finished());
        task.abort();
    }

    #[tokio::test]
    async fn cancelling_wakes_a_parked_game_and_is_too_late_once_it_closed() {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let control = Arc::new(GameControl::new(tx.clone()));
        let gate = control.clone();
        let task = tokio::spawn(async move { gate.cancelled().await });
        tokio::task::yield_now().await;
        assert!(!task.is_finished());
        assert!(control.cancel());
        tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .unwrap()
            .unwrap();
        assert!(control.status().cancelled);
        assert!(control.close());

        let finished = GameControl::new(tx);
        assert!(!finished.close());
        assert!(!finished.cancel());
    }

    #[test]
    fn a_transcript_joins_pieces_and_keeps_calls_apart() {
        let asked = |turn| Thought::Asked { turn, prompt: format!("prompt {turn}") };
        let mut transcript = super::Transcript::default();
        let sent = transcript.add([
            (Side::Axis, asked(1)),
            (Side::Axis, Thought::Thinking("Tob".into())),
            (Side::Axis, Thought::Thinking("ruk".into())),
        ]);
        assert_eq!(sent.len(), 2);
        transcript.add([
            (Side::Axis, Thought::Thinking(" first".into())),
            (Side::Axis, Thought::Reply("[]".into())),
            (Side::Allied, asked(1)),
        ]);
        assert_eq!(transcript.seq, 5);
        assert_eq!(transcript.calls.len(), 2);
        let texts: Vec<_> = transcript.calls[0].parts.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(texts, ["prompt 1", "Tobruk first", "[]"]);
        for turn in 2..40 {
            transcript.add([(Side::Axis, asked(turn))]);
        }
        assert_eq!(transcript.calls.len(), super::TRANSCRIPT_CALLS + 1, "each side keeps its own");
        transcript.add([(Side::Allied, Thought::Reply("hold".into()))]);
        assert_eq!(transcript.calls[0].parts.last().unwrap().text, "hold");
        assert_eq!(transcript.calls.last().unwrap().turn, 39);
    }

    #[test]
    fn scenarios_resolve_by_id_and_default_to_the_full_campaign() {
        assert_eq!(resolve_scenario(None).unwrap().id, "campaign");
        assert_eq!(resolve_scenario(Some("graziani")).unwrap().turn_horizon, 6);
        assert!(resolve_scenario(Some("no-such-scenario")).is_err());
    }

    #[test]
    fn a_replay_row_carries_its_scenario_and_length() {
        let facts = record_facts(&serde_json::json!({
            "scenario_id": "crusader",
            "scenario": "Operation Crusader (§62)",
            "horizon": 8,
            "turns": 8,
        }));
        assert_eq!(facts["scenario_id"], "crusader");
        assert_eq!(facts["scenario"], "Operation Crusader (§62)");
        assert_eq!(facts["horizon"], 8);
    }

    #[test]
    fn a_legacy_replay_row_gets_its_scenario_id_from_the_display_name() {
        let facts = record_facts(&serde_json::json!({
            "scenario": "Italian Campaign (full map)",
            "horizon": 20,
            "turns": 20,
        }));
        assert_eq!(facts["scenario_id"], "compass-full");
        assert_eq!(facts["scenario"], "Italian Campaign (full map)");
    }

    #[test]
    fn a_legacy_record_replays_on_the_scenario_its_display_name_names() {
        let snap = super::replay_snapshot(&serde_json::json!({
            "scenario": "Italian Campaign (full map)",
            "horizon": 20,
            "turns": 20,
        }));
        match snap {
            super::WsMessage::Snapshot {
                scenario, horizon, ..
            } => {
                assert_eq!(scenario, "Italian Campaign (full map)");
                assert_eq!(horizon, 20);
            }
            _ => panic!("expected a snapshot"),
        }
    }

    #[test]
    fn a_replay_id_is_a_file_name_in_games() {
        assert_eq!(
            replay_path("game_7.json").unwrap(),
            std::path::PathBuf::from("games/game_7.json")
        );
        assert_eq!(
            replay_path("live_12.json").unwrap(),
            std::path::PathBuf::from("games/live_12.json")
        );
    }

    #[test]
    fn a_replay_id_cannot_leave_games() {
        for id in [
            "",
            ".",
            "..",
            "../game_7.json",
            "../../etc/passwd",
            "/etc/passwd",
            "games/../Cargo.toml",
            "sub/game.json",
            "sub\\game.json",
            ".hidden.json",
        ] {
            assert!(replay_path(id).is_none(), "{id:?} must be refused");
        }
    }
}
