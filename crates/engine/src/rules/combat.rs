//! Ammunition, close assault, losses and retreats.

use super::*;
use crate::state::Phase;
use std::collections::BTreeMap;

/// CP a Phasing unit expends to attack (§11.22).
const ATTACK_CP: u32 = 5;
/// The Cohesion Level at which an assaulted unit surrenders (§15.88).
const SURRENDERS_AT: i16 = -17;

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
        if !a.may_spend(ATTACK_CP, ATTACK_CP) {
            return Err(ActionError::new(
                ActionErrorKind::NotEnoughMovement,
                "attack costs 5 CP, more than the unit may spend",
            ));
        }
        if !self.has_ammo(a, a.ammo_capacity) {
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
        if !self.is_visible_to(side, target_hex) {
            return Err(ActionError::new(
                ActionErrorKind::UnseenTarget,
                "target is not observed (fog of war)",
            ));
        }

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

    pub(super) fn resolve_attack(&mut self, attacker: UnitId, target: UnitId, air_support: &[UnitId]) {
        // Artillery fires a barrage; everything else makes a close assault.
        let close_assault = self.units[&attacker].kind != UnitType::Artillery;
        // §8.22: the first attack after movement ends the Movement Segment. A
        // unit attacks once, and a hex is assaulted once, in a Combat Segment
        // (§15.23), so a repeat is the next segment's combat (§8.25).
        if self.phase != Phase::Combat
            || self.units[&attacker].has_attacked
            || (close_assault && self.units[&target].assaulted)
        {
            self.open_combat_segment();
        }
        self.fire(attacker, self.units[&attacker].ammo_capacity);
        let barrage = self.units[&attacker].current_raw_barrage();
        let defender = self.units.get_mut(&target).unwrap();
        let held_at = defender.hex.unwrap();
        if close_assault {
            defender.assaulted = true;
            defender.close_assaulted = true;
        } else {
            defender.barraged = defender.barraged.saturating_add(barrage.min(u32::from(u16::MAX)) as u16);
        }
        // §6.22: CP are spent, and any DP earned, before the combat is resolved.
        let au = self.units.get_mut(&attacker).unwrap();
        au.spend_cp(ATTACK_CP);
        au.has_attacked = true;
        // §15.88: assaulted at -17 or worse, a unit surrenders. §50.12: so does
        // one with no ammunition, which may not even defend. A barrage does
        // neither, and its target uses no ammunition (errata).
        let broken = close_assault && self.units[&target].effective_cohesion() <= SURRENDERS_AT;
        let need = self.units[&target].defence_ammo();
        if broken || (close_assault && !self.fire(target, need)) {
            let cause = if broken {
                "surrendered disorganized"
            } else {
                "surrendered without ammunition"
            };
            self.eliminate_unit(target, cause);
            self.vacated.push(held_at);
            self.reorganize(attacker);
            self.units.get_mut(&attacker).unwrap().contact = false;
            return;
        }
        let a = self.units.get(&attacker).unwrap().clone();
        let t = self.units.get(&target).unwrap().clone();

        // Raw close-assault strength is the published raw total scaled by the
        // surviving TOE (§4.46); actual strength is raw/10 rounded (§11.3).
        let a_raw = a.current_raw_off();
        let mut d_raw = t.current_raw_def();
        if t.dry {
            d_raw /= 2; // waterless defenders fight at half strength
        }
        // Actual close assault = round-half-up(raw / 10), or raw when both
        // sides are below 10 raw (§3.5, §11.33).
        let (a_str, d_str) = actual_strength(a_raw, d_raw);

        // §8.37: a fortified hex shifts by its level, as "See Fortifications".
        let defended = t.hex.unwrap();
        let terrain_shift = match self.map.city_level(defended) {
            0 => self
                .map
                .get(defended)
                .map(|m| m.terrain.assault_defense() as i32)
                .unwrap_or(0),
            level => i32::from(level) + 1,
        };

        let mut air_shift = 0i32;
        for &s in air_support {
            let su = self.units.get_mut(&s).unwrap();
            if su.missions > 0 {
                su.missions -= 1;
                air_shift += 1;
            }
        }
        air_shift = air_shift.min(2);
        // §15.51 2:1 raw strength, §15.53 organization, §15.61–62 morale.
        let org_shift = org_shift(a.organization, t.organization);
        let ratio_shift = if a_raw >= 2 * d_raw {
            2
        } else if d_raw >= 2 * a_raw {
            -2
        } else {
            0
        };
        let morale_shift = a.morale as i32 - t.morale as i32;
        let shift = air_shift - terrain_shift + org_shift + ratio_shift + morale_shift;

        // §11.21, §11.27: the defender pays too, less when badly outmatched.
        let outmatched = close_assault && a_str as i32 - d_str as i32 + shift <= -4;
        self.pay_to_defend(target, if outmatched { 1 } else { 3 });

        let result = combat_result(&mut self.rng, a_str, d_str, shift);

        // Apply the CRT percentage to TOE strength: attacker rounds up,
        // defender down (§15.83). A zero close-assault rating still takes TOE
        // losses by percentage instead of being immune.
        let a_losses = toe_losses(a.strength, result.attacker_loss_pct, true);
        // §15.83c: hexes not retreated add to the percentage before rounding.
        // The owner may also choose to stand (§15.82); the engine cannot ask the
        // defender yet, so it always retreats as far as it can.
        let retreat =
            self.plan_retreat(target, a.hex.unwrap(), result.defender_retreat_hexes, RetreatCause::Combat);
        let d_losses = toe_losses(
            t.strength,
            result.defender_loss_pct + 10 * retreat.short,
            false,
        );

        self.apply_step_loss(attacker, a_losses);
        self.apply_step_loss(target, d_losses);
        self.retreat_unit(target, &retreat);
        // §10.24: a hex the enemy has left may be advanced into.
        if self.units.get(&target).and_then(|u| u.hex) != t.hex {
            self.vacated.push(held_at);
        }
        if close_assault {
            // §15.87: losing 30% in one assault earns three DP.
            for (id, lost, committed) in
                [(attacker, a_losses, a.strength), (target, d_losses, t.strength)]
            {
                if u32::from(lost) * 10 >= u32::from(committed) * 3 {
                    self.units.get_mut(&id).unwrap().cohesion -= 3;
                }
            }
            if self.units[&target].hex != t.hex {
                self.reorganize(attacker);
            }
        }

        // Engaged (§15.81): both sides are locked until they break off or the
        // stage ends; a retreat overrides. Capture is surfaced in the result;
        // the prisoner fraction needs the §15.89 table.
        let stood = self.units.get(&target).and_then(|u| u.hex) == t.hex;
        let engaged_now = result.engaged && stood;
        for id in [attacker, target] {
            if let Some(u) = self.units.get_mut(&id) {
                u.contact = engaged_now;
            }
        }

        let mut tags = String::new();
        if result.attacker_captured {
            let pct = crate::charts::prisoner_percent(self.rng.between(1, 6) as u8);
            let prisoners = ((a_losses as u32 * pct as u32 + 99) / 100) as u8;
            tags.push_str(&format!(" attacker-captured {prisoners}"));
        }
        if result.defender_captured {
            let pct = crate::charts::prisoner_percent(self.rng.between(1, 6) as u8);
            let prisoners = ((d_losses as u32 * pct as u32 + 99) / 100) as u8;
            tags.push_str(&format!(" defender-captured {prisoners}"));
        }
        if retreat.short > 0 {
            tags.push_str(&format!(" stood {}", retreat.short));
        }
        if engaged_now {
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
        });
    }

    /// §11.24: a defender pays once per Combat Segment, the most any one attack
    /// on it costs.
    fn pay_to_defend(&mut self, id: UnitId, cost: u8) {
        let unit = self.units.get_mut(&id).unwrap();
        unit.spend_cp(u32::from(cost.saturating_sub(unit.defence_cp)));
        unit.defence_cp = unit.defence_cp.max(cost);
    }

    /// §6.24: driving the defender out of its hex earns three Reorganization
    /// Points, up to +10 (§6.23).
    fn reorganize(&mut self, id: UnitId) {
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

        // One pass per hex marched, keeping the cheapest route to each hex.
        let mut seen: BTreeMap<(i16, i16), u32> = BTreeMap::from([((start.r, start.q), 0)]);
        let mut frontier = vec![(start, 0u32, Vec::new())];
        let mut best: Option<(RetreatRank, Vec<Hex>)> = None;
        while !frontier.is_empty() {
            let mut next: BTreeMap<(i16, i16), (Hex, u32, Vec<Hex>)> = BTreeMap::new();
            for (hex, cp, path) in frontier {
                for to in hex.neighbors() {
                    // §10.26: a friendly unit negates the zone over its hex.
                    let friend = !combat && self.occupied_by(unit.side, to);
                    if to.distance(enemy) < hex.distance(enemy)
                        || !self.map.enterable(to)
                        || (!friend
                            && (self.occupied_by_any(to) || (zones && self.in_enemy_zoc(to, unit.side))))
                    {
                        continue;
                    }
                    let cost = self.map.entry_cost(to, motorized);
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
                if short < wanted && !self.occupied_by_any(*hex) && best.as_ref().is_none_or(|(known, _)| rank < *known) {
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

/// Organizational column shift (§15.53): positive favors the attacker.
/// Uses the published stacking-point comparison (§9.4): division 5, super
/// brigade 3, standard brigade 2, battalion 1, company 0.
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
