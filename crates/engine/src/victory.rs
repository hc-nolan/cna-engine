//! Victory conditions and outcomes.

use crate::side::Side;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum VictoryReason {
    /// One side's units are all eliminated.
    Elimination,
    /// Objective-control majority at the turn horizon.
    ObjectiveControl,
    /// Both sides survived the horizon with equal objectives.
    Draw,
    /// More victory points at the horizon (§63.92, §64.73).
    Points,
    /// The scenario's own printed conditions at the horizon (§60.81, §63.91).
    Conditions,
    /// A win that ends the game before its horizon (§64.71, §64.72).
    Automatic,
}

/// How big a win was, in the rulebook's own words.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Grade {
    Marginal,
    Tactical,
    Substantive,
    Decisive,
    Strategic,
    Smashing,
}

impl Grade {
    /// Position on §60.81's ladder; the other scales are never compared.
    pub fn rank(self) -> i32 {
        match self {
            Grade::Marginal | Grade::Tactical => 1,
            Grade::Substantive | Grade::Decisive => 2,
            Grade::Strategic | Grade::Smashing => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Grade::Marginal => "marginal",
            Grade::Tactical => "tactical",
            Grade::Substantive => "substantive",
            Grade::Decisive => "decisive",
            Grade::Strategic => "strategic",
            Grade::Smashing => "smashing",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Outcome {
    pub winner: Option<Side>,
    pub reason: VictoryReason,
    pub allied_score: i32,
    pub axis_score: i32,
    /// Set only by the endings that print a scale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade: Option<Grade>,
}
