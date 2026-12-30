//! Ammunition, close assault, losses and retreats.

use super::*;

impl GameState {
    /// The side's dump in the unit's own hex, which it may use at once (§50.15).
    pub(super) fn ammo_in_hex(&self, unit: &Unit) -> Option<(Hex, u32)> {
        let hex = unit.hex?;
        (self.depot_owner(hex) == Some(unit.side))
            .then(|| (hex, self.available(hex, Resource::Ammo)))
    }

    pub(super) fn has_ammo(&self, unit: &Unit) -> bool {
        let short = u32::from(unit.ammo_capacity.saturating_sub(unit.ammo));
        short == 0 || self.ammo_in_hex(unit).is_some_and(|(_, held)| held >= short)
    }

    /// Spend the ammunition to fire once: what the unit carries, topped up from
    /// its hex. False, spending nothing, if that is not enough.
    pub(super) fn fire(&mut self, id: UnitId) -> bool {
        let unit = self.units[&id].clone();
        if !self.has_ammo(&unit) {
            return false;
        }
        let short = u32::from(unit.ammo_capacity.saturating_sub(unit.ammo));
        if short > 0 {
            if let Some((hex, _)) = self.ammo_in_hex(&unit) {
                self.draw(hex, Resource::Ammo, short);
            }
        }
        self.units.get_mut(&id).unwrap().ammo = 0;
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
        if a.has_attacked {
            return Err(ActionError::new(
                ActionErrorKind::AlreadyAttacked,
                "unit already attacked this turn",
            ));
        }
        if a.movement < 5 {
            return Err(ActionError::new(
                ActionErrorKind::NotEnoughMovement,
                "attack requires 5 CP",
            ));
        }
        if !self.has_ammo(a) {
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
        self.fire(attacker);
        // §50.12: a unit with no ammunition may not even defend; fired upon,
        // it surrenders.
        if !self.fire(target) {
            self.eliminate_unit(target, "surrendered without ammunition");
            if let Some(u) = self.units.get_mut(&attacker) {
                u.has_attacked = true;
                u.movement = u.movement.saturating_sub(5);
                u.contact = false;
            }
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

        let result = combat_result(&mut self.rng, a_str, d_str, shift);

        // Apply the CRT percentage to TOE strength: attacker rounds up,
        // defender down (§15.83). A zero close-assault rating still takes TOE
        // losses by percentage instead of being immune.
        let a_losses = toe_losses(a.strength, result.attacker_loss_pct, true);
        let d_losses = toe_losses(t.strength, result.defender_loss_pct, false);

        self.apply_step_loss(attacker, a_losses);
        self.apply_step_loss(target, d_losses);
        if result.defender_retreat_hexes > 0
            && !self.units.get(&target).map(|u| u.eliminated()).unwrap_or(true)
        {
            self.retreat_unit(target, result.defender_retreat_hexes);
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

        // Attacker expends its attack.
        let au = self.units.get_mut(&attacker).unwrap();
        au.has_attacked = true;
        au.movement = au.movement.saturating_sub(5);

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

    pub(super) fn retreat_unit(&mut self, id: UnitId, distance: u8) {
        for _ in 0..distance {
            let cur = match self.units.get(&id).and_then(|u| u.hex) {
                Some(h) => h,
                None => return, // already eliminated
            };
            // §15.82: units in, or retreated into, a major city may ignore the
            // rest of the result. The engine always takes the exemption.
            if self.map.city_level(cur) > 0 {
                return;
            }
            let candidates: Vec<Hex> = cur
                .neighbors()
                .into_iter()
                .filter(|&h| self.map.enterable(h) && !self.occupied_by_any(h))
                .collect();
            if candidates.is_empty() {
                self.eliminate_unit(id, "no retreat path");
                return;
            }
            let idx = self.rng.below(candidates.len() as u64) as usize;
            let to = candidates[idx];
            self.units.get_mut(&id).unwrap().hex = Some(to);
            self.log.push(Event::Retreat {
                turn: self.turn,
                unit: id,
                from: cur,
                to,
            });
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
