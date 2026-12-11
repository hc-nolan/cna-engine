//! Who is out of supply at turn 1, and how far the nearest depot of their own side
//! is — the check to run after adding a scenario, because a unit out of reach of
//! its own dumps loses a strength point before either player moves.
use cna_engine::scenario::Scenario;
use cna_engine::{GameState, Side};

fn main() {
    let id = std::env::args().nth(1).unwrap_or_else(|| "crusader".into());
    let scenario = Scenario::by_id(&id).unwrap();
    let state = GameState::new(scenario, 7);
    for side in [Side::Allied, Side::Axis] {
        let depots = state.map.depots_of(side);
        let mut rows: Vec<(i32, String)> = state
            .units
            .values()
            .filter(|u| u.side == side && !u.eliminated())
            .map(|u| {
                let hex = u.hex.unwrap();
                let (row, col) = hex.to_offset();
                let near = depots
                    .iter()
                    .map(|&d| hex.distance(d))
                    .min()
                    .unwrap_or(i32::MAX);
                let road = state.map.get(hex).map(|m| m.terrain.is_road_network()).unwrap_or(false);
                (
                    near,
                    format!(
                        "{:?} {:24} {:>4},{:<4} nearest depot {:2} road {:5} {:?}",
                        u.supply, u.name, row, col, near, road, u.strength
                    ),
                )
            })
            .collect();
        rows.sort();
        println!("--- {side} ({} depots)", depots.len());
        for (_, line) in rows {
            println!("{line}");
        }
    }
}
