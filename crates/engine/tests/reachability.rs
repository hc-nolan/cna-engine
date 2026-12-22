//! Every port and objective must be reachable by land. A depot on a hex the
//! rest of the map cannot reach starves its own side; an objective nobody can
//! stand on is scored by nobody. Reachability here is connectivity over ground a
//! unit can enter at all — sea is out, and swamp is only enterable along a road
//! or railway (§8.37) — not movement-cost affordability.

use cna_engine::scenario::Scenario;
use cna_engine::{Hex, Map};
use std::collections::{HashSet, VecDeque};

fn reachable_land(map: &Map) -> HashSet<Hex> {
    let Some(&start) = map
        .hexes
        .iter()
        .find(|m| map.enterable(m.hex))
        .map(|m| &m.hex)
    else {
        return HashSet::new();
    };
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(hex) = queue.pop_front() {
        for n in hex.neighbors() {
            if map.enterable(n) && seen.insert(n) {
                queue.push_back(n);
            }
        }
    }
    seen
}

#[test]
fn every_port_and_objective_is_reachable_by_land() {
    for id in Scenario::ids() {
        let scenario = Scenario::by_id(id).unwrap();
        let seen = reachable_land(&scenario.map);
        for depot in &scenario.map.depots {
            let name = scenario
                .map
                .get(*depot)
                .and_then(|m| m.name.as_deref())
                .unwrap_or("?");
            assert!(
                seen.contains(depot),
                "{id}: depot {name} is unreachable by land"
            );
        }
        for objective in &scenario.map.objectives {
            let name = scenario
                .map
                .get(*objective)
                .and_then(|m| m.name.as_deref())
                .unwrap_or("?");
            assert!(
                seen.contains(objective),
                "{id}: objective {name} is unreachable by land"
            );
        }
    }
}
