//! Zones of control: what exerts one, what it does to movement, and the combat
//! it makes mandatory (§10, §8.6).

use super::*;
use super::assault::{ammo_for, PROBE_CP};
use super::combat::{toe_losses, RetreatCause, ATTACK_CP};
use std::collections::{BTreeMap, HashSet};

/// Hexes a unit that can neither assault nor hold off must retreat (§10.36).
const HOLD_OFF_RETREAT: u8 = 3;

/// An enemy hex the Phasing side still has to attack (§10.31).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MustAttack {
    /// The enemy hex, and the first unit in it.
    pub hex: Hex,
    pub target: UnitId,
    /// Friendly units in its zone, which retreat if nothing can attack it.
    pub units: Vec<UnitId>,
    /// Who can assault it, or barrage it to hold it off. Empty if nobody can.
    pub attackers: Vec<UnitId>,
}

impl GameState {
    /// §10.11, §10.14, §10.15, §10.21, §50.12: whether the units of `side` on
    /// `from` together control the adjacent `hex`. Escarpment and river
    /// hexsides are not on the map yet (CNA-51).
    fn exerts_zoc(&self, side: Side, from: Hex, hex: Hex) -> bool {
        if from.distance(hex) != 1 || !self.map.enterable(hex) {
            return false;
        }
        let (points, defence) = self
            .ground_units_at(from)
            .into_iter()
            .filter(|u| {
                u.side == side
                    && !u.disorganized()
                    && self.has_any_ammo(u)
                    && self.map.entry_cost(hex, u.kind.is_mobile()) != u8::MAX
            })
            .fold((0, 0), |(points, defence), u| {
                (points + u.stacking_points(), defence + u.current_raw_def())
            });
        points > 1 && defence >= 10
    }

    /// Whether an enemy of `side` controls `hex`.
    pub(crate) fn in_enemy_zoc(&self, hex: Hex, side: Side) -> bool {
        hex.neighbors()
            .into_iter()
            .any(|from| self.exerts_zoc(side.other(), from, hex))
    }

    /// The enemy zones that bind `unit`'s movement. §10.26: a friendly combat
    /// unit in a hex negates them there.
    pub(crate) fn movement_zoc(&self, unit: &Unit) -> HashSet<Hex> {
        let mut zones = self.enemy_zoc(unit.side);
        for friend in self.units.values() {
            if friend.side == unit.side && friend.id != unit.id && friend.kind != UnitType::Air {
                if let Some(hex) = friend.hex {
                    zones.remove(&hex);
                }
            }
        }
        zones
    }

    /// §50.12: ammunition carried or in a dump underfoot. A counter that never
    /// uses any is not short of it.
    fn has_any_ammo(&self, unit: &Unit) -> bool {
        unit.ammo_capacity == 0
            || unit.ammo > 0
            || self.ammo_in_hex(unit).is_some_and(|(_, held)| held > 0)
    }

    /// Every hex an enemy of `side` controls, for searches that ask often.
    pub(crate) fn enemy_zoc(&self, side: Side) -> HashSet<Hex> {
        let enemy = side.other();
        let stacks: HashSet<Hex> = self
            .units
            .values()
            .filter(|u| u.side == enemy)
            .filter_map(|u| u.hex)
            .collect();
        stacks
            .into_iter()
            .flat_map(|from| from.neighbors().into_iter().map(move |to| (from, to)))
            .filter(|&(from, to)| self.exerts_zoc(enemy, from, to))
            .map(|(_, to)| to)
            .collect()
    }

    /// §8.65, §8.66: 4 CP to break off when Engaged, 2 when merely in an enemy
    /// zone.
    pub(crate) fn break_off_cost(&self, unit: &Unit) -> u8 {
        if unit.contact {
            4
        } else if unit.hex.is_some_and(|h| self.in_enemy_zoc(h, unit.side)) {
            2
        } else {
            0
        }
    }

    /// Why `unit` may not step from `from` into `to` on account of enemy zones,
    /// `controlled` being its `enemy_zoc`.
    pub(crate) fn zoc_bars(
        &self,
        unit: &Unit,
        controlled: &HashSet<Hex>,
        from: Hex,
        to: Hex,
    ) -> Option<&'static str> {
        if unit.kind == UnitType::Air {
            return None;
        }
        if unit.zoc_stopped {
            return Some(
                "unit stopped on entering an enemy zone of control and may not move \
                 again until after combat",
            );
        }
        let starting = unit.hex == Some(from);
        let from_controlled = controlled.contains(&from);
        if from_controlled && !starting {
            return Some("a unit must stop on entering an enemy zone of control");
        }
        if !controlled.contains(&to) {
            return None;
        }
        // §10.24: except into a hex the enemy has just vacated.
        if from_controlled && !self.vacated.contains(&to) {
            return Some("no direct move from one enemy zone of control into another");
        }
        // §50.12.
        let dump = self.depot_owner(to) == Some(unit.side)
            && self.available(to, Resource::Ammo) > 0;
        let carried = unit.ammo_capacity == 0 || unit.ammo > 0;
        if !carried && !dump {
            return Some("a unit without ammunition may not enter an enemy zone of control");
        }
        None
    }

    /// §10.34: whether an enemy stack has been assaulted, or barraged hard
    /// enough to hold it off.
    fn attacked_enough(assaulted: bool, stack: &[&Unit], extra_barrage: u32) -> bool {
        let needed: u32 = stack.iter().map(|u| u.non_gun_battalions()).sum();
        let barraged: u32 = stack.iter().map(|u| u32::from(u.barraged)).sum();
        assaulted
            || (barraged + extra_barrage + 5) / 10 >= needed.max(1)
    }

    /// §10.31-32, §10.35: the enemy hexes `side` has yet to attack since it last
    /// moved.
    pub fn must_attack(&self, side: Side) -> Vec<MustAttack> {
        let mut friends: Vec<&Unit> = self
            .units
            .values()
            .filter(|u| u.side == side && !u.eliminated() && u.kind != UnitType::Air)
            .collect();
        friends.sort_unstable_by_key(|u| u.id);
        let mut stacks: BTreeMap<(i16, i16), Hex> = BTreeMap::new();
        for u in self.units.values().filter(|u| u.side != side && u.kind != UnitType::Air) {
            if let Some(hex) = u.hex {
                stacks.insert((hex.r, hex.q), hex);
            }
        }
        let mut owed: Vec<MustAttack> = stacks
            .into_values()
            .filter_map(|hex| {
                let stack = self.ground_units_at(hex);
                // Lone artillery need not attack (§10.32).
                let units: Vec<UnitId> = friends
                    .iter()
                    .filter(|u| u.kind != UnitType::Artillery)
                    .filter(|u| u.hex.is_some_and(|h| self.exerts_zoc(side.other(), hex, h)))
                    .map(|u| u.id)
                    .collect();
                let assaulted = self.close_assaulted.contains(&hex);
                if units.is_empty() || Self::attacked_enough(assaulted, &stack, 0) {
                    return None;
                }
                let target = stack[0].id;
                let (guns, mut attackers): (Vec<&&Unit>, Vec<&&Unit>) = friends
                    .iter()
                    .filter(|u| {
                        // A unit short of a full load can still probe.
                        // Probing takes under half the TOE, so at least three.
                        let (ammo, cp) = match u.kind {
                            UnitType::Artillery => (u.ammo_capacity, ATTACK_CP),
                            _ if u.strength >= 3 => (ammo_for(u, 1), PROBE_CP),
                            _ => (ammo_for(u, 1), ATTACK_CP),
                        };
                        let paid = self.cp_already_paid(u, Some(hex));
                        self.validate_combatant(side, u.id, target, &[], ammo, cp, paid).is_ok()
                    })
                    .partition(|u| u.kind == UnitType::Artillery);
                // A gun fires once in a segment, and what it has fired is
                // already in `barraged`.
                let guns: Vec<&&Unit> = guns.into_iter().filter(|u| !u.has_attacked).collect();
                let barrage: u32 = guns.iter().map(|u| u.current_raw_barrage()).sum();
                if Self::attacked_enough(assaulted, &stack, barrage) {
                    attackers.extend(guns.into_iter().filter(|u| u.current_raw_barrage() > 0));
                }
                Some(MustAttack {
                    hex,
                    target,
                    units,
                    attackers: attackers.into_iter().map(|u| u.id).collect(),
                })
            })
            .collect();
        owed.sort_by_key(|m| m.target);
        owed
    }

    /// Refuse to close a Combat Segment while a required attack can still be made.
    pub(super) fn validate_segment_close(&self, side: Side) -> Result<(), ActionError> {
        let owed: Vec<String> = self
            .must_attack(side)
            .iter()
            .filter(|m| !m.attackers.is_empty())
            .map(|m| format!("unit {} (with one of {:?})", m.target, m.attackers))
            .collect();
        if owed.is_empty() {
            return Ok(());
        }
        Err(ActionError::new(
            ActionErrorKind::MustAttack,
            format!(
                "your units are in enemy zones of control: first attack {}",
                owed.join(", ")
            ),
        ))
    }

    /// §10.36: units in the zone of an enemy hex left unattacked retreat three
    /// hexes and earn three Disorganization Points, or surrender if they cannot
    /// without entering an enemy zone. The rules say nothing of a retreat that
    /// terrain, fuel or water cuts short; as after combat, each hex not made
    /// costs 10% (§15.82).
    pub(super) fn retreat_unattacking(&mut self, side: Side) {
        for owed in self.must_attack(side) {
            let enemy = owed.hex;
            for id in owed.units {
                let unit = &self.units[&id];
                // An earlier retreat may already have taken it clear.
                if !unit.hex.is_some_and(|h| self.exerts_zoc(side.other(), enemy, h)) {
                    continue;
                }
                let retreat = self.plan_retreat(id, enemy, HOLD_OFF_RETREAT, RetreatCause::Unattacked);
                let left = self.units[&id].hex.unwrap();
                let strength = self.units[&id].strength;
                let zones = RetreatCause::UnattackedIgnoringZones;
                if self.plan_retreat(id, enemy, HOLD_OFF_RETREAT, zones).short < retreat.short {
                    self.eliminate_unit(id, "surrendered in an enemy zone of control");
                    self.release_after_break_off(left, side);
                    continue;
                }
                self.retreat_unit(id, &retreat);
                let unit = self.units.get_mut(&id).unwrap();
                unit.cohesion = unit.cohesion.saturating_sub(3);
                if !retreat.path.is_empty() {
                    unit.contact = false;
                    self.release_after_break_off(left, side);
                }
                self.apply_step_loss(id, toe_losses(strength, 10 * retreat.short, false));
            }
        }
    }
}
