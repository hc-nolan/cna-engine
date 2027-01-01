//! Limited intelligence (§3.6): enemy counters are public, their contents not.

use cna_engine::{Action, GameState, Scenario, Side, UnitType};

fn compass() -> GameState {
    GameState::new(Scenario::by_id("compass").unwrap(), 7)
}

#[test]
fn every_enemy_counter_is_listed_with_its_face_only() {
    let state = compass();
    let side = state.active;
    let enemies = state
        .units
        .values()
        .filter(|u| u.side != side && !u.eliminated() && u.hex.is_some())
        .count();

    let obs = state.observation(side);

    assert!(obs.units.iter().all(|u| u.side == side));
    assert_eq!(obs.enemy.len(), enemies);
    let face = serde_json::to_value(&obs.enemy[0]).unwrap();
    let mut keys: Vec<&str> = face.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["hex", "id", "kind", "name", "nationality", "organization", "side"]);
}

#[test]
fn recon_reports_strength_within_two_and_keeps_the_report() {
    let mut state = compass();
    let side = state.active;
    let squadron = state
        .units
        .values()
        .find(|u| u.side == side && u.kind == UnitType::Air && u.missions > 0)
        .expect("an air squadron with a sortie")
        .id;
    let target = state
        .units
        .values()
        .find(|u| u.side != side && u.kind != UnitType::Air && u.hex.is_some())
        .unwrap()
        .clone();

    state
        .apply(side, &Action::AirRecon { squadron, target: target.hex.unwrap() })
        .unwrap();
    let report = |state: &GameState| {
        state
            .observation(side)
            .enemy
            .iter()
            .find(|u| u.id == target.id)
            .unwrap()
            .sighting
            .expect("a sighting")
    };
    let first = report(&state);
    assert!(first.strength.abs_diff(target.strength) <= 2);
    assert_eq!(first.turn, state.turn);

    // A report is what was seen then, not a standing watch on the unit.
    state.units.get_mut(&target.id).unwrap().strength = 0;
    assert_eq!(report(&state), first);

    let other = if side == Side::Axis { Side::Allied } else { Side::Axis };
    assert!(state.observation(other).enemy.iter().all(|u| u.sighting.is_none()));
}
