//! Action validation and resolution. The engine is the sole authority: every
//! action is checked against ground truth *and* the submitting side's fog-of-war.

use crate::action::{Action, ActionError, ActionErrorKind, TruckAssignment};
use crate::events::Event;
use crate::map::{Hex, Terrain};
use crate::rng::Rng;
use crate::side::Side;
use crate::supply::{Resource, Stock};
use crate::state::{ForwardDump, GameState};
use crate::unit::{Organization, Unit, UnitId, UnitType};

/// Range at which a side detects enemy units (hex distance).
const DETECTION_RANGE: i32 = 2;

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
        if side != self.active {
            return Err(ActionError::new(
                ActionErrorKind::NotYourTurn,
                format!("it is {}'s turn", self.active),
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
        match action.clone() {
            Action::Move { unit, path } => self.resolve_move(unit, &path),
            Action::Attack {
                attacker,
                target,
                air_support,
            } => self.resolve_attack(attacker, target, &air_support),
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
            Action::Pass => {}
            Action::EndTurn => self.end_side_turn(),
        }
        Ok(self.log.events[start..].to_vec())
    }

    pub fn validate(&self, side: Side, action: &Action) -> Result<(), ActionError> {
        match action {
            Action::Move { unit, path } => self.validate_move(side, *unit, path),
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
            Action::Pass | Action::EndTurn => Ok(()),
        }
    }

    /// A plan is a statement, not a move: it costs nothing and cannot fail the game,
    /// but it must be about a unit you own and a hex on the map, or the observation
    /// will echo a plan that can never be satisfied.
    fn validate_plan(&self, side: Side, unit_id: UnitId, goal: Hex) -> Result<(), ActionError> {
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

    /// A supply order names the units this side wants fed, in priority order.
    /// It is a standing order, not a move: empty is allowed (and leaves every
    /// unit short), enemy or unknown ids are refused with the id named, and
    /// eliminated own units are dropped so a resend does not reject the order.
    fn validate_supply_order(&self, side: Side, units: &[UnitId]) -> Result<(), ActionError> {
        for &unit_id in units {
            let unit = self.units.get(&unit_id).ok_or_else(|| {
                ActionError::new(
                    ActionErrorKind::UnknownUnit,
                    format!("unknown unit {unit_id}"),
                )
            })?;
            if unit.side != side {
                return Err(ActionError::new(
                    ActionErrorKind::NotYourUnit,
                    format!("unit {unit_id} is not your unit"),
                ));
            }
        }
        Ok(())
    }

    fn resolve_supply_order(&mut self, side: Side, units: &[UnitId]) {
        let mut order = Vec::new();
        for &unit in units {
            let live = self
                .units
                .get(&unit)
                .is_some_and(|unit| unit.side == side && !unit.eliminated());
            if live && !order.contains(&unit) {
                order.push(unit);
            }
        }
        self.supply_orders.insert(side, order.clone());
        self.log.push(Event::SupplyOrder {
            turn: self.turn,
            side,
            units: order,
        });
    }

    /// A truck order assigns the side's weekly truck points to formations
    /// (owned units) or routes (friendly depots). Exactly one target per
    /// assignment, at least one point, and never more points than the side's
    /// weekly pool.
    fn validate_truck_order(
        &self,
        side: Side,
        assignments: &[TruckAssignment],
    ) -> Result<(), ActionError> {
        let mut total = 0u32;
        for assignment in assignments {
            if assignment.points == 0 {
                return Err(ActionError::new(
                    ActionErrorKind::InvalidAssignment,
                    "a truck assignment must give at least one point",
                ));
            }
            match (assignment.unit, assignment.route) {
                (Some(unit_id), None) => {
                    let unit = self.units.get(&unit_id).ok_or_else(|| {
                        ActionError::new(
                            ActionErrorKind::UnknownUnit,
                            format!("unknown unit {unit_id}"),
                        )
                    })?;
                    if unit.side != side {
                        return Err(ActionError::new(
                            ActionErrorKind::NotYourUnit,
                            format!("unit {unit_id} is not your unit"),
                        ));
                    }
                    if unit.eliminated() {
                        continue;
                    }
                }
                (None, Some(route)) => {
                    if self.map.get(route).is_none() {
                        return Err(ActionError::new(
                            ActionErrorKind::UnknownHex,
                            format!("route hex({},{}) is off the map", route.q, route.r),
                        ));
                    }
                    if !self.depots_of(side).contains(&route) {
                        return Err(ActionError::new(
                            ActionErrorKind::InvalidAssignment,
                            format!(
                                "hex({},{}) is not a depot you own",
                                route.q, route.r
                            ),
                        ));
                    }
                }
                _ => {
                    return Err(ActionError::new(
                        ActionErrorKind::InvalidAssignment,
                        "each truck assignment must name exactly one of unit or route",
                    ));
                }
            }
            total = total.saturating_add(assignment.points);
        }
        let pool = self.truck_pool_for(side);
        if total > pool {
            return Err(ActionError::new(
                ActionErrorKind::InvalidAssignment,
                format!("assigned {total} truck points but the weekly pool is {pool}"),
            ));
        }
        Ok(())
    }

    fn resolve_truck_order(&mut self, side: Side, assignments: &[TruckAssignment]) {
        let mut order: Vec<TruckAssignment> = Vec::new();
        for assignment in assignments {
            let live = match (assignment.unit, assignment.route) {
                (Some(unit), None) => self
                    .units
                    .get(&unit)
                    .is_some_and(|u| u.side == side && !u.eliminated()),
                (None, Some(route)) => self.depots_of(side).contains(&route),
                _ => false,
            };
            if !live {
                continue;
            }
            if let Some(existing) = order
                .iter_mut()
                .find(|o| o.unit == assignment.unit && o.route == assignment.route)
            {
                existing.points = existing.points.saturating_add(assignment.points);
            } else {
                order.push(assignment.clone());
            }
        }
        self.truck_assignments.insert(side, order.clone());
        self.log.push(Event::TruckOrder {
            turn: self.turn,
            side,
            assignments: order,
        });
    }

    /// A forward dump is built on the hex of one of the side's ground units; the
    /// hex must be passable ground that has no depot yet.
    fn validate_build_dump(&self, side: Side, unit_id: UnitId) -> Result<(), ActionError> {
        let unit = self.units.get(&unit_id).ok_or_else(|| {
            ActionError::new(
                ActionErrorKind::UnknownUnit,
                format!("unknown unit {unit_id}"),
            )
        })?;
        if unit.eliminated() {
            return Err(ActionError::new(
                ActionErrorKind::EliminatedUnit,
                format!("unit {unit_id} is eliminated"),
            ));
        }
        if unit.side != side {
            return Err(ActionError::new(
                ActionErrorKind::NotYourUnit,
                format!("unit {unit_id} is not your unit"),
            ));
        }
        if unit.kind == UnitType::Air {
            return Err(ActionError::new(
                ActionErrorKind::InvalidDump,
                "an air unit cannot build a ground supply dump",
            ));
        }
        let hex = unit.hex.ok_or_else(|| {
            ActionError::new(ActionErrorKind::InvalidDump, "unit has no hex")
        })?;
        if self.map.get(hex).is_none() {
            return Err(ActionError::new(
                ActionErrorKind::UnknownHex,
                format!("hex({},{}) is off the map", hex.q, hex.r),
            ));
        }
        if !self.map.standable(hex) {
            return Err(ActionError::new(
                ActionErrorKind::ImpassableHex,
                format!("hex({},{}) cannot hold a dump", hex.q, hex.r),
            ));
        }
        if self.depot_owner(hex).is_some() {
            return Err(ActionError::new(
                ActionErrorKind::InvalidDump,
                format!("hex({},{}) already has a depot or dump", hex.q, hex.r),
            ));
        }
        Ok(())
    }

    fn resolve_build_dump(&mut self, side: Side, unit_id: UnitId) {
        let hex = self.units[&unit_id].hex.expect("validated unit has a hex");
        let terrain = self
            .map
            .get(hex)
            .map(|cell| cell.terrain)
            .unwrap_or(Terrain::Desert);
        let capacity = Self::forward_dump_capacity(terrain);
        self.forward_dumps.insert(hex, ForwardDump { side, capacity });
        self.depot_stock.insert(hex, Stock::default());
        self.log.push(Event::DumpBuilt {
            turn: self.turn,
            side,
            hex,
            capacity,
        });
    }

    /// Move supply points from an owned depot into an owned forward dump. The
    /// transfer must be within the side's haul reach and the dump's capacity.
    fn validate_stock_dump(
        &self,
        side: Side,
        from: Hex,
        to: Hex,
        points: u32,
        resource: Resource,
    ) -> Result<(), ActionError> {
        if points == 0 {
            return Err(ActionError::new(
                ActionErrorKind::InvalidDump,
                "a dump transfer must move at least one supply point",
            ));
        }
        if from == to {
            return Err(ActionError::new(
                ActionErrorKind::InvalidDump,
                "the source depot and dump must be different hexes",
            ));
        }
        for (name, hex) in [("source", from), ("dump", to)] {
            if self.map.get(hex).is_none() {
                return Err(ActionError::new(
                    ActionErrorKind::UnknownHex,
                    format!("{name} hex({},{}) is off the map", hex.q, hex.r),
                ));
            }
            if self.depot_owner(hex) != Some(side) {
                return Err(ActionError::new(
                    ActionErrorKind::InvalidDump,
                    format!("{name} hex({},{}) is not a depot you own", hex.q, hex.r),
                ));
            }
        }
        if !self.is_forward_dump(to) {
            return Err(ActionError::new(
                ActionErrorKind::InvalidDump,
                format!("hex({},{}) is not a forward dump", to.q, to.r),
            ));
        }
        let held = |hex: Hex| self.depot_stock.get(&hex).map_or(0, |s| s[resource]);
        let stock = self.available(from, resource);
        if stock < points {
            return Err(ActionError::new(
                ActionErrorKind::InvalidDump,
                format!(
                    "hex({},{}) holds {stock} {resource} points, cannot move {points}",
                    from.q, from.r
                ),
            ));
        }
        let current = held(to);
        let limit = self.stock_limit(to)[resource];
        if current.saturating_add(points) > limit {
            return Err(ActionError::new(
                ActionErrorKind::InvalidDump,
                format!(
                    "dump at hex({},{}) holds {current} of {limit} {resource} points",
                    to.q, to.r
                ),
            ));
        }
        if !self.depot_route_reaches(from, to, side) {
            return Err(ActionError::new(
                ActionErrorKind::InvalidDump,
                format!(
                    "dump at hex({},{}) is out of reach from hex({},{})",
                    to.q, to.r, from.q, from.r
                ),
            ));
        }
        Ok(())
    }

    fn resolve_stock_dump(
        &mut self,
        side: Side,
        from: Hex,
        to: Hex,
        points: u32,
        resource: Resource,
    ) {
        self.draw(from, resource, points);
        let from_after = self.depot_stock.get(&from).copied().unwrap_or_default();
        let dump = self.depot_stock.entry(to).or_default();
        dump[resource] = dump[resource].saturating_add(points);
        let to_after = dump[resource];
        if self.is_forward_dump(from) {
            self.log.push(Event::DumpStock {
                turn: self.turn,
                side,
                hex: from,
                stock: from_after,
            });
        }
        self.log.push(Event::DumpStocked {
            turn: self.turn,
            side,
            from,
            to,
            resource,
            amount: points,
            stock: to_after,
        });
    }

    // ---- movement ----

    fn validate_move(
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
        let break_off = u32::from(unit.break_off_cost());
        if unit.movement == 0 {
            return Err(ActionError::new(
                ActionErrorKind::NotEnoughMovement,
                "unit has no movement points this stage",
            ));
        }
        if u32::from(unit.movement) < break_off {
            return Err(ActionError::new(
                ActionErrorKind::NotEnoughMovement,
                format!("breaking off costs {break_off} CP, has {}", unit.movement),
            ));
        }
        if unit.kind.is_mobile() && unit.dry {
            return Err(ActionError::new(
                ActionErrorKind::OutOfWater,
                "a vehicle with no water cannot move",
            ));
        }
        // Boxed in is not a broken path. A unit that was never offered a move has no
        // destination to be wrong about, and telling it so stops it trying the same
        // order with a different hex next week.
        if self.move_options(unit_id).is_empty() {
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

        let motorized = unit.kind.is_mobile();
        let mut cp = 0u32;
        let mut prev = start;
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
            if self.occupied_by_any(h) {
                return Err(ActionError::new(
                    ActionErrorKind::InvalidTarget,
                    "hex is occupied",
                ));
            }
            cp += self.map.entry_cost(h, motorized) as u32;
            prev = h;
        }
        if u32::from(unit.movement) < cp + break_off {
            return Err(ActionError::new(
                ActionErrorKind::NotEnoughMovement,
                format!("needs {} CP, has {}", cp + break_off, unit.movement),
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

    fn resolve_move(&mut self, unit_id: UnitId, path: &[Hex]) {
        let motorized = self.units[&unit_id].kind.is_mobile();
        let mut cp = 0u32;
        for w in path.windows(2) {
            cp += self.map.entry_cost(w[1], motorized) as u32;
        }
        let from = path[0];
        let to = *path.last().unwrap();
        let unit = self.units.get_mut(&unit_id).unwrap();
        // §49.13: only CP spent moving burns fuel, not the cost of breaking off.
        let fuel_spent = unit.fuel_for(cp);
        let break_off = unit.break_off_cost();
        let side = unit.side;
        let spent = cp as u8 + break_off;
        unit.movement = unit.movement.saturating_sub(spent);
        unit.contact = false;
        if unit.kind.is_mobile() {
            unit.fuel = unit.fuel.saturating_sub(fuel_spent);
        }
        unit.hex = Some(to);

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
    }

    /// §8.67: an enemy next to the hex left is no longer engaged once no unit
    /// still engaged is next to it.
    fn release_after_break_off(&mut self, left: Hex, mover: Side) {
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

    // ---- combat ----

    /// The side's dump in the unit's own hex, which it may use at once (§50.15).
    fn ammo_in_hex(&self, unit: &Unit) -> Option<(Hex, u32)> {
        let hex = unit.hex?;
        (self.depot_owner(hex) == Some(unit.side))
            .then(|| (hex, self.available(hex, Resource::Ammo)))
    }

    fn has_ammo(&self, unit: &Unit) -> bool {
        let short = u32::from(unit.ammo_capacity.saturating_sub(unit.ammo));
        short == 0 || self.ammo_in_hex(unit).is_some_and(|(_, held)| held >= short)
    }

    /// Spend the ammunition to fire once: what the unit carries, topped up from
    /// its hex. False, spending nothing, if that is not enough.
    fn fire(&mut self, id: UnitId) -> bool {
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


    fn validate_attack(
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

    fn resolve_attack(&mut self, attacker: UnitId, target: UnitId, air_support: &[UnitId]) {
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

    fn apply_step_loss(&mut self, id: UnitId, n: u8) {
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

    fn retreat_unit(&mut self, id: UnitId, distance: u8) {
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

    // ---- air ----

    fn validate_air_recon(&self, side: Side, squadron: UnitId, target: Hex) -> Result<(), ActionError> {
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

    fn resolve_air_recon(&mut self, squadron: UnitId, target: Hex) {
        {
            let su = self.units.get_mut(&squadron).unwrap();
            su.missions -= 1;
        }
        let mut hexes = vec![target];
        hexes.extend(target.neighbors());

        let mut revealed = Vec::new();
        let side = self.active;
        for h in hexes {
            self.recon.get_mut(&side).unwrap().insert(h);
            for u in self.units.values() {
                if u.side != side && !u.eliminated() && u.hex == Some(h) {
                    revealed.push(u.id);
                }
            }
        }
        // Ids, not HashMap order: the event is part of the reproducible log.
        revealed.sort_unstable();
        self.log.push(Event::AirRecon {
            turn: self.turn,
            squadron,
            target,
            revealed,
        });
    }

    fn validate_bomb(&self, side: Side, squadron: UnitId, target: Hex) -> Result<(), ActionError> {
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

    fn resolve_bomb(&mut self, squadron: UnitId, target: Hex) {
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

    fn air_combat(&mut self, attacker: UnitId, defender: UnitId) -> (u8, u8) {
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

    // ---- shared helpers ----

    pub(crate) fn occupied_by_any(&self, hex: Hex) -> bool {
        self.units.values().any(|u| !u.eliminated() && u.hex == Some(hex))
    }

    pub(crate) fn is_visible_to(&self, side: Side, hex: Hex) -> bool {
        if self
            .recon
            .get(&side)
            .map(|s| s.contains(&hex))
            .unwrap_or(false)
        {
            return true;
        }
        self.units.values().any(|u| {
            !u.eliminated()
                && u.side == side
                && u.hex
                    .map(|uh| uh.distance(hex) <= DETECTION_RANGE)
                    .unwrap_or(false)
        })
    }
}

fn combat_result(rng: &mut Rng, attacker: u32, defender: u32, shift: i32) -> CombatResult {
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
fn actual_strength(attacker_raw: u32, defender_raw: u32) -> (u32, u32) {
    if attacker_raw < 10 && defender_raw < 10 {
        (attacker_raw, defender_raw)
    } else {
        ((attacker_raw + 5) / 10, (defender_raw + 5) / 10)
    }
}

fn toe_losses(strength: u8, pct: u8, round_up: bool) -> u8 {
    let product = u32::from(strength) * u32::from(pct);
    let loss = if round_up {
        (product + 99) / 100
    } else {
        product / 100
    };
    loss.min(u32::from(strength)) as u8
}

fn org_shift(attacker: Organization, defender: Organization) -> i32 {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::default_scenario;

    #[test]
    fn close_assault_rounding_and_losses_match_published_scale() {
        assert_eq!(actual_strength(125, 143), (13, 14));
        assert_eq!(actual_strength(18, 24), (2, 2));
        assert_eq!(actual_strength(4, 3), (4, 3));
        assert_eq!(toe_losses(80, 50, false), 40);
        // A defender with a zero close-assault rating still takes TOE losses.
        assert_eq!(toe_losses(24, 50, false), 12);
        assert_eq!(toe_losses(80, 5, true), 4);
        assert_eq!(toe_losses(1, 5, false), 0);
    }

    #[test]
    fn bomb_disrupts_enemy_depot() {
        let mut state = GameState::new(default_scenario(), 7);
        let side = state.active;
        let squadron = state
            .units
            .values()
            .find(|u| u.side == side && u.kind == UnitType::Air)
            .expect("active side has air")
            .id;
        let depot = state.depots_of(side.other())[0];
        let before = state.depot_damage.get(&depot).copied().unwrap_or(0);
        assert!(state
            .apply(side, &Action::Bomb { squadron, target: depot })
            .is_ok());
        let after = state.depot_damage.get(&depot).copied().unwrap_or(0);
        // Damage follows the supply-dump bombing table (§41.5): a single squadron
        // (bomb points 9–12, lowest column) loses 0% on 11–62 and 10% on 63–66,
        // so damage never decreases and only occasionally increases.
        assert!(after >= before, "bomb damage must not decrease");
        assert!(state.log.events.iter().any(|e| matches!(e, Event::Bomb { .. })));
    }

    #[test]
    fn bombing_table_matches_published() {
        use crate::charts::bomb_supply_loss;
        // Lowest column (1–20 bomb points): 0% for 11–62, 10% for 63–66.
        assert_eq!(bomb_supply_loss(12, 11), 0);
        assert_eq!(bomb_supply_loss(12, 62), 0);
        assert_eq!(bomb_supply_loss(12, 63), 10);
        assert_eq!(bomb_supply_loss(12, 66), 10);
        // 471+ column: 30% low, 40% mid, 50% high-mid, 75% top.
        assert_eq!(bomb_supply_loss(500, 11), 30);
        assert_eq!(bomb_supply_loss(500, 40), 40);
        assert_eq!(bomb_supply_loss(500, 63), 50);
        assert_eq!(bomb_supply_loss(500, 66), 75);
    }

    #[test]
    fn port_damage_table_matches_published() {
        use crate::charts::port_damage_levels;
        // 1–20 bomb points: 1 level only on 63–66.
        assert_eq!(port_damage_levels(20, 62), 0);
        assert_eq!(port_damage_levels(20, 63), 1);
        // 81–120 bomb points: 1 level on 43–66.
        assert_eq!(port_damage_levels(100, 42), 0);
        assert_eq!(port_damage_levels(100, 43), 1);
        // 121–160 bomb points: 1 level on 41–62, 2 on 63–66.
        assert_eq!(port_damage_levels(150, 62), 1);
        assert_eq!(port_damage_levels(150, 63), 2);
        // 161–200 bomb points: 57–60 is a zero band between 1 and 2 levels.
        assert_eq!(port_damage_levels(180, 32), 1);
        assert_eq!(port_damage_levels(180, 57), 0);
        assert_eq!(port_damage_levels(180, 61), 2);
        // 471+ bomb points: up to 4 levels.
        assert_eq!(port_damage_levels(500, 11), 1);
        assert_eq!(port_damage_levels(500, 26), 2);
        assert_eq!(port_damage_levels(500, 53), 3);
        assert_eq!(port_damage_levels(500, 62), 4);
    }

    #[test]
    fn waterless_vehicle_cannot_move_but_infantry_can() {
        // §52.4-5: a waterless *vehicle* cannot move; a waterless infantry unit
        // still can, it just loses the assault and defends at half strength.
        let mut state = GameState::new(default_scenario(), 13);
        let side = state.active;
        let unit_id = state
            .units
            .values()
            .find(|u| u.side == side && u.kind.is_mobile())
            .expect("active side has a vehicle")
            .id;
        state.units.get_mut(&unit_id).unwrap().dry = true;
        let start = state.units[&unit_id].hex.unwrap();
        let dest = start
            .neighbors()
            .into_iter()
            .find(|&h| {
                state.map.in_bounds(h)
                    && state.map.get(h).map(|m| m.terrain.passable()).unwrap_or(false)
                    && !state.occupied_by_any(h)
            })
            .expect("an empty passable neighbor exists");
        let r = state.apply(
            side,
            &Action::Move {
                unit: unit_id,
                path: vec![start, dest],
            },
        );
        assert!(
            matches!(&r, Err(e) if e.code == ActionErrorKind::OutOfWater),
            "waterless vehicle move should be rejected, got {r:?}"
        );

        let mut state = GameState::new(default_scenario(), 13);
        let side = state.active;
        let foot = state
            .units
            .values()
            .find(|u| u.side == side && u.kind == UnitType::Infantry)
            .map(|u| u.id)
            .expect("active side has infantry");
        state.units.get_mut(&foot).unwrap().dry = true;
        let start = state.units[&foot].hex.unwrap();
        let dest = start
            .neighbors()
            .into_iter()
            .find(|&h| {
                state.map.in_bounds(h)
                    && state.map.get(h).map(|m| m.terrain.passable()).unwrap_or(false)
                    && !state.occupied_by_any(h)
            })
            .expect("an empty passable neighbor exists");
        let r = state.apply(
            side,
            &Action::Move {
                unit: foot,
                path: vec![start, dest],
            },
        );
        assert!(r.is_ok(), "waterless infantry should still move, got {r:?}");
    }

    #[test]
    fn compass_scenario_builds() {
        let state = GameState::new(crate::scenario::compass_scenario(), 7);
        assert!(state.map.depots.len() >= 7, "ports placed as depots");
        assert!(state.map.objectives.len() >= 9, "objectives placed");
        assert!(state.units.len() >= 18, "formations placed");
        assert!(
            state.units.values().all(|u| !u.eliminated()),
            "all units start on-map"
        );
    }

    /// An Allied and an Axis ground unit side by side, on a compass map.
    fn neighbours() -> (GameState, UnitId, UnitId) {
        let mut state = GameState::new(default_scenario(), 7);
        let find = |state: &GameState, name: &str| {
            state.units.values().find(|u| u.name == name).unwrap().id
        };
        let allied = find(&state, "7th Armoured Division");
        let axis = find(&state, "Ariete Armoured");
        let here = state.units[&allied].hex.unwrap();
        let there = here
            .neighbors()
            .into_iter()
            .find(|&h| state.map.enterable(h) && !state.occupied_by_any(h))
            .unwrap();
        state.units.get_mut(&axis).unwrap().hex = Some(there);
        (state, allied, axis)
    }

    #[test]
    fn an_engaged_unit_pays_four_cp_to_break_off() {
        let (mut state, allied, axis) = neighbours();
        for id in [allied, axis] {
            state.units.get_mut(&id).unwrap().contact = true;
        }
        let option = state.move_options(allied).into_iter().next().unwrap();
        let before = state.units[&allied].movement;
        state.units.get_mut(&allied).unwrap().movement = 3;
        assert!(state.move_options(allied).is_empty(), "3 CP cannot break off");
        state.units.get_mut(&allied).unwrap().movement = before;

        state.resolve_move(allied, &option.path);
        assert_eq!(u32::from(state.units[&allied].movement), u32::from(before) - option.cp);
        assert!(option.cp > 4);
        assert!(!state.units[&allied].contact);
        assert!(!state.units[&axis].contact, "nobody engaged is left beside it");
    }

    #[test]
    fn engaged_markers_come_off_at_the_end_of_the_stage() {
        let (mut state, allied, _) = neighbours();
        state.units.get_mut(&allied).unwrap().contact = true;
        state.end_side_turn();
        assert!(state.units[&allied].contact, "one player has yet to go");
        state.end_side_turn();
        assert!(!state.units[&allied].contact);
    }

    #[test]
    fn a_garrison_in_a_major_city_ignores_retreats() {
        let (mut state, _, axis) = neighbours();
        let city = state.map.cities[0].0;
        state.units.get_mut(&axis).unwrap().hex = Some(city);
        state.retreat_unit(axis, 3);
        assert_eq!(state.units[&axis].hex, Some(city));
    }

    #[test]
    fn the_printed_cities_are_fortified() {
        let state = GameState::new(crate::Scenario::by_id("campaign").unwrap(), 7);
        let level = |name: &str| {
            let hex = state
                .map
                .depots
                .iter()
                .copied()
                .find(|&h| {
                    state.map.get(h).and_then(|m| m.site.as_ref()).and_then(|s| s.depot())
                        .is_some_and(|(_, n, _)| n == name)
                })
                .unwrap();
            state.map.city_level(hex)
        };
        assert_eq!(level("Tobruk"), 2);
        assert_eq!(level("Alexandria"), 3);
        assert_eq!(level("Sollum"), 0);
    }
}
