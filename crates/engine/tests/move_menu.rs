//! The observation's move menu is a promise: every path it offers is legal.
//! If that stops being true, agents go back to guessing geometry and the
//! refusal rate returns to two-thirds of all orders.

use cna_engine::action::Action;
use cna_engine::scenario::compass_scenario;
use cna_engine::side::Side;
use cna_engine::state::GameState;

#[test]
fn every_offered_path_is_accepted() {
    let mut state = GameState::new(compass_scenario(), 3);
    let mut offered = 0;
    for side in [Side::Axis, Side::Allied] {
        // The menu is per side; the engine only accepts orders from the active one.
        state.active = side;
        for entry in &state.observation(side).moves {
            for option in &entry.options {
                offered += 1;
                let action = Action::Move {
                    unit: entry.unit,
                    path: option.path.clone(),
                };
                // A fresh state per attempt: applying one move changes occupancy.
                let mut probe = GameState::new(compass_scenario(), 3);
                probe.active = side;
                probe
                    .apply(side, &action)
                    .unwrap_or_else(|e| panic!("offered path for unit {} was refused: {e}", entry.unit));
            }
        }
    }
    assert!(
        offered >= 5,
        "expected a menu worth choosing from at the opening, got {offered}"
    );
}
