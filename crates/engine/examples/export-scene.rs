//! Emit a scenario as JSON a browser can draw: the map, its sites, the opening
//! roster. The demo UI reads this instead of linking the engine.

use cna_engine::map::Site;
use cna_engine::scenario::Scenario;
use serde_json::json;

fn main() {
    let id = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "compass-full".to_string());
    let Some(scenario) = Scenario::by_id(&id) else {
        eprintln!("unknown scenario {id:?}; known: {:?}", Scenario::ids());
        std::process::exit(2);
    };

    let depots: Vec<_> = scenario
        .map
        .depots
        .iter()
        .filter_map(|&hex| {
            let cell = scenario.map.get(hex)?;
            match &cell.site {
                Some(Site::Depot {
                    side,
                    name,
                    capacity,
                }) => Some(json!({ "hex": hex, "side": side, "name": name, "capacity": capacity })),
                _ => None,
            }
        })
        .collect();

    let objectives: Vec<_> = scenario
        .map
        .objectives
        .iter()
        .filter_map(|&hex| {
            let cell = scenario.map.get(hex)?;
            match &cell.site {
                Some(Site::Objective { name }) => Some(json!({ "hex": hex, "name": name })),
                _ => None,
            }
        })
        .collect();

    let scene = json!({
        "id": scenario.id,
        "scenario": scenario.name,
        "horizon": scenario.turn_horizon,
        "start": { "year": scenario.start_year, "month": scenario.start_month },
        "map": scenario.map,
        "objectives": objectives,
        "depots": depots,
        "units": scenario.initial_units(),
        "reinforcements": scenario.reinforcements.iter().map(|(turn, spec)| json!({ "turn": turn, "unit": spec })).collect::<Vec<_>>(),
    });

    println!("{}", serde_json::to_string(&scene).expect("scene serializes"));
}
