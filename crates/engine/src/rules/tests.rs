use super::*;
use super::combat::{actual_strength, toe_losses};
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
