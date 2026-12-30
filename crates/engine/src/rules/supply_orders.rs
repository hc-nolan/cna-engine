//! Supply priority, truck assignments and forward dumps.

use super::*;

impl GameState {
    /// A supply order names the units this side wants fed, in priority order.
    /// It is a standing order, not a move: empty is allowed (and leaves every
    /// unit short), enemy or unknown ids are refused with the id named, and
    /// eliminated own units are dropped so a resend does not reject the order.
    pub(super) fn validate_supply_order(&self, side: Side, units: &[UnitId]) -> Result<(), ActionError> {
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

    pub(super) fn resolve_supply_order(&mut self, side: Side, units: &[UnitId]) {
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
    pub(super) fn validate_truck_order(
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

    pub(super) fn resolve_truck_order(&mut self, side: Side, assignments: &[TruckAssignment]) {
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
    pub(super) fn validate_build_dump(&self, side: Side, unit_id: UnitId) -> Result<(), ActionError> {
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

    pub(super) fn resolve_build_dump(&mut self, side: Side, unit_id: UnitId) {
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
    pub(super) fn validate_stock_dump(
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

    pub(super) fn resolve_stock_dump(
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
}
