//! Fog-of-war observations: what a side may see.

use crate::events::Event;
use crate::map::{Hex, Site, Terrain};
use crate::side::Side;
use crate::state::GameState;
use crate::unit::{Unit, UnitId, UnitType};
use serde::{Deserialize, Serialize};

/// CNA's five staff roles — the observation partition of a side (one agent per
/// side plays all five; see ADR 0005).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Role {
    CinC,
    Logistics,
    RearArea,
    Air,
    FrontLine,
}

impl Role {
    /// Whether this role controls the given unit in 5v5 play (§9 command
    /// partition). CinC commands any unit; Air commands air; FrontLine commands
    /// armor/motorized/infantry; Logistics commands artillery; RearArea none.
    pub fn controls(self, unit: &Unit) -> bool {
        match self {
            Role::CinC => true,
            Role::Air => unit.kind == UnitType::Air,
            Role::FrontLine => matches!(
                unit.kind,
                UnitType::Armor | UnitType::Motorized | UnitType::Infantry
            ),
            Role::Logistics => unit.kind == UnitType::Artillery,
            Role::RearArea => false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoleView {
    pub role: Role,
    pub note: String,
    pub units: Vec<UnitId>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DepotView {
    pub hex: Hex,
    pub name: String,
    pub side: Side,
    pub capacity: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Observation {
    pub scenario: String,
    pub turn: u32,
    pub horizon: u32,
    pub active: Side,
    pub viewer: Side,
    pub game_over: bool,
    pub winner: Option<Side>,
    /// Compact terrain grid (offset rows, char codes). Fog-of-war hides units,
    /// not geography; terrain is public and cheap to serialize.
    pub terrain: Vec<String>,
    /// Top-left origin of the terrain window, in offset (row, col) coordinates.
    pub terrain_origin: [i16; 2],
    /// Visible units: the side's own units in full, enemy units only if detected
    /// (within detection range or in a reconnoitered hex).
    pub units: Vec<Unit>,
    pub depots: Vec<DepotView>,
    pub objectives: Vec<Hex>,
    /// Last few events for situational context.
    pub recent_events: Vec<Event>,
    /// The five-role staff partition: which units each role is responsible for.
    pub role_views: Vec<RoleView>,
    /// Legal moves for the viewer's own units, with the exact path to submit.
    ///
    /// Asking a model to rebuild axial geometry from a terrain grid is how 70% of
    /// its orders came back refused: paths with non-adjacent steps, or through
    /// terrain it could not read. Legality is the engine's knowledge, so the
    /// engine offers the menu and leaves the *choice* to the model.
    pub moves: Vec<UnitOptions>,
}

/// One legal move: the path to submit and what it will cost.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MoveOption {
    pub path: Vec<Hex>,
    pub cp: u32,
    pub fuel: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitOptions {
    pub unit: UnitId,
    pub options: Vec<MoveOption>,
}

impl GameState {
    /// Compute a terrain grid window around the side's units plus its top-left
    /// origin in offset (row, col) coordinates, so observations send only the
    /// relevant board rather than the full map.
    fn terrain_window(&self, side: Side, radius: i16) -> (Vec<String>, i16, i16) {
        let mut min_r = i16::MAX;
        let mut max_r = i16::MIN;
        let mut min_c = i16::MAX;
        let mut max_c = i16::MIN;
        let mut any = false;
        for u in self.units.values() {
            if u.side != side || u.eliminated() {
                continue;
            }
            if let Some(h) = u.hex {
                let (r, c) = h.to_offset();
                min_r = min_r.min(r);
                max_r = max_r.max(r);
                min_c = min_c.min(c);
                max_c = max_c.max(c);
                any = true;
            }
        }
        if !any {
            return (self.map.terrain_grid(), 0, 0);
        }
        let r0 = (min_r - radius).max(0);
        let r1 = (max_r + radius).min(self.map.rows - 1);
        let c0 = (min_c - radius).max(0);
        let c1 = (max_c + radius).min(self.map.cols - 1);
        let mut rows = Vec::with_capacity((r1 - r0 + 1) as usize);
        for row in r0..=r1 {
            let mut s = String::with_capacity((c1 - c0 + 1) as usize);
            for col in c0..=c1 {
                let hex = Hex::from_offset(row, col);
                let t = self
                    .map
                    .get(hex)
                    .map(|m| m.terrain)
                    .unwrap_or(Terrain::Sea);
                s.push(t.code());
            }
            rows.push(s);
        }
        (rows, r0, c0)
    }

    pub fn observation(&self, side: Side) -> Observation {
        let mut units = Vec::new();
        for u in self.units.values() {
            if u.eliminated() {
                continue;
            }
            let visible = u.side == side
                || u
                    .hex
                    .map(|h| self.is_visible_to(side, h))
                    .unwrap_or(false);
            if visible {
                units.push(u.clone());
            }
        }
        // Own units first, then detected enemy units; stable within each group.
        units.sort_by_key(|u| (!(u.side == side), u.id));

        let mut depots = Vec::new();
        for &h in &self.map.depots {
            if let Some(m) = self.map.get(h) {
                if let Some(Site::Depot {
                    side: s,
                    name,
                    capacity,
                }) = &m.site
                {
                    depots.push(DepotView {
                        hex: h,
                        name: name.clone(),
                        side: *s,
                        capacity: *capacity,
                    });
                }
            }
        }

        let recent_events = self
            .log
            .events
            .iter()
            .rev()
            .take(12)
            .cloned()
            .rev()
            .collect();

        let mut cinc = Vec::new();
        let mut air = Vec::new();
        let mut front = Vec::new();
        let mut logistics = Vec::new();
        for u in &units {
            cinc.push(u.id);
            if u.kind == UnitType::Air {
                air.push(u.id);
            } else {
                front.push(u.id);
            }
            if u.side == side {
                logistics.push(u.id);
            }
        }
        let role_views = vec![
            RoleView {
                role: Role::CinC,
                note: "overall command".to_string(),
                units: cinc,
            },
            RoleView {
                role: Role::Logistics,
                note: "supply, fuel, water".to_string(),
                units: logistics,
            },
            RoleView {
                role: Role::RearArea,
                note: "reinforcements & rear".to_string(),
                units: vec![],
            },
            RoleView {
                role: Role::Air,
                note: "air squadrons".to_string(),
                units: air,
            },
            RoleView {
                role: Role::FrontLine,
                note: "ground forces".to_string(),
                units: front,
            },
        ];

        let (terrain, tr, tc) = self.terrain_window(side, 20);

        let mut moves = Vec::new();
        for u in self.units.values() {
            if u.side != side || u.eliminated() {
                continue;
            }
            let options = self.move_menu(u);
            if !options.is_empty() {
                moves.push(UnitOptions {
                    unit: u.id,
                    options,
                });
            }
        }

        moves.sort_by_key(|entry| entry.unit);

        Observation {
            scenario: self.scenario_name.clone(),
            turn: self.turn,
            horizon: self.turn_horizon,
            active: self.active,
            viewer: side,
            game_over: self.game_over,
            winner: self.winner,
            terrain,
            terrain_origin: [tr, tc],
            units,
            depots,
            objectives: self.map.objectives.clone(),
            recent_events,
            role_views,
            moves,
        }
    }

    /// Up to six affordable destinations, each with the path that reaches it.
    /// Costs are the engine's own: a path offered here passes `validate_move`.
    fn move_menu(&self, unit: &Unit) -> Vec<MoveOption> {
        let Some(start) = unit.hex else {
            return Vec::new();
        };
        let budget = unit.movement as u32;
        // Vehicles need water to move (§52.4); infantry can march dry. Fuel only
        // applies to vehicles - an infantry unit with zero fuel can still walk.
        let mobile = unit.kind.is_mobile();
        if budget == 0 || unit.contact || (mobile && unit.water == 0) {
            return Vec::new();
        }
        let motorized = unit.kind.is_mobile();
        let mut best: std::collections::HashMap<Hex, (u32, Vec<Hex>)> = std::collections::HashMap::new();
        let mut queue = std::collections::VecDeque::from([(start, 0u32, vec![start])]);
        best.insert(start, (0, vec![start]));
        while let Some((hex, cp, path)) = queue.pop_front() {
            for next in hex.neighbors() {
                let Some(cell) = self.map.get(next) else {
                    continue;
                };
                if !cell.terrain.passable() || self.occupied_by_any(next) {
                    continue;
                }
                let total = cp + cell.terrain.move_cost(motorized) as u32;
                if total > budget {
                    continue;
                }
                if let Some((known, _)) = best.get(&next) {
                    if *known <= total {
                        continue;
                    }
                }
                let mut next_path = path.clone();
                next_path.push(next);
                best.insert(next, (total, next_path.clone()));
                queue.push_back((next, total, next_path));
            }
        }
        let mut options: Vec<MoveOption> = best
            .into_iter()
            .filter(|(hex, (cp, _))| {
                *hex != start && (!mobile || (*cp + 4) / 5 <= unit.fuel as u32)
            })
            .map(|(_, (cp, path))| MoveOption {
                path,
                cp,
                fuel: (cp + 4) / 5,
            })
            .collect();
        // Ties broken by the path itself, not by HashMap iteration order: the
        // observation is hashed into every record, so two identical games must
        // produce byte-identical menus. (This is determinism bug #3 in this repo.)
        options.sort_by(|a, b| {
            a.cp
                .cmp(&b.cp)
                .then_with(|| a.path.len().cmp(&b.path.len()))
                .then_with(|| {
                    a.path
                        .iter()
                        .map(|h| (h.q, h.r))
                        .collect::<Vec<_>>()
                        .cmp(&b.path.iter().map(|h| (h.q, h.r)).collect::<Vec<_>>())
                })
        });
        options.truncate(6);
        options
    }

    /// Role-scoped observation for 5v5 play: the role sees its own controlled
    /// units (own side only) plus all visible enemy units for targeting.
    pub fn role_observation(&self, role: Role, side: Side) -> Observation {
        let mut obs = self.observation(side);
        obs.units.retain(|u| u.side != side || role.controls(u));
        obs
    }
}
