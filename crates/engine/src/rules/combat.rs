//! Ammunition, close assault, losses and retreats.

use super::*;
use crate::state::Phase;
use std::collections::BTreeMap;

/// CP a Phasing unit expends to attack (§11.22).
pub(super) const ATTACK_CP: u8 = 5;

/// How good an end hex is, best first: hexes short, hexes marched, distance to
/// the refuge, CP, then the hex itself to settle ties.
type RetreatRank = (i32, usize, i32, u32, i16, i16);

/// Why a unit is retreating, which decides what bars its way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RetreatCause {
    /// A Combat Results Table retreat (§15.82).
    Combat,
    /// An enemy left unattacked (§10.36): it may pass through friendly units
    /// and gets no major-city exemption.
    Unattacked,
    /// The same with enemy zones ignored, to learn whether they are what stops it.
    UnattackedIgnoringZones,
}

/// A retreat the Combat Results Table forces on a defender (§15.82).
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Retreat {
    /// The hexes entered, in order.
    pub(super) path: Vec<Hex>,
    pub(super) cp: u32,
    /// Mandated hexes not retreated, at 10% extra loss each.
    pub(super) short: u8,
}

impl GameState {
    /// The side's dump in the unit's own hex, which it may use at once (§50.15).
    pub(super) fn ammo_in_hex(&self, unit: &Unit) -> Option<(Hex, u32)> {
        let hex = unit.hex?;
        (self.depot_owner(hex) == Some(unit.side))
            .then(|| (hex, self.available(hex, Resource::Ammo)))
    }

    /// Whether what the unit carries and what is in its hex cover `need`.
    pub(super) fn has_ammo(&self, unit: &Unit, need: u16) -> bool {
        let short = u32::from(need.saturating_sub(unit.ammo));
        short == 0 || self.ammo_in_hex(unit).is_some_and(|(_, held)| held >= short)
    }

    /// Spend `need` Ammunition Points: what the unit carries, topped up from
    /// its hex. False, spending nothing, if that is not enough.
    pub(super) fn fire(&mut self, id: UnitId, need: u16) -> bool {
        let unit = self.units[&id].clone();
        if !self.has_ammo(&unit, need) {
            return false;
        }
        let short = u32::from(need.saturating_sub(unit.ammo));
        if short > 0 {
            if let Some((hex, _)) = self.ammo_in_hex(&unit) {
                self.draw(hex, Resource::Ammo, short);
            }
        }
        self.units.get_mut(&id).unwrap().ammo = unit.ammo.saturating_sub(need);
        true
    }

    pub(super) fn validate_attack(
        &self,
        side: Side,
        attacker: UnitId,
        target: UnitId,
        air_support: &[UnitId],
    ) -> Result<(), ActionError> {
        let (ammo, paid) = match self.units.get(&attacker) {
            Some(a) => {
                let assaulted = (a.kind != UnitType::Artillery)
                    .then(|| self.units.get(&target).and_then(|t| t.hex))
                    .flatten();
                (a.ammo_capacity, self.cp_already_paid(a, assaulted))
            }
            None => (0, 0),
        };
        self.validate_combatant(side, attacker, target, air_support, ammo, ATTACK_CP, paid)
    }

    /// What `unit` has paid toward an attack, which is nothing if the attack
    /// opens a new Combat Segment (§8.22): after movement, on a second attack,
    /// or on a hex already `assaulted`.
    pub(super) fn cp_already_paid(&self, unit: &Unit, assaulted: Option<Hex>) -> u8 {
        let new_segment = self.phase != Phase::Combat
            || unit.has_attacked
            || assaulted.is_some_and(|hex| self.assaulted.contains(&hex));
        if new_segment {
            0
        } else {
            unit.attack_cp
        }
    }

    /// Whether `attacker` can attack `target`, spending `ammo` Ammunition
    /// Points and `cp` CP.
    pub(super) fn validate_combatant(
        &self,
        side: Side,
        attacker: UnitId,
        target: UnitId,
        air_support: &[UnitId],
        ammo: u16,
        cp: u8,
        paid: u8,
    ) -> Result<(), ActionError> {
        let a = self
            .units
            .get(&attacker)
            .ok_or_else(|| ActionError::new(ActionErrorKind::UnknownUnit, "unknown attacker"))?;
        if a.eliminated() {
            return Err(ActionError::new(
                ActionErrorKind::EliminatedUnit,
                "attacker is eliminated",
            ));
        }
        if a.side != side {
            return Err(ActionError::new(ActionErrorKind::NotYourUnit, "not your unit"));
        }
        let owed = u32::from(cp.saturating_sub(paid));
        if !a.may_spend(owed, owed) {
            return Err(ActionError::new(
                ActionErrorKind::NotEnoughMovement,
                "the attack costs more CP than the unit may spend",
            ));
        }
        if !self.has_ammo(a, ammo) {
            return Err(ActionError::new(
                ActionErrorKind::OutOfAmmo,
                "unit has no ammunition",
            ));
        }
        // §52.51-52: no offensive close assault without water.
        if a.dry && a.kind != UnitType::Artillery {
            return Err(ActionError::new(
                ActionErrorKind::OutOfWater,
                "unit has no water",
            ));
        }

        let t = self
            .units
            .get(&target)
            .ok_or_else(|| ActionError::new(ActionErrorKind::UnknownUnit, "unknown target"))?;
        if t.eliminated() {
            return Err(ActionError::new(
                ActionErrorKind::EliminatedUnit,
                "target is eliminated",
            ));
        }
        if t.side == side {
            return Err(ActionError::new(
                ActionErrorKind::InvalidTarget,
                "cannot attack your own unit",
            ));
        }

        let target_hex = t.hex.unwrap();
        let range = a.hex.unwrap().distance(target_hex);
        match a.kind {
            UnitType::Artillery => {
                if !(1..=2).contains(&range) {
                    return Err(ActionError::new(
                        ActionErrorKind::NotInRange,
                        "artillery range is 1-2 hexes",
                    ));
                }
            }
            UnitType::Air => {
                return Err(ActionError::new(
                    ActionErrorKind::InvalidTarget,
                    "air units sortie via AirRecon or air support",
                ));
            }
            _ => {
                if range != 1 {
                    return Err(ActionError::new(
                        ActionErrorKind::NotAdjacent,
                        "attacker must be adjacent",
                    ));
                }
            }
        }

        for &s in air_support {
            let su = self
                .units
                .get(&s)
                .ok_or_else(|| ActionError::new(ActionErrorKind::UnknownUnit, "unknown air unit"))?;
            if su.side != side {
                return Err(ActionError::new(ActionErrorKind::NotYourUnit, "not your air unit"));
            }
            if su.kind != UnitType::Air {
                return Err(ActionError::new(ActionErrorKind::NotAirUnit, "not an air unit"));
            }
            if su.eliminated() {
                return Err(ActionError::new(
                    ActionErrorKind::EliminatedUnit,
                    "air unit is eliminated",
                ));
            }
            if su.missions == 0 {
                return Err(ActionError::new(
                    ActionErrorKind::NoMissions,
                    "air unit has no sorties left",
                ));
            }
        }
        Ok(())
    }

    /// A barrage on one unit. Artillery fire is against units, not hexes
    /// (errata [12.44]); the combat itself is still resolved on the assault
    /// table (CNA-61).
    pub(super) fn resolve_barrage(&mut self, attacker: UnitId, target: UnitId, air_support: &[UnitId]) {
        // §8.22: the first attack after movement ends the Movement Segment, and
        // a unit attacks once in a Combat Segment.
        if self.phase != Phase::Combat || self.units[&attacker].has_attacked {
            self.open_combat_segment();
        }
        self.fire(attacker, self.units[&attacker].ammo_capacity);
        let barrage = self.units[&attacker].current_raw_barrage();
        let defender = self.units.get_mut(&target).unwrap();
        let held_at = defender.hex.unwrap();
        defender.barraged = defender.barraged.saturating_add(barrage.min(u32::from(u16::MAX)) as u16);
        // §6.22, §11.25: CP are spent before the combat is resolved.
        self.hex_pays_to_attack(self.units[&attacker].hex.unwrap(), self.units[&attacker].side, ATTACK_CP);
        self.units.get_mut(&attacker).unwrap().has_attacked = true;
        let a = self.units[&attacker].clone();
        let t = self.units[&target].clone();
        let mut d_raw = t.current_raw_def();
        if t.dry {
            d_raw /= 2; // waterless defenders fight at half strength
        }
        let (a_str, d_str) = actual_strength(a.current_raw_off(), d_raw);
        let air_shift = self.fly_support(air_support);
        let ratio_shift = ratio_shift(a.current_raw_off(), d_raw);
        let shift = air_shift - self.terrain_shift(held_at) + org_shift(a.organization, t.organization)
            + ratio_shift
            + a.morale as i32
            - t.morale as i32;

        self.pay_to_defend(target, 3);
        let result = combat_result(&mut self.rng, a_str, d_str, shift);
        let a_losses = toe_losses(a.strength, result.attacker_loss_pct, true);
        let retreat =
            self.plan_retreat(target, a.hex.unwrap(), result.defender_retreat_hexes, RetreatCause::Combat);
        let d_losses = toe_losses(t.strength, result.defender_loss_pct + 10 * retreat.short, false);

        self.apply_step_loss(attacker, a_losses);
        self.apply_step_loss(target, d_losses);
        self.retreat_unit(target, &retreat);
        // §10.24: a hex the enemy has left may be advanced into.
        if self.ground_units_at(held_at).iter().all(|u| u.side == a.side) {
            self.vacated.push(held_at);
        }
        let stood = self.units.get(&target).and_then(|u| u.hex) == t.hex;
        let engaged = result.engaged && stood;
        for id in [attacker, target] {
            if let Some(u) = self.units.get_mut(&id) {
                u.contact = engaged;
            }
        }
        let mut tags = String::new();
        if retreat.short > 0 {
            tags.push_str(&format!(" stood {}", retreat.short));
        }
        if engaged {
            tags.push_str(" engaged");
        }
        self.log.push(Event::Attack {
            turn: self.turn,
            attacker,
            defender: target,
            odds_numerator: a_str,
            odds_denominator: d_str,
            result: format!("diff {shift:+}{tags}"),
            attacker_losses: Some(a_losses),
            defender_losses: Some(d_losses),
            attackers: vec![attacker],
            defenders: vec![target],
            losses: [(attacker, a_losses), (target, d_losses)]
                .into_iter()
                .filter(|&(_, toe)| toe > 0)
                .map(|(unit, toe)| ToeLoss { unit, toe })
                .collect(),
        });
    }

    /// The close-assault column shift for a hex: its terrain, plus the §8.37
    /// fortification shift of one more than the level (§15.35 adds them).
    pub(super) fn terrain_shift(&self, hex: Hex) -> i32 {
        let terrain = self.map.get(hex).map_or(0, |m| i32::from(m.terrain.assault_defense()));
        match self.map.fort_level(hex) {
            0 => terrain,
            level => terrain + i32::from(level) + 1,
        }
    }

    /// Fly the supporting sorties and return their column shift, at most two.
    pub(super) fn fly_support(&mut self, air_support: &[UnitId]) -> i32 {
        let mut shift = 0;
        for &s in air_support {
            let su = self.units.get_mut(&s).unwrap();
            if su.missions > 0 {
                su.missions -= 1;
                shift += 1;
            }
        }
        shift.min(2)
    }

    /// §11.22, §11.25: every unit in an attacking hex pays, once per Combat
    /// Segment, the most any of its attacks costs.
    pub(super) fn hex_pays_to_attack(&mut self, hex: Hex, side: Side, cost: u8) {
        for unit in self.units.values_mut() {
            if unit.side == side && unit.hex == Some(hex) && unit.kind != UnitType::Air {
                unit.spend_cp(u32::from(cost.saturating_sub(unit.attack_cp)));
                unit.attack_cp = unit.attack_cp.max(cost);
            }
        }
    }

    /// §11.24: a defender pays once per Combat Segment, the most any one attack
    /// on it costs.
    pub(super) fn pay_to_defend(&mut self, id: UnitId, cost: u8) {
        let unit = self.units.get_mut(&id).unwrap();
        unit.spend_cp(u32::from(cost.saturating_sub(unit.defence_cp)));
        unit.defence_cp = unit.defence_cp.max(cost);
    }

    /// §6.24: driving the defender out of its hex earns three Reorganization
    /// Points, up to +10 (§6.23).
    pub(super) fn reorganize(&mut self, id: UnitId) {
        let unit = self.units.get_mut(&id).unwrap();
        if !unit.eliminated() {
            unit.cohesion = (unit.cohesion + 3).min(10);
        }
    }

    pub(super) fn apply_step_loss(&mut self, id: UnitId, n: u8) {
        let strength = {
            let u = self.units.get_mut(&id).unwrap();
            u.strength = u.strength.saturating_sub(n);
            u.sync_fuel();
            u.strength
        };
        if strength == 0 {
            self.eliminate_unit(id, "combat");
        }
    }

    /// Where a unit goes on a `distance`-hex retreat from `enemy` (§15.82), and
    /// how many of those hexes it cannot make. It never steps closer to `enemy`.
    /// It gets as far as it can, up to `distance`, in the fewest hexes, then
    /// heads for its nearest supply dump or city, then takes the cheapest route.
    pub(super) fn plan_retreat(&self, id: UnitId, enemy: Hex, distance: u8, cause: RetreatCause) -> Retreat {
        self.plan_retreat_from(id, enemy, &[], distance, cause)
    }

    /// `plan_retreat` under a combined assault: no step may close on any of
    /// the `others` attacking either.
    pub(super) fn plan_retreat_from(
        &self,
        id: UnitId,
        enemy: Hex,
        others: &[Hex],
        distance: u8,
        cause: RetreatCause,
    ) -> Retreat {
        let unit = &self.units[&id];
        let combat = cause == RetreatCause::Combat;
        let zones = cause != RetreatCause::UnattackedIgnoringZones;
        let stand = Retreat { path: Vec::new(), cp: 0, short: distance };
        let Some(start) = unit.hex else {
            return stand;
        };
        // The engine always takes the major-city exemption.
        if distance == 0 || (combat && self.map.city_level(start) > 0) {
            return Retreat { short: 0, ..stand };
        }
        let motorized = unit.kind.is_mobile();
        // §52.51: a vehicle without water may not move.
        if motorized && unit.dry {
            return stand;
        }
        let wanted = i32::from(distance);
        let origin = start.distance(enemy);
        let shortfall = |hex: Hex| {
            if combat && self.map.city_level(hex) > 0 {
                0
            } else {
                (wanted - (hex.distance(enemy) - origin)).max(0)
            }
        };
        let refuge = self
            .depots_of(unit.side)
            .into_iter()
            .chain(self.map.cities.iter().map(|&(hex, _)| hex))
            .filter(|&hex| self.depot_owner(hex) != Some(unit.side.other()))
            .min_by_key(|&hex| (start.distance(hex), hex.r, hex.q));

        let zoc = self.movement_zoc(unit);

        // One pass per hex marched, keeping the cheapest route to each hex.
        let mut seen: BTreeMap<(i16, i16), u32> = BTreeMap::from([((start.r, start.q), 0)]);
        let mut frontier = vec![(start, 0u32, Vec::new())];
        let mut best: Option<(RetreatRank, Vec<Hex>)> = None;
        while !frontier.is_empty() {
            let mut next: BTreeMap<(i16, i16), (Hex, u32, Vec<Hex>)> = BTreeMap::new();
            for (hex, cp, path) in frontier {
                for to in hex.neighbors() {
                    // §9.35: not through a hex in violation of stacking.
                    // §10.26: a friendly unit negates the zone over its hex.
                    if to.distance(enemy) < hex.distance(enemy)
                        || others.iter().any(|&o| to.distance(o) < hex.distance(o))
                        || !self.map.enterable(to)
                        || self.enemy_occupies(to, unit.side)
                        || !self.fits(unit, to)
                        || (zones && zoc.contains(&to))
                    {
                        continue;
                    }
                    let cost = self.step_cost(unit, to);
                    let total = cp + u32::from(cost);
                    let key = (to.r, to.q);
                    // §49.13: a retreat burns fuel like any other movement.
                    if cost == u8::MAX
                        || (motorized && unit.fuel_for(total) > unit.fuel)
                        || seen.get(&key).is_some_and(|&known| known <= total)
                    {
                        continue;
                    }
                    seen.insert(key, total);
                    let mut route = path.clone();
                    route.push(to);
                    next.insert(key, (to, total, route));
                }
            }
            for (hex, cp, path) in next.values() {
                let short = shortfall(*hex);
                let toward = refuge.map_or(0, |r| hex.distance(r));
                let rank = (short, path.len(), toward, *cp, hex.r, hex.q);
                if short < wanted && best.as_ref().is_none_or(|(known, _)| rank < *known) {
                    best = Some((rank, path.clone()));
                }
            }
            if best.as_ref().is_some_and(|(rank, _)| rank.0 == 0) {
                break;
            }
            frontier = next.into_values().filter(|(hex, ..)| shortfall(*hex) > 0).collect();
        }
        match best {
            Some(((short, _, _, cp, ..), path)) => Retreat { path, cp, short: short as u8 },
            None => stand,
        }
    }

    /// March a planned retreat, paying its CP and fuel (§8.12, §15.82). It is
    /// involuntary, so no limit applies, and CP over the allowance earn
    /// Disorganization Points (§6.21).
    pub(super) fn retreat_unit(&mut self, id: UnitId, retreat: &Retreat) {
        let unit = self.units.get_mut(&id).unwrap();
        let Some(mut from) = unit.hex else {
            return;
        };
        if unit.kind.is_mobile() {
            unit.fuel = unit.fuel.saturating_sub(unit.fuel_for(retreat.cp));
        }
        unit.spend_cp(retreat.cp);
        unit.hex = Some(retreat.path.last().copied().unwrap_or(from));
        for &to in &retreat.path {
            self.log.push(Event::Retreat { turn: self.turn, unit: id, from, to });
            from = to;
        }
    }
}

pub(super) fn combat_result(rng: &mut Rng, attacker: u32, defender: u32, shift: i32) -> CombatResult {
    let differential = attacker as i32 - defender as i32;
    let o = crate::charts::resolve_crt(rng, differential, shift);
    CombatResult {
        attacker_loss_pct: o.attacker_loss_pct,
        defender_loss_pct: o.defender_loss_pct,
        defender_retreat_hexes: o.defender_retreat,
        attacker_captured: o.attacker_captured,
        defender_captured: o.defender_captured,
        engaged: o.engaged,
    }
}

/// §15.51: twice the raw strength is worth two columns.
pub(super) fn ratio_shift(attacker_raw: u32, defender_raw: u32) -> i32 {
    if attacker_raw >= 2 * defender_raw {
        2
    } else if defender_raw >= 2 * attacker_raw {
        -2
    } else {
        0
    }
}

pub(super) fn actual_strength(attacker_raw: u32, defender_raw: u32) -> (u32, u32) {
    if attacker_raw < 10 && defender_raw < 10 {
        (attacker_raw, defender_raw)
    } else {
        ((attacker_raw + 5) / 10, (defender_raw + 5) / 10)
    }
}

pub(super) fn toe_losses(strength: u8, pct: u8, round_up: bool) -> u8 {
    let product = u32::from(strength) * u32::from(pct);
    let loss = if round_up {
        (product + 99) / 100
    } else {
        product / 100
    };
    loss.min(u32::from(strength)) as u8
}

/// Organizational column shift (§15.53): positive favors the attacker.
/// Uses the published stacking-point comparison (§9.4): division 5, super
/// brigade 3, standard brigade 2, battalion 1, company 0.
pub(super) fn org_shift(attacker: Organization, defender: Organization) -> i32 {
    let ar = attacker.rank() as i32;
    let dr = defender.rank() as i32;
    if ar == dr {
        return 0;
    }
    let (larger, smaller) = if ar > dr { (ar, dr) } else { (dr, ar) };
    let mag = match (larger, smaller) {
        (5, 3) => 1,
        (5, 2) => 2,
        (5, 1) => 4,
        (5, 0) => 8,
        (3, 2) => 0,
        (2..=3, 1) => 2,
        (2..=3, 0) => 4,
        (1, 0) => 2,
        _ => 0,
    };
    if ar > dr {
        mag
    } else {
        -mag
    }
}
