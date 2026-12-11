//! Every scenario the engine claims to know must be playable from turn one:
//! a roster that stands on the map, one unit to a hex, and nothing already
//! destroyed before a player has moved.

use cna_engine::scenario::Scenario;
use cna_engine::{GameState, Side};
use std::collections::HashSet;

#[test]
fn every_scenario_builds() {
    for id in Scenario::ids() {
        let scenario = Scenario::by_id(id).unwrap_or_else(|| panic!("{id} is listed but unknown"));
        assert_eq!(
            scenario.id, *id,
            "the id is the contract every record depends on"
        );
        assert!(!scenario.units.is_empty(), "{id} deploys no units");
        assert!(
            !scenario.map.objectives.is_empty(),
            "{id} has no victory objectives, so the game is decided by nothing"
        );
        assert!(
            !scenario.map.depots_of(Side::Allied).is_empty()
                && !scenario.map.depots_of(Side::Axis).is_empty(),
            "{id} leaves one side without a supply source"
        );

        let state = GameState::new(scenario, 7);
        for side in [Side::Allied, Side::Axis] {
            assert!(
                state.units.values().any(|u| u.side == side && !u.eliminated()),
                "{id} gives {side} nothing to play with"
            );
        }
    }
}

/// The later groups were transcribed onto a map where one unit to a hex is the
/// rule. `compass` predates it — it is a reduced teaching setup whose roster
/// every existing record depends on — so it is exempt, not fixed under us.
#[test]
fn transcribed_scenarios_put_one_unit_in_a_hex() {
    for id in ["desert-fox", "crusader", "el-alamein"] {
        let scenario = Scenario::by_id(id).unwrap();
        let mut seen = HashSet::new();
        for unit in &scenario.units {
            let hex = cna_engine::Hex::from_offset(unit.row, unit.col);
            assert!(seen.insert(hex), "{id}: {} shares a hex", unit.name);
            assert!(
                scenario
                    .map
                    .get(hex)
                    .map(|m| m.terrain.passable())
                    .unwrap_or(false),
                "{id}: {} is standing in the sea",
                unit.name
            );
        }
    }
}

/// Week one runs the supply phase, and an out-of-supply unit loses a strength
/// point — so a one-point counter placed out of reach dies before either player
/// has ordered anything. That is the setup deciding the game, not the player.
#[test]
fn no_scenario_destroys_a_unit_before_turn_one() {
    for id in Scenario::ids() {
        let scenario = Scenario::by_id(id).unwrap();
        let state = GameState::new(scenario, 7);
        for unit in state.units.values().filter(|u| u.eliminated()) {
            panic!(
                "{id}: {} died in the opening supply phase, before either player moved",
                unit.name
            );
        }
    }
}
