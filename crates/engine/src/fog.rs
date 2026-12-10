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
pub struct ObjectiveView {
    pub hex: Hex,
    pub name: String,
    /// Who stands on it now. `null` means nobody, which is an invitation.
    pub held_by: Option<Side>,
    /// How far the viewer's nearest unit is, so "Tobruk is 40 hexes away" is a
    /// number the model does not have to derive from two coordinate pairs.
    pub distance: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VictoryView {
    /// Plain-language condition, e.g. "at the last turn, the side holding more
    /// objectives wins; a tie is a draw".
    pub condition: String,
    pub objectives_held: Vec<SideCount>,
    pub last_turn: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SideCount {
    pub side: Side,
    pub count: u32,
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
    /// The hexes that decide the game, named and with a current holder. A bare
    /// list of coordinates tells a model nothing about why it should care: nine
    /// anonymous hexes in a 20,000-hex desert read as scenery.
    pub objectives: Vec<ObjectiveView>,
    /// Which hexes each side holds, and how the game is won. The rulebook's
    /// victory condition is not something a model can infer from a terrain grid.
    pub victory: VictoryView,
    /// A coarse picture of the theatre: terrain, both sides' units, objectives and
    /// depots in one glyph per cell, so the model can see where the war is instead
    /// of decoding 118 rows of letters with an offset formula.
    pub theatre: Vec<String>,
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
    /// The standing intent each of your units is executing. Absent means the unit is
    /// re-deciding from scratch this week, which is how a unit spends eleven weeks in
    /// one neighbourhood: nothing it decided last week survives the turn.
    pub plans: Vec<PlanView>,
}

/// One unit's standing intent, as its owner wrote it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlanView {
    pub unit: UnitId,
    pub goal: Hex,
    /// The name of the hex if it has one ("Tobruk", "Sidi Barrani").
    pub goal_name: Option<String>,
    pub note: Option<String>,
    /// Hexes still to go; 0 means the unit is standing on its goal.
    pub distance: i32,
    /// The week the plan was written.
    pub set_turn: u32,
}

/// One legal move: the path to submit and what it will cost.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MoveOption {
    /// Where the unit ends up. Send `{"type":"move","unit":N,"to":<hex>}` and the
    /// engine plots the route.
    pub to: Hex,
    /// The route, kept for validation and tests but not sent: a menu that offers
    /// both a destination and a step list gets its step list copied, and a step
    /// list computed against a stale board is the top refusal at every scale.
    #[serde(skip_serializing)]
    pub path: Vec<Hex>,
    pub cp: u32,
    pub fuel: u32,
    /// The objective this move gets closer to, and by how many hexes. A list of
    /// reachable hexes is a puzzle; a list of reachable hexes with a reason is a
    /// decision the model can make.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toward: Option<String>,
    pub gain: i32,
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
            objectives: self.objective_views(side),
            victory: self.victory_view(side),
            theatre: self.theatre_map(side),
            recent_events,
            role_views,
            moves,
            plans: self.plan_views(side),
        }
    }

    fn plan_views(&self, side: Side) -> Vec<PlanView> {
        self.plans
            .iter()
            .filter_map(|(&unit_id, plan)| {
                let unit = self.units.get(&unit_id)?;
                if unit.side != side || unit.eliminated() {
                    return None;
                }
                Some(PlanView {
                    unit: unit_id,
                    goal: plan.goal,
                    goal_name: self.map.get(plan.goal).and_then(|cell| cell.name.clone()),
                    note: plan.note.clone(),
                    distance: unit.hex.map(|hex| hex.distance(plan.goal)).unwrap_or(-1),
                    set_turn: plan.turn,
                })
            })
            .collect()
    }

    fn objective_views(&self, side: Side) -> Vec<ObjectiveView> {
        let mine: Vec<Hex> = self
            .units
            .values()
            .filter(|u| u.side == side && !u.eliminated())
            .filter_map(|u| u.hex)
            .collect();
        self.map
            .objectives
            .iter()
            .map(|&hex| {
                let held_by = self
                    .units
                    .values()
                    .find(|u| !u.eliminated() && u.hex == Some(hex))
                    .map(|u| u.side);
                let distance = mine
                    .iter()
                    .map(|&from| from.distance(hex))
                    .min()
                    .unwrap_or(i32::MAX) as u32;
                let name = self
                    .map
                    .get(hex)
                    .and_then(|cell| cell.name.clone())
                    .unwrap_or_else(|| format!("objective {},{}", hex.q, hex.r));
                ObjectiveView { hex, name, held_by, distance }
            })
            .collect()
    }

    fn victory_view(&self, side: Side) -> VictoryView {
        let mut counts = Vec::new();
        for s in [Side::Allied, Side::Axis] {
            counts.push(SideCount {
                side: s,
                count: self.objectives_controlled(s).max(0) as u32,
            });
        }
        let lead = counts
            .iter()
            .find(|c| c.side == side)
            .map(|c| c.count)
            .unwrap_or(0);
        let behind = counts
            .iter()
            .find(|c| c.side != side)
            .map(|c| c.count)
            .unwrap_or(0);
        VictoryView {
            condition: format!(
                "The game ends after turn {}. Whoever holds more named objectives then wins; a tie is a draw.                  Objectives change hands only when a unit stands on the hex. You hold {lead}, your opponent holds {behind}.",
                self.turn_horizon
            ),
            objectives_held: counts,
            last_turn: self.turn_horizon,
        }
    }

    /// The shortest affordable path from a unit to a named destination, or None
    /// when the rules say it cannot get there this week.
    ///
    /// This is the counterpart to the move menu: the model chooses *where*, and
    /// when its destination is legal but its step list is not - a path through
    /// terrain it cannot read is the top refusal at every scale - the engine can
    /// still honour the intent. A destination that is unreachable is a real
    /// refusal; a route it plotted badly is not.
    pub fn path_to(&self, unit: UnitId, destination: Hex) -> Option<Vec<Hex>> {
        let u = self.units.get(&unit)?;
        if u.eliminated() || u.contact {
            return None;
        }
        let start = u.hex?;
        if start == destination {
            return Some(vec![start]);
        }
        let mobile = u.kind.is_mobile();
        if u.movement == 0 || (mobile && u.water == 0) {
            return None;
        }
        let budget = u.movement as u32;
        let mut best: std::collections::HashMap<Hex, (u32, Vec<Hex>)> = std::collections::HashMap::new();
        let mut queue = std::collections::VecDeque::from([(start, 0u32, vec![start])]);
        best.insert(start, (0, vec![start]));
        // A plan is a batch: by the time the third order is applied, the hex the
        // menu offered may be occupied by the first. Stopping as close as possible
        // to the named hex keeps the intent ("go there") and turns a refusal into a
        // partial move, which is what a staff officer would do.
        let mut closest: Option<(i32, u32, Vec<Hex>)> = None;
        while let Some((hex, cp, path)) = queue.pop_front() {
            if hex == destination && !self.occupied_by_any(hex) {
                return Some(path);
            }
            if hex != start {
                let distance = hex.distance(destination);
                let better = match &closest {
                    None => true,
                    Some((best_distance, best_cp, _)) => {
                        (distance, cp) < (*best_distance, *best_cp)
                    }
                };
                if better {
                    closest = Some((distance, cp, path.clone()));
                }
            }
            for next in hex.neighbors() {
                let Some(cell) = self.map.get(next) else { continue };
                if !cell.terrain.passable() || self.occupied_by_any(next) {
                    continue;
                }
                let total = cp + cell.terrain.move_cost(mobile) as u32;
                if total > budget {
                    continue;
                }
                let better = best.get(&next).map(|(seen, _)| total < *seen).unwrap_or(true);
                if better {
                    let mut step = path.clone();
                    step.push(next);
                    best.insert(next, (total, step.clone()));
                    queue.push_back((next, total, step));
                }
            }
        }
        closest.map(|(_, _, path)| path)
    }

    /// One glyph per theatre cell: `~` sea, `.` open desert, `^` rough going, `#`
    /// mountain or city, `$` a port or depot, `*` an objective nobody holds, `O` one
    /// you hold, `@` one the enemy holds, `A` your units, `x` enemy units.
    ///
    /// Projected through pixel space, not offset rows (sampling an odd-r grid shears
    /// the coastline into diagonal bands), and cropped to the war: the full theatre
    /// is 70% empty sea, and a picture of empty sea is not a briefing.
    fn theatre_map(&self, side: Side) -> Vec<String> {
        let px = |hex: Hex| (1.5 * hex.r as f32, -(hex.q as f32 + hex.r as f32 / 2.0) * 0.866);
        let mut terrain: Vec<(f32, f32, char)> = Vec::new();
        for row in 0..self.map.rows {
            for col in 0..self.map.cols {
                let hex = Hex::from_offset(row, col);
                let Some(cell) = self.map.get(hex) else { continue };
                let glyph = match cell.terrain {
                    Terrain::Sea => '~',
                    Terrain::Clear | Terrain::Desert | Terrain::SaltMarsh | Terrain::Oasis => '.',
                    Terrain::Rough | Terrain::HeavyVegetation | Terrain::Swamp | Terrain::Delta => '^',
                    Terrain::Mountain | Terrain::RockGravel | Terrain::Escarpment => '#',
                    _ => '.',
                };
                let (x, y) = px(hex);
                terrain.push((x, y, glyph));
            }
        }
        if terrain.is_empty() {
            return Vec::new();
        }

        // Where the war is: units, objectives and ports, with a margin so a unit on
        // the edge is not on the edge of the picture.
        let mut focus: Vec<(f32, f32)> = Vec::new();
        for u in self.units.values() {
            if u.eliminated() {
                continue;
            }
            if let Some(hex) = u.hex {
                if u.side == side || self.is_visible_to(side, hex) {
                    focus.push(px(hex));
                }
            }
        }
        for &hex in &self.map.objectives {
            focus.push(px(hex));
        }
        for &hex in &self.map.depots {
            focus.push(px(hex));
        }
        let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
        for (x, y) in &focus {
            min_x = min_x.min(*x); max_x = max_x.max(*x);
            min_y = min_y.min(*y); max_y = max_y.max(*y);
        }
        if !focus.is_empty() && max_x > min_x && max_y > min_y {
            let pad_x = (max_x - min_x) * 0.12;
            let pad_y = (max_y - min_y) * 0.12;
            min_x -= pad_x; max_x += pad_x;
            min_y -= pad_y; max_y += pad_y;
        } else {
            min_x = terrain.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
            max_x = terrain.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
            min_y = terrain.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
            max_y = terrain.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        }

        // 34 cells across at two characters each is a picture that fits a terminal
        // and a prompt without wrapping.
        let cols = 68usize;
        let rows = 26usize;
        let sx = ((max_x - min_x) / (cols as f32 / 2.0)).max(0.01);
        let sy = ((max_y - min_y) / rows as f32).max(0.01);
        let mut grid = vec![vec![' '; cols + 1]; rows + 1];
        let mut put = |grid: &mut Vec<Vec<char>>, x: f32, y: f32, glyph: char| {
            if x < min_x || y < min_y {
                return;
            }
            let cx = (((x - min_x) / sx) * 2.0).round() as isize;
            let cy = ((y - min_y) / sy).round() as isize;
            if cx >= 0 && cy >= 0 && (cy as usize) < grid.len() && (cx as usize) < grid[0].len() {
                grid[cy as usize][cx as usize] = glyph;
            }
        };
        for &(x, y, glyph) in &terrain {
            put(&mut grid, x, y, glyph);
        }
        for &depot in &self.map.depots {
            let (x, y) = px(depot);
            put(&mut grid, x, y, '$');
        }
        for u in self.units.values() {
            if u.eliminated() {
                continue;
            }
            let Some(hex) = u.hex else { continue };
            if u.side != side && !self.is_visible_to(side, hex) {
                continue;
            }
            let (x, y) = px(hex);
            put(&mut grid, x, y, if u.side == side { 'A' } else { 'x' });
        }
        for &hex in &self.map.objectives {
            let holder = self
                .units
                .values()
                .find(|u| !u.eliminated() && u.hex == Some(hex))
                .map(|u| u.side);
            let glyph = match holder {
                Some(s) if s == side => 'O',
                Some(_) => '@',
                None => '*',
            };
            let (x, y) = px(hex);
            put(&mut grid, x, y, glyph);
        }
        grid.into_iter()
            .map(|line| line.into_iter().collect::<String>().trim_end().to_string())
            .collect()
    }

    /// The destinations this unit can reach this week, freshly computed. Used for
    /// refusal feedback, which must not quote a menu the plan has already moved on
    /// from.
    pub fn move_options(&self, unit: UnitId) -> Vec<MoveOption> {
        match self.units.get(&unit) {
            Some(u) if !u.eliminated() => self.move_menu(u),
            _ => Vec::new(),
        }
    }

    /// Up to twelve affordable destinations, each with the path that reaches it.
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
        // What the unit is trying to reach: the goal it was given, if it has one,
        // and otherwise the nearest objective its side does not hold. Movement is
        // scored by progress toward it, so the menu is a set of choices with a
        // purpose rather than an alphabetical list of hexes - and a unit that was
        // told to take Tobruk is offered Tobruk-ward hexes every week until it
        // arrives or is told otherwise.
        let planned = self.plans.get(&unit.id).map(|plan| plan.goal);
        let target = planned
            .map(|goal| (goal, start.distance(goal)))
            .or_else(|| self
            .map
            .objectives
            .iter()
            .filter(|&&hex| {
                self.units
                    .values()
                    .find(|u| !u.eliminated() && u.hex == Some(hex))
                    .map(|u| u.side != unit.side)
                    .unwrap_or(true)
            })
            .map(|&hex| (hex, start.distance(hex)))
            .min_by_key(|&(_, distance)| distance));
        let mut options: Vec<MoveOption> = best
            .into_iter()
            .filter(|(hex, (cp, _))| {
                *hex != start && (!mobile || (*cp + 4) / 5 <= unit.fuel as u32)
            })
            .map(|(hex, (cp, path))| MoveOption {
                to: hex,
                path,
                cp,
                fuel: (cp + 4) / 5,
                toward: target.and_then(|(goal, _)| self.map.get(goal).and_then(|cell| cell.name.clone())),
                gain: target
                    .map(|(goal, from)| from - hex.distance(goal))
                    .unwrap_or(0),
            })
            .collect();
        // Progress first, then cheapness. Ties broken by the path itself, not by
        // HashMap iteration order: the observation is hashed into every record, so
        // two identical games must produce byte-identical menus. (Determinism bug #3.)
        options.sort_by(|a, b| {
            b.gain
                .cmp(&a.gain)
                .then_with(|| a.cp.cmp(&b.cp))
                .then_with(|| a.path.len().cmp(&b.path.len()))
                .then_with(|| {
                    a.path
                        .iter()
                        .map(|h| (h.q, h.r))
                        .collect::<Vec<_>>()
                        .cmp(&b.path.iter().map(|h| (h.q, h.r)).collect::<Vec<_>>())
                })
        });
        // A dozen, not six: six was an arbitrary cap that hid most of the map from a
        // model that could not see the map anyway.
        options.truncate(12);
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
