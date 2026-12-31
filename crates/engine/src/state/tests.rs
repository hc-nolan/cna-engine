use super::*;
use crate::scenario::compass_scenario;
use crate::side::Nationality;

fn british_unit_with_fuel_capacity(state: &mut GameState, capacity: u32) -> UnitId {
    let (id, _) = state
        .units
        .iter_mut()
        .find(|(_, u)| u.side == Side::Allied)
        .map(|(id, u)| {
            u.nationality = Nationality::British;
            u.supply = SupplyStatus::InSupply;
            u.fuel_capacity = capacity;
            u.fuel = capacity;
            (*id, ())
        })
        .expect("compass deploys Allied units");
    state.active = Side::Allied;
    id
}

#[test]
fn commonwealth_fuel_evaporation_drops_to_six_percent_after_august_1941() {
    let mut state = GameState::new(compass_scenario(), 3);
    let id = british_unit_with_fuel_capacity(&mut state, 100);

    // Four turns per month from September 1940: turn 48 is August 1941.
    state.turn = 48;
    state.weekly_attrition();
    assert_eq!(state.units[&id].fuel, 91, "August 1941 should still lose 9%");

    // Turn 49 is September 1941, the first 6% turn.
    state.turn = 49;
    state.units.get_mut(&id).unwrap().fuel = 100;
    state.weekly_attrition();
    assert_eq!(state.units[&id].fuel, 94, "September 1941 should lose 6%");
}

#[test]
fn tanks_and_burn_follow_the_vehicle_fuel_rate() {
    let state = GameState::new(compass_scenario(), 3);
    let template = state.units.values().next().unwrap();
    let mut tank = Unit::rated(
        template.id,
        "tanks",
        Side::Allied,
        template.nationality,
        UnitType::Armor,
        10,
        template.organization,
        0,
        0,
        0,
        0,
        template.hex.unwrap(),
    )
    .with_fuel_rate(40);
    // §49.14: CPA 25 / 5 x 40; §49.13: 40 per five CP or fraction.
    assert_eq!((tank.fuel, tank.fuel_capacity), (200, 200));
    assert_eq!(tank.fuel_for(12), 120);

    // Losing half the tanks halves the burn, the capacity and their fuel.
    tank.strength = 5;
    tank.sync_fuel();
    assert_eq!((tank.fuel, tank.fuel_capacity), (100, 100));
    assert_eq!(tank.fuel_for(5), 20);
}

#[test]
fn fuel_evaporation_rounds_down_and_does_not_round_up_to_one() {
    let mut state = GameState::new(compass_scenario(), 3);
    let id = british_unit_with_fuel_capacity(&mut state, 10);
    state.turn = 49; // 6% rate
    state.weekly_attrition();
    assert_eq!(state.units[&id].fuel, 10, "6% of 10 rounds down to zero");
}

fn depot_by_name(state: &GameState, name: &str) -> Hex {
    state
        .map
        .depots
        .iter()
        .copied()
        .find(|&h| {
            state
                .map
                .get(h)
                .and_then(|m| m.site.as_ref())
                .and_then(|s| s.depot())
                .map(|(_, n, _)| n == name)
                .unwrap_or(false)
        })
        .unwrap_or_else(|| panic!("no depot named {name}"))
}

#[test]
fn full_map_ports_use_the_published_capacity_and_efficiency() {
    let scenario = compass_scenario();
    for (name, capacity, efficiency) in [
        ("Alexandria", 15_000 * 3, 10),
        ("Benghazi", 2_500 * 3, 3),
        ("Tobruk", 1_700 * 3, 5),
        ("Bardia", 400 * 3, 1),
        ("Mersa Matruh", 250 * 3, 1),
        ("Sollum", 250 * 3, 1),
        ("Derna", 300 * 3, 1),
    ] {
        let site = scenario
            .map
            .depots
            .iter()
            .filter_map(|&h| scenario.map.get(h)?.site.as_ref())
            .find(|s| s.depot().is_some_and(|(_, n, _)| n == name))
            .unwrap_or_else(|| panic!("no port named {name}"));
        let (_, _, got_capacity) = site.depot().unwrap();
        assert_eq!(got_capacity, capacity, "{name} capacity");
        assert_eq!(site.depot_max_efficiency(), efficiency, "{name} efficiency");
    }
    let cairo = scenario
        .map
        .hexes
        .iter()
        .find(|m| m.site.as_ref().and_then(|s| s.depot()).is_some_and(|(_, n, _)| n == "Cairo"))
        .unwrap();
    assert_eq!(
        cairo.site.as_ref().unwrap().depot_max_efficiency(),
        0,
        "Cairo is a city supply source, not a §55.3 port"
    );

    let campaign = crate::scenario::campaign_scenario();
    let base = campaign
        .map
        .depots
        .iter()
        .filter_map(|&h| campaign.map.get(h)?.site.as_ref())
        .find(|s| s.depot().is_some_and(|(_, n, _)| n == "Ras el Ali (Tripoli base)"))
        .unwrap();
    let (_, _, capacity) = base.depot().unwrap();
    assert_eq!(capacity, 15_000 * 3);
    assert_eq!(base.depot_max_efficiency(), 10);
}

#[test]
fn port_capacity_scales_with_efficiency_and_recovers_one_level_per_undamaged_stage() {
    let mut state = GameState::new(compass_scenario(), 7);
    let tobruk = depot_by_name(&state, "Tobruk");
    let benghazi = depot_by_name(&state, "Benghazi");

    assert_eq!(state.depot_capacity(tobruk), 5_100);
    assert_eq!(state.depot_max_efficiency(tobruk), 5);
    assert_eq!(state.depot_limit(tobruk), 5_100);

    // Tobruk at efficiency 5 -> 3 of 5: 1700 * 3/5 = 1020/stage, x3 stages.
    state.depot_damage.insert(tobruk, 2);
    assert_eq!(state.depot_efficiency(tobruk), 3);
    assert_eq!(state.depot_limit(tobruk), 1_020 * 3);

    // Benghazi at 2 of 3: 2500 * 2/3 rounds up to 1667 per stage.
    state.depot_damage.insert(benghazi, 1);
    assert_eq!(state.depot_efficiency(benghazi), 2);
    assert_eq!(state.depot_limit(benghazi), 1_667 * 3);

    // A stage in which the port was bombed does not heal it.
    state.depot_bombed_stage.insert(tobruk);
    state.recover_ports();
    assert_eq!(state.depot_damage.get(&tobruk), Some(&2));
    assert!(state.depot_bombed_stage.is_empty());

    // The next undamaged stage heals one level, and a damage of zero is dropped.
    state.recover_ports();
    assert_eq!(state.depot_damage.get(&tobruk), Some(&1));
    state.recover_ports();
    assert_eq!(state.depot_efficiency(tobruk), 5);
    assert!(!state.depot_damage.contains_key(&tobruk));
}

#[test]
fn a_completed_operations_stage_recovers_port_efficiency() {
    let mut state = GameState::new(compass_scenario(), 7);
    let tobruk = depot_by_name(&state, "Tobruk");
    state.depot_damage.insert(tobruk, 2);
    state.first_this_turn = Side::Allied;
    state.declaring = false;
    state.active = Side::Allied;

    state.apply(Side::Allied, &crate::action::Action::EndTurn).unwrap();
    assert_eq!(state.depot_damage.get(&tobruk), Some(&2), "half a stage is not a stage");
    state.apply(Side::Axis, &crate::action::Action::EndTurn).unwrap();
    assert_eq!(state.depot_damage.get(&tobruk), Some(&1));
}

/// Two dry four-TOE infantry brigades at a port with no well, stocked to
/// feed `fed` of them.
fn allied_infantry_state(fed: u32) -> (GameState, Hex, UnitId, UnitId) {
    let mut state = GameState::new(compass_scenario(), 3);
    let depot = state.depots_of(Side::Allied)[0];
    state.units.clear();
    for (id, name) in [(1, "First"), (2, "Second")] {
        state.units.insert(
            id,
            Unit::new(
                id,
                name,
                Side::Allied,
                Nationality::British,
                UnitType::Infantry,
                4,
                crate::unit::Organization::Brigade,
                0,
                depot,
            ),
        );
    }
    state.depot_stock.clear();
    for &d in &state.map.depots {
        state.depot_stock.insert(d, Stock::default());
    }
    state.depot_stock.insert(
        depot,
        // Each four-TOE battalion needs 16 stores and 3 water.
        Stock { stores: 16 * fed, water: 3 * fed, ..Stock::default() },
    );
    for unit in state.units.values_mut() {
        unit.water = 0;
    }
    state.trucks.insert(Side::Allied, 6);
    state.active = Side::Allied;
    state.turn = 2;
    (state, depot, 1, 2)
}

#[test]
fn each_commodity_runs_short_on_its_own() {
    let (mut state, depot, first, second) = allied_infantry_state(0);
    state.depot_stock.insert(
        depot,
        Stock { stores: 100, water: 3, ..Stock::default() },
    );
    for id in [first, second] {
        state.units.get_mut(&id).unwrap().ammo = 0;
    }
    state.supply_orders.insert(Side::Allied, vec![first, second]);
    state.run_supply();

    // No ammo anywhere: the unit cannot fight but is still in supply.
    assert_eq!(state.units[&first].supply, SupplyStatus::InSupply);
    assert_eq!(state.units[&first].ammo, 0);
    assert_eq!(state.units[&second].supply, SupplyStatus::OutOfSupply);
    let report = &state.supply_shortages[&Side::Allied];
    assert_eq!(report[0].missing, vec![Resource::Ammo]);
    assert_eq!(report[1].missing, vec![Resource::Ammo, Resource::Water]);
}

#[test]
fn ammo_does_not_take_the_truck_that_stores_and_water_need() {
    let (mut state, _, first, _) = allied_infantry_state(0);
    // A hex that two depots can each reach only by truck.
    let depots = state.depots_of(Side::Allied);
    let (near, other, hex) = depots
        .iter()
        .flat_map(|&a| depots.iter().map(move |&b| (a, b)))
        .filter(|(a, b)| a != b)
        .find_map(|(a, b)| {
            let others = truck_only_hexes(&state, b);
            truck_only_hexes(&state, a)
                .into_iter()
                .find(|h| others.contains(h))
                .map(|h| (a, b, h))
        })
        .expect("two depots share truck-only ground");
    state.units.get_mut(&first).unwrap().hex = Some(hex);
    state.units.get_mut(&first).unwrap().ammo = 0;
    state.depot_stock.insert(
        near,
        Stock { stores: 20, water: 10, ..Stock::default() },
    );
    state
        .depot_stock
        .insert(other, Stock { ammo: 10, ..Stock::default() });
    state.supply_orders.insert(Side::Allied, vec![first]);
    state.truck_assignments.insert(
        Side::Allied,
        vec![TruckAssignment { unit: Some(first), route: None, points: 1 }],
    );
    state.run_supply();
    assert_eq!(state.units[&first].supply, SupplyStatus::InSupply);
}

#[test]
fn supply_order_priority_serves_the_first_unit_and_reports_no_stock() {
    let (mut state, _depot, first, second) = allied_infantry_state(1);
    state
        .supply_orders
        .insert(Side::Allied, vec![second, first]);
    state.run_supply();

    assert_eq!(state.units[&second].supply, SupplyStatus::InSupply);
    assert_eq!(state.units[&first].supply, SupplyStatus::OutOfSupply);
    let report = &state.supply_shortages[&Side::Allied];
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].unit, first);
    assert_eq!(report[0].reason, SupplyShortageReason::NoStock);
    assert_eq!(report[0].demand, 19, "16 stores and 3 water");
}

#[test]
fn dry_infantry_that_reaches_a_well_takes_no_loss() {
    let (mut state, _depot, first, _) = allied_infantry_state(0);
    for _ in 0..2 {
        state.start_stage_water();
        state.end_stage_water();
    }
    assert_eq!(state.units[&first].strength, 3);
    state.start_stage_water();
    let well = state
        .depots_of(Side::Allied)
        .into_iter()
        .find(|&d| state.well(d).is_some())
        .expect("Alexandria has wells");
    state.units.get_mut(&first).unwrap().hex = Some(well);
    state.end_stage_water();
    assert_eq!(state.units[&first].strength, 3);
    assert!(!state.units[&first].dry);
}

#[test]
fn infantry_lose_two_percent_after_two_weeks_without_stores() {
    let (mut state, _depot, first, second) = allied_infantry_state(6);
    let unit = state.units.get_mut(&first).unwrap();
    (unit.strength, unit.max_strength, unit.infantry_toe) = (50, 50, 50);
    state.supply_orders.insert(Side::Allied, vec![second]);
    state.run_supply();
    state.weekly_attrition();
    assert_eq!(state.units[&first].strength, 50, "one week costs no TOE");
    state.run_supply();
    state.weekly_attrition();
    assert_eq!(state.units[&first].strength, 49);
    let report = &state.supply_shortages[&Side::Allied];
    let entry = report.iter().find(|s| s.unit == first).unwrap();
    assert_eq!(entry.reason, SupplyShortageReason::NoOrder);
    assert_eq!(entry.strength_lost, 1);
    assert!(state.log.events.iter().any(|e| matches!(
        e,
        Event::SupplyCost { unit, strength_lost: 1, .. } if *unit == first
    )));
}

#[test]
fn infantry_lose_a_point_for_each_dry_stage_after_the_first() {
    let (mut state, _depot, first, _) = allied_infantry_state(6);
    for stage in 1..=3 {
        state.start_stage_water();
        assert!(state.units[&first].dry, "stage {stage}");
        state.end_stage_water();
    }
    assert_eq!(state.units[&first].strength, 2);
    state.supply_orders.insert(Side::Allied, vec![first]);
    state.run_supply();
    state.start_stage_water();
    assert!(!state.units[&first].dry, "water delivered");
}

#[test]
fn forecast_lists_next_weeks_shortages_under_the_current_order() {
    let (mut state, _depot, first, second) = allied_infantry_state(6);
    // Water for this week and next, so only stores are at stake.
    for unit in state.units.values_mut() {
        unit.water = 6;
    }
    state.supply_orders.insert(Side::Allied, vec![first]);
    let forecast = state.supply_forecast(Side::Allied);
    assert_eq!(forecast.len(), 1);
    assert_eq!(forecast[0].unit, second);
    assert_eq!(forecast[0].reason, SupplyShortageReason::NoOrder);
}

#[test]
fn a_truck_only_unit_goes_short_without_trucks_and_is_fed_with_one() {
    let (mut state, depot, first, second) = allied_infantry_state(6);
    state.units.remove(&second);
    let reach = state.truck_reach(depot, 60, &HashSet::new());
    let far = reach
        .iter()
        .filter(|(hex, cp)| {
            **cp > FOOT_HAUL_CP && **cp <= 60 && !state.on_the_network_with(**hex, depot)
        })
        .min_by_key(|(_, cp)| **cp)
        .map(|(hex, _)| *hex)
        .expect("a hex beyond foot haul for a truck test");
    state.units.get_mut(&first).unwrap().hex = Some(far);
    state.supply_orders.insert(Side::Allied, vec![first]);

    state.trucks.insert(Side::Allied, 0);
    state.run_supply();
    assert_eq!(state.units[&first].supply, SupplyStatus::OutOfSupply);
    assert_eq!(
        state.supply_shortages[&Side::Allied][0].reason,
        SupplyShortageReason::NoTrucks
    );

    // A truck in the pool is not spent without a standing assignment.
    state.depot_stock.insert(depot, Stock::from_fn(|_| 100));
    state.trucks.insert(Side::Allied, 1);
    state.run_supply();
    assert_eq!(state.units[&first].supply, SupplyStatus::OutOfSupply);
    assert_eq!(
        state.supply_shortages[&Side::Allied][0].reason,
        SupplyShortageReason::NoTrucks
    );
    assert_eq!(state.trucks[&Side::Allied], 1, "unassigned truck stays free");

    state
        .apply(
            Side::Allied,
            &crate::action::Action::TruckOrder {
                assignments: vec![TruckAssignment {
                    unit: Some(first),
                    route: None,
                    points: 1,
                }],
            },
        )
        .expect("own formation assignment is legal");
    state.run_supply();
    assert_eq!(state.units[&first].supply, SupplyStatus::InSupply);
    assert_eq!(
        state.trucks[&Side::Allied],
        0,
        "truck delivery spends a truck point"
    );
    assert!(
        state.log.events.iter().any(|event| matches!(
            event,
            Event::Supply {
                unit,
                by_truck: true,
                ..
            } if *unit == first
        )),
        "the supply event records the truck delivery"
    );
}

fn truck_only_hexes(state: &GameState, depot: Hex) -> Vec<Hex> {
    let reach = state.truck_reach(depot, 60, &HashSet::new());
    let mut hexes: Vec<(Hex, u32)> = reach
        .into_iter()
        .filter(|(hex, cp)| {
            *cp > FOOT_HAUL_CP && *cp <= 60 && !state.on_the_network_with(*hex, depot)
        })
        .collect();
    hexes.sort_by_key(|(hex, cp)| (*cp, hex.r, hex.q));
    hexes.into_iter().map(|(hex, _)| hex).collect()
}

#[test]
fn route_assignment_pays_for_multiple_truck_deliveries_in_order() {
    let (mut state, depot, first, second) = allied_infantry_state(6);
    let far = truck_only_hexes(&state, depot);
    assert!(far.len() >= 2, "need two truck-only hexes");
    state.units.get_mut(&first).unwrap().hex = Some(far[0]);
    state.units.get_mut(&second).unwrap().hex = Some(far[1]);
    state.supply_orders.insert(Side::Allied, vec![first, second]);
    state.trucks.insert(Side::Allied, 2);

    state.truck_assignments.insert(
        Side::Allied,
        vec![TruckAssignment {
            unit: None,
            route: Some(depot),
            points: 1,
        }],
    );
    state.run_supply();
    assert_eq!(state.units[&first].supply, SupplyStatus::InSupply);
    assert_eq!(state.units[&second].supply, SupplyStatus::OutOfSupply);
    assert_eq!(
        state.supply_shortages[&Side::Allied][0].reason,
        SupplyShortageReason::NoTrucks
    );
    assert_eq!(state.trucks[&Side::Allied], 1, "one route point was spent");

    state.run_supply();
    assert_eq!(
        state.units[&second].supply,
        SupplyStatus::OutOfSupply,
        "the standing one-point route assignment still only covers one delivery"
    );

    state.depot_stock.insert(depot, Stock::from_fn(|_| 100));
    state.trucks.insert(Side::Allied, 2);
    state.truck_assignments.insert(
        Side::Allied,
        vec![TruckAssignment {
            unit: None,
            route: Some(depot),
            points: 2,
        }],
    );
    state.run_supply();
    assert_eq!(state.units[&first].supply, SupplyStatus::InSupply);
    assert_eq!(state.units[&second].supply, SupplyStatus::InSupply);
    assert_eq!(state.trucks[&Side::Allied], 0);
}

#[test]
fn a_free_depot_is_preferred_before_spending_a_route_point() {
    let mut map = Map::new_grid(1, 24);
    map.fill_terrain(0..1, 0..24, crate::map::Terrain::Desert);
    let near = map.add_depot(0, 0, Side::Allied, "A", 100);
    let foot = map.add_depot(0, 6, Side::Allied, "B", 100);
    let mut state = GameState::new(
        Scenario {
            id: "route-preference".to_string(),
            name: "Route preference".to_string(),
            turn_horizon: 3,
            start_year: 1940,
            start_month: 9,
            map,
            units: Vec::new(),
            reinforcements: Vec::new(),
            trucks: Vec::new(),
            rules: CampaignRules::default(),
        },
        7,
    );
    state.units.clear();
    for (id, name, col) in [(1, "First", 5), (2, "Second", 14)] {
        let mut unit = Unit::new(
            id,
            name,
            Side::Allied,
            Nationality::British,
            UnitType::Infantry,
            4,
            crate::unit::Organization::Brigade,
            0,
            near,
        );
        unit.hex = Some(Hex::from_offset(0, col));
        state.units.insert(id, unit);
    }
    state.depot_stock.clear();
    state.depot_stock.insert(near, Stock::from_fn(|_| 100));
    state.depot_stock.insert(foot, Stock::from_fn(|_| 100));
    state.trucks.insert(Side::Allied, 1);
    state.supply_orders.insert(Side::Allied, vec![1, 2]);
    state.truck_assignments.insert(
        Side::Allied,
        vec![TruckAssignment {
            unit: None,
            route: Some(near),
            points: 1,
        }],
    );
    state.turn = 2;
    state.run_supply();
    assert_eq!(state.units[&1].supply, SupplyStatus::InSupply);
    assert_eq!(
        state.units[&2].supply,
        SupplyStatus::InSupply,
        "First drew from the foot depot, leaving the route point for Second"
    );
    assert_eq!(state.trucks[&Side::Allied], 0);
    assert!(
        state.log.events.iter().any(|event| matches!(
            event,
            Event::Supply { unit, by_truck: true, .. } if *unit == 2
        )),
        "Second was the one supplied by truck"
    );
}

#[test]
fn captured_depots_drop_their_standing_route_assignments() {
    let (mut state, depot, first, _second) = allied_infantry_state(6);
    state
        .apply(
            Side::Allied,
            &crate::action::Action::TruckOrder {
                assignments: vec![
                    TruckAssignment {
                        unit: Some(first),
                        route: None,
                        points: 1,
                    },
                    TruckAssignment {
                        unit: None,
                        route: Some(depot),
                        points: 1,
                    },
                ],
            },
        )
        .unwrap();
    state.rules.open_theatre = true;
    state.depot_owners.insert(depot, Side::Axis);
    state.prune_truck_assignments();
    assert_eq!(
        state.truck_assignments(Side::Allied),
        &[TruckAssignment {
            unit: Some(first),
            route: None,
            points: 1,
        }],
        "the lost depot's route assignment is dropped, the live formation kept"
    );
    assert!(state.log.events.iter().any(|event| matches!(
        event,
        Event::TruckOrder { side: Side::Allied, assignments, .. } if assignments.len() == 1
    )));
}

#[test]
fn observation_history_hides_the_other_sides_supply_and_truck_orders() {
    let mut state = GameState::new(compass_scenario(), 3);
    let enemy = state
        .units
        .values()
        .find(|u| u.side == Side::Axis && !u.eliminated())
        .unwrap()
        .id;
    state.log.push(Event::TruckOrder {
        turn: state.turn,
        side: Side::Axis,
        assignments: vec![TruckAssignment {
            unit: Some(enemy),
            route: None,
            points: 1,
        }],
    });
    state.log.push(Event::SupplyOrder {
        turn: state.turn,
        side: Side::Axis,
        units: vec![enemy],
    });
    let allied = state.observation(Side::Allied);
    assert!(
        !allied.recent_events.iter().any(|event| matches!(
            event,
            Event::TruckOrder { side: Side::Axis, .. }
                | Event::SupplyOrder { side: Side::Axis, .. }
        )),
        "the opponent's order events must not leak through recent_events"
    );
    let axis = state.observation(Side::Axis);
    assert!(axis.recent_events.iter().any(|event| matches!(
        event,
        Event::TruckOrder { side: Side::Axis, .. }
    )));
}

#[test]
fn a_formation_assignment_is_used_before_a_route_assignment() {
    let (mut state, depot, first, second) = allied_infantry_state(6);
    let far = truck_only_hexes(&state, depot);
    assert!(far.len() >= 2, "need two truck-only hexes");
    state.units.get_mut(&first).unwrap().hex = Some(far[0]);
    state.units.get_mut(&second).unwrap().hex = Some(far[1]);
    state.supply_orders.insert(Side::Allied, vec![second, first]);
    state.trucks.insert(Side::Allied, 2);
    state
        .apply(
            Side::Allied,
            &crate::action::Action::TruckOrder {
                assignments: vec![
                    TruckAssignment {
                        unit: None,
                        route: Some(depot),
                        points: 1,
                    },
                    TruckAssignment {
                        unit: Some(second),
                        route: None,
                        points: 1,
                    },
                ],
            },
        )
        .unwrap();
    state.run_supply();
    assert_eq!(
        state.units[&second].supply,
        SupplyStatus::InSupply
    );
    assert_eq!(
        state.units[&first].supply,
        SupplyStatus::InSupply,
        "Second's formation point leaves the route point for First"
    );
    assert_eq!(state.trucks[&Side::Allied], 0);
}

#[test]
fn truck_order_validation_rejects_bad_targets_and_over_allocation() {
    let (mut state, depot, first, _second) = allied_infantry_state(6);
    let error = state
        .apply(
            Side::Allied,
            &crate::action::Action::TruckOrder {
                assignments: vec![TruckAssignment {
                    unit: Some(first),
                    route: None,
                    points: 0,
                }],
            },
        )
        .unwrap_err();
    assert_eq!(error.code, crate::ActionErrorKind::InvalidAssignment);

    let error = state
        .apply(
            Side::Allied,
            &crate::action::Action::TruckOrder {
                assignments: vec![TruckAssignment {
                    unit: Some(first),
                    route: Some(depot),
                    points: 1,
                }],
            },
        )
        .unwrap_err();
    assert_eq!(error.code, crate::ActionErrorKind::InvalidAssignment);

    let error = state
        .apply(
            Side::Allied,
            &crate::action::Action::TruckOrder {
                assignments: vec![TruckAssignment {
                    unit: Some(9999),
                    route: None,
                    points: 1,
                }],
            },
        )
        .unwrap_err();
    assert_eq!(error.code, crate::ActionErrorKind::UnknownUnit);

    let pool = state.truck_pool_for(Side::Allied);
    let error = state
        .apply(
            Side::Allied,
            &crate::action::Action::TruckOrder {
                assignments: vec![TruckAssignment {
                    unit: None,
                    route: Some(depot),
                    points: pool + 1,
                }],
            },
        )
        .unwrap_err();
    assert_eq!(error.code, crate::ActionErrorKind::InvalidAssignment);
    assert!(
        error.message.contains("weekly pool"),
        "pool error should explain the limit: {}",
        error.message
    );

    let error = state
        .apply(
            Side::Allied,
            &crate::action::Action::TruckOrder {
                assignments: vec![TruckAssignment {
                    unit: None,
                    route: Some(Hex { q: 999, r: 999 }),
                    points: 1,
                }],
            },
        )
        .unwrap_err();
    assert_eq!(error.code, crate::ActionErrorKind::UnknownHex);

    let mut compass = GameState::new(compass_scenario(), 3);
    compass.active = Side::Allied;
    let enemy = compass
        .units
        .values()
        .find(|u| u.side == Side::Axis)
        .unwrap()
        .id;
    let error = compass
        .apply(
            Side::Allied,
            &crate::action::Action::TruckOrder {
                assignments: vec![TruckAssignment {
                    unit: Some(enemy),
                    route: None,
                    points: 1,
                }],
            },
        )
        .unwrap_err();
    assert_eq!(error.code, crate::ActionErrorKind::NotYourUnit);
}

#[test]
fn forecast_no_trucks_clears_after_a_truck_assignment() {
    let (mut state, depot, first, second) = allied_infantry_state(6);
    // Water for this week and next, so only stores are at stake.
    for unit in state.units.values_mut() {
        unit.water = 6;
    }
    state.units.remove(&second);
    let far = truck_only_hexes(&state, depot);
    let hex = *far.first().expect("a truck-only hex");
    state.units.get_mut(&first).unwrap().hex = Some(hex);
    state.supply_orders.insert(Side::Allied, vec![first]);

    let forecast = state.supply_forecast(Side::Allied);
    assert_eq!(forecast.len(), 1);
    assert_eq!(forecast[0].reason, SupplyShortageReason::NoTrucks);

    state
        .apply(
            Side::Allied,
            &crate::action::Action::TruckOrder {
                assignments: vec![TruckAssignment {
                    unit: Some(first),
                    route: None,
                    points: 1,
                }],
            },
        )
        .unwrap();
    assert!(
        state.supply_forecast(Side::Allied).is_empty(),
        "the assigned truck point covers the forecast"
    );
}

#[test]
fn an_unreachable_unit_is_reported_out_of_reach() {
    let (mut state, _depot, first, second) = allied_infantry_state(6);
    for depot in state.map.depots.clone() {
        state.depot_owners.insert(depot, Side::Axis);
    }
    state.supply_orders.insert(Side::Allied, vec![first]);
    state.run_supply();
    assert_eq!(state.units[&first].supply, SupplyStatus::OutOfSupply);
    let report = &state.supply_shortages[&Side::Allied];
    assert_eq!(
        report.iter().find(|s| s.unit == first).unwrap().reason,
        SupplyShortageReason::OutOfReach
    );
    assert_eq!(
        report.iter().find(|s| s.unit == second).unwrap().reason,
        SupplyShortageReason::NoOrder
    );
}

#[test]
fn observation_shows_depot_stock_trucks_and_shortage_costs() {
    let (mut state, depot, first, second) = allied_infantry_state(1);
    state.supply_orders.insert(Side::Allied, vec![second, first]);
    state.run_supply();
    state.weekly_attrition();
    let obs = state.observation(Side::Allied);
    assert_eq!(obs.supply.orders, vec![second, first]);
    assert_eq!(obs.supply.trucks_free, 6);
    assert_eq!(obs.supply.trucks_weekly, 6);
    state
        .apply(
            Side::Allied,
            &crate::action::Action::TruckOrder {
                assignments: vec![
                    TruckAssignment {
                        unit: Some(first),
                        route: None,
                        points: 1,
                    },
                    TruckAssignment {
                        unit: None,
                        route: Some(depot),
                        points: 2,
                    },
                ],
            },
        )
        .unwrap();
    let obs = state.observation(Side::Allied);
    assert_eq!(obs.supply.trucks_assigned, 3);
    assert_eq!(obs.supply.truck_assignments.len(), 2);
    assert_eq!(obs.supply.truck_assignments[0].unit, Some(first));
    assert_eq!(obs.supply.truck_assignments[1].route, Some(depot));
    assert!(obs.supply.truck_assignments[1].route_name.is_some());
    let stock = obs
        .supply
        .depots
        .iter()
        .find(|d| d.hex == depot)
        .expect("the owned depot is listed");
    assert_eq!(stock.stock, Stock::default());
    assert!(stock.capacity.total() > 0);
    let shortage = obs
        .supply
        .shortages_this_week
        .iter()
        .find(|s| s.unit == first)
        .expect("the unserved unit is reported");
    assert_eq!(shortage.reason, SupplyShortageReason::NoStock);
    assert_eq!(shortage.demand, 19);
}

#[test]
fn forecast_skips_units_that_withdraw_before_next_weeks_supply() {
    let (mut state, _depot, first, second) = allied_infantry_state(1);
    // Water for this week and next, so only stores are at stake.
    for unit in state.units.values_mut() {
        unit.water = 6;
    }
    state.supply_orders.insert(Side::Allied, vec![second, first]);
    state.rules.withdrawals.push(crate::campaign::Withdrawal {
        turn: state.turn + 1,
        side: Side::Allied,
        name: "Second".to_string(),
    });
    let forecast = state.supply_forecast(Side::Allied);
    assert!(
        forecast.is_empty(),
        "Second is gone before next week's supply, so First gets the stock: {forecast:?}"
    );
}

#[test]
fn forecast_is_empty_on_the_last_week() {
    let (mut state, _depot, _first, _second) = allied_infantry_state(6);
    state.turn_horizon = state.turn;
    assert!(state.supply_forecast(Side::Allied).is_empty());
}

#[test]
fn forecast_convoy_uses_the_median_die_across_a_month_roll() {
    let mut state = GameState::new(compass_scenario(), 3);
    state.turn = 4;
    let (year, month) = state.current_month();
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let expected = crate::charts::monthly_tonnage(next_year, next_month, 3).unwrap_or(0);
    assert_eq!(state.forecast_axis_tons(), expected);
}

#[test]
fn late_ob_split_reduces_the_parent_when_the_child_lands() {
    let mut state = GameState::new(crate::Scenario::by_id("campaign").unwrap(), 7);
    let (parent_id, before_max, before_strength) = {
        let parent = state
            .units
            .values()
            .find(|u| u.name == "6th Australian Division")
            .expect("6th Australian Division");
        (parent.id, parent.max_strength, parent.strength)
    };
    let child_strength = state
        .reinforcements
        .iter()
        .find(|(t, s)| *t == 9 && s.name == "19th Australian Bde")
        .map(|(_, s)| s.strength)
        .expect("19th Australian Bde arrival");
    let damaged = before_strength * 3 / 4;
    state.units.get_mut(&parent_id).unwrap().strength = damaged;
    state.turn = 9;
    state.place_reinforcements();
    let parent = state.units.get(&parent_id).unwrap();
    let child = state
        .units
        .values()
        .find(|u| u.name == "19th Australian Bde")
        .expect("child arrived");
    assert_eq!(parent.max_strength + child.max_strength, before_max);
    assert_eq!(parent.max_strength + child_strength, before_max);
    assert_eq!(parent.strength + child.strength, damaged, "split moves TOE, not creates it");
    let expected_child = ((u32::from(damaged) * u32::from(child_strength)
        + u32::from(before_max) / 2)
        / u32::from(before_max)) as u8;
    assert_eq!(child.strength, expected_child, "child inherits parent's loss ratio");
    assert_eq!(child.max_strength, child_strength);
    assert!(
        state.log.iter().any(|e| matches!(
            e,
            Event::Detached { parent: p, child: c, strength, .. }
                if *p == parent_id && *c == child.id && *strength == expected_child
        )),
        "the parent reduction is logged for replay views"
    );
}

#[test]
fn late_ob_split_eliminates_a_parent_left_at_zero() {
    let mut state = GameState::new(crate::Scenario::by_id("campaign").unwrap(), 7);
    let parent_id = state
        .units
        .values()
        .find(|u| u.name == "6th Australian Division")
        .expect("6th Australian Division")
        .id;
    state.units.get_mut(&parent_id).unwrap().strength = 0;
    state.turn = 9;
    state.place_reinforcements();
    let parent = state.units.get(&parent_id).unwrap();
    assert!(parent.eliminated(), "a parent left at zero is eliminated");
    assert!(parent.hex.is_none());
}

#[test]
fn late_ob_split_rows_come_from_each_parent() {
    let mut state = GameState::new(crate::Scenario::by_id("campaign").unwrap(), 7);
    state.turn = 48;
    state.place_reinforcements();
    let splits: Vec<crate::campaign::ObSplit> = state
        .rules
        .ob_splits
        .iter()
        .filter(|s| s.turn == 49 && s.child == "200th Rifle Regt")
        .cloned()
        .collect();
    assert_eq!(splits.len(), 2);
    let before: Vec<(String, u8, u16, u16, u8)> = splits
        .iter()
        .map(|split| {
            let parent = state
                .units
                .values()
                .find(|u| u.name == split.parent && !u.eliminated())
                .unwrap_or_else(|| panic!("missing parent {}", split.parent));
            (
                split.parent.clone(),
                parent.max_strength,
                parent.raw_off,
                parent.raw_def,
                parent.aa,
            )
        })
        .collect();
    state.turn = 49;
    state.place_reinforcements();
    let child = state
        .units
        .values()
        .find(|u| u.name == "200th Rifle Regt")
        .expect("200th Rifle Regt arrived");
    let total: u32 = splits.iter().map(|s| u32::from(s.strength)).sum();
    assert_eq!(u32::from(child.max_strength), total);
    for (split, (name, max, raw_off, raw_def, aa)) in splits.iter().zip(before) {
        let parent = state.units.values().find(|u| u.name == name).unwrap();
        assert_eq!(parent.max_strength, max - split.strength, "{name} max");
        assert_eq!(parent.raw_off, raw_off - split.raw_off, "{name} raw_off");
        assert_eq!(parent.raw_def, raw_def - split.raw_def, "{name} raw_def");
        assert_eq!(parent.aa, aa - split.aa, "{name} aa");
    }
}

#[test]
fn reinforcements_land_after_supply_and_must_then_be_ordered() {
    let mut state = GameState::new(crate::scenario::default_scenario(), 7);
    state.turn = 4;
    for side in [Side::Allied, Side::Axis] {
        let mut ids: Vec<UnitId> = state
            .units
            .values()
            .filter(|u| u.side == side && !u.eliminated())
            .map(|u| u.id)
            .collect();
        ids.sort_unstable();
        state.supply_orders.insert(side, ids);
    }
    state.begin_week();
    let arrived = state
        .units
        .values()
        .find(|u| u.name == "2nd Armoured Division")
        .expect("turn-4 reinforcement arrived");
    let id = arrived.id;
    assert_eq!(arrived.supply, SupplyStatus::InSupply, "lands after supply");
    assert!(
        !state.supply_orders[&Side::Allied].contains(&id),
        "arrival is not added to the standing order"
    );

    state.turn = 5;
    state.begin_week();
    assert_eq!(state.units[&id].supply, SupplyStatus::OutOfSupply);
    assert!(state.supply_shortages[&Side::Allied]
        .iter()
        .any(|s| s.unit == id && s.reason == SupplyShortageReason::NoOrder));
}

#[test]
fn each_scenario_opens_with_the_printed_initiative() {
    use crate::scenario::Scenario;
    for (id, holder) in [
        ("graziani", Side::Axis),
        ("campaign", Side::Axis),
        ("compass-full", Side::Axis),
        ("campaign-rommel", Side::Axis),
        ("desert-fox", Side::Axis),
        ("crusader", Side::Allied),
        ("el-alamein", Side::Axis),
        ("last-chance", Side::Axis),
        ("long-retreat", Side::Axis),
    ] {
        for seed in 0..8 {
            let scenario = Scenario::by_id(id).expect(id);
            let state = GameState::new(scenario, seed);
            assert_eq!(state.initiative, holder, "{id} seed {seed}");
        }
    }
}

#[test]
fn the_initiative_is_held_for_all_three_stages() {
    use crate::action::Action;
    for seed in 0..8 {
        let mut state = GameState::new(compass_scenario(), seed);
        state.turn = 2;
        state.begin_week();
        let holder = state.initiative;
        for stage in 1..=3 {
            assert_eq!(state.stage, stage);
            assert_eq!(state.active, holder);
            assert!(state.observation(holder).can_declare);
            state.apply(holder, &Action::EndTurn).unwrap();
            state.apply(holder.other(), &Action::EndTurn).unwrap();
        }
    }
}

#[test]
fn the_holder_may_move_last_and_then_first_again() {
    use crate::action::Action;
    let mut state = GameState::new(compass_scenario(), 1);
    let holder = state.initiative;
    let last = Action::DeclareInitiative { move_first: false };

    state.apply(holder, &last).unwrap();
    assert_eq!(state.active, holder.other());
    assert!(state.apply(holder.other(), &last).is_err(), "not the holder's choice twice");
    state.apply(holder.other(), &Action::EndTurn).unwrap();
    assert_eq!(state.active, holder);
    assert!(state.apply(holder, &last).is_err(), "already declared this stage");
    state.apply(holder, &Action::EndTurn).unwrap();

    assert_eq!(state.stage, 2);
    assert_eq!(state.active, holder, "two turns in a row");
    assert!(state.observation(holder).can_declare);
}

#[test]
fn initiative_ratings_follow_the_printed_chart() {
    use crate::charts::commonwealth_initiative;
    let ratings = [1, 42, 43, 90, 91, 111].map(commonwealth_initiative);
    assert_eq!(ratings, [3, 3, 4, 4, 5, 5]);

    // Italians alone: 1. Germans without Rommel: 3. Rommel: 6, or 3 while away.
    let mut state = GameState::new(compass_scenario(), 1);
    for unit in state.units.values_mut() {
        if unit.nationality == Nationality::German {
            unit.hex = None;
        }
    }
    assert_eq!(state.axis_initiative(25), 1);
    let german = state.units.values_mut().find(|u| u.side == Side::Axis).unwrap();
    german.nationality = Nationality::German;
    assert_eq!(state.axis_initiative(25), 3);
    let with_rommel: Vec<u8> = (0..400).map(|_| state.axis_initiative(26)).collect();
    assert!(with_rommel.iter().all(|&r| r == 6 || r == 3));
    assert!(with_rommel.contains(&3) && with_rommel.iter().filter(|&&r| r == 6).count() > 350);
}

#[test]
fn enemy_zones_cut_supply_lines_unless_friendly_units_hold_them() {
    let (mut state, depot, first, second) = allied_infantry_state(6);
    let desert = *truck_only_hexes(&state, depot)
        .iter()
        .find(|h| h.distance(depot) > 3)
        .expect("a desert hex well clear of the depot");
    let near = *truck_only_hexes(&state, depot)
        .iter()
        .find(|&&h| h != desert && h.distance(depot) > 3)
        .expect("a second desert hex");
    state.units.get_mut(&first).unwrap().hex = Some(desert);
    state.units.get_mut(&second).unwrap().hex = Some(near);
    state.supply_orders.insert(Side::Allied, vec![first, second]);
    assert!(state.depot_route_reaches(depot, desert, Side::Allied));

    // Three brigades that between them control every hex next to the depot.
    for (id, (q, r)) in [(10, (2, -1)), (11, (-1, -1)), (12, (-1, 2))] {
        let hex = Hex::new(depot.q + q, depot.r + r);
        let enemy = Unit::new(
            id,
            "Enemy",
            Side::Axis,
            Nationality::Italian,
            UnitType::Infantry,
            12,
            crate::unit::Organization::Brigade,
            0,
            hex,
        );
        state.units.insert(id, enemy);
    }
    let ring: Vec<Hex> = depot.neighbors().into_iter().filter(|&h| state.map.enterable(h)).collect();
    assert!(ring.iter().all(|&h| state.in_enemy_zoc(h, Side::Allied)));
    assert!(!state.depot_route_reaches(depot, desert, Side::Allied));
    state.run_supply();
    for shortage in &state.supply_shortages[&Side::Allied] {
        assert_eq!(shortage.reason, SupplyShortageReason::OutOfReach);
    }
    assert_eq!(state.supply_shortages[&Side::Allied].len(), 2);

    // §10.26: a friendly unit in each controlled hex keeps the line open.
    let held = ring.iter().copied().chain(ring.iter().flat_map(|h| h.neighbors()));
    let enemy_at: HashSet<Hex> = [10, 11, 12].iter().filter_map(|id| state.units[id].hex).collect();
    for (id, hex) in (20..).zip(held.filter(|h| !enemy_at.contains(h))) {
        let mut friend = state.units[&first].clone();
        friend.id = id;
        friend.hex = Some(hex);
        state.units.insert(id, friend);
    }
    assert!(state.depot_route_reaches(depot, desert, Side::Allied));
}

#[test]
fn an_enemy_held_hex_cuts_the_road_network() {
    let mut state = GameState::new(crate::scenario::default_scenario(), 3);
    state.units.clear();
    let depots = state.depots_of(Side::Allied);
    let network = |state: &GameState, depot| {
        state.network_trace(depot, &state.supply_blocked(Side::Allied))
    };
    let (depot, open) = depots
        .iter()
        .map(|&d| (d, network(&state, d)))
        .find(|(_, open)| open.len() > 1)
        .expect("a depot on the road");
    // Hold every road hex two from the depot.
    let cut: Vec<Hex> = open.iter().copied().filter(|h| h.distance(depot) == 2).collect();
    for (id, &hex) in (1..).zip(&cut) {
        let enemy = Unit::new(
            id,
            "Enemy",
            Side::Axis,
            Nationality::Italian,
            UnitType::Infantry,
            1,
            crate::unit::Organization::Battalion,
            0,
            hex,
        );
        state.units.insert(id, enemy);
    }
    let traced = network(&state, depot);
    assert!(traced.contains(&depot));
    assert!(traced.iter().all(|h| h.distance(depot) < 2));
}
