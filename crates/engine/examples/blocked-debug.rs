//! Who has no legal move this week, and why — the check behind the `Blocked`
//! refusal. A unit with nowhere to go is refused every week its standing plan
//! still names a destination, so the count matters: a few is a front line, a
//! permanent resident is a bug in the move menu.
use cna_engine::scenario::Scenario;
use cna_engine::{GameState, Side};

fn main() {
    let id = std::env::args().nth(1).unwrap_or_else(|| "compass-full".into());
    let turns: u32 = std::env::args()
        .nth(2)
        .and_then(|t| t.parse().ok())
        .unwrap_or(1);
    let scenario = Scenario::by_id(&id).unwrap();
    let mut state = GameState::new(scenario, 7);
    for turn in 1..=turns {
        for side in [Side::Allied, Side::Axis] {
            let mut stuck: Vec<(String, String)> = Vec::new();
            for unit in state.units.values() {
                if unit.side != side || unit.eliminated() {
                    continue;
                }
                if !state.move_options(unit.id).is_empty() {
                    continue;
                }
                let hex = unit.hex.unwrap();
                let neighbours: Vec<String> = hex
                    .neighbors()
                    .iter()
                    .map(|&n| {
                        if state.units.values().any(|u| !u.eliminated() && u.hex == Some(n)) {
                            "unit".to_string()
                        } else {
                            match state.map.get(n) {
                                Some(cell) => format!("{:?}/{}", cell.terrain, cell.terrain.move_cost(unit.kind.is_mobile())),
                                None => "offmap".to_string(),
                            }
                        }
                    })
                    .collect();
                stuck.push((
                    unit.name.clone(),
                    format!(
                        "{:?} cp {} water {} contact {} :: {}",
                        hex,
                        unit.movement,
                        unit.water,
                        unit.contact,
                        neighbours.join(", ")
                    ),
                ));
            }
            if !stuck.is_empty() {
                println!("turn {turn} {side}: {} with no move", stuck.len());
                for (name, why) in stuck {
                    println!("   {name:28} {why}");
                }
            }
        }
        // End both sides' turns until the week rolls over.
        for _ in 0..12 {
            if state.turn > turn || state.game_over {
                break;
            }
            let side = state.active;
            let _ = state.apply(side, &cna_engine::Action::EndTurn);
        }
    }
}
