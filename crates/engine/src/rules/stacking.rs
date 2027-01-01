//! How many units a hex holds (§9, limits from the §8.37 chart).

use super::*;

/// §9.33: what a road or track carries.
const ROAD_LIMIT: u32 = 5;
/// §9.25: loose companies and batteries a hex outside a major city holds.
const LOOSE_COMPANIES: usize = 5;

impl Unit {
    /// §9.14-15: air units have no Stacking Point value.
    pub(crate) fn stacking_points(&self) -> u32 {
        match self.kind {
            UnitType::Air => 0,
            _ => u32::from(self.organization.rank()),
        }
    }
}

impl GameState {
    fn major_city(&self, hex: Hex) -> bool {
        self.map.city_level(hex) > 0
            || self.map.get(hex).is_some_and(|m| m.terrain == Terrain::MajorCity)
    }

    /// The most Stacking Points that may end movement in `hex`.
    pub(crate) fn stacking_limit(&self, hex: Hex) -> u32 {
        if self.major_city(hex) {
            8
        } else if self.map.get(hex).is_some_and(|m| m.terrain == Terrain::Mountain) {
            3
        } else {
            6
        }
    }

    /// The ground units on `hex`, in id order.
    pub(crate) fn ground_units_at(&self, hex: Hex) -> Vec<&Unit> {
        let mut units: Vec<&Unit> = self
            .units
            .values()
            .filter(|u| u.hex == Some(hex) && u.kind != UnitType::Air)
            .collect();
        units.sort_unstable_by_key(|u| u.id);
        units
    }

    /// `side`'s points on `hex`, not counting `except`.
    fn points_at(&self, hex: Hex, side: Side, except: UnitId) -> u32 {
        self.units
            .values()
            .filter(|u| u.hex == Some(hex) && u.side == side && u.id != except)
            .map(Unit::stacking_points)
            .sum()
    }

    /// §9.31: whether `unit` may cease movement on `hex`.
    pub(crate) fn fits(&self, unit: &Unit, hex: Hex) -> bool {
        if unit.kind == UnitType::Air {
            return true;
        }
        if unit.stacking_points() == 0 {
            return self.major_city(hex)
                || self
                    .ground_units_at(hex)
                    .iter()
                    .filter(|u| u.id != unit.id && u.stacking_points() == 0)
                    .count()
                    < LOOSE_COMPANIES;
        }
        self.points_at(hex, unit.side, unit.id) + unit.stacking_points() <= self.stacking_limit(hex)
    }

    /// The CP `unit` spends to enter `hex`. §9.33: a motorized unit that would
    /// put more than five points on a road or track goes around, without the
    /// road's benefit.
    pub(crate) fn step_cost(&self, unit: &Unit, hex: Hex) -> u8 {
        let motorized = unit.kind.is_mobile();
        let cost = self.map.entry_cost(hex, motorized);
        let Some(terrain) = self.map.get(hex).map(|m| m.terrain) else {
            return cost;
        };
        let road_terrain = matches!(terrain, Terrain::Road | Terrain::Coast | Terrain::Track);
        if !motorized
            || !(road_terrain || self.map.has_road(hex))
            || self.points_at(hex, unit.side, unit.id) + unit.stacking_points() <= ROAD_LIMIT
        {
            return cost;
        }
        if road_terrain {
            Terrain::Clear.move_cost(motorized)
        } else {
            terrain.move_cost(motorized)
        }
    }

    pub(crate) fn enemy_occupies(&self, hex: Hex, side: Side) -> bool {
        self.units.values().any(|u| u.side != side && u.hex == Some(hex))
    }
}
