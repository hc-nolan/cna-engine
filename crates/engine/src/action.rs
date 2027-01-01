//! The structured action schema. Agents submit exactly these variants; the engine
//! validates every one against ground truth and fog-of-war, then applies it.

use crate::supply::{ConvoyMix, Resource};
use crate::map::Hex;
use crate::unit::UnitId;
use serde::{Deserialize, Serialize};

/// One standing allocation of truck points. A target is either a formation
/// (`unit`) or a depot route (`route`, named by the depot hex whose route the
/// points supply); exactly one of the two is set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TruckAssignment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<UnitId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<Hex>,
    pub points: u32,
}

/// A unit's share of one Close Assault (§15.16, §15.25).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commitment {
    pub unit: UnitId,
    /// TOE Strength Points committed; absent means all not committed elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toe: Option<u8>,
}

/// One enemy hex and everyone assaulting it (§15.24).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Assault {
    pub hex: Hex,
    pub attackers: Vec<Commitment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub air_support: Vec<UnitId>,
}

/// TOE Strength Points one unit gives up (§15.83).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToeLoss {
    pub unit: UnitId,
    pub toe: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Action {
    /// Move a unit along an explicit ordered path of hexes (first = current hex,
    /// last = destination). Engine re-validates the whole path.
    Move { unit: UnitId, path: Vec<Hex> },
    /// Attack an enemy unit; optional air support (air units already committed).
    Attack {
        attacker: UnitId,
        target: UnitId,
        #[serde(default)]
        air_support: Vec<UnitId>,
    },
    /// Every Close Assault of a Combat Segment, announced together and
    /// resolved in order (§15.22). `attack` is the one-unit form.
    Assault { assaults: Vec<Assault> },
    /// Which units absorb a combat's losses, answering `loss_request`.
    AllocateLosses { losses: Vec<ToeLoss> },
    /// Recon a hex with an air squadron, revealing enemy units there.
    AirRecon { squadron: UnitId, target: Hex },
    /// Bomb an enemy depot (disrupts supply) or pin enemy units in a hex.
    Bomb { squadron: UnitId, target: Hex },
    /// A standing intent: "this unit is going here, for this reason". Changes
    /// nothing in the game except the plan itself, which is echoed in every later
    /// observation until it is replaced. A unit re-decided from scratch every week
    /// is a unit that walks back and forth.
    #[serde(rename = "plan")]
    SetPlan {
        unit: UnitId,
        goal: Hex,
        #[serde(default)]
        note: Option<String>,
    },
    /// Replace the side's standing supply priority. Units are supplied in list
    /// order; units left out go short. Lasts until changed.
    #[serde(rename = "supplyOrder")]
    SupplyOrder {
        units: Vec<UnitId>,
    },
    /// Replace the side's standing truck assignments. Each truck-delivered unit
    /// spends one point from an assignment covering it: its own formation
    /// assignment first, then a route assignment for the depot it draws from.
    /// Assignments last until replaced and cannot exceed the weekly truck pool.
    #[serde(rename = "truckOrder")]
    TruckOrder {
        assignments: Vec<TruckAssignment>,
    },
    /// Build a forward supply dump on the hex of one of the side's ground units.
    #[serde(rename = "buildDump")]
    BuildDump { unit: UnitId },
    /// Axis only: how to split convoy tonnage between the four cargoes, from the next
    /// convoy on (§56 plans convoys a Game-Turn ahead).
    #[serde(rename = "convoyOrder")]
    ConvoyOrder {
        #[serde(flatten)]
        mix: ConvoyMix,
    },
    /// Move supply points from one of the side's depots into one of its forward
    /// supply dumps.
    #[serde(rename = "stockDump")]
    StockDump {
        from: Hex,
        to: Hex,
        points: u32,
        #[serde(default)]
        resource: Resource,
    },
    /// §7.11: the initiative holder says, at the start of an Operations Stage,
    /// whether it moves first or last. Acting without saying so moves first.
    #[serde(rename = "declareInitiative")]
    DeclareInitiative { move_first: bool },
    Pass,
    EndTurn,
    /// Issued by the match runner, never a player, to close a turn left open
    /// with attacks still owed: the units concerned retreat (§10.36).
    #[serde(rename = "forceEndTurn")]
    ForceEndTurn,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ActionErrorKind {
    GameOver,
    NotYourTurn,
    UnknownUnit,
    EliminatedUnit,
    NotYourUnit,
    UnseenUnit,
    UnseenTarget,
    UnknownHex,
    ImpassableHex,
    PathDiscontinuous,
    NotEnoughMovement,
    OutOfFuel,
    OutOfAmmo,
    OutOfWater,
    OutOfSupply,
    NotAdjacent,
    NotInRange,
    NotAirUnit,
    NoMissions,
    InvalidTarget,
    /// No longer raised; kept because game records carry it.
    AlreadyAttacked,
    /// Ended a Movement Segment too far from the enemy to move again (§8.23).
    Halted,
    CannotRetreat,
    EmptyPath,
    Engaged,
    /// No legal move exists: boxed in by units, terrain, or the movement budget.
    Blocked,
    /// A truck assignment named no target, both targets, zero points, a route
    /// that is not an owned depot, or more points than the weekly pool.
    InvalidAssignment,
    /// A forward dump could not be built or stocked: no suitable unit or hex,
    /// an existing depot, a non-dump target, zero points, or insufficient stock.
    InvalidDump,
    /// An enemy zone of control bars the move (§10.2).
    ZoneOfControl,
    /// An enemy hex that must be attacked has not been (§10.31).
    MustAttack,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActionError {
    pub code: ActionErrorKind,
    pub message: String,
}

impl ActionError {
    pub fn new(code: ActionErrorKind, message: impl Into<String>) -> Self {
        ActionError {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ActionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.code, self.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::Hex;

    #[test]
    fn attack_action_uses_camelcase_air_support() {
        // The exact JSON shape the prompt tells models to emit.
        let json = r#"{"type":"attack","attacker":9,"target":4,"airSupport":[]}"#;
        let action: Action = serde_json::from_str(json).expect("deserialize");
        match &action {
            Action::Attack {
                attacker,
                target,
                air_support,
            } => {
                assert_eq!(*attacker, 9);
                assert_eq!(*target, 4);
                assert!(air_support.is_empty());
            }
            _ => panic!("expected Attack, got {action:?}"),
        }
        let out = serde_json::to_value(&action).unwrap();
        assert_eq!(out["type"], "attack");
        assert!(out.get("airSupport").is_some(), "round-trip must use airSupport");
        assert!(out.get("air_support").is_none());
    }

    #[test]
    fn attack_action_defaults_missing_air_support() {
        let json = r#"{"type":"attack","attacker":7,"target":1}"#;
        let action: Action = serde_json::from_str(json).expect("deserialize");
        match &action {
            Action::Attack { air_support, .. } => assert!(air_support.is_empty()),
            _ => panic!("expected Attack, got {action:?}"),
        }
    }

    #[test]
    fn supply_order_roundtrip() {
        let action: Action =
            serde_json::from_str(r#"{"type":"supplyOrder","units":[3,1,2]}"#).expect("deserialize");
        match &action {
            Action::SupplyOrder { units } => assert_eq!(units, &vec![3, 1, 2]),
            _ => panic!("expected SupplyOrder, got {action:?}"),
        }
        let out = serde_json::to_value(&action).unwrap();
        assert_eq!(out["type"], "supplyOrder");
        assert_eq!(out["units"], serde_json::json!([3, 1, 2]));
    }

    #[test]
    fn truck_order_roundtrip() {
        let action: Action = serde_json::from_str(
            r#"{"type":"truckOrder","assignments":[{"unit":3,"points":1},{"route":{"q":2,"r":14},"points":2}]}"#,
        )
        .expect("deserialize");
        match &action {
            Action::TruckOrder { assignments } => {
                assert_eq!(assignments.len(), 2);
                assert_eq!(assignments[0].unit, Some(3));
                assert_eq!(assignments[0].route, None);
                assert_eq!(assignments[0].points, 1);
                assert_eq!(assignments[1].unit, None);
                assert_eq!(assignments[1].route, Some(Hex { q: 2, r: 14 }));
                assert_eq!(assignments[1].points, 2);
            }
            _ => panic!("expected TruckOrder, got {action:?}"),
        }
        let out = serde_json::to_value(&action).unwrap();
        assert_eq!(out["type"], "truckOrder");
        assert_eq!(out["assignments"][0]["unit"], 3);
        assert!(out["assignments"][0].get("route").is_none());
        assert_eq!(out["assignments"][1]["points"], 2);
    }

    #[test]
    fn dump_actions_roundtrip() {
        let build: Action = serde_json::from_str(r#"{"type":"buildDump","unit":4}"#)
            .expect("deserialize buildDump");
        assert!(matches!(build, Action::BuildDump { unit: 4 }));

        let stock: Action = serde_json::from_str(
            r#"{"type":"stockDump","from":{"q":2,"r":14},"to":{"q":8,"r":20},"points":12}"#,
        )
        .expect("deserialize stockDump");
        match stock {
            Action::StockDump {
                from, to, points, ..
            } => {
                assert_eq!(from, Hex { q: 2, r: 14 });
                assert_eq!(to, Hex { q: 8, r: 20 });
                assert_eq!(points, 12);
            }
            other => panic!("expected StockDump, got {other:?}"),
        }
    }

    #[test]
    fn move_action_roundtrip() {
        let json = r#"{"type":"move","unit":3,"path":[{"q":1,"r":2},{"q":1,"r":3}]}"#;
        let action: Action = serde_json::from_str(json).expect("deserialize");
        match &action {
            Action::Move { unit, path } => {
                assert_eq!(*unit, 3);
                assert_eq!(path, &vec![Hex::new(1, 2), Hex::new(1, 3)]);
            }
            _ => panic!("expected Move, got {action:?}"),
        }
    }
}
