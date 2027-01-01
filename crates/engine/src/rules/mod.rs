//! Action validation and resolution. The engine is the sole authority: every
//! action is checked against ground truth *and* the submitting side's fog-of-war.

use crate::action::{Action, ActionError, ActionErrorKind, Assault, Commitment, ToeLoss, TruckAssignment};
use crate::events::Event;
use crate::map::{Hex, Terrain};
use crate::rng::Rng;
use crate::side::Side;
use crate::supply::{Resource, Stock};
use crate::state::{ForwardDump, GameState};
use crate::unit::{Organization, Unit, UnitId, UnitType};
use serde::{Deserialize, Serialize};

mod air;
mod assault;
mod combat;
mod movement;
mod stacking;
mod supply_orders;
mod zoc;

pub use assault::{Absorber, Battle, LossRequest};
pub use zoc::MustAttack;

/// Differential CRT result (research-corrected; see docs/cna-rules.md §15).
/// Percentage losses per side, capture/Engaged effects, and retreat distance.
#[derive(Debug)]
struct CombatResult {
    attacker_loss_pct: u8,
    defender_loss_pct: u8,
    defender_retreat_hexes: u8,
    attacker_captured: bool,
    defender_captured: bool,
    engaged: bool,
}

impl GameState {
    pub fn apply(&mut self, side: Side, action: &Action) -> Result<Vec<Event>, ActionError> {
        if self.game_over {
            return Err(ActionError::new(ActionErrorKind::GameOver, "game is over"));
        }
        if side != self.to_act() {
            return Err(ActionError::new(
                ActionErrorKind::NotYourTurn,
                format!("it is {}'s turn", self.to_act()),
            ));
        }

        if let Err(e) = self.validate(side, action) {
            self.log.push(Event::IllegalAction {
                turn: self.turn,
                side,
                action: action.clone(),
                error: e.to_string(),
            });
            return Err(e);
        }

        let start = self.log.len();
        // A holder that acts without declaring has chosen to move first.
        if self.declaring
            && matches!(
                action,
                Action::Move { .. }
                    | Action::Attack { .. }
                    | Action::Assault { .. }
                    | Action::AirRecon { .. }
                    | Action::Bomb { .. }
                    | Action::BuildDump { .. }
                    | Action::StockDump { .. }
                    | Action::EndTurn
                    | Action::ForceEndTurn
            )
        {
            self.declare_initiative(true);
        }
        // Closing a Combat Segment settles the attacks nobody could make (§10.36).
        if matches!(action, Action::EndTurn | Action::ForceEndTurn)
            || matches!(action, Action::Move { unit, .. } if self.ends_combat_segment(*unit))
        {
            self.retreat_unattacking(side);
        }
        match action.clone() {
            Action::Move { unit, path } => self.resolve_move(unit, &path),
            Action::Attack {
                attacker,
                target,
                air_support,
            } => self.resolve_attack(attacker, target, &air_support),
            Action::Assault { assaults } => self.resolve_assaults(assaults),
            Action::AllocateLosses { losses } => self.resolve_allocation(&losses),
            Action::AirRecon { squadron, target } => self.resolve_air_recon(squadron, target),
            Action::Bomb { squadron, target } => self.resolve_bomb(squadron, target),
            Action::SetPlan { unit, goal, note } => {
                self.plans.insert(unit, crate::state::Plan { goal, note, turn: self.turn });
            }
            Action::SupplyOrder { units } => self.resolve_supply_order(side, &units),
            Action::TruckOrder { assignments } => self.resolve_truck_order(side, &assignments),
            Action::BuildDump { unit } => self.resolve_build_dump(side, unit),
            Action::ConvoyOrder { mix } => {
                self.convoy_mix = Some(mix);
                self.log.push(Event::ConvoyOrder {
                    turn: self.turn,
                    mix,
                });
            }
            Action::StockDump {
                from,
                to,
                points,
                resource,
            } => self.resolve_stock_dump(side, from, to, points, resource),
            Action::DeclareInitiative { move_first } => self.declare_initiative(move_first),
            Action::Pass => {}
            Action::EndTurn | Action::ForceEndTurn => self.end_side_turn(),
        }
        Ok(self.log.events[start..].to_vec())
    }

    /// `attack`: a barrage from a gun, otherwise one unit assaulting the
    /// target's hex.
    fn resolve_attack(&mut self, attacker: UnitId, target: UnitId, air_support: &[UnitId]) {
        if self.units[&attacker].kind == UnitType::Artillery {
            return self.resolve_barrage(attacker, target, air_support);
        }
        let hex = self.units[&target].hex.unwrap();
        self.resolve_assaults(vec![Assault {
            hex,
            attackers: vec![Commitment { unit: attacker, toe: None }],
            air_support: air_support.to_vec(),
        }]);
    }

    pub fn validate(&self, side: Side, action: &Action) -> Result<(), ActionError> {
        if self.loss_request().is_some() && !matches!(action, Action::AllocateLosses { .. }) {
            return Err(ActionError::new(
                ActionErrorKind::InvalidTarget,
                "allocate your combat losses first",
            ));
        }
        match action {
            Action::Assault { assaults } => self.validate_assaults(side, assaults),
            Action::AllocateLosses { losses } => self.validate_allocation(side, losses),
            Action::Move { unit, path } => {
                if !self.ends_combat_segment(*unit) {
                    return self.validate_move(side, *unit, path);
                }
                self.validate_segment_close(side)?;
                if self.must_attack(side).is_empty() {
                    return self.validate_move(side, *unit, path);
                }
                // The retreats come first, and may change what the move can do.
                let mut after = self.clone();
                after.retreat_unattacking(side);
                after.validate_move(side, *unit, path)
            }
            Action::Attack {
                attacker,
                target,
                air_support,
            } => self.validate_attack(side, *attacker, *target, air_support),
            Action::AirRecon { squadron, target } => {
                self.validate_air_recon(side, *squadron, *target)
            }
            Action::Bomb { squadron, target } => self.validate_bomb(side, *squadron, *target),
            Action::SetPlan { unit, goal, .. } => self.validate_plan(side, *unit, *goal),
            Action::SupplyOrder { units } => self.validate_supply_order(side, units),
            Action::TruckOrder { assignments } => self.validate_truck_order(side, assignments),
            Action::BuildDump { unit } => self.validate_build_dump(side, *unit),
            Action::ConvoyOrder { mix } => {
                if side != Side::Axis || !mix.is_valid() {
                    return Err(ActionError::new(
                        ActionErrorKind::InvalidAssignment,
                        "only the Axis orders convoys, with ammo, fuel and stores \
                         percentages that add to 100",
                    ));
                }
                Ok(())
            }
            Action::StockDump {
                from,
                to,
                points,
                resource,
            } => self.validate_stock_dump(side, *from, *to, *points, *resource),
            Action::DeclareInitiative { .. } => {
                if !self.declaring {
                    return Err(ActionError::new(
                        ActionErrorKind::InvalidTarget,
                        "only the initiative holder declares, before it acts in a stage",
                    ));
                }
                Ok(())
            }
            Action::EndTurn => self.validate_segment_close(side),
            Action::Pass | Action::ForceEndTurn => Ok(()),
        }
    }

    /// Whether moving `unit` closes a Combat Segment (§8.22).
    fn ends_combat_segment(&self, unit: UnitId) -> bool {
        self.phase == crate::state::Phase::Combat
            && self.units.get(&unit).is_some_and(|u| {
                u.side == self.active && !u.eliminated() && u.kind != UnitType::Air
            })
    }

    // ---- movement ----

    // ---- combat ----


    // ---- air ----

    // ---- shared helpers ----
}

#[cfg(test)]
mod tests;
