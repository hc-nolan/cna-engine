//! Hex map: axial coordinates, terrain, depots, and objectives.
//!
//! `Map.hexes` is a `Vec` (each cell carries its own `Hex`) rather than a
//! `HashMap<Hex, _>` so the map serializes to clean JSON — `serde_json` cannot
//! use a struct as a map key. The grid is small (a few hundred cells), so lookup
//! is a linear scan.

use crate::side::Side;
use serde::{Deserialize, Serialize};

/// Axial hex coordinate. `q` is the column axis, `r` the row axis.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Hex {
    pub q: i16,
    pub r: i16,
}

impl Hex {
    pub fn new(q: i16, r: i16) -> Self {
        Hex { q, r }
    }

    /// Convert from "odd-r" offset coordinates (authoring-friendly rectangular grid).
    pub fn from_offset(row: i16, col: i16) -> Self {
        let q = col - (row - (row & 1)) / 2;
        Hex { q, r: row }
    }

    pub fn to_offset(self) -> (i16, i16) {
        let row = self.r;
        let col = self.q + (row - (row & 1)) / 2;
        (row, col)
    }

    pub fn neighbors(self) -> [Hex; 6] {
        const DIRS: [(i16, i16); 6] = [(1, 0), (1, -1), (0, -1), (-1, 0), (-1, 1), (0, 1)];
        DIRS.map(|(dq, dr)| Hex::new(self.q + dq, self.r + dr))
    }

    /// Hex (cube) distance between two hexes.
    pub fn distance(self, other: Hex) -> i32 {
        let ax = self.q as i32;
        let az = self.r as i32;
        let ay = -ax - az;
        let bx = other.q as i32;
        let bz = other.r as i32;
        let by = -bx - bz;
        ((ax - bx).abs() + (ay - by).abs() + (az - bz).abs()) / 2
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Terrain {
    Sea,
    Clear,
    Desert,
    Rough,
    Mountain,
    SaltMarsh,
    RockGravel,
    HeavyVegetation,
    Delta,
    Swamp,
    Escarpment,
    Road,
    Track,
    Coast,
    Oasis,
    Village,
    MajorCity,
}

impl Terrain {
    /// Movement cost in CP (published §8.37 chart; motorized costs more off-road).
    pub fn move_cost(self, motorized: bool) -> u8 {
        match self {
            Terrain::Sea => u8::MAX,
            Terrain::Clear | Terrain::Village => 2,
            Terrain::Desert | Terrain::Oasis | Terrain::Rough => {
                if motorized {
                    4
                } else {
                    3
                }
            }
            Terrain::Mountain => {
                if motorized {
                    6
                } else {
                    4
                }
            }
            Terrain::SaltMarsh => {
                if motorized {
                    2
                } else {
                    3
                }
            }
            // §8.37: rock/gravel 2/2, heavy vegetation 3/3, delta 2/4.
            Terrain::RockGravel => 2,
            Terrain::HeavyVegetation => 3,
            Terrain::Delta => {
                if motorized {
                    4
                } else {
                    2
                }
            }
            // Swamp entry requires road/rail (§8.37); treated as impassable here.
            Terrain::Swamp => u8::MAX,
            // Up-escarpment: +6 non-motorized, prohibited for motorized.
            Terrain::Escarpment => {
                if motorized {
                    u8::MAX
                } else {
                    6
                }
            }
            Terrain::Road | Terrain::Coast | Terrain::Track | Terrain::MajorCity => 1,
        }
    }

    /// Close-assault column shift favoring the defender (positive = L columns).
    pub fn assault_defense(self) -> i8 {
        match self {
            Terrain::Rough => 2,
            Terrain::Mountain => 3,
            Terrain::Escarpment => 3,
            Terrain::SaltMarsh => -1, // R1 favors the attacker
            Terrain::HeavyVegetation => 1, // L1 (infantry column)
            _ => 0,
        }
    }

    pub fn passable(self) -> bool {
        !matches!(self, Terrain::Sea)
    }

    /// Unlimited water source (§52): major cities and oases provide water.
    pub fn is_water_source(self) -> bool {
        matches!(self, Terrain::Oasis | Terrain::MajorCity)
    }

    /// Road or coast — the Via Balbia supply artery.
    pub fn is_road_network(self) -> bool {
        matches!(self, Terrain::Road | Terrain::Coast)
    }

    /// One-char code for the compact serialized terrain grid.
    pub fn code(self) -> char {
        match self {
            Terrain::Sea => 'S',
            Terrain::Clear => '.',
            Terrain::Desert => 'D',
            Terrain::Rough => 'G',
            Terrain::Mountain => 'M',
            Terrain::SaltMarsh => 'L',
            Terrain::RockGravel => 'B',
            Terrain::HeavyVegetation => 'F',
            Terrain::Delta => 'A',
            Terrain::Swamp => 'W',
            Terrain::Escarpment => 'E',
            Terrain::Road => 'R',
            Terrain::Track => 'T',
            Terrain::Coast => 'C',
            Terrain::Oasis => 'O',
            Terrain::Village => 'V',
            Terrain::MajorCity => 'K',
        }
    }

    pub fn from_code(c: char) -> Terrain {
        match c {
            'S' => Terrain::Sea,
            '.' => Terrain::Clear,
            'D' => Terrain::Desert,
            'G' => Terrain::Rough,
            'M' => Terrain::Mountain,
            'L' => Terrain::SaltMarsh,
            'B' => Terrain::RockGravel,
            'F' => Terrain::HeavyVegetation,
            'A' => Terrain::Delta,
            'W' => Terrain::Swamp,
            'E' => Terrain::Escarpment,
            'R' => Terrain::Road,
            'T' => Terrain::Track,
            'C' => Terrain::Coast,
            'O' => Terrain::Oasis,
            'V' => Terrain::Village,
            'K' => Terrain::MajorCity,
            _ => Terrain::Desert,
        }
    }

    /// Map a `docs/data/map-terrain.md` base-terrain code to engine Terrain.
    /// `None` for unresolved (`?`) cells. Transcription codes: S sea, C clear,
    /// D desert, R rough, M mountain, H salt marsh, G rock/gravel, L delta,
    /// W swamp, F heavy vegetation.
    pub fn from_transcription_code(c: char) -> Option<Terrain> {
        match c {
            'S' => Some(Terrain::Sea),
            'C' => Some(Terrain::Clear),
            'D' => Some(Terrain::Desert),
            'R' => Some(Terrain::Rough),
            'M' => Some(Terrain::Mountain),
            'H' => Some(Terrain::SaltMarsh),
            'G' => Some(Terrain::RockGravel),
            'L' => Some(Terrain::Delta),
            'W' => Some(Terrain::Swamp),
            'F' => Some(Terrain::HeavyVegetation),
            _ => None,
        }
    }
}

/// A named feature on a hex. Depots are supply sources; objectives are victory points.
///
/// A hex can be both — Tobruk, Bardia, Sollum and Alexandria are all ports *and*
/// victory objectives — so the two are kept side by side rather than one erasing
/// the other. Losing a port's depot silently starves the army standing on it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Site {
    Depot {
        side: Side,
        name: String,
        capacity: u32,
        /// Published §55.3 maximum efficiency; 0 for a plain supply dump.
        #[serde(default)]
        max_efficiency: u32,
    },
    Objective { name: String },
    DepotObjective {
        side: Side,
        name: String,
        capacity: u32,
        #[serde(default)]
        max_efficiency: u32,
    },
}

impl Site {
    /// The depot aspect, if this hex has one.
    pub fn depot(&self) -> Option<(Side, &str, u32)> {
        match self {
            Site::Depot {
                side,
                name,
                capacity,
                ..
            }
            | Site::DepotObjective {
                side,
                name,
                capacity,
                ..
            } => Some((*side, name.as_str(), *capacity)),
            Site::Objective { .. } => None,
        }
    }

    /// The published maximum efficiency of a port, or 0 for a plain dump.
    pub fn depot_max_efficiency(&self) -> u32 {
        match self {
            Site::Depot { max_efficiency, .. }
            | Site::DepotObjective { max_efficiency, .. } => *max_efficiency,
            Site::Objective { .. } => 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MapHex {
    pub hex: Hex,
    pub terrain: Terrain,
    /// Cosmetic name (e.g. "Tobruk") for the report and UI.
    pub name: Option<String>,
    pub site: Option<Site>,
}

impl MapHex {
    fn blank(hex: Hex) -> Self {
        MapHex {
            hex,
            terrain: Terrain::Sea,
            name: None,
            site: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Map {
    pub rows: i16,
    pub cols: i16,
    pub hexes: Vec<MapHex>,
    pub depots: Vec<Hex>,
    pub objectives: Vec<Hex>,
    /// Hexes a road or railway crosses. Overlays base terrain: a swamp hex on a
    /// road is enterable (§8.37), everything else moves at the road cost.
    #[serde(default)]
    pub roads: Vec<Hex>,
    /// Major-city hexes and their fortification level (§25.12).
    #[serde(default)]
    pub cities: Vec<(Hex, u8)>,
    /// Constructed fortifications and their level (§25.13), on the map for
    /// both sides to see.
    #[serde(default)]
    pub forts: Vec<(Hex, u8)>,
}

impl Map {
    /// O(1) lookup: the `Vec` is stored in row-major offset order.
    pub fn get(&self, hex: Hex) -> Option<&MapHex> {
        let (row, col) = hex.to_offset();
        if row < 0 || row >= self.rows || col < 0 || col >= self.cols {
            return None;
        }
        Some(&self.hexes[(row * self.cols + col) as usize])
    }

    pub fn get_mut(&mut self, hex: Hex) -> Option<&mut MapHex> {
        let (row, col) = hex.to_offset();
        if row < 0 || row >= self.rows || col < 0 || col >= self.cols {
            return None;
        }
        Some(&mut self.hexes[(row * self.cols + col) as usize])
    }

    pub fn in_bounds(&self, hex: Hex) -> bool {
        let (row, col) = hex.to_offset();
        row >= 0 && row < self.rows && col >= 0 && col < self.cols
    }

    /// Whether a road or railway crosses this hex (a transport overlay on top of
    /// the base terrain).
    pub fn has_road(&self, hex: Hex) -> bool {
        self.roads.contains(&hex)
    }

    /// Record that a road or railway crosses this hex.
    pub fn add_road(&mut self, hex: Hex) {
        if !self.roads.contains(&hex) {
            self.roads.push(hex);
        }
    }

    /// The CP a unit spends to *enter* `hex`. One per-hex terrain plus the §8.37
    /// exception: a swamp hex crossed by a road or railway is entered at the road
    /// cost instead of being impassable.
    pub fn entry_cost(&self, hex: Hex, motorized: bool) -> u8 {
        let terrain = self.get(hex).map(|m| m.terrain).unwrap_or(Terrain::Sea);
        match terrain {
            Terrain::Swamp if self.has_road(hex) => 1, // road/rail cost
            _ => terrain.move_cost(motorized),
        }
    }

    /// Whether a land unit can enter this hex at all, cost aside: not sea, and
    /// swamp only along a road or railway (\u00a78.37).
    pub fn enterable(&self, hex: Hex) -> bool {
        match self.get(hex).map(|m| m.terrain) {
            Some(Terrain::Sea) => false,
            Some(Terrain::Swamp) => self.has_road(hex),
            Some(_) => true,
            None => false,
        }
    }

    /// Whether a unit can *stand* here (arrive, deploy, hold a port or depot):
    /// passable and not swamp, whatever road runs through it.
    pub fn standable(&self, hex: Hex) -> bool {
        self.get(hex)
            .map(|m| m.terrain.passable() && m.terrain != Terrain::Swamp)
            .unwrap_or(false)
    }

    /// Compact serialized terrain: one string per offset row, one char per hex.
    pub fn terrain_grid(&self) -> Vec<String> {
        let mut rows = Vec::with_capacity(self.rows as usize);
        for row in 0..self.rows {
            let mut s = String::with_capacity(self.cols as usize);
            for col in 0..self.cols {
                let hex = Hex::from_offset(row, col);
                let t = self.get(hex).map(|m| m.terrain).unwrap_or(Terrain::Sea);
                s.push(t.code());
            }
            rows.push(s);
        }
        rows
    }

    /// Build an all-sea grid of `rows` x `cols` (odd-r offset).
    pub fn new_grid(rows: i16, cols: i16) -> Self {
        let mut hexes = Vec::with_capacity((rows * cols) as usize);
        for row in 0..rows {
            for col in 0..cols {
                hexes.push(MapHex::blank(Hex::from_offset(row, col)));
            }
        }
        Map {
            rows,
            cols,
            hexes,
            depots: Vec::new(),
            objectives: Vec::new(),
            roads: Vec::new(),
            cities: Vec::new(),
            forts: Vec::new(),
        }
    }

    /// Build a map from a set of (axial hex, terrain) cells, normalizing the
    /// offset bounding box to (0,0). Unlisted cells default to Sea.
    pub fn from_axial_hexes<I: IntoIterator<Item = (Hex, Terrain)>>(cells: I) -> Self {
        let cells: Vec<(Hex, Terrain)> = cells.into_iter().collect();
        if cells.is_empty() {
            return Map::new_grid(0, 0);
        }
        let min_row = cells.iter().map(|(h, _)| h.r).min().unwrap();
        let max_row = cells.iter().map(|(h, _)| h.r).max().unwrap();
        let min_col = cells.iter().map(|(h, _)| h.to_offset().1).min().unwrap();
        let max_col = cells.iter().map(|(h, _)| h.to_offset().1).max().unwrap();
        let rows = (max_row - min_row + 1).max(1);
        let cols = (max_col - min_col + 1).max(1);
        let mut map = Map::new_grid(rows, cols);
        for (h, t) in cells {
            let (r, c) = h.to_offset();
            let norm = Hex::from_offset(r - min_row, c - min_col);
            if let Some(mh) = map.get_mut(norm) {
                mh.terrain = t;
            }
        }
        map
    }

    /// Set the terrain of every hex in an offset row/col rectangle.
    pub fn fill_terrain(&mut self, rows: std::ops::Range<i16>, cols: std::ops::Range<i16>, t: Terrain) {
        for row in rows {
            for col in cols.clone() {
                let hex = Hex::from_offset(row, col);
                if let Some(h) = self.get_mut(hex) {
                    h.terrain = t;
                }
            }
        }
    }

    pub fn set_terrain(&mut self, row: i16, col: i16, t: Terrain) {
        let hex = Hex::from_offset(row, col);
        if let Some(h) = self.get_mut(hex) {
            h.terrain = t;
        }
    }

    pub fn add_depot(&mut self, row: i16, col: i16, side: Side, name: &str, capacity: u32) -> Hex {
        self.add_depot_site(row, col, side, name, capacity, 0)
    }

    /// Mark a major-city hex.
    pub fn add_city(&mut self, row: i16, col: i16, level: u8) {
        self.cities.push((Hex::from_offset(row, col), level));
    }

    /// The fortification level of a major city (§25.12), 0 elsewhere.
    pub fn city_level(&self, hex: Hex) -> u8 {
        self.cities
            .iter()
            .find(|(h, _)| *h == hex)
            .map_or(0, |(_, level)| *level)
    }

    /// Emplace a constructed fortification.
    pub fn add_fort(&mut self, hex: Hex, level: u8) {
        self.forts.push((hex, level));
    }

    /// The fortification level of any hex: a major city's, or a constructed
    /// fort's (§25.0), 0 where there is neither.
    pub fn fort_level(&self, hex: Hex) -> u8 {
        self.forts
            .iter()
            .find(|(h, _)| *h == hex)
            .map_or_else(|| self.city_level(hex), |(_, level)| *level)
    }

    /// A published port: its weekly max supply points and §55.3 efficiency level.
    pub fn add_port(
        &mut self,
        row: i16,
        col: i16,
        side: Side,
        name: &str,
        capacity: u32,
        max_efficiency: u32,
    ) -> Hex {
        self.add_depot_site(row, col, side, name, capacity, max_efficiency)
    }

    fn add_depot_site(
        &mut self,
        row: i16,
        col: i16,
        side: Side,
        name: &str,
        capacity: u32,
        max_efficiency: u32,
    ) -> Hex {
        let hex = Hex::from_offset(row, col);
        if let Some(h) = self.get_mut(hex) {
            let site = match h.site.take() {
                // The port a victory objective stands on keeps both.
                Some(Site::Objective { .. }) | Some(Site::DepotObjective { .. }) => {
                    Site::DepotObjective {
                        side,
                        name: name.to_string(),
                        capacity,
                        max_efficiency,
                    }
                }
                _ => Site::Depot {
                    side,
                    name: name.to_string(),
                    capacity,
                    max_efficiency,
                },
            };
            h.site = Some(site);
            h.name = Some(name.to_string());
        }
        self.depots.push(hex);
        hex
    }

    pub fn add_objective(&mut self, row: i16, col: i16, name: &str) -> Hex {
        let hex = Hex::from_offset(row, col);
        if let Some(h) = self.get_mut(hex) {
            let site = match h.site.take() {
                Some(Site::Depot {
                    side,
                    capacity,
                    max_efficiency,
                    ..
                })
                | Some(Site::DepotObjective {
                    side,
                    capacity,
                    max_efficiency,
                    ..
                }) => Site::DepotObjective {
                    side,
                    name: name.to_string(),
                    capacity,
                    max_efficiency,
                },
                _ => Site::Objective {
                    name: name.to_string(),
                },
            };
            h.site = Some(site);
            h.name = Some(name.to_string());
        }
        self.objectives.push(hex);
        hex
    }

    /// Depots the scenario starts with for `side`. For the side a depot
    /// currently supplies after captures, use `GameState::depots_of`.
    pub fn depots_of(&self, side: Side) -> Vec<Hex> {
        self.depots
            .iter()
            .copied()
            .filter(|&h| {
                self.get(h)
                    .and_then(|m| m.site.as_ref())
                    .and_then(|s| s.depot())
                    .map(|(s, _, _)| s == side)
                    .unwrap_or(false)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swamp_entry_requires_a_road() {
        let mut map = Map::new_grid(3, 3);
        let swamp = Hex::from_offset(1, 1);
        map.set_terrain(1, 1, Terrain::Swamp);

        // Without a road the swamp is impassable by cost (\u00a78.37).
        assert_eq!(map.entry_cost(swamp, false), u8::MAX);
        assert_eq!(map.entry_cost(swamp, true), u8::MAX);

        // A road crossing it opens it at the road cost, for foot and motor alike.
        map.add_road(swamp);
        assert!(map.has_road(swamp));
        assert_eq!(map.entry_cost(swamp, false), 1);
        assert_eq!(map.entry_cost(swamp, true), 1);

        // The overlay leaves ordinary terrain's cost untouched.
        let clear = Hex::from_offset(0, 1);
        map.set_terrain(0, 1, Terrain::Clear);
        assert_eq!(map.entry_cost(clear, false), Terrain::Clear.move_cost(false));
        assert_eq!(map.entry_cost(clear, true), Terrain::Clear.move_cost(true));
    }
}
