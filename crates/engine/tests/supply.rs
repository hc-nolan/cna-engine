//! Supply and water have to reach the units on week 1, or nothing else matters:
//! a starved unit runs dry, and a dry vehicle cannot move at all. The opening
//! week deploys with full stocks; later weeks depend on the side's supply order.

use cna_engine::supply::{ConvoyMix, Resource, Stock};
use cna_engine::action::Action;
use cna_engine::fog::Observation;
use cna_engine::unit::SupplyStatus;
use cna_engine::scenario::compass_scenario;
use cna_engine::side::Side;
use cna_engine::state::GameState;
use cna_engine::{ActionErrorKind, Event, Hex, SupplyShortageReason, TruckAssignment};

fn supply_counts(obs: &Observation) -> (usize, usize) {
    let mut fed = 0;
    let mut all = 0;
    for u in &obs.units {
        all += 1;
        if u.supply == SupplyStatus::InSupply {
            fed += 1;
        }
    }
    (fed, all)
}

#[test]
fn the_opening_week_deploys_all_units_in_supply() {
    let state = GameState::new(compass_scenario(), 3);
    for side in [Side::Axis, Side::Allied] {
        let (fed, all) = supply_counts(&state.observation(side));
        assert_eq!(fed, all, "{side:?} deployed {fed} of {all} units in supply");
    }
}

#[test]
fn supply_order_is_standing_and_the_observation_forecasts_shortages() {
    let mut state = GameState::new(compass_scenario(), 3);
    state.active = Side::Allied;
    let obs = state.observation(Side::Allied);
    assert!(obs.supply.orders.is_empty(), "no order at the start");
    assert!(
        obs.supply
            .shortages_next_week
            .iter()
            .any(|s| s.reason == SupplyShortageReason::NoOrder),
        "without an order, week 2's shortages must be forecast"
    );

    let mut ids: Vec<u16> = state
        .units
        .values()
        .filter(|u| u.side == Side::Allied && !u.eliminated())
        .map(|u| u.id)
        .collect();
    ids.sort_unstable();
    state
        .apply(Side::Allied, &Action::SupplyOrder { units: ids.clone() })
        .unwrap();
    let obs = state.observation(Side::Allied);
    assert_eq!(obs.supply.orders, ids, "the order is echoed until replaced");
    assert!(
        obs.supply
            .shortages_next_week
            .iter()
            .all(|s| s.reason != SupplyShortageReason::NoOrder),
        "listing the units removes the no-order forecast"
    );
}

#[test]
fn supply_order_rejects_an_enemy_unit() {
    let mut state = GameState::new(compass_scenario(), 3);
    state.active = Side::Allied;
    let enemy = state
        .units
        .values()
        .find(|u| u.side == Side::Axis)
        .unwrap()
        .id;
    assert!(state
        .apply(Side::Allied, &Action::SupplyOrder { units: vec![enemy] })
        .is_err());
}

#[test]
fn dry_infantry_may_still_move_but_a_dry_vehicle_may_not() {
    // §52.4-5: waterless vehicles cannot move; waterless infantry can (it loses
    // the assault and defends at half strength instead).
    let mut state = GameState::new(compass_scenario(), 3);
    state.active = Side::Axis;

    let obs = state.observation(Side::Axis);
    let entry = obs
        .moves
        .iter()
        .find(|m| !m.options.is_empty())
        .expect("at least one Axis unit should have somewhere to go");
    let unit = entry.unit;

    for u in state.units.values_mut() {
        u.dry = true;
    }

    let mut probe = GameState::new(compass_scenario(), 3);
    probe.active = Side::Axis;
    for u in probe.units.values_mut() {
        u.dry = true;
    }
    let opt = entry.options[0].clone();
    let act = Action::Move {
        unit,
        path: opt.path.clone(),
    };
    let mobile = probe.units[&unit].kind.is_mobile();
    let result = probe.apply(Side::Axis, &act);
    if mobile {
        assert!(result.is_err(), "a waterless vehicle moved");
    } else {
        assert!(
            result.is_ok(),
            "a waterless infantry unit was refused: {result:?}"
        );
    }
}

#[test]
fn a_supply_order_lasts_across_weeks_without_being_resent() {
    let mut state = GameState::new(compass_scenario(), 3);
    let side = Side::Allied;
    let mut ids: Vec<u16> = state
        .units
        .values()
        .filter(|u| u.side == side && !u.eliminated())
        .map(|u| u.id)
        .collect();
    ids.sort_unstable();
    if state.active != side {
        let active = state.active;
        state.apply(active, &Action::EndTurn).unwrap();
    }
    assert_eq!(state.active, side);
    state
        .apply(side, &Action::SupplyOrder { units: ids.clone() })
        .unwrap();
    while state.turn == 1 {
        let active = state.active;
        state.apply(active, &Action::EndTurn).unwrap();
    }
    let obs = state.observation(side);
    assert_eq!(obs.supply.orders, ids, "the standing order survived the week");
    assert!(
        obs.supply
            .shortages_this_week
            .iter()
            .all(|s| s.reason != SupplyShortageReason::NoOrder),
        "ordered units are not reported as having no order"
    );
}

#[test]
fn supply_order_errors_name_the_offending_unit() {
    let mut state = GameState::new(compass_scenario(), 3);
    state.active = Side::Allied;
    let enemy = state
        .units
        .values()
        .find(|u| u.side == Side::Axis)
        .unwrap()
        .id;
    let error = state
        .apply(
            Side::Allied,
            &Action::SupplyOrder {
                units: vec![enemy],
            },
        )
        .unwrap_err();
    assert_eq!(error.code, ActionErrorKind::NotYourUnit);
    assert!(
        error.message.contains(&enemy.to_string()),
        "enemy error should name unit {enemy}: {}",
        error.message
    );
    let error = state
        .apply(Side::Allied, &Action::SupplyOrder { units: vec![9999] })
        .unwrap_err();
    assert_eq!(error.code, ActionErrorKind::UnknownUnit);
    assert!(
        error.message.contains("9999"),
        "unknown-unit error should name the id: {}",
        error.message
    );
}

#[test]
fn a_supply_order_drops_eliminated_own_units() {
    let mut state = GameState::new(compass_scenario(), 3);
    state.active = Side::Allied;
    let mut own: Vec<u16> = state
        .units
        .values()
        .filter(|u| u.side == Side::Allied && !u.eliminated())
        .map(|u| u.id)
        .collect();
    own.sort_unstable();
    let dead = own[0];
    let live = own[1];
    state.units.get_mut(&dead).unwrap().hex = None;
    state
        .apply(
            Side::Allied,
            &Action::SupplyOrder {
                units: vec![dead, live],
            },
        )
        .expect("a dead own unit is dropped, not a refusal");
    assert_eq!(state.observation(Side::Allied).supply.orders, vec![live]);
}

#[test]
fn truck_order_is_standing_and_checked_against_the_pool() {
    let mut state = GameState::new(compass_scenario(), 3);
    let side = Side::Allied;
    state.active = side;
    let own = state
        .units
        .values()
        .filter(|u| u.side == side && !u.eliminated())
        .map(|u| u.id)
        .min()
        .unwrap();
    let enemy = state
        .units
        .values()
        .find(|u| u.side == Side::Axis)
        .unwrap()
        .id;
    state
        .apply(
            side,
            &Action::TruckOrder {
                assignments: vec![TruckAssignment {
                    unit: Some(own),
                    route: None,
                    points: 1,
                }],
            },
        )
        .expect("an own formation assignment is legal");
    let obs = state.observation(side);
    assert_eq!(obs.supply.truck_assignments.len(), 1);
    assert_eq!(obs.supply.truck_assignments[0].unit, Some(own));
    assert_eq!(obs.supply.truck_assignments[0].points, 1);
    assert_eq!(obs.supply.trucks_assigned, 1);

    let error = state
        .apply(
            side,
            &Action::TruckOrder {
                assignments: vec![TruckAssignment {
                    unit: Some(enemy),
                    route: None,
                    points: 1,
                }],
            },
        )
        .unwrap_err();
    assert_eq!(error.code, ActionErrorKind::NotYourUnit);

    let error = state
        .apply(
            side,
            &Action::TruckOrder {
                assignments: vec![TruckAssignment {
                    unit: Some(own),
                    route: None,
                    points: obs.supply.trucks_weekly + 1,
                }],
            },
        )
        .unwrap_err();
    assert_eq!(error.code, ActionErrorKind::InvalidAssignment);

    while state.turn == 1 {
        let active = state.active;
        state.apply(active, &Action::EndTurn).unwrap();
    }
    let obs = state.observation(side);
    assert_eq!(
        obs.supply.truck_assignments.len(),
        1,
        "the standing truck order survived the week"
    );
    assert_eq!(obs.supply.truck_assignments[0].unit, Some(own));
}

/// Minimum motorized truck CP from `from` to `to`, matching the engine's
/// `truck_reach` cost model.
fn cp_from_depot(state: &GameState, from: Hex, to: Hex) -> u32 {
    use std::cmp::Reverse;
    use std::collections::{BinaryHeap, HashMap};
    let mut best: HashMap<Hex, u32> = HashMap::from([(from, 0)]);
    let mut heap = BinaryHeap::new();
    let (r0, c0) = from.to_offset();
    heap.push(Reverse((0u32, r0, c0)));
    while let Some(Reverse((cp, row, col))) = heap.pop() {
        let hex = Hex::from_offset(row, col);
        if cp > *best.get(&hex).unwrap_or(&u32::MAX) {
            continue;
        }
        if hex == to {
            return cp;
        }
        for next in hex.neighbors() {
            if !state.map.enterable(next) {
                continue;
            }
            let cost = u32::from(state.map.entry_cost(next, true));
            if cost == u32::from(u8::MAX) {
                continue;
            }
            let total = cp + cost;
            if total < *best.get(&next).unwrap_or(&u32::MAX) {
                best.insert(next, total);
                let (nr, nc) = next.to_offset();
                heap.push(Reverse((total, nr, nc)));
            }
        }
    }
    best.get(&to).copied().unwrap_or(u32::MAX)
}

fn place_ground_unit_on_free_neighbour(state: &mut GameState, side: Side, depot: Hex) -> u16 {
    let target = depot
        .neighbors()
        .into_iter()
        .find(|&hex| {
            state.map.enterable(hex)
                && state.map.standable(hex)
                && state.depot_owner(hex).is_none()
                && !state.units.values().any(|u| u.hex == Some(hex))
        })
        .expect("a free land hex beside the depot");
    let unit = state
        .units
        .values_mut()
        .find(|u| u.side == side && !u.eliminated() && u.kind != cna_engine::UnitType::Air)
        .expect("a ground unit");
    let id = unit.id;
    unit.hex = Some(target);
    id
}

#[test]
fn build_and_stock_a_forward_dump_then_lose_it_when_overrun() {
    let mut state = GameState::new(compass_scenario(), 3);
    let side = Side::Allied;
    state.active = side;
    let depot = state.depots_of(side)[0];
    let builder = place_ground_unit_on_free_neighbour(&mut state, side, depot);
    let dump_hex = state.units[&builder].hex.unwrap();
    let source_stock = state
        .observation(side)
        .supply
        .depots
        .iter()
        .find(|d| d.hex == depot)
        .expect("source depot in observation")
        .stock
        .stores;
    assert!(source_stock >= 20, "compass depots start stocked");

    state
        .apply(side, &Action::BuildDump { unit: builder })
        .expect("a ground unit can build a dump on its free hex");
    let obs = state.observation(side);
    let dump = obs
        .supply
        .depots
        .iter()
        .find(|d| d.hex == dump_hex)
        .expect("forward dump in the observation");
    assert!(dump.forward);
    assert_eq!(dump.stock, Stock::default());
    assert!(dump.capacity.stores > 0);
    assert!(obs.depots.iter().any(|d| d.hex == dump_hex && d.forward));

    state
        .apply(
            side,
            &Action::StockDump {
                from: depot,
                to: dump_hex,
                points: 12,
                resource: Resource::Stores,
            },
        )
        .expect("stock moves from an owned depot into the dump");
    let obs = state.observation(side);
    assert_eq!(
        obs.supply
            .depots
            .iter()
            .find(|d| d.hex == dump_hex)
            .unwrap()
            .stock
            .stores,
        12
    );
    assert_eq!(
        obs.supply
            .depots
            .iter()
            .find(|d| d.hex == depot)
            .unwrap()
            .stock
            .stores,
        source_stock - 12
    );

    // The other side does not see the dump until a unit is close enough.
    let far = state
        .map
        .hexes
        .iter()
        .map(|cell| cell.hex)
        .filter(|&hex| state.map.enterable(hex))
        .max_by_key(|&hex| hex.distance(dump_hex))
        .expect("a far map hex");
    for unit in state.units.values_mut().filter(|u| u.side == Side::Axis) {
        unit.hex = Some(far);
    }
    let enemy_view = state.observation(Side::Axis);
    assert!(
        enemy_view.depots.iter().all(|d| d.hex != dump_hex),
        "the enemy should not see an out-of-sight dump"
    );
    assert!(
        !enemy_view.recent_events.iter().any(|event| matches!(
            event,
            Event::DumpBuilt { .. } | Event::DumpStocked { .. } | Event::DumpStock { .. }
        )),
        "the enemy should not see dump events"
    );

    // An enemy ground unit on the dump's hex overruns it at the end of a turn.
    state.active = Side::Axis;
    let enemy = state
        .units
        .values_mut()
        .find(|u| u.side == Side::Axis && !u.eliminated() && u.kind != cna_engine::UnitType::Air)
        .expect("an Axis ground unit");
    enemy.hex = Some(dump_hex);
    // Companies exert no zone of control, so no attack is owed (§10.11).
    for unit in state.units.values_mut().filter(|u| u.side == Side::Allied) {
        unit.organization = cna_engine::unit::Organization::Company;
    }
    let events = state
        .apply(Side::Axis, &Action::EndTurn)
        .expect("end turn");
    assert!(events.iter().any(|event| matches!(
        event,
        Event::DumpLost {
            side: Side::Allied,
            by: Side::Axis,
            hex,
            stock: Stock { stores: 12, .. },
            ..
        } if *hex == dump_hex
    )));
    let obs = state.observation(side);
    assert!(
        obs.supply.depots.iter().all(|d| d.hex != dump_hex),
        "the overrun dump is gone from the observation"
    );
}

#[test]
fn forward_dump_actions_validate_targets_and_stock() {
    let mut state = GameState::new(compass_scenario(), 3);
    let side = Side::Allied;
    state.active = side;
    let depot = state.depots_of(side)[0];

    // A depot hex already has a depot.
    let ground = place_ground_unit_on_free_neighbour(&mut state, side, depot);
    state.units.get_mut(&ground).unwrap().hex = Some(depot);
    let error = state
        .apply(side, &Action::BuildDump { unit: ground })
        .unwrap_err();
    assert_eq!(error.code, ActionErrorKind::InvalidDump);

    let air = state
        .units
        .values()
        .find(|u| u.side == side && u.kind == cna_engine::UnitType::Air)
        .map(|u| u.id);
    if let Some(air) = air {
        let error = state
            .apply(side, &Action::BuildDump { unit: air })
            .unwrap_err();
        assert_eq!(error.code, ActionErrorKind::InvalidDump);
    }

    // Pick a free land hex beyond foot haul from every depot so the unit has to
    // draw from the forward dump, not the port beside it.
    let depots = state.depots_of(side);
    let dump_hex = state
        .map
        .hexes
        .iter()
        .map(|cell| cell.hex)
        .filter(|&hex| {
            state.map.enterable(hex)
                && state.map.standable(hex)
                && !state.map.get(hex).unwrap().terrain.is_road_network()
                && state.depot_owner(hex).is_none()
                && !state.units.values().any(|u| u.hex == Some(hex))
        })
        .filter(|&hex| {
            let nearest = depots
                .iter()
                .map(|&depot| cp_from_depot(&state, depot, hex))
                .min()
                .unwrap_or(u32::MAX);
            (16..=60).contains(&nearest)
        })
        .max_by_key(|&hex| {
            depots
                .iter()
                .map(|&depot| cp_from_depot(&state, depot, hex))
                .min()
                .unwrap_or(u32::MAX)
        })
        .expect("a free hex beyond foot haul but within truck reach");
    let builder = state
        .units
        .values_mut()
        .find(|u| u.side == side && !u.eliminated() && u.kind != cna_engine::UnitType::Air)
        .map(|unit| {
            unit.hex = Some(dump_hex);
            unit.id
        })
        .expect("a ground unit");
    state
        .apply(side, &Action::BuildDump { unit: builder })
        .unwrap();

    let error = state
        .apply(
            side,
            &Action::StockDump {
                from: depot,
                to: dump_hex,
                points: 0,
                resource: Resource::Stores,
            },
        )
        .unwrap_err();
    assert_eq!(error.code, ActionErrorKind::InvalidDump);
    let error = state
        .apply(
            side,
            &Action::StockDump {
                from: depot,
                to: depot,
                points: 5,
                resource: Resource::Stores,
            },
        )
        .unwrap_err();
    assert_eq!(error.code, ActionErrorKind::InvalidDump);
    let other_depot = state.depots_of(side)[1];
    let error = state
        .apply(
            side,
            &Action::StockDump {
                from: depot,
                to: other_depot,
                points: 5,
                resource: Resource::Stores,
            },
        )
        .unwrap_err();
    assert_eq!(error.code, ActionErrorKind::InvalidDump);

    // A dump far beyond the side's truck budget cannot be stocked from a far port.
    let obs = state.observation(side);
    let dump_capacity = obs
        .supply
        .depots
        .iter()
        .find(|d| d.hex == dump_hex)
        .unwrap()
        .capacity
        .stores;
    if let Some(far_depot) = obs.supply.depots.iter().find(|d| {
        !d.forward && d.stock.stores > 0 && cp_from_depot(&state, d.hex, dump_hex) > 60
    }) {
        let error = state
            .apply(
                side,
                &Action::StockDump {
                    from: far_depot.hex,
                    to: dump_hex,
                    points: 1,
                    resource: Resource::Stores,
                },
            )
            .unwrap_err();
        assert_eq!(error.code, ActionErrorKind::InvalidDump);
        assert!(error.message.contains("out of reach"), "{}", error.message);
    }

    // A transfer beyond the dump's capacity is refused.
    if let Some(huge) = obs
        .supply
        .depots
        .iter()
        .filter(|d| !d.forward && d.stock.stores > dump_capacity)
        .max_by_key(|d| d.stock.stores)
    {
        let error = state
            .apply(
                side,
                &Action::StockDump {
                    from: huge.hex,
                    to: dump_hex,
                    points: dump_capacity + 1,
                    resource: Resource::Stores,
                },
            )
            .unwrap_err();
        assert_eq!(error.code, ActionErrorKind::InvalidDump);
        assert!(error.message.contains("stores points"), "{}", error.message);
    }

    // Stock moved into the dump survives the weekly replenishment and feeds a unit on it.
    let source = depots
        .iter()
        .copied()
        .min_by_key(|&hex| cp_from_depot(&state, hex, dump_hex))
        .expect("a nearby owned depot");
    // A week's stores for the builder, at four a TOE point.
    let ration = state.units[&builder].stores_draw();
    state
        .apply(
            side,
            &Action::StockDump {
                from: source,
                to: dump_hex,
                points: ration,
                resource: Resource::Stores,
            },
        )
        .unwrap();
    state
        .apply(
            side,
            &Action::StockDump {
                from: source,
                to: dump_hex,
                points: state.units[&builder].stage_water(true) * 3,
                resource: Resource::Water,
            },
        )
        .unwrap();
    state.units.get_mut(&builder).unwrap().hex = Some(dump_hex);
    state
        .apply(side, &Action::SupplyOrder { units: vec![builder] })
        .unwrap();
    state.active = Side::Allied;
    while state.turn == 1 {
        let active = state.active;
        state.apply(active, &Action::EndTurn).unwrap();
    }
    let obs = state.observation(side);
    let dump = obs
        .supply
        .depots
        .iter()
        .find(|d| d.hex == dump_hex)
        .expect("dump survives replenishment");
    assert!(dump.stock.stores < ration, "the unit drew supply from the dump");
    assert_eq!(state.units[&builder].supply, SupplyStatus::InSupply);
}

#[test]
fn the_convoy_mix_is_an_axis_only_standing_order() {
    let mut state = GameState::new(compass_scenario(), 3);
    let mix = ConvoyMix {
        ammo_percent: 10,
        fuel_percent: 70,
        stores_percent: 20,
    };
    let order = Action::ConvoyOrder { mix };
    state.active = Side::Allied;
    assert!(state.apply(Side::Allied, &order).is_err());
    state.active = Side::Axis;
    let short = ConvoyMix { stores_percent: 19, ..mix };
    assert!(state
        .apply(Side::Axis, &Action::ConvoyOrder { mix: short })
        .is_err());
    state.apply(Side::Axis, &order).expect("a legal mix");
    assert_eq!(state.observation(Side::Axis).supply.convoy_mix, Some(mix));
    assert_eq!(state.observation(Side::Allied).supply.convoy_mix, None);
}

#[test]
fn depots_hold_the_four_commodities_apart() {
    let mut state = GameState::new(compass_scenario(), 3);
    // Before its first convoy the Axis has only what its wells give.
    for d in state.observation(Side::Axis).supply.depots {
        assert_eq!((d.stock.ammo, d.stock.fuel, d.stock.stores), (0, 0, 0));
    }
    let allied = state.observation(Side::Allied).supply.depots;
    for resource in Resource::ALL {
        assert!(
            allied.iter().any(|d| d.stock[resource] > 0),
            "no {resource}"
        );
    }
    state.active = Side::Axis;
    let mix = ConvoyMix {
        ammo_percent: 30,
        fuel_percent: 30,
        stores_percent: 40,
    };
    state.apply(Side::Axis, &Action::ConvoyOrder { mix }).unwrap();
    while state.turn == 1 {
        let active = state.active;
        state.apply(active, &Action::EndTurn).unwrap();
    }
    let axis = state.observation(Side::Axis).supply.depots;
    for resource in Resource::ALL {
        assert!(axis.iter().any(|d| d.stock[resource] > 0), "no {resource}");
    }
}
