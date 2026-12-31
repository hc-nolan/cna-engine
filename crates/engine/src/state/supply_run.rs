//! Weekly supply allocation and the forecast.

use super::*;

impl GameState {
    /// One unit's draw for a supply phase, in supply points.
    /// What a unit needs this week besides fuel: ammunition to fire once, its
    /// stores, and three Operations Stages of water beyond what it carries.
    pub(super) fn supply_demand(&self, id: UnitId, stages_to_drink: u32) -> (Stock, String) {
        let unit = self.units.get(&id).unwrap();
        let hex = unit.hex.unwrap();
        // §52.3: an oasis has all the water and stores a unit needs.
        let oasis = self
            .map
            .get(hex)
            .is_some_and(|m| m.terrain == Terrain::Oasis);
        let week = unit.stage_water(true) * STAGES_PER_WEEK;
        let demand = Stock {
            ammo: u32::from(unit.ammo_capacity.saturating_sub(unit.ammo)),
            fuel: 0,
            stores: if oasis { 0 } else { unit.stores_draw() },
            water: if self.well(hex).is_some() {
                0
            } else {
                week.saturating_sub(
                    unit.water
                        .saturating_sub(unit.stage_water(true) * stages_to_drink),
                )
            },
        };
        (demand, unit.name.clone())
    }

    /// One unit's outcome in a supply allocation.
    pub(super) fn allocate_supply(
        &self,
        side: Side,
        mut stocks: HashMap<Hex, Stock>,
        mut tonnage: HashMap<Hex, u64>,
        mut trucks: u32,
        skip: &HashSet<UnitId>,
        stages_to_drink: u32,
    ) -> Allocation {
        let depots = self.depots_of(side);
        let budget = SUPPLY_ROUTE_CP
            .iter()
            .find(|(s, _)| *s == side)
            .map(|(_, cp)| *cp)
            .unwrap_or(60);
        let blocked = self.supply_blocked(side);
        let reach: Vec<Arc<HashMap<Hex, u32>>> = depots
            .iter()
            .map(|&d| self.cached_truck_reach(d, budget, &blocked))
            .collect();
        let network: Vec<HashSet<Hex>> = depots
            .iter()
            .map(|&d| self.network_trace(d, &blocked))
            .collect();
        // Per-assignment points left this pass. The standing order is cloned as
        // plain triples so a consumed point never mutates the standing order.
        let mut credits: Vec<(Option<UnitId>, Option<Hex>, u32)> = self
            .truck_assignments(side)
            .iter()
            .map(|a| (a.unit, a.route, a.points))
            .filter(|(_, _, points)| *points > 0)
            .collect();

        // The standing order decides who is fed, and in what order. Units left
        // out are listed after the ordered ones with NoOrder, sorted by id so
        // the report never depends on HashMap iteration order.
        let mut ordered: Vec<UnitId> = Vec::new();
        if let Some(list) = self.supply_orders.get(&side) {
            for &id in list {
                if let Some(unit) = self.units.get(&id) {
                    if !unit.eliminated() && unit.side == side && !ordered.contains(&id) {
                        ordered.push(id);
                    }
                }
            }
        }
        let mut unlisted: Vec<UnitId> = self
            .units
            .values()
            .filter(|u| !u.eliminated() && u.side == side && !ordered.contains(&u.id))
            .map(|u| u.id)
            .collect();
        unlisted.sort_unstable();
        let ordered_set: HashSet<UnitId> = ordered.iter().copied().collect();
        let mut ids = ordered;
        ids.extend(unlisted);

        let mut decisions = Vec::with_capacity(ids.len());
        for id in ids {
            if skip.contains(&id) {
                continue;
            }
            let Some(hex) = self.units.get(&id).and_then(|u| u.hex) else {
                continue;
            };
            let (demand, name) = self.supply_demand(id, stages_to_drink);
            if !ordered_set.contains(&id) {
                decisions.push(SupplyDecision {
                    unit: id,
                    name,
                    supplied: false,
                    by_truck: false,
                    reason: Some(SupplyShortageReason::NoOrder),
                    pasta: None,
                    water: 0,
                    demand: demand.total(),
                    missing: Resource::ALL.into_iter().filter(|&r| demand[r] > 0).collect(),
                    fuel: 0,
                });
                continue;
            }

            let mut used_truck = false;
            let mut tried = false;
            let mut truck_blocked_with_stock = false;
            let mut candidates: Vec<(usize, bool)> = Vec::new();
            for i in 0..depots.len() {
                let d = depots[i];
                let traced = hex == d || network[i].contains(&hex);
                let haul = reach[i].get(&hex).copied();
                let on_foot = haul.map(|cp| cp <= FOOT_HAUL_CP).unwrap_or(false);
                if !traced && haul.is_none() {
                    continue;
                }
                candidates.push((i, !traced && !on_foot));
            }
            // A depot that reaches the unit on foot or over the network never
            // costs a truck point; try those first so a route credit is kept
            // for a unit that has no free depot.
            candidates.sort_by_key(|(_, by_truck)| *by_truck);

            // Ammo, stores and water each come whole from one depot; one truck
            // point carries everything this unit takes from a depot.
            let mut loaded: HashSet<Hex> = HashSet::new();
            let mut missing: Vec<Resource> = Vec::new();
            // What keeps a unit in supply goes first, so ammo never takes its truck.
            for resource in [Resource::Water, Resource::Stores, Resource::Ammo] {
                let need = demand[resource];
                if need == 0 {
                    continue;
                }
                let mut delivered = false;
                for &(i, by_truck) in &candidates {
                    let d = depots[i];
                    tried = true;
                    let stocked = holds(&stocks, &tonnage, d, resource) >= need;
                    if by_truck && !loaded.contains(&d) {
                        let credit = truck_credit(&credits, id, d).filter(|_| trucks > 0);
                        let Some(credit) = credit else {
                            truck_blocked_with_stock |= stocked;
                            continue;
                        };
                        if !stocked {
                            continue;
                        }
                        credits[credit].2 -= 1;
                        trucks -= 1;
                        loaded.insert(d);
                        used_truck = true;
                    }
                    if !stocked {
                        continue;
                    }
                    take_from(&mut stocks, &mut tonnage, d, resource, need);
                    delivered = true;
                    break;
                }
                if !delivered {
                    missing.push(resource);
                }
            }
            // Fuel: tanks fill from whatever reachable depots hold, and hauling
            // it costs a truck point per 120 (§54).
            let unit = &self.units[&id];
            let mut need = unit.fuel_capacity.saturating_sub(unit.fuel);
            let mut fuel = 0;
            for &(i, by_truck) in &candidates {
                if need == 0 {
                    break;
                }
                let d = depots[i];
                let mut take = need.min(holds(&stocks, &tonnage, d, Resource::Fuel));
                if by_truck {
                    let mut hauled = 0;
                    while hauled < take && trucks > 0 {
                        let Some(credit) = truck_credit(&credits, id, d) else {
                            break;
                        };
                        credits[credit].2 -= 1;
                        trucks -= 1;
                        hauled += TRUCK_CAPACITY[1].fuel;
                        used_truck = true;
                    }
                    take = take.min(hauled);
                }
                if take > 0 {
                    take_from(&mut stocks, &mut tonnage, d, Resource::Fuel, take);
                    need -= take;
                    fuel += take;
                }
            }

            // §52.6: Italian battalions want one more Water Point with their
            // stores; going without only stops them exceeding their CPA.
            let pasta = match unit.pasta_water() {
                0 => None,
                _ if self.well(hex).is_some() => Some(true),
                need => Some(candidates.iter().any(|&(i, by_truck)| {
                    let d = depots[i];
                    let fed = (!by_truck || loaded.contains(&d))
                        && holds(&stocks, &tonnage, d, Resource::Water) >= need;
                    if fed {
                        take_from(&mut stocks, &mut tonnage, d, Resource::Water, need);
                    }
                    fed
                })),
            };

            // Missing ammo only stops a unit fighting (§50); stores and water
            // are what keep it in supply.
            let supplied = !missing.contains(&Resource::Stores)
                && !missing.contains(&Resource::Water);
            if need > 0 {
                missing.push(Resource::Fuel);
            }
            missing.sort_by_key(|&r| r as u8);
            let reason = if missing.is_empty() {
                None
            } else if missing == [Resource::Fuel] {
                Some(SupplyShortageReason::NoFuel)
            } else if truck_blocked_with_stock {
                Some(SupplyShortageReason::NoTrucks)
            } else if tried {
                Some(SupplyShortageReason::NoStock)
            } else {
                Some(SupplyShortageReason::OutOfReach)
            };
            decisions.push(SupplyDecision {
                unit: id,
                name,
                supplied,
                by_truck: used_truck,
                reason,
                demand: demand.total(),
                missing,
                pasta,
                water: demand.water,
                fuel,
            });
        }
        Allocation {
            decisions,
            stocks,
            tonnage,
            trucks,
        }
    }

    pub(super) fn run_supply(&mut self) {
        let side = self.active;
        let stocks = self.depot_stock.clone();
        let before_dumps: Vec<(Hex, Stock)> = self
            .forward_dumps()
            .into_iter()
            .filter(|(_, dump_side)| *dump_side == side)
            .map(|(hex, _)| (hex, stocks.get(&hex).copied().unwrap_or_default()))
            .collect();
        let trucks = self.trucks.get(&side).copied().unwrap_or(0);
        let skipped = HashSet::new();
        let Allocation {
            decisions,
            stocks,
            tonnage,
            trucks,
        } = self.allocate_supply(side, stocks, self.port_tonnage.clone(), trucks, &skipped, 0);
        self.depot_stock = stocks;
        self.port_tonnage = tonnage;
        self.trucks.insert(side, trucks);
        for (hex, before) in before_dumps {
            let after = self.depot_stock.get(&hex).copied().unwrap_or_default();
            if after != before {
                self.log.push(Event::DumpStock {
                    turn: self.turn,
                    side,
                    hex,
                    stock: after,
                });
            }
        }

        let mut shortages = Vec::new();
        for decision in decisions {
            let unit = self.units.get_mut(&decision.unit).unwrap();
            unit.fuel += decision.fuel;
            if !decision.missing.contains(&Resource::Ammo) {
                unit.ammo = unit.ammo_capacity;
            }
            if !decision.missing.contains(&Resource::Water) {
                unit.water += decision.water;
            }
            unit.unfed = decision.pasta == Some(false);
            if let Some(fed) = decision.pasta {
                let name = unit.name.clone();
                self.log.push(Event::Pasta {
                    turn: self.turn,
                    unit: decision.unit,
                    name,
                    note: if fed {
                        "got its pasta water".to_string()
                    } else {
                        "no pasta water: may not exceed its CPA".to_string()
                    },
                });
            }
            unit.supply = if decision.supplied {
                SupplyStatus::InSupply
            } else {
                SupplyStatus::OutOfSupply
            };
            self.log.push(Event::Supply {
                turn: self.turn,
                side,
                unit: decision.unit,
                name: decision.name.clone(),
                status: if decision.supplied {
                    "inSupply"
                } else {
                    "outOfSupply"
                }
                .to_string(),
                reason: decision.reason,
                demand: if decision.supplied {
                    0
                } else {
                    decision.demand
                },
                missing: decision.missing.clone(),
                by_truck: decision.by_truck,
            });
            if let Some(reason) = decision.reason {
                shortages.push(SupplyShortage {
                    unit: decision.unit,
                    name: decision.name,
                    reason,
                    demand: decision.demand,
                    missing: decision.missing,
                    strength_lost: 0,
                });
            }
        }
        shortages.sort_by_key(|s| s.unit);
        self.supply_shortages.insert(side, shortages);
    }

    /// Units that will go short in the next supply phase under the current
    /// standing orders, using next week's replenished depots and truck pool.
    pub(crate) fn supply_forecast(&self, side: Side) -> Vec<SupplyShortage> {
        if self.turn >= self.turn_horizon {
            return Vec::new();
        }
        let withdrawn: HashSet<UnitId> = self
            .rules
            .withdrawals
            .iter()
            .filter(|w| w.turn == self.turn + 1 && w.side == side)
            .filter_map(|w| {
                self.units
                    .values()
                    .filter(|u| u.side == w.side && !u.eliminated() && u.name == w.name)
                    .map(|u| u.id)
                    .min()
            })
            .collect();
        let stocks = self.stocked_depots(self.forecast_axis_tons());
        let tonnage = self
            .depots_of(side)
            .into_iter()
            .filter(|_| side == Side::Allied)
            .filter(|&d| !self.is_forward_dump(d))
            .map(|d| (d, u64::from(self.depot_limit(d)) * 24))
            .collect();
        let trucks = self.truck_pool_for(side);
        let decisions = self
            .allocate_supply(
                side,
                stocks,
                tonnage,
                trucks,
                &withdrawn,
                STAGES_PER_WEEK + 1 - u32::from(self.stage),
            )
            .decisions;
        let mut shortages: Vec<SupplyShortage> = decisions
            .into_iter()
            .filter_map(|decision| {
                let reason = decision.reason?;
                Some(SupplyShortage {
                    unit: decision.unit,
                    name: decision.name,
                    reason,
                    demand: decision.demand,
                    missing: decision.missing,
                    strength_lost: 0,
                })
            })
            .collect();
        shortages.sort_by_key(|s| s.unit);
        shortages
    }
}

/// Stock of a commodity that a port's remaining tonnage still lets through.
pub(super) fn within_tonnage(stock: u32, tonnage: Option<u64>, resource: Resource) -> u32 {
    match (tonnage, resource.tonnage_24ths()) {
        (Some(left), cost) if cost > 0 => stock.min((left / cost) as u32),
        _ => stock,
    }
}

pub(super) fn holds(
    stocks: &HashMap<Hex, Stock>,
    tonnage: &HashMap<Hex, u64>,
    hex: Hex,
    resource: Resource,
) -> u32 {
    let stock = stocks.get(&hex).map_or(0, |s| s[resource]);
    within_tonnage(stock, tonnage.get(&hex).copied(), resource)
}

pub(super) fn take_from(
    stocks: &mut HashMap<Hex, Stock>,
    tonnage: &mut HashMap<Hex, u64>,
    hex: Hex,
    resource: Resource,
    points: u32,
) {
    if let Some(stock) = stocks.get_mut(&hex) {
        stock[resource] = stock[resource].saturating_sub(points);
    }
    if let Some(left) = tonnage.get_mut(&hex) {
        *left = left.saturating_sub(u64::from(points) * resource.tonnage_24ths());
    }
}

/// The assignment a truck-delivered unit spends: its own formation assignment
/// first, then a route assignment from the depot it draws on.
pub(super) fn truck_credit(
    credits: &[(Option<UnitId>, Option<Hex>, u32)],
    unit: UnitId,
    depot: Hex,
) -> Option<usize> {
    if let Some(index) = credits
        .iter()
        .position(|(target, _, left)| *left > 0 && *target == Some(unit))
    {
        return Some(index);
    }
    credits
        .iter()
        .position(|(_, route, left)| *left > 0 && *route == Some(depot))
}
