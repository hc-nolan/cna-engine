//! Provider-agnostic model adapter. One [`Agent`] controls one side of a game.

pub mod adapter;
pub mod anthropic;
pub mod env;
pub mod game;
pub mod memory;
pub mod mock;
pub mod openai;
pub mod record;
pub mod replay;
pub mod usage;
pub mod watch;

pub use adapter::{build_agent, build_watched_agent, parse_plan, Agent, AgentConfig, ModelError, Provider, ACTION_SCHEMA_DOC};
pub use game::{
    run_streaming, run_streaming_team, run_streaming_with_control, run_streaming_with_memory,
    GameStats, RunResult, TurnGate,
};
pub use memory::{
    outcome_text, render_event, run_session_id, session_id, MemoryAgent, MemoryClient, MemoryEvent,
    MemoryPointer, MemorySession, RecallMode, RecallQuery, RecallResponse, RECALL_LIMIT,
};
pub use usage::{GameUsage, Price, SeatUsage, Usage};
pub use watch::{Thought, Watcher};
pub use replay::{replay, Frame, Replay, ReplayError};
pub use record::{
    obs_hash, stable_hash, Decision, GameRecord, Participant, RejectedAction, RECORD_VERSION,
};
