//! Depots, ports, wells and what they hold.

use super::*;

impl GameState {
    /// The side a depot currently supplies. Falls back to the map's starting
    /// owner so states saved before owners were tracked still load.
    pub fn depot_owner(&self, hex: Hex) -> Option<Side> {
        if let Some(dump) = self.forward_dumps.get(&hex) {
            return Some(dump.side);
        }
        if let Some(&side) = self.depot_owners.get(&hex) {
            return Some(side);
        }
        self.map
            .get(hex)
            .and_then(|m| m.site.as_ref())
            .and_then(|s| s.depot())
            .map(|(side, _, _)| side)
    }

    /// Whether `hex` is a player-built forward dump.
    pub fn is_forward_dump(&self, hex: Hex) -> bool {
        self.forward_dumps.contains_key(&hex)
    }

    /// Forward dumps, sorted by hex for deterministic observations and digests.
    pub fn forward_dumps(&self) -> Vec<(Hex, Side)> {
        let mut dumps: Vec<(Hex, Side)> = self
            .forward_dumps
            .iter()
            .map(|(&hex, dump)| (hex, dump.side))
            .collect();
        dumps.sort_by_key(|(hex, _)| (hex.r, hex.q));
        dumps
    }

    /// A depot's display name: its printed name on the map, or "Forward dump".
    pub fn depot_name(&self, hex: Hex) -> Option<String> {
        if self.map.get(hex).and_then(|m| m.site.as_ref()).and_then(|s| s.depot()).is_some() {
            return self
                .map
                .get(hex)
                .and_then(|m| m.site.as_ref())
                .and_then(|s| s.depot())
                .map(|(_, name, _)| name.to_string());
        }
        self.is_forward_dump(hex).then(|| "Forward dump".to_string())
    }

    /// Depots currently supplying `side`, map depots first in map order, then
    /// forward dumps in hex order.
    pub fn depots_of(&self, side: Side) -> Vec<Hex> {
        let mut depots: Vec<Hex> = self
            .map
            .depots
            .iter()
            .copied()
            .filter(|&hex| self.depot_owner(hex) == Some(side))
            .collect();
        depots.extend(
            self.forward_dumps()
                .into_iter()
                .filter(|(_, dump_side)| *dump_side == side)
                .map(|(hex, _)| hex),
        );
        depots
    }

    /// A depot's listed maximum weekly capacity, before damage or efficiency.
    pub fn depot_capacity(&self, hex: Hex) -> u32 {
        if let Some(dump) = self.forward_dumps.get(&hex) {
            return dump.capacity.total();
        }
        self.map
            .get(hex)
            .and_then(|m| m.site.as_ref())
            .and_then(|s| s.depot())
            .map(|(_, _, capacity)| capacity)
            .unwrap_or(0)
    }

    /// The published maximum efficiency of a port; 0 for a plain supply dump
    /// (including every forward dump).
    pub fn depot_max_efficiency(&self, hex: Hex) -> u32 {
        if self.forward_dumps.contains_key(&hex) {
            return 0;
        }
        self.map
            .get(hex)
            .and_then(|m| m.site.as_ref())
            .map(|s| s.depot_max_efficiency())
            .unwrap_or(0)
    }

    /// Published §54.5 dump maxima for a forward dump on this terrain.
    pub(crate) fn forward_dump_capacity(terrain: Terrain) -> Stock {
        let row = match terrain {
            Terrain::Village => 0,
            Terrain::MajorCity => 2,
            _ => 1,
        };
        let [ammo, fuel, stores, water] = DUMP_MAXIMA[row];
        Stock { ammo, fuel, stores, water }
    }

    /// What a depot may hold of each commodity: the §54 dump maxima for a
    /// forward dump, the port's tonnage in that cargo otherwise.
    pub fn stock_limit(&self, hex: Hex) -> Stock {
        if let Some(dump) = self.forward_dumps.get(&hex) {
            let damage = self.depot_damage.get(&hex).copied().unwrap_or(0);
            return Stock::from_fn(|r| dump.capacity[r].saturating_sub(damage));
        }
        let tons = self.depot_limit(hex);
        Stock::from_fn(|r| r.points_in(tons))
    }

    /// A port's current efficiency level (0 for a non-port depot).
    pub fn depot_efficiency(&self, hex: Hex) -> u32 {
        let max = self.depot_max_efficiency(hex);
        if max == 0 {
            return max;
        }
        let damage = self.depot_damage.get(&hex).copied().unwrap_or(0);
        max.saturating_sub(damage.min(max))
    }

    /// Current weekly supply a depot can deliver. Ports scale by current/max
    /// efficiency (§55.3), rounding each Operations Stage's tonnage upward;
    /// plain dumps lose capacity points directly.
    pub fn depot_limit(&self, hex: Hex) -> u32 {
        let max_cap = self.depot_capacity(hex);
        let max_eff = self.depot_max_efficiency(hex);
        let damage = self.depot_damage.get(&hex).copied().unwrap_or(0);
        if max_eff == 0 {
            return max_cap.saturating_sub(damage);
        }
        let eff = max_eff.saturating_sub(damage.min(max_eff));
        let per_stage = max_cap / STAGES_PER_WEEK;
        let current_stage = (per_stage * eff + max_eff - 1) / max_eff;
        current_stage * STAGES_PER_WEEK
    }

    /// Bomb damage heals one efficiency level per undamaged Operations Stage
    /// (§55.3).
    pub(super) fn recover_ports(&mut self) {
        let bombed = std::mem::take(&mut self.depot_bombed_stage);
        let ports: Vec<Hex> = self
            .map
            .depots
            .iter()
            .copied()
            .filter(|&d| self.depot_max_efficiency(d) > 0)
            .collect();
        for d in ports {
            if bombed.contains(&d) {
                continue;
            }
            if let Some(dmg) = self.depot_damage.get_mut(&d) {
                *dmg = dmg.saturating_sub(1);
            }
            if self.depot_damage.get(&d) == Some(&0) {
                self.depot_damage.remove(&d);
            }
        }
    }

    /// Map the 1-based Game-Turn to a (year, month), four weeks per month,
    /// starting from the scenario's calendar date.
    pub(super) fn current_month(&self) -> (u32, u32) {
        let months_elapsed = self.turn.saturating_sub(1) / 4;
        let total = self.start_month + months_elapsed; // 1-based
        let year = self.start_year + (total - 1) / 12;
        let month = (total - 1) % 12 + 1;
        (year, month)
    }

    /// Replenish each depot's weekly stock. Allies draw on unlimited reserves
    /// (bounded by port capacity); Axis supply arrives by sea and is allocated
    /// proportionally to port capacity, capped by the weekly convoy tonnage.
    pub(crate) fn replenish_depots(&mut self) {
        let mut stocks = self.stocked_depots(self.axis_convoy_tons);
        self.port_tonnage.clear();
        for &d in &self.map.depots.clone() {
            if self.depot_owner(d) == Some(Side::Allied) {
                self.port_tonnage
                    .insert(d, u64::from(self.depot_limit(d)) * 24);
            }
            // §52.13: drawing from a village or bir well is a die roll.
            let yields = match self.well(d) {
                Some(Well::Village) => VILLAGE_YIELD,
                Some(Well::Bir) => BIR_YIELD,
                _ => continue,
            };
            let roll = self.rng.between(1, 6) as usize - 1;
            if let Some(stock) = stocks.get_mut(&d) {
                stock.water = yields[roll];
            }
        }
        self.depot_stock = stocks;
    }

    /// The stocks a depot network would hold after a convoy of `tons`, without
    /// mutating the game state. Die-rolled wells show a middling yield.
    pub(super) fn stocked_depots(&self, tons: u32) -> HashMap<Hex, Stock> {
        let mut stocks = HashMap::new();
        let axis_cap: u64 = self
            .map
            .depots
            .iter()
            .copied()
            .filter(|&d| self.depot_owner(d) == Some(Side::Axis))
            .map(|d| u64::from(self.depot_limit(d)))
            .sum();
        for &d in &self.map.depots {
            let cap = self.depot_limit(d);
            let held = self.depot_stock.get(&d).copied().unwrap_or_default();
            let mut stock = if self.depot_owner(d) == Some(Side::Allied) {
                // §57: the Commonwealth has unlimited supplies; the port's
                // tonnage limits how much of them moves in a Game-Turn.
                Stock::from_fn(|r| r.points_in(cap))
            } else {
                // What landed earlier stays landed. The convoy splits between
                // ports by capacity, and none takes more than it can (§56.27).
                let mut stock = held;
                if let (Some(mix), true) = (self.convoy_mix, axis_cap > 0) {
                    let share = (u64::from(tons) * u64::from(cap) / axis_cap) as u32;
                    let landed = mix.load(share.min(cap));
                    for r in Resource::ALL {
                        stock[r] = stock[r].saturating_add(landed[r]);
                    }
                }
                stock
            };
            stock.water = match self.well(d) {
                Some(Well::Unlimited) => UNLIMITED_WATER,
                Some(Well::Village) => VILLAGE_YIELD[2],
                Some(Well::Bir) => BIR_YIELD[2],
                None => 0,
            };
            stocks.insert(d, stock);
        }
        // Forward dumps keep whatever the side moved into them.
        for &hex in self.forward_dumps.keys() {
            stocks.insert(hex, self.depot_stock.get(&hex).copied().unwrap_or_default());
        }
        stocks
    }

    /// The Axis tonnage expected next week, for the supply forecast. Same-month
    /// weeks reuse this week's; a month roll uses the chart's median die.
    pub(super) fn forecast_axis_tons(&self) -> u32 {
        let next_turn = self.turn + 1;
        let months_elapsed = next_turn.saturating_sub(1) / 4;
        let total = self.start_month + months_elapsed;
        let year = self.start_year + (total - 1) / 12;
        let month = (total - 1) % 12 + 1;
        if (year, month) == self.current_month() {
            self.axis_convoy_tons
        } else {
            crate::charts::monthly_tonnage(year, month, 3).unwrap_or(0)
        }
    }

    /// The well in a hex, if any: by its terrain or its name on the map.
    pub(crate) fn well(&self, hex: Hex) -> Option<Well> {
        let cell = self.map.get(hex)?;
        match cell.terrain {
            Terrain::Oasis | Terrain::MajorCity => return Some(Well::Unlimited),
            Terrain::Village => return Some(Well::Village),
            _ => {}
        }
        let named = cell
            .site
            .as_ref()
            .and_then(|s| s.depot())
            .map(|(_, name, _)| name)
            .or(cell.name.as_deref());
        named.and_then(well_at)
    }

    /// Points of a commodity that can still be drawn from a depot.
    pub(crate) fn available(&self, hex: Hex, resource: Resource) -> u32 {
        let stock = self.depot_stock.get(&hex).copied().unwrap_or_default();
        within_tonnage(stock[resource], self.port_tonnage.get(&hex).copied(), resource)
    }

    /// Take points out of a depot; the caller has checked they are there.
    pub(crate) fn draw(&mut self, hex: Hex, resource: Resource, points: u32) {
        let stock = self.depot_stock.entry(hex).or_default();
        stock[resource] = stock[resource].saturating_sub(points);
        if let Some(left) = self.port_tonnage.get_mut(&hex) {
            *left = left.saturating_sub(u64::from(points) * resource.tonnage_24ths());
        }
    }
}
