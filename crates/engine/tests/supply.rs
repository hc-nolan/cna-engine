//! Supply and water have to reach the units on week 1, or nothing else matters:
//! a starved unit runs dry, and a dry vehicle cannot move at all.

use cna_engine::action::Action;
use cna_engine::fog::Observation;
use cna_engine::unit::SupplyStatus;
use cna_engine::scenario::compass_scenario;
use cna_engine::side::Side;
use cna_engine::state::GameState;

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
fn most_units_are_in_supply_on_the_first_week() {
    let state = GameState::new(compass_scenario(), 3);
    for side in [Side::Axis, Side::Allied] {
        let (fed, all) = supply_counts(&state.observation(side));
        assert!(
            fed * 2 >= all,
            "{side:?} starts with only {fed} of {all} units in supply: depot stock is below \
             what the formation eats in a week, so every unit runs dry and the board freezes"
        );
    }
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
        u.water = 0;
    }

    let mut probe = GameState::new(compass_scenario(), 3);
    probe.active = Side::Axis;
    for u in probe.units.values_mut() {
        u.water = 0;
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
