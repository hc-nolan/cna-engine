//! Truck routes, reach and standing supply orders.

use super::*;

impl GameState {
    /// The side's haul budget in truck CP for supply and dump transfers.
    pub(crate) fn route_budget(&self, side: Side) -> u32 {
        SUPPLY_ROUTE_CP
            .iter()
            .find(|(s, _)| *s == side)
            .map(|(_, cp)| *cp)
            .unwrap_or(60)
    }

    /// Whether a depot's stock can be hauled to `to`: same hex, the road/coast
    /// network, or within the side's truck-CP budget.
    pub(crate) fn depot_route_reaches(&self, from: Hex, to: Hex, side: Side) -> bool {
        from == to
            || self.on_the_network_with(to, from)
            || self
                .cached_truck_reach(from, self.route_budget(side))
                .contains_key(&to)
    }

    /// The side's weekly truck allowance.
    pub(crate) fn truck_pool_for(&self, side: Side) -> u32 {
        self.truck_pool
            .iter()
            .find(|(s, _)| *s == side)
            .map(|(_, n)| *n)
            .unwrap_or(0)
    }

    /// The railhead rule: a unit on the road/coast network draws from any depot on
    /// it, however far, because the cargo travels by rail and lorry along the
    /// network rather than across the desert.
    pub(super) fn on_the_network_with(&self, unit_hex: Hex, depot: Hex) -> bool {
        let uh = self.map.get(unit_hex).map(|m| m.terrain);
        let dh = self.map.get(depot).map(|m| m.terrain);
        match (uh, dh) {
            (Some(uh), Some(dh)) => uh.is_road_network() && dh.is_road_network(),
            _ => false,
        }
    }

    /// Cached truck reach for a depot; the terrain part of reach never changes.
    pub(super) fn cached_truck_reach(&self, depot: Hex, budget: u32) -> Arc<ReachMap> {
        let key = (depot, budget);
        if let Ok(cache) = self.reach_cache.lock() {
            if let Some(found) = cache.get(&key) {
                return found.clone();
            }
        }
        let computed = Arc::new(self.truck_reach(depot, budget));
        if let Ok(mut cache) = self.reach_cache.lock() {
            cache.insert(key, computed.clone());
        }
        computed
    }

    /// What a truck spends reaching each hex from one depot, in CP, capped at the
    /// side's haul budget. Multi-source Dijkstra over passable ground; the map is
    /// a few thousand hexes, so this is cheaper than it looks and it is computed
    /// once per supply phase, not per unit.
    pub(crate) fn truck_reach(&self, depot: Hex, budget: u32) -> HashMap<Hex, u32> {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;
        let mut best: HashMap<Hex, u32> = HashMap::from([(depot, 0)]);
        let mut heap: BinaryHeap<Reverse<(u32, i16, i16)>> = BinaryHeap::new();
        let (r0, c0) = depot.to_offset();
        heap.push(Reverse((0, r0, c0)));
        while let Some(Reverse((cp, row, col))) = heap.pop() {
            let hex = Hex::from_offset(row, col);
            if cp > *best.get(&hex).unwrap_or(&u32::MAX) {
                continue;
            }
            for next in hex.neighbors() {
                if !self.map.enterable(next) {
                    continue;
                }
                let total = cp + u32::from(self.map.entry_cost(next, true));
                if total > budget {
                    continue;
                }
                if total < *best.get(&next).unwrap_or(&u32::MAX) {
                    best.insert(next, total);
                    let (nr, nc) = next.to_offset();
                    heap.push(Reverse((total, nr, nc)));
                }
            }
        }
        best
    }

    /// The side's standing supply priority order, as stored.
    pub fn supply_order(&self, side: Side) -> &[UnitId] {
        self.supply_orders
            .get(&side)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// The side's standing truck assignments, as stored.
    pub fn truck_assignments(&self, side: Side) -> &[TruckAssignment] {
        self.truck_assignments
            .get(&side)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Drop standing truck assignments whose target is gone: eliminated own
    /// units and depots no longer owned. A pruned order is logged as a new
    /// standing order so the record and live view stay in step with the state.
    pub(crate) fn prune_truck_assignments(&mut self) {
        let mut changed: Vec<(Side, Vec<TruckAssignment>)> = Vec::new();
        for side in [Side::Allied, Side::Axis] {
            let current = self.truck_assignments.get(&side).cloned().unwrap_or_default();
            if current.is_empty() {
                continue;
            }
            let kept: Vec<TruckAssignment> = current
                .iter()
                .filter(|assignment| match (assignment.unit, assignment.route) {
                    (Some(id), None) => self
                        .units
                        .get(&id)
                        .is_some_and(|u| u.side == side && !u.eliminated()),
                    (None, Some(route)) => self.depots_of(side).contains(&route),
                    _ => false,
                })
                .cloned()
                .collect();
            if kept != current {
                changed.push((side, kept));
            }
        }
        for (side, kept) in changed {
            self.truck_assignments.insert(side, kept.clone());
            self.log.push(Event::TruckOrder {
                turn: self.turn,
                side,
                assignments: kept,
            });
        }
    }
}
