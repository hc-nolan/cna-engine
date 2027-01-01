//! A deterministic, heuristic agent used for offline smoke tests and as a
//! baseline competitor. It requires no network and no API key.
//!
//! It keeps light per-turn memory of *failed* moves (e.g. moving into a hex a
//! hidden enemy occupies) so it explores alternatives instead of deterministically
//! repeating an illegal action — which keeps the legality telemetry meaningful.

use crate::adapter::{Agent, ModelError};
use async_trait::async_trait;
use cna_engine::{
    Action, ActionError, Assault, Commitment, EnemyCounter, Hex, Observation, SupplyShortageReason, Terrain, TruckAssignment, UnitId,
    UnitType,
};
use parking_lot::Mutex;
use std::collections::HashSet;

#[derive(Default)]
struct MockState {
    turn: u32,
    failed: HashSet<(UnitId, Hex)>,
    last_move: Option<(UnitId, Hex)>,
}

impl MockState {
    fn reset(&mut self, turn: u32) {
        self.turn = turn;
        self.failed.clear();
        self.last_move = None;
    }
}

pub struct MockAgent {
    name: String,
    state: Mutex<MockState>,
}

impl MockAgent {
    pub fn new(name: String) -> Self {
        MockAgent {
            name,
            state: Mutex::new(MockState::default()),
        }
    }
}

#[async_trait]
impl Agent for MockAgent {
    fn name(&self) -> &str {
        &self.name
    }

    async fn act(
        &self,
        obs: &Observation,
        feedback: Option<&ActionError>,
    ) -> Result<Vec<Action>, ModelError> {
        let mut st = self.state.lock();
        if st.turn != obs.turn {
            st.reset(obs.turn);
        }
        if feedback.is_some() {
            if let Some((uid, h)) = st.last_move.take() {
                st.failed.insert((uid, h));
            }
        }
        let action = decide(obs, &st.failed);
        if let Action::Move { unit, path } = &action {
            st.last_move = Some((*unit, *path.last().unwrap()));
        } else {
            st.last_move = None;
        }
        Ok(vec![action])
    }

    async fn chat(&self, _system: &str, _user: &str) -> Result<String, ModelError> {
        Ok("(no narrative — mock agent has no language model)".to_string())
    }
}

fn decide(obs: &Observation, failed: &HashSet<(UnitId, Hex)>) -> Action {
    let viewer = obs.viewer;
    let own: Vec<&cna_engine::Unit> = obs.units.iter().collect();
    let enemy: Vec<&EnemyCounter> = obs.enemy.iter().collect();

    if let Some(request) = &obs.loss_request {
        return Action::AllocateLosses {
            losses: request.proportional(),
        };
    }

    if obs.game_over || own.is_empty() {
        return Action::EndTurn;
    }

    // Once combat has begun, the compulsory attacks come before anything else
    // (§10.31): a further move or the end of the turn would be refused.
    if own.iter().any(|u| u.has_attacked) {
        if let Some(attack) = owed_attack(obs, &own) {
            return attack;
        }
    }

    // 0. The mock is a competent player: it orders supply for every live unit
    // (in id order) whenever the standing order is missing one, then goes back
    // to moving and attacking. In 5v5 play only the CinC owns that order.
    let may_order_supply = obs.supply.role.map_or(true, |role| role.sets_supply_order());
    if may_order_supply {
        let mut own_ids: Vec<UnitId> = own.iter().map(|u| u.id).collect();
        own_ids.sort_unstable();
        if obs.supply.orders != own_ids {
            return Action::SupplyOrder { units: own_ids };
        }
        // Keep the existing formation assignments and add any unit the next
        // supply phase forecasts as short of trucks, up to the weekly pool. The
        // set, not its order, is compared so movements do not churn the order.
        let current: Vec<UnitId> = obs
            .supply
            .truck_assignments
            .iter()
            .filter(|a| a.unit.is_some() && a.route.is_none() && a.points == 1)
            .filter_map(|a| a.unit)
            .collect();
        let all_formation_assignments = obs
            .supply
            .truck_assignments
            .iter()
            .all(|a| a.unit.is_some() && a.route.is_none() && a.points == 1);
        let mut wanted: Vec<UnitId> = current.clone();
        wanted.sort_unstable();
        wanted.dedup();
        let mut needed: Vec<UnitId> = obs
            .supply
            .shortages_next_week
            .iter()
            .filter(|shortage| shortage.reason == SupplyShortageReason::NoTrucks)
            .map(|shortage| shortage.unit)
            .collect();
        needed.sort_unstable();
        needed.dedup();
        for id in needed {
            if !wanted.contains(&id) && wanted.len() < obs.supply.trucks_weekly as usize {
                wanted.push(id);
            }
        }
        wanted.sort_unstable();
        let pool = obs.supply.trucks_weekly as usize;
        if wanted.is_empty() && pool > 0 {
            // Nothing is forecast short yet: seed the standing order with the
            // furthest formations once, so the side has a truck assignment in
            // play without reordering it every time units move.
            let mut by_distance: Vec<(i32, UnitId)> = own
                .iter()
                .filter(|unit| unit.kind != UnitType::Air)
                .map(|unit| {
                    let distance = unit
                        .hex
                        .map(|hex| {
                            obs.supply
                                .depots
                                .iter()
                                .map(|depot| hex.distance(depot.hex))
                                .min()
                                .unwrap_or(0)
                        })
                        .unwrap_or(0);
                    (-distance, unit.id)
                })
                .collect();
            by_distance.sort_unstable();
            wanted = by_distance
                .into_iter()
                .take(pool)
                .map(|(_, id)| id)
                .collect();
            wanted.sort_unstable();
        }
        let current_sorted: Vec<UnitId> = {
            let mut ids = current;
            ids.sort_unstable();
            ids
        };
        if !all_formation_assignments || wanted != current_sorted {
            let assignments = wanted
                .into_iter()
                .map(|unit| TruckAssignment {
                    unit: Some(unit),
                    route: None,
                    points: 1,
                })
                .collect();
            return Action::TruckOrder { assignments };
        }
    }

    // Nothing sails for the Axis until it orders a convoy.
    if may_order_supply && obs.viewer == cna_engine::Side::Axis && obs.supply.convoy_mix.is_none() {
        return Action::ConvoyOrder {
            mix: cna_engine::supply::ConvoyMix {
                ammo_percent: 20,
                fuel_percent: 40,
                stores_percent: 40,
            },
        };
    }

    // 0b. A forward dump gives the side a stocked field depot the live view can
    // show: build one near an owned port when none exists, then stock it once.
    let own_dumps: Vec<&cna_engine::DepotStockView> = obs
        .supply
        .depots
        .iter()
        .filter(|depot| depot.forward)
        .collect();
    if own_dumps.is_empty() {
        let depots: Vec<cna_engine::DepotStockView> = obs
            .supply
            .depots
            .iter()
            .filter(|depot| !depot.forward)
            .cloned()
            .collect();
        let builder = own
            .iter()
            .filter(|unit| unit.kind != UnitType::Air && unit.hex.is_some())
            .filter(|unit| !obs.depots.iter().any(|depot| Some(depot.hex) == unit.hex))
            .min_by_key(|unit| {
                let hex = unit.hex.unwrap();
                (
                    depots
                        .iter()
                        .map(|depot| hex.distance(depot.hex))
                        .min()
                        .unwrap_or(i32::MAX),
                    unit.id,
                )
            });
        if let Some(unit) = builder {
            return Action::BuildDump { unit: unit.id };
        }
    } else if may_order_supply {
        if let Some(dump) = own_dumps.iter().find(|depot| depot.stock.stores == 0) {
            if let Some(source) = obs
                .supply
                .depots
                .iter()
                .filter(|depot| !depot.forward && depot.stock.stores > 0)
                .min_by_key(|depot| depot.hex.distance(dump.hex))
            {
                let points = source
                    .stock
                    .stores
                    .min(dump.capacity.stores.saturating_sub(dump.stock.stores))
                    .min(10);
                if points > 0 {
                    return Action::StockDump {
                        from: source.hex,
                        to: dump.hex,
                        points,
                        resource: cna_engine::supply::Resource::Stores,
                    };
                }
            }
        }
    }

    // 1. Move one hex toward the nearest enemy, else the nearest objective.
    // All movement comes before combat: the first attack halts every unit more
    // than two hexes from the enemy (§8.23).
    if let Some((uid, next)) = best_move(obs, &own, &enemy, failed) {
        let cur = own.iter().find(|u| u.id == uid).unwrap().hex.unwrap();
        return Action::Move {
            unit: uid,
            path: vec![cur, next],
        };
    }

    // 2. Attack any adjacent (or artillery-range) visible enemy.
    for u in &own {
        if u.kind == UnitType::Air {
            continue; // air units sortie via recon/support, not direct attack
        }
        if !can_attack(u) {
            continue;
        }
        let range = attack_range(u);
        if let Some(t) = enemy.iter().find(|t| u.hex.unwrap().distance(t.hex) <= range) {
            let air: Vec<UnitId> = own
                .iter()
                .filter(|a| a.kind == UnitType::Air && a.missions > 0)
                .take(2)
                .map(|a| a.id)
                .collect();
            return attack(&own, u.id, t.id, t.hex, air);
        }
    }

    // An attack owed by a unit that chose not to fight above (§10.31).
    if let Some(attack) = owed_attack(obs, &own) {
        return attack;
    }

    // 3. Bomb an enemy depot in range (strategic supply disruption).
    if let Some(a) = own.iter().find(|a| a.kind == UnitType::Air && a.missions > 0) {
        if let Some(depot) = obs
            .depots
            .iter()
            .find(|d| d.side != viewer && a.hex.unwrap().distance(d.hex) <= 6)
        {
            return Action::Bomb {
                squadron: a.id,
                target: depot.hex,
            };
        }
    }

    // 4. Recon toward the nearest enemy (or objective) if air is available.
    if let Some(a) = own.iter().find(|a| a.kind == UnitType::Air && a.missions > 0) {
        let target = nearest_target(obs, a.hex.unwrap(), &enemy);
        return Action::AirRecon {
            squadron: a.id,
            target,
        };
    }

    Action::EndTurn
}

/// A compulsory attack one of these units can make; in 5v5 play a role sees
/// other roles' attackers too.
fn owed_attack(obs: &Observation, own: &[&cna_engine::Unit]) -> Option<Action> {
    obs.must_attack.iter().find_map(|owed| {
        let first = *owed.attackers.iter().find(|&&id| own.iter().any(|u| u.id == id))?;
        Some(attack(own, first, owed.target, owed.hex, Vec::new()))
    })
}

/// A barrage by a gun; otherwise an assault on `hex` by `first` and every other
/// unit that can join it.
fn attack(
    own: &[&cna_engine::Unit],
    first: UnitId,
    target: UnitId,
    hex: Hex,
    air_support: Vec<UnitId>,
) -> Action {
    let gun = |id: UnitId| own.iter().any(|u| u.id == id && u.kind == UnitType::Artillery);
    if gun(first) {
        return Action::Attack { attacker: first, target, air_support };
    }
    let attackers = own
        .iter()
        .filter(|u| {
            u.id == first
                || (u.kind != UnitType::Artillery
                    && u.kind != UnitType::Air
                    && u.hex.is_some_and(|h| h.distance(hex) == 1)
                    && can_attack(u))
        })
        .map(|u| Commitment { unit: u.id, toe: None })
        .collect();
    Action::Assault {
        assaults: vec![Assault { hex, attackers, air_support }],
    }
}

fn can_attack(unit: &cna_engine::Unit) -> bool {
    !unit.has_attacked && unit.movement >= 5 && unit.ammo >= unit.ammo_capacity && unit.water > 0
}

fn attack_range(unit: &cna_engine::Unit) -> i32 {
    match unit.kind {
        UnitType::Artillery => 2,
        _ => 1,
    }
}

fn nearest_target(obs: &Observation, cur: Hex, enemy: &[&EnemyCounter]) -> Hex {
    if let Some(e) = enemy.iter().map(|e| e.hex).min_by_key(|&h| cur.distance(h)) {
        return e;
    }
    obs.objectives
        .iter()
        .map(|objective| objective.hex)
        .min_by_key(|&h| cur.distance(h))
        .unwrap_or(cur)
}

fn terrain_at(obs: &Observation, h: Hex) -> Option<Terrain> {
    let (row, col) = h.to_offset();
    let row_str = obs.terrain.get(row as usize)?;
    let ch = row_str.as_bytes().get(col as usize)?;
    Some(Terrain::from_code(*ch as char))
}

fn passable(obs: &Observation, h: Hex) -> bool {
    terrain_at(obs, h).map(|t| t.passable()).unwrap_or(false)
}

/// Friends may be joined; a hex too full for the unit is refused once and then
/// avoided.
fn occupied(obs: &Observation, h: Hex) -> bool {
    obs.enemy.iter().any(|u| u.hex == h)
}

fn best_move(
    obs: &Observation,
    own: &[&cna_engine::Unit],
    enemy: &[&EnemyCounter],
    failed: &HashSet<(UnitId, Hex)>,
) -> Option<(UnitId, Hex)> {
    let mut sorted: Vec<&&cna_engine::Unit> = own.iter().collect();
    sorted.sort_by_key(|u| u.id);

    for u in sorted {
        if u.movement == 0 || u.halted {
            continue;
        }
        // A unit already in range stays to fight.
        let range = attack_range(u);
        if can_attack(u) && enemy.iter().any(|e| u.hex.unwrap().distance(e.hex) <= range) {
            continue;
        }
        if u.kind.is_mobile() && u.fuel == 0 {
            continue;
        }
        if u.water == 0 {
            continue;
        }
        let cur = u.hex?;
        let target = nearest_target(obs, cur, enemy);

        let mut best: Option<(Hex, u8, i32)> = None;
        for n in cur.neighbors() {
            if failed.contains(&(u.id, n)) {
                continue;
            }
            if !passable(obs, n) || occupied(obs, n) {
                continue;
            }
            let cost = terrain_at(obs, n)
                .map(|t| t.move_cost(u.kind.is_mobile()))
                .unwrap_or(u8::MAX);
            if cost == u8::MAX || u.movement < cost {
                continue;
            }
            let d = n.distance(target);
            if best.map_or(true, |(_, _, bd)| d < bd) {
                best = Some((n, cost, d));
            }
        }
        if let Some((n, _, _)) = best {
            return Some((u.id, n));
        }
    }
    None
}
