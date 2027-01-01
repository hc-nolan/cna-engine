use super::*;
use super::combat::{actual_strength, toe_losses, Retreat, RetreatCause};
use crate::{default_scenario, Phase};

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
    let over = state.move_options(allied);
    assert!(over.iter().all(|o| o.dp == o.cp - 3), "§8.16: breaking off past the CPA costs DP");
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

/// A lone Axis unit in open desert with an Allied one beside it, and one Axis
/// dump due east (+q) of it. Returns the state, the Axis unit and both hexes.
fn assaulted() -> (GameState, UnitId, Hex, Hex) {
    let (mut state, allied, axis) = neighbours();
    state.units.retain(|id, _| *id == allied || *id == axis);
    state.map = crate::map::Map::new_grid(21, 21);
    state.map.fill_terrain(0..21, 0..21, Terrain::Desert);
    state.depot_owners.clear();
    state.forward_dumps.clear();
    let at = Hex::from_offset(10, 10);
    let enemy = Hex::new(at.q - 1, at.r);
    state.units.get_mut(&axis).unwrap().hex = Some(at);
    state.units.get_mut(&allied).unwrap().hex = Some(enemy);
    let dump = Hex::new(at.q + 6, at.r);
    let capacity = GameState::forward_dump_capacity(Terrain::Desert);
    state.forward_dumps.insert(dump, ForwardDump { side: Side::Axis, capacity });
    (state, axis, at, enemy)
}

/// Fill `hexes` with copies of `id`, as neighbours of its own side.
fn crowd(state: &mut GameState, id: UnitId, hexes: impl IntoIterator<Item = Hex>) {
    for hex in hexes {
        let mut unit = state.units[&id].clone();
        unit.id = state.next_unit_id;
        unit.hex = Some(hex);
        state.next_unit_id += 1;
        state.units.insert(unit.id, unit);
    }
}

#[test]
fn a_garrison_in_a_major_city_ignores_retreats() {
    let (mut state, axis, at, enemy) = assaulted();
    state.map.cities.push((at, 2));
    let retreat = state.plan_retreat(axis, enemy, 3, RetreatCause::Combat);
    assert!(retreat.path.is_empty());
    assert_eq!(retreat.short, 0);
}

#[test]
fn a_retreat_that_reaches_a_major_city_ends_there() {
    let (mut state, axis, at, enemy) = assaulted();
    let city = Hex::new(at.q + 1, at.r);
    state.map.cities.push((city, 2));
    let retreat = state.plan_retreat(axis, enemy, 3, RetreatCause::Combat);
    assert_eq!((retreat.path, retreat.short), (vec![city], 0));
}

#[test]
fn a_fort_shifts_the_assault_by_one_more_than_its_level_on_top_of_terrain() {
    let (mut state, _, at, _) = assaulted();
    state.map.set_terrain(10, 10, Terrain::Rough);
    assert_eq!(state.terrain_shift(at), 2);
    state.map.add_fort(at, 1);
    assert_eq!(state.terrain_shift(at), 4);
}

#[test]
fn a_fort_does_not_excuse_a_retreat() {
    let (mut state, axis, at, enemy) = assaulted();
    state.map.add_fort(at, 2);
    let retreat = state.plan_retreat(axis, enemy, 3, RetreatCause::Combat);
    assert_eq!(retreat.path.len(), 3);
}

#[test]
fn a_retreat_heads_away_from_the_enemy_to_the_nearest_dump() {
    let (mut state, axis, at, enemy) = assaulted();
    let before = state.units[&axis].clone();
    let retreat = state.plan_retreat(axis, enemy, 3, RetreatCause::Combat);
    let east: Vec<Hex> = (1..=3).map(|n| Hex::new(at.q + n, at.r)).collect();
    assert_eq!(retreat, Retreat { path: east.clone(), cp: 12, short: 0 });

    // §15.82, §49.13: it costs CP, and vehicles burn fuel.
    state.retreat_unit(axis, &retreat);
    let after = &state.units[&axis];
    assert_eq!(after.hex, east.last().copied());
    assert_eq!(after.movement, before.movement - 12);
    assert_eq!(after.fuel, before.fuel - before.fuel_for(12));
    let steps = state.log.events.iter().filter(|e| matches!(e, Event::Retreat { .. }));
    assert_eq!(steps.count(), 3);
}

#[test]
fn a_hemmed_in_unit_stands_for_every_hex_it_cannot_retreat() {
    let (mut state, axis, at, enemy) = assaulted();
    crowd(&mut state, axis, at.neighbors().into_iter().filter(|&h| h != enemy));
    let retreat = state.plan_retreat(axis, enemy, 1, RetreatCause::Combat);
    assert!(retreat.path.is_empty());
    assert_eq!(retreat.short, 1);

    // With room for one hex of three, it goes one and stands for two.
    let (mut state, axis, at, enemy) = assaulted();
    let ring = (0..21)
        .flat_map(|row| (0..21).map(move |col| Hex::from_offset(row, col)))
        .filter(|h| h.distance(at) == 2);
    crowd(&mut state, axis, ring.collect::<Vec<_>>());
    let retreat = state.plan_retreat(axis, enemy, 3, RetreatCause::Combat);
    assert_eq!((retreat.path.len(), retreat.short), (1, 2));
}

#[test]
fn a_retreat_avoids_enemy_zones_of_control() {
    let (mut state, axis, at, enemy) = assaulted();
    let allied = state.units.values().find(|u| u.side == Side::Allied).unwrap().id;
    // A second division two hexes behind controls every hex between.
    crowd(&mut state, allied, [Hex::new(at.q + 2, at.r)]);
    let retreat = state.plan_retreat(axis, enemy, 1, RetreatCause::Combat);
    assert!(retreat.path.iter().all(|&h| !state.in_enemy_zoc(h, Side::Axis)));
    assert!(!retreat.path.contains(&Hex::new(at.q + 1, at.r)));

    // A battalion controls nothing (§10.11), nor does a spent unit (§10.15).
    let behind = state.next_unit_id - 1;
    let east = Hex::new(at.q + 1, at.r);
    assert!(state.in_enemy_zoc(east, Side::Axis));
    state.units.get_mut(&behind).unwrap().organization = Organization::Battalion;
    assert!(!state.in_enemy_zoc(east, Side::Axis));
    let unit = state.units.get_mut(&behind).unwrap();
    unit.organization = Organization::Division;
    unit.raw_def = 9;
    assert!(!state.in_enemy_zoc(east, Side::Axis));
}

#[test]
fn a_vehicle_that_cannot_move_stands() {
    let (mut state, axis, _, enemy) = assaulted();
    state.units.get_mut(&axis).unwrap().fuel = 0;
    assert_eq!(state.plan_retreat(axis, enemy, 2, RetreatCause::Combat).short, 2);
    let (mut state, axis, _, enemy) = assaulted();
    state.units.get_mut(&axis).unwrap().dry = true;
    assert_eq!(state.plan_retreat(axis, enemy, 2, RetreatCause::Combat).short, 2);
}

/// Attack a boxed-in defender under many seeds: a retreat result costs it 10% a
/// hex and never removes it from the map.
#[test]
fn a_boxed_in_defender_survives_a_retreat_result() {
    let (mut base, axis, at, enemy) = assaulted();
    crowd(&mut base, axis, at.neighbors().into_iter().filter(|&h| h != enemy));
    let allied = base.units.values().find(|u| u.side == Side::Allied).unwrap().id;
    let mut stood = 0;
    for seed in 0..200 {
        let mut state = base.clone();
        state.rng = Rng::new(seed);
        state.resolve_attack(allied, axis, &[]);
        let Some(Event::Attack { result, defender_losses, .. }) = state.log.events.last() else {
            panic!("no attack logged");
        };
        assert_eq!(state.units[&axis].hex, Some(at), "{result}");
        if result.contains("stood") {
            stood += 1;
            let tenth = base.units[&axis].strength / 10;
            assert!(defender_losses.unwrap() >= tenth, "{result}");
        }
    }
    assert!(stood > 0, "no seed gave a retreat");
}

#[test]
fn cp_spent_retreating_counts_against_the_same_stage() {
    let (mut state, _, _) = neighbours();
    let second = state.active.other();
    let id = state.units.values().find(|u| u.side == second && u.hex.is_some()).unwrap().id;
    state.units.get_mut(&id).unwrap().movement = 3;
    state.end_side_turn();
    assert_eq!(state.active, second);
    assert_eq!(state.units[&id].movement, 3, "§6.14: one allowance per stage");
    state.end_side_turn();
    assert_eq!(state.units[&id].movement, state.units[&id].movement_allowance);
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

fn unit(state: &mut GameState, id: UnitId) -> &mut Unit {
    state.units.get_mut(&id).unwrap()
}

/// An Allied infantry unit on the move, away from everyone.
fn walker() -> (GameState, Side, UnitId) {
    let mut state = GameState::new(default_scenario(), 13);
    let side = state.active;
    let id = state
        .units
        .values()
        .filter(|u| u.side == side && u.kind == UnitType::Infantry)
        .map(|u| u.id)
        .min()
        .unwrap();
    (state, side, id)
}

#[test]
fn every_cp_over_the_allowance_earns_a_disorganization_point() {
    let (mut state, _, id) = walker();
    let u = unit(&mut state, id);
    u.spend_cp(8);
    assert_eq!((u.movement, u.cohesion), (2, 0));
    u.spend_cp(5);
    assert_eq!((u.movement, u.overrun, u.cohesion), (0, 3, -3));
}

#[test]
fn a_cpa_of_ten_stops_at_fifteen_of_its_own_accord() {
    let (mut state, _, id) = walker();
    let u = unit(&mut state, id);
    assert_eq!(u.voluntary_cp(), Some(15));
    u.spend_cp(12);
    assert_eq!(u.voluntary_cp(), Some(3));
    assert!(u.may_spend(3, 1) && !u.may_spend(4, 1));
    // §52.52: dry infantry may not exceed the CPA at all.
    u.dry = true;
    assert_eq!(u.voluntary_cp(), Some(0));
}

#[test]
fn a_vehicle_unit_has_no_cap_until_disorganized() {
    let (mut state, allied, _) = neighbours();
    let u = unit(&mut state, allied);
    assert_eq!(u.voluntary_cp(), None);
    u.cohesion = -25;
    u.movement = 0;
    assert!(u.may_spend(5, 5), "§6.26: one action may jump past -26");
    u.cohesion = -26;
    assert!(!u.may_spend(1, 1));
}

#[test]
fn the_move_menu_offers_overruns_only_within_the_cap() {
    let (mut state, _, id) = walker();
    unit(&mut state, id).movement = 0;
    let options = state.move_options(id);
    assert!(!options.is_empty());
    assert!(options.iter().all(|o| o.dp == o.cp && o.cp <= 5));
    let option = options[0].clone();
    state.resolve_move(id, &option.path);
    assert_eq!(u32::from(state.units[&id].overrun), option.dp);
    assert_eq!(i32::from(state.units[&id].cohesion), -(option.dp as i32));
}

/// Axis attacks the Allied unit beside it.
fn assault(setup: impl FnOnce(&mut GameState, UnitId, UnitId)) -> (GameState, UnitId, UnitId) {
    let (mut state, allied, axis) = neighbours();
    for id in [allied, axis] {
        let u = unit(&mut state, id);
        u.ammo = u.ammo_capacity;
    }
    setup(&mut state, allied, axis);
    state.resolve_attack(axis, allied, &[]);
    (state, allied, axis)
}

#[test]
fn the_defender_pays_three_cp_once_a_segment() {
    let (mut state, allied, axis) = assault(|state, allied, axis| {
        // Evenly matched, so §11.27's discount does not apply.
        let raw = state.units[&allied].raw_def;
        unit(state, axis).raw_off = raw;
        unit(state, allied).morale = -3;
    });
    let spent = |state: &GameState| {
        let u = &state.units[&allied];
        u.movement_allowance - u.movement
    };
    assert_eq!(state.units[&axis].movement_allowance - state.units[&axis].movement, 5);
    assert_eq!(state.units[&allied].defence_cp, 3);
    let after_one = spent(&state);
    assert!(after_one >= 3, "three to defend, and more if it retreated");
    let u = unit(&mut state, allied);
    u.ammo = u.ammo_capacity;
    state.end_side_turn();
    assert_eq!(state.units[&allied].defence_cp, 0);
}

#[test]
fn a_badly_outmatched_defender_pays_one_cp() {
    let (state, allied, _) = assault(|state, allied, axis| {
        unit(state, axis).raw_off = 1;
        unit(state, allied).raw_def = 200;
    });
    assert_eq!(state.units[&allied].defence_cp, 1);
}

#[test]
fn a_unit_at_minus_seventeen_surrenders_when_assaulted() {
    let (state, allied, axis) = assault(|state, allied, _| unit(state, allied).cohesion = -17);
    assert!(state.units[&allied].eliminated());
    assert_eq!(state.units[&axis].cohesion, 3, "§6.24: the hex was vacated");
}

#[test]
fn losing_thirty_per_cent_in_an_assault_earns_three_dp() {
    let mut hit = 0;
    for seed in 0..60 {
        let (state, allied, axis) = assault(|state, allied, axis| {
            state.rng = Rng::new(seed);
            let u = unit(state, axis);
            u.raw_off = u16::from(u.max_strength);
            unit(state, allied).raw_def = 200;
        });
        let (a, d) = (&state.units[&axis], &state.units[&allied]);
        let before = neighbours().0.units[&axis].strength;
        let heavy = u32::from(before - a.strength) * 10 >= u32::from(before) * 3;
        if a.eliminated() {
            continue;
        }
        hit += u32::from(heavy);
        let vacated = d.hex != neighbours().0.units[&allied].hex;
        assert_eq!(a.cohesion, i16::from(vacated) * 3 - i16::from(heavy) * 3, "seed {seed}");
    }
    assert!(hit > 0, "no seed reached 30%");
}

#[test]
fn a_disorganized_unit_surrenders_to_an_enemy_moving_adjacent() {
    let (mut state, allied, axis) = neighbours();
    let beside = state.units[&axis].hex.unwrap();
    unit(&mut state, axis).cohesion = -26;
    assert!(state.move_options(axis).is_empty());
    let here = state.units[&allied].hex.unwrap();
    state.resolve_move(allied, &[beside, here]);
    assert!(state.units[&axis].eliminated());
}

#[test]
fn a_stage_without_cp_earns_five_rp_up_to_zero() {
    let (mut state, _, id) = walker();
    unit(&mut state, id).cohesion = -7;
    state.end_side_turn();
    state.end_side_turn();
    assert_eq!(state.units[&id].cohesion, -2);
    state.end_side_turn();
    state.end_side_turn();
    assert_eq!(state.units[&id].cohesion, 0);
}

#[test]
fn an_unfed_italian_battalion_at_minus_ten_is_disorganized() {
    let (mut state, _, id) = walker();
    let u = unit(&mut state, id);
    u.cohesion = -10;
    u.unfed = true;
    assert!(u.disorganized());
    assert_eq!(u.voluntary_cp(), Some(u32::from(u.movement)));
    u.unfed = false;
    assert!(!u.disorganized() && u.cohesion == -10);
}

fn reload(state: &mut GameState, ids: &[UnitId]) {
    for &id in ids {
        let u = unit(state, id);
        u.ammo = u.ammo_capacity;
    }
}

/// The Axis to move, its unit beside an Allied one in open desert and a second
/// Axis unit four hexes from that enemy. Returns both Axis units and the Allied.
fn engagement() -> (GameState, UnitId, UnitId, UnitId) {
    let (mut state, axis, at, _) = assaulted();
    let allied = *state.units.keys().find(|&&id| id != axis).unwrap();
    let far = state.next_unit_id;
    crowd(&mut state, axis, [Hex::new(at.q + 3, at.r)]);
    state.active = Side::Axis;
    state.reset_stage();
    reload(&mut state, &[axis, far, allied]);
    (state, axis, far, allied)
}

fn attack(state: &mut GameState, attacker: UnitId, target: UnitId) {
    reload(state, &[attacker, target]);
    let action = Action::Attack { attacker, target, air_support: vec![] };
    state.apply(Side::Axis, &action).unwrap();
}

#[test]
fn combat_halts_units_more_than_two_hexes_from_the_enemy() {
    let (mut state, axis, far, allied) = engagement();
    assert!(!state.move_options(far).is_empty());
    attack(&mut state, axis, allied);
    assert_eq!(state.phase, Phase::Combat);
    assert!(state.units[&far].halted);
    assert!(state.move_options(far).is_empty());
    assert!(!state.units[&axis].halted, "beside the enemy, so free to move again");
    let path = state.move_options(axis)[0].path.clone();
    let step = Action::Move { unit: far, path: path.clone() };
    let refused = state.apply(Side::Axis, &step).unwrap_err();
    assert_eq!(refused.code, ActionErrorKind::Halted);
    state.apply(Side::Axis, &Action::Move { unit: axis, path }).unwrap();
    assert_eq!(state.phase, Phase::Movement);

    state.apply(Side::Axis, &Action::EndTurn).unwrap();
    assert!(!state.units[&far].halted);
}

#[test]
fn a_unit_may_attack_the_same_enemy_again_in_a_later_segment() {
    let (mut state, axis, _, allied) = engagement();
    attack(&mut state, axis, allied);
    let beside = state.units[&allied].hex.is_some_and(|h| {
        h.distance(state.units[&axis].hex.unwrap()) == 1
    });
    if !beside {
        // It retreated; bring it back to be attacked again.
        let at = state.units[&axis].hex.unwrap();
        unit(&mut state, allied).hex = Some(Hex::new(at.q - 1, at.r));
    }
    let before = state.units[&axis].movement;
    attack(&mut state, axis, allied);
    assert_eq!(state.units[&axis].movement, before - 5);
}

#[test]
fn a_second_assault_on_a_unit_is_a_new_segment() {
    let (mut state, axis, far, allied) = engagement();
    let at = state.units[&axis].hex.unwrap();
    let target = state.units[&allied].hex.unwrap();
    let second = target
        .neighbors()
        .into_iter()
        .find(|&h| h != at && h.distance(at) == 1)
        .unwrap();
    unit(&mut state, far).hex = Some(second);
    attack(&mut state, axis, allied);
    unit(&mut state, allied).hex = Some(target);
    let before = state.units[&allied].movement;
    attack(&mut state, far, allied);
    assert!(!state.units[&axis].has_attacked, "the first segment is over");
    assert!(state.units[&allied].movement < before, "it pays to defend again");
}

#[test]
fn a_barrage_neither_uses_the_targets_ammunition_nor_forces_surrender() {
    // Errata §50.12: only an assault captures a unit without ammunition.
    for carried in [0, 1] {
        let (state, allied, _) = assault(|state, allied, axis| {
            unit(state, axis).kind = UnitType::Artillery;
            unit(state, allied).ammo = carried;
            unit(state, allied).strength = 100;
        });
        assert!(!state.units[&allied].eliminated());
        assert_eq!(state.units[&allied].ammo, carried);
    }
}

#[test]
fn artillery_defends_an_assault_at_half_its_barrage_load() {
    let (state, allied, _) = assault(|state, allied, _| {
        let u = unit(state, allied);
        u.kind = UnitType::Artillery;
        u.strength = 100;
        u.max_strength = 100;
        u.ammo_rate = 400;
        u.ammo_capacity = 400;
        u.ammo = 400;
    });
    assert_eq!(state.units[&allied].ammo, 200);
}

/// `assaulted`, with Axis to act and `steps` hexes of clear water between them.
fn facing(steps: i16) -> (GameState, UnitId, UnitId, Hex, Hex) {
    let (mut state, axis, at, enemy) = assaulted();
    let allied = state.units.values().find(|u| u.id != axis).unwrap().id;
    let at = Hex::new(at.q + steps - 1, at.r);
    state.units.get_mut(&axis).unwrap().hex = Some(at);
    state.active = Side::Axis;
    state.declaring = false;
    (state, axis, allied, at, enemy)
}

fn march(unit: UnitId, path: &[Hex]) -> Action {
    Action::Move { unit, path: path.to_vec() }
}

fn refusal(state: &GameState, action: &Action) -> Option<ActionErrorKind> {
    state.validate(state.active, action).err().map(|e| e.code)
}

#[test]
fn a_unit_stops_on_entering_an_enemy_zone() {
    let (mut state, axis, _, at, enemy) = facing(3);
    let near = Hex::new(at.q - 1, at.r);
    let contact = Hex::new(at.q - 2, at.r);
    assert_eq!(contact.distance(enemy), 1);
    let beyond = Hex::new(contact.q, contact.r - 1);
    assert_eq!(
        refusal(&state, &march(axis, &[at, near, contact, beyond])),
        Some(ActionErrorKind::ZoneOfControl)
    );
    state.apply(Side::Axis, &march(axis, &[at, near, contact])).unwrap();
    assert!(state.units[&axis].zoc_stopped);
    assert_eq!(
        refusal(&state, &march(axis, &[contact, near])),
        Some(ActionErrorKind::ZoneOfControl)
    );
    assert!(state.move_options(axis).is_empty());
}

#[test]
fn leaving_contact_costs_two_cp_and_may_not_reach_another_zone() {
    let (mut state, axis, _, at, enemy) = facing(1);
    let other = at.neighbors().into_iter().find(|h| h.distance(enemy) == 1).unwrap();
    assert_eq!(
        refusal(&state, &march(axis, &[at, other])),
        Some(ActionErrorKind::ZoneOfControl)
    );
    // §10.24: unless the enemy has just left it.
    state.vacated.push(other);
    assert_eq!(refusal(&state, &march(axis, &[at, other])), None);

    let before = state.units[&axis].movement;
    let clear = Hex::new(at.q + 1, at.r);
    state.apply(Side::Axis, &march(axis, &[at, clear])).unwrap();
    let cost = state.map.entry_cost(clear, true);
    assert_eq!(state.units[&axis].movement, before - cost - 2);
}

#[test]
fn a_held_enemy_must_be_attacked_before_the_turn_ends() {
    let (mut state, axis, allied, ..) = facing(1);
    assert_eq!(
        state.must_attack(Side::Axis),
        vec![MustAttack { hex: state.units[&allied].hex.unwrap(), target: allied, units: vec![axis], attackers: vec![axis] }]
    );
    assert_eq!(refusal(&state, &Action::EndTurn), Some(ActionErrorKind::MustAttack));
    let attack = Action::Attack { attacker: axis, target: allied, air_support: Vec::new() };
    state.apply(Side::Axis, &attack).unwrap();
    assert!(state.must_attack(Side::Axis).is_empty());
    assert_eq!(refusal(&state, &Action::EndTurn), None);
}

#[test]
fn a_unit_that_cannot_attack_retreats_three_hexes_and_disorganizes() {
    let (mut state, axis, _, _, enemy) = facing(1);
    state.units.get_mut(&axis).unwrap().dry = true;
    state.units.get_mut(&axis).unwrap().kind = UnitType::Infantry;
    state.apply(Side::Axis, &Action::EndTurn).unwrap();
    let unit = &state.units[&axis];
    assert_eq!(unit.hex.unwrap().distance(enemy), 4);
    assert!(unit.cohesion <= -3);
}

#[test]
fn an_attack_owed_and_not_made_is_settled_by_a_forced_end() {
    let (mut state, axis, _, _, enemy) = facing(1);
    state.apply(Side::Axis, &Action::ForceEndTurn).unwrap();
    assert_eq!(state.units[&axis].hex.unwrap().distance(enemy), 4);
}

#[test]
fn a_retreat_for_want_of_an_attack_cut_short_by_terrain_costs_losses() {
    let (mut state, axis, _, at, enemy) = facing(1);
    let ring: Vec<Hex> = at.neighbors().into_iter().filter(|&h| h != enemy).collect();
    for hex in ring {
        let (row, col) = hex.to_offset();
        state.map.set_terrain(row, col, Terrain::Sea);
    }
    let unit = state.units.get_mut(&axis).unwrap();
    unit.ammo = 0;
    unit.strength = 10;
    state.apply(Side::Axis, &Action::EndTurn).unwrap();
    let unit = &state.units[&axis];
    assert_eq!(unit.hex, Some(at));
    assert_eq!(unit.strength, 7);
    assert!(unit.cohesion <= -3);
}

#[test]
fn a_retreat_for_want_of_an_attack_forced_into_enemy_zones_surrenders() {
    let (mut state, axis, allied, at, _) = facing(1);
    state.units.get_mut(&axis).unwrap().ammo = 0;
    let behind: Vec<Hex> = (0..21)
        .flat_map(|row| (0..21).map(move |col| Hex::from_offset(row, col)))
        .filter(|h| h.distance(at) == 2)
        .collect();
    crowd(&mut state, allied, behind);
    state.apply(Side::Axis, &Action::EndTurn).unwrap();
    assert!(state.units[&axis].eliminated());
}

#[test]
fn a_barrage_holds_off_only_if_heavy_enough() {
    let (mut state, axis, allied, at, _) = facing(1);
    let gun = state.next_unit_id;
    crowd(&mut state, axis, [Hex::new(at.q + 1, at.r - 1)]);
    let unit = state.units.get_mut(&gun).unwrap();
    unit.kind = UnitType::Artillery;
    unit.raw_barrage = 30;
    state.units.get_mut(&allied).unwrap().line_battalions = 4;
    // Three Actual Points cannot hold off four battalions.
    assert_eq!(state.must_attack(Side::Axis)[0].attackers, vec![axis]);
    state.units.get_mut(&gun).unwrap().raw_barrage = 40;
    assert_eq!(state.must_attack(Side::Axis)[0].attackers, vec![axis, gun]);
    let barrage = Action::Attack { attacker: gun, target: allied, air_support: Vec::new() };
    state.apply(Side::Axis, &barrage).unwrap();
    if !state.units[&allied].eliminated() {
        assert!(state.must_attack(Side::Axis).is_empty());
    }
}

#[test]
fn lone_artillery_and_empty_ammunition_boxes_owe_and_exert_nothing() {
    let (mut state, axis, allied, at, _) = facing(1);
    state.units.get_mut(&axis).unwrap().kind = UnitType::Artillery;
    assert!(state.must_attack(Side::Axis).is_empty());
    assert!(state.in_enemy_zoc(at, Side::Axis));
    state.units.get_mut(&allied).unwrap().ammo = 0;
    assert!(!state.in_enemy_zoc(at, Side::Axis));
}

#[test]
fn ammunition_left_behind_does_not_open_an_enemy_zone() {
    let (mut state, axis, _, at, _) = facing(2);
    let into = Hex::new(at.q - 1, at.r);
    let capacity = GameState::forward_dump_capacity(Terrain::Desert);
    state.forward_dumps.insert(at, ForwardDump { side: Side::Axis, capacity });
    state.depot_stock.insert(at, Stock { ammo: 50, ..Stock::default() });
    state.units.get_mut(&axis).unwrap().ammo = 0;
    assert_eq!(
        refusal(&state, &march(axis, &[at, into])),
        Some(ActionErrorKind::ZoneOfControl)
    );
}

#[test]
fn a_retreat_for_want_of_an_attack_releases_the_engaged_enemy() {
    let (mut state, axis, allied, ..) = facing(1);
    for id in [axis, allied] {
        state.units.get_mut(&id).unwrap().contact = true;
    }
    state.apply(Side::Axis, &Action::ForceEndTurn).unwrap();
    assert!(!state.units[&allied].contact);
}

impl GameState {
    pub(crate) fn occupied_by_any(&self, hex: Hex) -> bool {
        self.units.values().any(|u| u.hex == Some(hex))
    }
}

/// A friendly ground unit of `of`'s side put next to it, both on open desert
/// with nobody else near.
fn friends() -> (GameState, UnitId, UnitId) {
    let mut state = GameState::new(default_scenario(), 7);
    let side = state.active;
    let mut ids: Vec<UnitId> = state
        .units
        .values()
        .filter(|u| u.side == side && u.kind.is_mobile())
        .map(|u| u.id)
        .collect();
    ids.sort_unstable();
    let (a, b) = (ids[0], ids[1]);
    let here = state.units[&a].hex.unwrap();
    for unit in state.units.values_mut() {
        if unit.id != a && unit.id != b {
            unit.hex = None;
        }
    }
    for hex in here.neighbors().into_iter().chain([here]) {
        state.map.get_mut(hex).unwrap().terrain = Terrain::Clear;
        state.map.roads.retain(|&h| h != hex);
        state.map.cities.retain(|&(h, _)| h != hex);
    }
    let there = here.neighbors()[0];
    state.units.get_mut(&b).unwrap().hex = Some(there);
    (state, a, b)
}

#[test]
fn a_unit_joins_a_friend_within_the_stacking_limit() {
    let (mut state, a, b) = friends();
    let side = state.active;
    let (from, to) = (state.units[&a].hex.unwrap(), state.units[&b].hex.unwrap());
    let order = Action::Move { unit: a, path: vec![from, to] };
    state.units.get_mut(&a).unwrap().organization = Organization::Division;
    state.units.get_mut(&b).unwrap().organization = Organization::Brigade;
    let refused = state.validate(side, &order).unwrap_err();
    assert!(refused.message.contains("at most 6"), "{refused}");
    assert!(state.move_options(a).iter().all(|o| o.to != to));

    state.units.get_mut(&b).unwrap().organization = Organization::Battalion;
    state.apply(side, &order).unwrap();
    assert_eq!(state.units[&a].hex, state.units[&b].hex);
}

#[test]
fn a_unit_moves_through_a_full_hex() {
    let (mut state, a, b) = friends();
    let side = state.active;
    for id in [a, b] {
        state.units.get_mut(&id).unwrap().organization = Organization::Division;
    }
    let (from, through) = (state.units[&a].hex.unwrap(), state.units[&b].hex.unwrap());
    let beyond = through
        .neighbors()
        .into_iter()
        .find(|h| h.distance(from) == 2)
        .unwrap();
    state.map.get_mut(beyond).unwrap().terrain = Terrain::Clear;
    let order = Action::Move { unit: a, path: vec![from, through, beyond] };
    state.apply(side, &order).unwrap();
    assert_eq!(state.units[&a].hex, Some(beyond));
}

#[test]
fn a_crowded_road_gives_no_road_benefit() {
    let (mut state, a, b) = friends();
    let road = state.units[&b].hex.unwrap();
    state.map.get_mut(road).unwrap().terrain = Terrain::Road;
    for id in [a, b] {
        state.units.get_mut(&id).unwrap().organization = Organization::Brigade;
    }
    assert_eq!(state.step_cost(&state.units[&a], road), 1);
    state.units.get_mut(&b).unwrap().organization = Organization::Division;
    assert_eq!(state.step_cost(&state.units[&a], road), Terrain::Clear.move_cost(true));
}

#[test]
fn two_stacked_battalions_exert_a_zone_of_control() {
    let (mut state, a, b) = friends();
    let side = state.units[&a].side;
    let hex = state.units[&a].hex.unwrap();
    for id in [a, b] {
        let unit = state.units.get_mut(&id).unwrap();
        unit.organization = Organization::Battalion;
        unit.raw_def = 10;
        unit.strength = unit.max_strength;
    }
    let next = state.units[&b].hex.unwrap();
    assert!(!state.in_enemy_zoc(next, side.other()), "one battalion exerts none");
    state.units.get_mut(&b).unwrap().hex = Some(hex);
    assert!(state.in_enemy_zoc(next, side.other()));
}

/// Two Allied brigades beside one Axis division, ready to fight.
fn two_on_one() -> (GameState, UnitId, UnitId, UnitId) {
    let (mut state, a, b) = friends();
    let side = state.active;
    let hex = state.units[&b].hex.unwrap();
    let enemy = GameState::new(default_scenario(), 7)
        .units
        .values()
        .filter(|u| u.side != side && u.kind != UnitType::Air)
        .map(|u| u.id)
        .min()
        .unwrap();
    let from = state.units[&a].hex.unwrap();
    // `b` joins `a`, and the enemy takes the hex `b` left.
    state.units.get_mut(&b).unwrap().hex = Some(from);
    state.units.get_mut(&enemy).unwrap().hex = Some(hex);
    for id in [a, b, enemy] {
        let unit = state.units.get_mut(&id).unwrap();
        unit.kind = UnitType::Infantry;
        unit.organization = Organization::Brigade;
        unit.strength = 10;
        unit.max_strength = 10;
        unit.raw_off = 100;
        unit.raw_def = 100;
        unit.ammo_rate = 10;
        unit.sync_fuel();
        unit.ammo = unit.ammo_capacity;
    }
    (state, a, b, enemy)
}

fn assault_on(state: &GameState, enemy: UnitId, units: &[(UnitId, Option<u8>)]) -> Action {
    Action::Assault {
        assaults: vec![Assault {
            hex: state.units[&enemy].hex.unwrap(),
            attackers: units.iter().map(|&(unit, toe)| Commitment { unit, toe }).collect(),
            air_support: Vec::new(),
        }],
    }
}

#[test]
fn losses_wait_for_the_player_who_has_a_choice() {
    let mut asked = 0;
    for seed in 0..40 {
        let (mut state, a, b, enemy) = two_on_one();
        state.rng = Rng::new(seed);
        let side = state.active;
        state.apply(side, &assault_on(&state, enemy, &[(a, None), (b, None)])).unwrap();
        let Some(request) = state.loss_request().cloned() else {
            continue;
        };
        asked += 1;
        // The lone defender has nothing to choose; only the attacker is asked.
        assert_eq!(request.side, side);
        assert_eq!(state.to_act(), side);
        assert!(state.apply(side, &Action::EndTurn).is_err());
        let none = Action::AllocateLosses { losses: Vec::new() };
        assert!(state.apply(side, &none).is_err());
        let all = request.units.iter().map(|u| ToeLoss { unit: u.unit, toe: u.toe }).collect();
        assert!(state.apply(side, &Action::AllocateLosses { losses: all }).is_err());
        let losses = request.proportional();
        state.apply(side, &Action::AllocateLosses { losses: losses.clone() }).unwrap();
        assert!(state.loss_request().is_none());
        for loss in losses {
            assert_eq!(state.units[&loss.unit].strength, 10 - loss.toe);
        }
    }
    assert!(asked > 0, "no seed cost the attacker anything");
}

#[test]
fn under_half_the_toe_is_a_probe() {
    let (mut state, a, b, enemy) = two_on_one();
    let side = state.active;
    state.apply(side, &assault_on(&state, enemy, &[(a, Some(4)), (b, Some(4))])).unwrap();
    while let Some(request) = state.loss_request().cloned() {
        let losses = request.proportional();
        state.apply(request.side, &Action::AllocateLosses { losses }).unwrap();
    }
    assert_eq!(state.units[&a].attack_cp, 2);
    assert!(!state.units[&enemy].contact);
    assert!(state.log.events.iter().any(|e| matches!(e, Event::Attack { result, .. } if result.contains("probe"))));
}

#[test]
fn a_full_assault_costs_every_unit_in_the_hex_five_cp() {
    let (mut state, a, b, enemy) = two_on_one();
    let side = state.active;
    state.apply(side, &assault_on(&state, enemy, &[(a, None)])).unwrap();
    assert_eq!(state.units[&a].attack_cp, 5);
    assert_eq!(state.units[&b].attack_cp, 5, "§11.25");
}

#[test]
fn a_hex_is_assaulted_once_in_a_segment() {
    let (state, a, b, enemy) = two_on_one();
    let hex = state.units[&enemy].hex.unwrap();
    let one = |unit| Assault { hex, attackers: vec![Commitment { unit, toe: None }], air_support: Vec::new() };
    let twice = Action::Assault { assaults: vec![one(a), one(b)] };
    assert!(state.validate(state.active, &twice).is_err());
}

#[test]
fn proportional_losses_take_no_more_than_owed() {
    let request = LossRequest {
        side: Side::Axis,
        hex: Hex::new(0, 0),
        points: 25,
        units: vec![
            Absorber { unit: 1, toe: 10, raw: 100 },
            Absorber { unit: 2, toe: 5, raw: 35 },
            Absorber { unit: 3, toe: 4, raw: 0 },
        ],
    };
    let losses = request.proportional();
    let raw: u32 = losses.iter().map(|l| u32::from(l.toe) * if l.unit == 1 { 10 } else { 7 }).sum();
    assert!(raw >= 25 && raw < 35, "{losses:?}");
    assert!(losses.iter().all(|l| l.unit != 3));
}

#[test]
fn a_second_attack_needs_the_cp_for_it() {
    let (mut state, a, _, enemy) = two_on_one();
    let side = state.active;
    let unit = state.units.get_mut(&a).unwrap();
    unit.movement_allowance = 10;
    unit.movement = 0;
    unit.overrun = 4;
    // One CP past the allowance is left: enough for nothing but what was paid.
    unit.attack_cp = 5;
    unit.has_attacked = true;
    state.phase = Phase::Combat;
    let err = state.validate(side, &assault_on(&state, enemy, &[(a, None)])).unwrap_err();
    assert_eq!(err.code, ActionErrorKind::NotEnoughMovement);
}

#[test]
fn a_split_rounds_ammunition_once() {
    let (mut state, a, _, _) = two_on_one();
    let side = state.active;
    let from = state.units[&a].hex.unwrap();
    let enemies: Vec<Hex> = from.neighbors().into_iter().take(2).collect();
    let mut foes: Vec<UnitId> = state
        .units
        .values()
        .filter(|u| u.side != side && u.kind != UnitType::Air)
        .map(|u| u.id)
        .collect();
    foes.sort_unstable();
    for (&id, &hex) in foes.iter().zip(&enemies) {
        state.units.get_mut(&id).unwrap().hex = Some(hex);
    }
    let unit = state.units.get_mut(&a).unwrap();
    unit.ammo_rate = 3;
    unit.sync_fuel();
    unit.ammo = 3;
    let split = Action::Assault {
        assaults: enemies
            .iter()
            .map(|&hex| Assault {
                hex,
                attackers: vec![Commitment { unit: a, toe: Some(5) }],
                air_support: Vec::new(),
            })
            .collect(),
    };
    state.validate(side, &split).unwrap();
}

#[test]
fn a_unit_with_only_probe_cp_still_owes_the_attack() {
    let (mut state, a, b, enemy) = two_on_one();
    let side = state.active;
    state.units.get_mut(&b).unwrap().hex = None;
    let unit = state.units.get_mut(&a).unwrap();
    unit.movement_allowance = 10;
    unit.movement = 0;
    unit.overrun = 3;
    let owed = state.must_attack(side);
    assert_eq!(owed.len(), 1, "the enemy {enemy} is in contact");
    assert_eq!(owed[0].attackers, vec![a]);
}
