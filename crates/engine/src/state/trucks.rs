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

    /// §32.16, §10.26, §10.29: the hexes no supply line of `side` may be traced
    /// through: enemy zones of control and enemy-held hexes, unless a friendly
    /// combat unit is there.
    ///
    /// Undetected enemies count too, in forecasts and order validation as in the
    /// supply run, so a shortage or refusal can give one away. §3.6 lets a
    /// player examine any stack on the map, keeping only its contents secret,
    /// and filtering by detection would let stock move through a real zone
    /// (CNA-124).
    pub(crate) fn supply_blocked(&self, side: Side) -> HashSet<Hex> {
        let mut blocked = self.enemy_zoc(side);
        let ground = || {
            self.units
                .values()
                .filter(|u| u.kind != UnitType::Air)
                .filter_map(|u| Some((u.side, u.hex?)))
        };
        blocked.extend(ground().filter(|&(s, _)| s != side).map(|(_, h)| h));
        for (_, hex) in ground().filter(|&(s, _)| s == side) {
            blocked.remove(&hex);
        }
        blocked
    }

    /// Whether a depot's stock can be hauled to `to`: same hex, the road/coast
    /// network, or within the side's truck-CP budget, by a line the enemy does
    /// not cut.
    pub(crate) fn depot_route_reaches(&self, from: Hex, to: Hex, side: Side) -> bool {
        if from == to {
            return true;
        }
        let blocked = self.supply_blocked(side);
        self.network_trace(from, &blocked).contains(&to)
            || self
                .cached_truck_reach(from, self.route_budget(side), &blocked)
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

    /// The hexes the depot serves along the road/coast network without passing a
    /// `blocked` one.
    pub(super) fn network_trace(&self, depot: Hex, blocked: &HashSet<Hex>) -> HashSet<Hex> {
        let mut traced = HashSet::new();
        let mut open = vec![depot];
        while let Some(hex) = open.pop() {
            if !blocked.contains(&hex)
                && self.on_the_network_with(hex, depot)
                && traced.insert(hex)
            {
                open.extend(hex.neighbors());
            }
        }
        traced
    }

    /// Truck reach for a depot. The terrain part never changes, so it is cached
    /// and only searched again when a `blocked` hex lies inside it.
    pub(super) fn cached_truck_reach(
        &self,
        depot: Hex,
        budget: u32,
        blocked: &HashSet<Hex>,
    ) -> Arc<ReachMap> {
        let terrain = self.terrain_truck_reach(depot, budget);
        if blocked.iter().any(|hex| terrain.contains_key(hex)) {
            Arc::new(self.truck_reach(depot, budget, blocked))
        } else {
            terrain
        }
    }

    fn terrain_truck_reach(&self, depot: Hex, budget: u32) -> Arc<ReachMap> {
        let key = (depot, budget);
        if let Ok(cache) = self.reach_cache.lock() {
            if let Some(found) = cache.get(&key) {
                return found.clone();
            }
        }
        let computed = Arc::new(self.truck_reach(depot, budget, &HashSet::new()));
        if let Ok(mut cache) = self.reach_cache.lock() {
            cache.insert(key, computed.clone());
        }
        computed
    }

    /// What a truck spends reaching each hex from one depot, in CP, capped at the
    /// side's haul budget. Dijkstra over passable ground that is not `blocked`;
    /// the map is a few thousand hexes, so this is cheaper than it looks and it
    /// is computed once per supply phase, not per unit.
    pub(crate) fn truck_reach(
        &self,
        depot: Hex,
        budget: u32,
        blocked: &HashSet<Hex>,
    ) -> HashMap<Hex, u32> {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;
        if blocked.contains(&depot) {
            return HashMap::new();
        }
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
                if !self.map.enterable(next) || blocked.contains(&next) {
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
