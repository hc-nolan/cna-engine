//! Air reconnaissance, bombing and air-to-air combat.

use super::*;
use crate::fog::Sighting;

impl GameState {
    pub(super) fn validate_air_recon(&self, side: Side, squadron: UnitId, target: Hex) -> Result<(), ActionError> {
        let su = self
            .units
            .get(&squadron)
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
        if !self.map.in_bounds(target) {
            return Err(ActionError::new(ActionErrorKind::UnknownHex, "hex out of bounds"));
        }
        Ok(())
    }

    pub(super) fn resolve_air_recon(&mut self, squadron: UnitId, target: Hex) {
        {
            let su = self.units.get_mut(&squadron).unwrap();
            su.missions -= 1;
        }
        let mut hexes = vec![target];
        hexes.extend(target.neighbors());

        let side = self.active;
        let mut revealed: Vec<UnitId> = self
            .units
            .values()
            .filter(|u| u.side != side && u.kind != UnitType::Air && !u.eliminated())
            .filter(|u| u.hex.is_some_and(|h| hexes.contains(&h)))
            .map(|u| u.id)
            .collect();
        // Ids, not HashMap order: the event is part of the reproducible log.
        revealed.sort_unstable();
        // §42.24: the reported strength may be out by two either way. The rules
        // let its owner choose the figure; the engine rolls it instead.
        for &id in &revealed {
            let error = self.rng.between(1, 5) as i16 - 3;
            let strength = (i16::from(self.units[&id].strength) + error).clamp(0, 255) as u8;
            let sighting = Sighting { strength, turn: self.turn };
            self.sightings.entry(side).or_default().insert(id, sighting);
        }
        self.log.push(Event::AirRecon {
            turn: self.turn,
            squadron,
            target,
            revealed,
        });
    }

    pub(super) fn validate_bomb(&self, side: Side, squadron: UnitId, target: Hex) -> Result<(), ActionError> {
        let su = self
            .units
            .get(&squadron)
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
        if !self.map.in_bounds(target) {
            return Err(ActionError::new(ActionErrorKind::UnknownHex, "hex out of bounds"));
        }
        Ok(())
    }

    pub(super) fn resolve_bomb(&mut self, squadron: UnitId, target: Hex) {
        let side = self.active;
        {
            let su = self.units.get_mut(&squadron).unwrap();
            su.missions -= 1;
        }

        // Scramble (§40.4): enemy fighters within 15 hexes roll to intercept,
        // stronger squadrons first.
        let mut interceptors: Vec<UnitId> = self
            .units
            .values()
            .filter(|u| {
                !u.eliminated()
                    && u.side != side
                    && u.kind == UnitType::Air
                    && u.hex.map(|h| h.distance(target) <= 15).unwrap_or(false)
            })
            .map(|u| u.id)
            .collect();
        interceptors.sort_by_key(|&id| std::cmp::Reverse(self.units[&id].strength));

        let mut intercepted = false;
        for defender in interceptors {
            let dist = self.units[&defender].hex.unwrap().distance(target);
            let roll = self.rng.between(1, 6) as u8;
            if crate::charts::scramble_max(dist)
                .map(|max| roll <= max)
                .unwrap_or(false)
            {
                intercepted = true;
                self.air_combat(squadron, defender);
                if self.units.get(&squadron).unwrap().eliminated() {
                    return;
                }
                break;
            }
        }

        // AA/flak (§46): flak points in the target hex fire at the squadron,
        // scaled by each counter's surviving TOE.
        let flak_points: u32 = self
            .units
            .values()
            .filter(|u| !u.eliminated() && u.side != side && u.hex == Some(target))
            .map(|u| u.current_aa())
            .sum();
        if flak_points > 0 {
            let (destroyed, aborted) = crate::charts::flak_result(flak_points, &mut self.rng);
            if destroyed > 0 {
                self.apply_step_loss(squadron, destroyed);
                if self.units.get(&squadron).map(|u| u.eliminated()).unwrap_or(true) {
                    self.log.push(Event::Bomb {
                        turn: self.turn,
                        squadron,
                        target,
                        intercepted,
                        supply_hit: 0,
                        capacity_hit: 0,
                    });
                    return;
                }
            }
            if aborted > 0 {
                self.log.push(Event::Bomb {
                    turn: self.turn,
                    squadron,
                    target,
                    intercepted,
                    supply_hit: 0,
                    capacity_hit: 0,
                });
                return;
            }
        }

        let target_is_enemy_depot = self
            .depot_owner(target)
            .map(|ds| ds != side)
            .unwrap_or(false);

        let mut supply_hit = 0;
        let mut capacity_hit = 0;
        if target_is_enemy_depot {
            let points = self.units.get(&squadron).map(|u| u.strength as u32).unwrap_or(1);
            let max_eff = self.depot_max_efficiency(target);
            if max_eff > 0 {
                // A port loses efficiency levels from the air-facility/port
                // capacity damage table (§55.3), never below zero efficiency.
                let levels = crate::charts::port_damage_levels(
                    points,
                    crate::charts::roll_seq(&mut self.rng),
                );
                let damage = self.depot_damage.get(&target).copied().unwrap_or(0);
                let applied = u32::from(levels).min(max_eff.saturating_sub(damage));
                if applied > 0 {
                    *self.depot_damage.entry(target).or_insert(0) += applied;
                    self.depot_bombed_stage.insert(target);
                    capacity_hit = applied;
                }
            } else {
                let loss = crate::charts::bomb_supply_loss(points, crate::charts::roll_seq(&mut self.rng));
                if loss > 0 {
                    let hit = (loss / 10).max(1) as u32;
                    let dmg = self.depot_damage.entry(target).or_insert(0);
                    *dmg += hit;
                    supply_hit = hit;
                }
            }
        }

        self.log.push(Event::Bomb {
            turn: self.turn,
            squadron,
            target,
            intercepted,
            supply_hit,
            capacity_hit,
        });
    }

    pub(super) fn air_combat(&mut self, attacker: UnitId, defender: UnitId) -> (u8, u8) {
        let a = self.units.get(&attacker).unwrap().strength as i32;
        let d = self.units.get(&defender).unwrap().strength as i32;
        let a_kill = crate::charts::tacair_kill(a - d)
            .map(|max| u8::from(crate::charts::roll_seq(&mut self.rng) <= max))
            .unwrap_or(0);
        let d_kill = crate::charts::tacair_kill(d - a)
            .map(|max| u8::from(crate::charts::roll_seq(&mut self.rng) <= max))
            .unwrap_or(0);
        self.apply_step_loss(attacker, d_kill);
        self.apply_step_loss(defender, a_kill);
        self.log.push(Event::AirCombat {
            turn: self.turn,
            attacker,
            defender,
            attacker_losses: Some(d_kill),
            defender_losses: Some(a_kill),
        });
        (d_kill, a_kill)
    }
}
