//! `cna-engine` — the pure, deterministic rules engine.
//!
//! No I/O, no randomness sources except the serializable `SplitMix64` PRNG seeded
//! from the game seed. The same state + the same actions always produce the same
//! event log. This crate is the single authority on game truth; agents (models)
//! only ever submit [`Action`]s which are validated against ground truth and the
//! submitting side's fog-of-war view.

pub mod supply;
pub mod wells;
pub mod action;
pub mod campaign;
pub mod charts;
pub mod events;
pub mod fog;
pub mod map;
pub mod ob;
pub mod rng;
pub mod rules;
pub mod scenario;
pub mod side;
pub mod state;
pub mod unit;
pub mod victory;

pub use action::{Action, ActionError, ActionErrorKind, Assault, Commitment, ToeLoss, TruckAssignment};
pub use events::{Event, EventLog};
pub use fog::{
    DepotStockView, EnemyCounter, Observation, Sighting, Role, RoleView, SupplyShortageView, SupplyView,
    TruckAssignmentView,
};
pub use map::{Hex, Map, MapHex, Site, Terrain};
pub use scenario::{campaign_scenario, compass_scenario, default_scenario, full_map, Scenario};
pub use rules::{Absorber, LossRequest, MustAttack};
pub use side::{Nationality, Side};
pub use state::{GameState, Phase, SupplyShortage};
pub use unit::{SupplyShortageReason, SupplyStatus, Unit, UnitId, UnitType};
pub use victory::{Grade, Outcome, VictoryReason};
