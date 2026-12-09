//! Provider-agnostic model adapter. One [`Agent`] controls one side of a game.

pub mod adapter;
pub mod anthropic;
pub mod game;
pub mod mock;
pub mod openai;
pub mod record;
pub mod replay;

pub use adapter::{build_agent, Agent, AgentConfig, ModelError, Provider, ACTION_SCHEMA_DOC};
pub use game::{run_streaming, run_streaming_team, GameStats, RunResult};
pub use replay::{replay, Frame, Replay, ReplayError};
pub use record::{
    obs_hash, stable_hash, Decision, GameRecord, Participant, RejectedAction, RECORD_VERSION,
};
