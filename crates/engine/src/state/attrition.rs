//! Weekly attrition and water at each Operations Stage.

use super::*;

impl GameState {
    pub(super) fn weekly_attrition(&mut self) {
        let side = self.active;
        let (year, month) = self.current_month();

        // Collect ids first to satisfy the borrow checker, in id order so the
        // event log (and with it every observation's recent history) is
        // reproducible run to run.
        let mut ids: Vec<UnitId> = self
            .units
            .values()
            .filter(|u| !u.eliminated() && u.side == side)
            .map(|u| u.id)
            .collect();
        ids.sort_unstable();

        for id in ids {
            let unit = self.units.get_mut(&id).unwrap();
            let was_out = unit.supply == SupplyStatus::OutOfSupply;
            let mut strength_lost = 0u32;
            let no_stores = self
                .supply_shortages
                .get(&side)
                .and_then(|list| list.iter().find(|s| s.unit == id))
                .is_some_and(|s| s.missing.contains(&Resource::Stores));
            unit.weeks_without_stores = if no_stores {
                unit.weeks_without_stores.saturating_add(1)
            } else {
                0
            };

            // CNA signature: fuel evaporates each Game-Turn (research-corrected
            // 6% baseline / 9% Commonwealth through August 1941), rounded down (§49.3).
            if unit.fuel > 0 {
                let rate: u8 = unit.nationality.fuel_evaporation_percent(year, month);
                let amount = unit.fuel * u32::from(rate) / 100;
                if amount > 0 {
                    unit.fuel = unit.fuel.saturating_sub(amount);
                    let subject = format!("{} (fuel {})", unit.name, unit.fuel);
                    self.log.push(Event::Evaporation {
                        turn: self.turn,
                        side,
                        subject,
                        amount,
                        rate_percent: rate,
                    });
                }
            }

            // §51.22: every second consecutive week without stores costs
            // infantry a progressively larger share: 2%, 4%, 6%...
            let weeks = u32::from(unit.weeks_without_stores);
            if weeks > 0 && weeks % 2 == 0 {
                let before = unit.strength;
                let loss = (u32::from(unit.infantry_points()) * weeks + 50) / 100;
                unit.strength = unit.strength.saturating_sub(loss.min(255) as u8);
                unit.sync_fuel();
                strength_lost = u32::from(before - unit.strength);
                if unit.strength == 0 {
                    self.eliminate_unit(id, "attrition (out of supply)");
                }
            }
            if was_out || strength_lost > 0 {
                let name = self
                    .units
                    .get(&id)
                    .map(|u| u.name.clone())
                    .unwrap_or_default();
                self.log.push(Event::SupplyCost {
                    turn: self.turn,
                    side,
                    unit: id,
                    name,
                    strength_lost,
                });
                if let Some(list) = self.supply_shortages.get_mut(&side) {
                    if let Some(entry) = list.iter_mut().find(|s| s.unit == id) {
                        entry.strength_lost = strength_lost;
                    }
                }
            }
        }

        // Air squadrons refit (separate pass to avoid holding a unit borrow
        // across the RNG): recover a share of the reserve (§38.37).
        let air_ids: Vec<UnitId> = self
            .units
            .values()
            .filter(|u| !u.eliminated() && u.side == side && u.kind == UnitType::Air)
            .map(|u| u.id)
            .collect();
        for id in air_ids {
            let reserve = {
                let u = &self.units[&id];
                u.max_strength.saturating_sub(u.strength)
            };
            if reserve == 0 {
                continue;
            }
            let pct = crate::charts::refit_percent(self.rng.between(1, 9) as u8);
            let recovered = ((reserve as u32 * pct as u32 + 99) / 100) as u8;
            let u = self.units.get_mut(&id).unwrap();
            u.strength = u.strength.saturating_add(recovered.max(1));
            u.sync_fuel();
        }
    }

    /// Per-Operations-Stage reset: fresh CP allowance, missions, and attack flag.
    /// Close the active side's Operations Stage: drink the water, and take a
    /// TOE point from infantry dry for a second stage running (§52.53).
    pub(super) fn end_stage_water(&mut self) {
        let side = self.active;
        let mut ids: Vec<UnitId> = self
            .units
            .values()
            .filter(|u| !u.eliminated() && u.side == side)
            .map(|u| u.id)
            .collect();
        ids.sort_unstable();
        for id in ids {
            let on_well = self.units[&id].hex.is_some_and(|h| self.well(h).is_some());
            let unit = self.units.get_mut(&id).unwrap();
            let moved = unit.movement < unit.movement_allowance || unit.has_attacked;
            if on_well || !unit.dry {
                unit.dry = false;
                unit.dry_stages = 0;
                if !on_well {
                    unit.water = unit.water.saturating_sub(unit.stage_water(moved));
                }
                continue;
            }
            unit.dry_stages = unit.dry_stages.saturating_add(1);
            if unit.dry_stages < 2 || unit.infantry_points() == 0 {
                continue;
            }
            unit.strength = unit.strength.saturating_sub(1);
            unit.sync_fuel();
            let (name, strength) = (unit.name.clone(), unit.strength);
            self.log.push(Event::SupplyCost {
                turn: self.turn,
                side,
                unit: id,
                name,
                strength_lost: 1,
            });
            if strength == 0 {
                self.eliminate_unit(id, "thirst");
            }
        }
    }

    /// Both sides share an Operations Stage (§52.4): as it starts, every unit
    /// either has that stage's water, from its load or a well, or is dry.
    pub(super) fn start_stage_water(&mut self) {
        let on_well: HashSet<UnitId> = self
            .units
            .values()
            .filter(|u| u.hex.is_some_and(|h| self.well(h).is_some()))
            .map(|u| u.id)
            .collect();
        for unit in self.units.values_mut() {
            unit.dry = !on_well.contains(&unit.id) && unit.water < unit.stage_water(true);
        }
    }
}
