//! A full campaign is 111 Game-Turns. Before spending a night of model calls on
//! one, walk the engine through all of it with every order declined: no panics,
//! no month that silently stops delivering convoys, no side that quietly starves
//! to immobility halfway down the map.

use cna_engine::action::Action;
use cna_engine::fog::Observation;
use cna_engine::scenario::{campaign_rommel_scenario, campaign_scenario, Scenario};
use cna_engine::side::Side;
use cna_engine::state::GameState;
use cna_engine::unit::SupplyStatus;

const CAMPAIGN_TURNS: u32 = 111;

fn fed_units(obs: &Observation) -> (usize, usize) {
    let (mut fed, mut all) = (0, 0);
    for u in &obs.units {
        all += 1;
        if u.supply == SupplyStatus::InSupply {
            fed += 1;
        }
    }
    (fed, all)
}

#[test]
fn a_full_campaign_runs_to_the_last_turn() {
    runs_to_the_last_turn(campaign_scenario(), CAMPAIGN_TURNS);
}

#[test]
fn the_campaign_from_rommel_runs_to_the_last_turn() {
    runs_to_the_last_turn(campaign_rommel_scenario(), 86);
}

fn runs_to_the_last_turn(scenario: Scenario, turns: u32) {
    let mut state = GameState::new(scenario, 41);

    while !state.game_over {
        let side = state.active;
        let obs = state.observation(side);
        let (fed, all) = fed_units(&obs);
        assert!(
            all > 0,
            "turn {}: {side:?} has no units left; the board emptied out",
            state.turn
        );
        // A dark week is survivable (a convoy is late, a port is bombed); a dark
        // month is not, because water drains and dry vehicles stop moving.
        assert!(
            fed > 0 || state.turn < 4,
            "turn {}: {side:?} has {fed} of {all} units in supply and no depot is delivering",
            state.turn
        );
        state.apply(side, &Action::EndTurn).expect("endTurn is always legal");
    }

    assert_eq!(state.turn, turns, "campaign ended early");
    assert!(state.game_over, "game should be over at the horizon");

    // Nothing about the losses should be total: a campaign that annihilates a
    // side by attrition (rather than by combat) is a supply bug, not a result.
    let (axis, allied) = (
        state.observation(Side::Axis).units.len(),
        state.observation(Side::Allied).units.len(),
    );
    assert!(axis > 0 && allied > 0, "one side was wiped out: axis={axis} allied={allied}");
}

#[test]
fn convoys_keep_arriving_for_the_whole_campaign() {
    // `monthly_tonnage` is a printed table; past its last column it returns None
    // and the Axis silently gets zero supply for the rest of the war.
    let start = 1940 * 12 + 8; // September 1940 (index form: month - 1), the campaign start
    let mut last = (0, 0);
    // Four Game-Turns per month, as `current_month` counts them: turn 111 is the
    // 28th month, which is the chart's last column. One turn later and the Axis
    // silently gets zero convoy tonnage for the rest of the war.
    for turn in 1..=CAMPAIGN_TURNS {
        let month = start + (turn - 1) / 4;
        let year = month / 12;
        let m = month % 12 + 1;
        last = (year, m);
        let tons = cna_engine::charts::monthly_tonnage(year, m, 3);
        assert!(
            tons.is_some_and(|t| t > 0),
            "{year}-{m:02}: no convoy tonnage in the chart"
        );
    }
    assert_eq!(
        last,
        (1942, 12),
        "the campaign horizon must land on or before the last month of the tonnage chart"
    );
}
