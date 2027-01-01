//! Movement, standing plans and breaking off.

use super::*;

impl GameState {
    /// A plan is a statement, not a move: it costs nothing and cannot fail the game,
    /// but it must be about a unit you own and a hex on the map, or the observation
    /// will echo a plan that can never be satisfied.
    pub(super) fn validate_plan(&self, side: Side, unit_id: UnitId, goal: Hex) -> Result<(), ActionError> {
        let unit = self
            .units
            .get(&unit_id)
            .ok_or_else(|| ActionError::new(ActionErrorKind::UnknownUnit, "unknown unit"))?;
        if unit.eliminated() {
            return Err(ActionError::new(ActionErrorKind::EliminatedUnit, "unit is eliminated"));
        }
        if unit.side != side {
            return Err(ActionError::new(ActionErrorKind::NotYourUnit, "not your unit"));
        }
        if self.map.get(goal).is_none() {
            return Err(ActionError::new(ActionErrorKind::UnknownHex, "goal is off the map"));
        }
        Ok(())
    }

    pub(super) fn validate_move(
        &self,
        side: Side,
        unit_id: UnitId,
        path: &[Hex],
    ) -> Result<(), ActionError> {
        if path.is_empty() {
            return Err(ActionError::new(
                ActionErrorKind::EmptyPath,
                "path is empty",
            ));
        }
        let unit = self
            .units
            .get(&unit_id)
            .ok_or_else(|| ActionError::new(ActionErrorKind::UnknownUnit, "unknown unit"))?;
        if unit.eliminated() {
            return Err(ActionError::new(
                ActionErrorKind::EliminatedUnit,
                "unit is eliminated",
            ));
        }
        if unit.side != side {
            return Err(ActionError::new(
                ActionErrorKind::NotYourUnit,
                "not your unit",
            ));
        }
        let start = unit
            .hex
            .ok_or_else(|| ActionError::new(ActionErrorKind::EliminatedUnit, "unit is eliminated"))?;
        // Why this unit cannot move comes before what is wrong with its path. A model
        // that is told "your path is broken" tries a different path and is refused
        // again.
        let break_off = u32::from(self.break_off_cost(unit));
        if unit.halted {
            return Err(ActionError::new(
                ActionErrorKind::Halted,
                "unit was more than two hexes from the enemy when combat began, \
                 and may not move again until the next stage",
            ));
        }
        if unit.disorganized() {
            return Err(ActionError::new(
                ActionErrorKind::NotEnoughMovement,
                format!(
                    "unit is disorganized (cohesion {}) and may not move",
                    unit.effective_cohesion()
                ),
            ));
        }
        if unit.voluntary_cp().is_some_and(|most| most == 0 || most < break_off) {
            return Err(ActionError::new(
                ActionErrorKind::NotEnoughMovement,
                "unit has no movement points this stage",
            ));
        }
        if unit.kind.is_mobile() && unit.dry {
            return Err(ActionError::new(
                ActionErrorKind::OutOfWater,
                "a vehicle with no water cannot move",
            ));
        }
        if unit.zoc_stopped {
            return Err(ActionError::new(
                ActionErrorKind::ZoneOfControl,
                "unit stopped on entering an enemy zone of control and may not move \
                 again until after combat",
            ));
        }
        // Boxed in is not a broken path. A unit that was never offered a move has no
        // destination to be wrong about, and telling it so stops it trying the same
        // order with a different hex next week.
        if !self.can_step(unit) {
            return Err(ActionError::new(
                ActionErrorKind::Blocked,
                "unit has no legal move this week: boxed in by units or terrain",
            ));
        }
        if path[0] != start {
            return Err(ActionError::new(
                ActionErrorKind::PathDiscontinuous,
                "path must start at the unit's current hex",
            ));
        }
        if path.len() < 2 {
            return Err(ActionError::new(
                ActionErrorKind::EmptyPath,
                "path has no movement",
            ));
        }

        let mut cp = 0u32;
        let mut step = 0u32;
        let mut prev = start;
        let controlled = self.movement_zoc(unit);
        for &h in &path[1..] {
            if prev.distance(h) != 1 {
                return Err(ActionError::new(
                    ActionErrorKind::PathDiscontinuous,
                    "path steps must be adjacent",
                ));
            }
            if self.map.get(h).is_none() {
                return Err(ActionError::new(
                    ActionErrorKind::UnknownHex,
                    "hex out of bounds",
                ));
            }
            if !self.map.enterable(h) {
                return Err(ActionError::new(
                    ActionErrorKind::ImpassableHex,
                    "hex is impassable",
                ));
            }
            if self.enemy_occupies(h, side) {
                return Err(ActionError::new(
                    ActionErrorKind::InvalidTarget,
                    "hex is occupied by the enemy",
                ));
            }
            if let Some(why) = self.zoc_bars(unit, &controlled, prev, h) {
                return Err(ActionError::new(ActionErrorKind::ZoneOfControl, why));
            }
            step = u32::from(self.step_cost(unit, h));
            cp += step;
            prev = h;
        }
        // §9.32: friends may be passed through; only the end hex must hold us.
        if !self.fits(unit, prev) {
            return Err(ActionError::new(
                ActionErrorKind::InvalidTarget,
                format!(
                    "stacking: that hex holds at most {} points",
                    self.stacking_limit(prev)
                ),
            ));
        }
        if !unit.may_spend(cp + break_off, step) {
            return Err(ActionError::new(
                ActionErrorKind::NotEnoughMovement,
                format!("needs {} CP, more than the unit may spend", cp + break_off),
            ));
        }
        let fuel_need = unit.fuel_for(cp);
        if unit.kind.is_mobile() && unit.fuel < fuel_need {
            return Err(ActionError::new(
                ActionErrorKind::OutOfFuel,
                format!("needs {fuel_need} fuel, has {}", unit.fuel),
            ));
        }
        // Rulebook §52.4-5: waterless *vehicles* cannot move; waterless infantry
        // can (it may not overrun CPA or assault, and defends at half strength,
        // which the attack and combat paths enforce separately).
        if unit.dry && unit.kind.is_mobile() {
            return Err(ActionError::new(
                ActionErrorKind::OutOfWater,
                "vehicle has no water and cannot move",
            ));
        }
        Ok(())
    }

    pub(super) fn resolve_move(&mut self, unit_id: UnitId, path: &[Hex]) {
        let mut cp = 0u32;
        for w in path.windows(2) {
            cp += u32::from(self.step_cost(&self.units[&unit_id], w[1]));
        }
        let from = path[0];
        let to = *path.last().unwrap();
        let unit = self.units.get_mut(&unit_id).unwrap();
        // §49.13: only CP spent moving burns fuel, not the cost of breaking off.
        let fuel_spent = unit.fuel_for(cp);
        let break_off = self.break_off_cost(&self.units[&unit_id]);
        let closes_segment = self.ends_combat_segment(unit_id);
        let unit = self.units.get_mut(&unit_id).unwrap();
        let side = unit.side;
        let total = cp + u32::from(break_off);
        let spent = total.min(u32::from(u8::MAX)) as u8;
        unit.spend_cp(total);
        unit.contact = false;
        if unit.kind.is_mobile() {
            unit.fuel = unit.fuel.saturating_sub(fuel_spent);
        }
        unit.hex = Some(to);
        // §8.22: moving after combat starts the next Movement Segment, whose
        // Combat Segment owes its own attacks.
        if closes_segment {
            self.phase = crate::state::Phase::Movement;
            for unit in self.units.values_mut() {
                unit.close_assaulted = false;
                unit.barraged = 0;
                unit.has_attacked = false;
            }
        }
        // §10.23.
        let stopped = self.units[&unit_id].kind != UnitType::Air
            && self.movement_zoc(&self.units[&unit_id]).contains(&to);
        self.units.get_mut(&unit_id).unwrap().zoc_stopped = stopped;

        self.log.push(Event::Move {
            turn: self.turn,
            unit: unit_id,
            from,
            to,
            mp_spent: spent,
            fuel_spent,
        });
        if break_off > 0 {
            self.release_after_break_off(from, side);
        }
        if self.units[&unit_id].kind != UnitType::Air {
            for &hex in &path[1..] {
                self.surrender_disorganized(hex, side);
            }
        }
    }

    /// §6.26: a disorganized unit surrenders when an enemy combat unit moves
    /// adjacent to it.
    fn surrender_disorganized(&mut self, arrived: Hex, mover: Side) {
        let mut ids: Vec<UnitId> = self
            .units
            .values()
            .filter(|u| u.side != mover && u.kind != UnitType::Air && u.disorganized())
            .filter(|u| u.hex.is_some_and(|h| h.distance(arrived) == 1))
            .map(|u| u.id)
            .collect();
        ids.sort_unstable();
        for id in ids {
            self.eliminate_unit(id, "surrendered disorganized");
        }
    }

    /// §8.67: an enemy next to the hex left is no longer engaged once no unit
    /// still engaged is next to it.
    pub(super) fn release_after_break_off(&mut self, left: Hex, mover: Side) {
        let still_engaged: Vec<Hex> = self
            .units
            .values()
            .filter(|u| u.side == mover && u.contact)
            .filter_map(|u| u.hex)
            .collect();
        for unit in self.units.values_mut() {
            if unit.side == mover || !unit.contact {
                continue;
            }
            if let Some(hex) = unit.hex {
                if hex.distance(left) == 1 && !still_engaged.iter().any(|h| h.distance(hex) == 1) {
                    unit.contact = false;
                }
            }
        }
    }
}
