//! The state digest used to verify replays.

use super::*;

impl GameState {
    /// Canonical, order-independent dump of the mutable state.
    ///
    /// `GameState` cannot go through `serde_json` — its maps are keyed by hexes,
    /// which JSON cannot express — so a replay check compares this instead: equal
    /// digests mean an identical position. Field order is fixed and every
    /// collection is sorted, so the digest never depends on hash-map iteration
    /// order. Hash it (fnv/sha) when a short fingerprint is wanted; the string
    /// itself is for debugging a mismatch.
    pub fn digest(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "state|{}|{}|seed={}|turn={}|stage={}|phase={:?}|active={:?}|first={:?}|initiative={:?}|declaring={}|winner={:?}|over={}|next_unit={}|rng={:016x}\n",
            self.scenario_id,
            self.scenario_name,
            self.seed,
            self.turn,
            self.stage,
            self.phase,
            self.active,
            self.first_this_turn,
            self.initiative,
            self.declaring,
            self.winner,
            self.game_over,
            self.next_unit_id,
            self.rng.state(),
        ));

        let mut ids: Vec<UnitId> = self.units.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            let u = &self.units[&id];
            out.push_str(&format!(
                "unit={id}|{:?}|{:?}|str={}/{}|mp={}/{}|fuel={}/{}|ammo={}/{}|water={}/{}|supply={:?}|morale={}|contact={}|cohesion={}|overrun={}|unfed={}|aa={}|assault={}/{}|hex={:?}|attacked={}|assaulted={}|halted={}|zoc={}|answered={}/{}|barrage={}/{}\n",
                u.side,
                u.kind,
                u.strength,
                u.max_strength,
                u.movement,
                u.movement_allowance,
                u.fuel,
                u.fuel_capacity,
                u.ammo,
                u.ammo_capacity,
                u.water,
                u.dry,
                u.supply,
                u.morale,
                u.contact,
                u.cohesion,
                u.overrun,
                u.unfed,
                u.aa,
                u.raw_off,
                u.raw_def,
                u.hex,
                u.has_attacked,
                u.assaulted,
                u.halted,
                u.zoc_stopped,
                u.close_assaulted,
                u.barraged,
                u.raw_barrage,
                u.line_battalions,
            ));
        }

        for hex in &self.vacated {
            out.push_str(&format!("vacated={},{}\n", hex.q, hex.r));
        }

        out.push_str(&format!(
            "convoy_tons={}|mix={:?}\n",
            self.axis_convoy_tons, self.convoy_mix
        ));
        let mut tonnage: Vec<(&Hex, &u64)> = self.port_tonnage.iter().collect();
        tonnage.sort_by_key(|(h, _)| (h.r, h.q));
        for (h, v) in tonnage {
            out.push_str(&format!("tonnage={},{}=|{}\n", h.q, h.r, v));
        }
        let mut stock: Vec<(&Hex, &Stock)> = self.depot_stock.iter().collect();
        stock.sort_by_key(|(h, _)| (h.r, h.q));
        for (h, v) in stock {
            out.push_str(&format!("stock={},{}=|{}\n", h.q, h.r, v));
        }

        let mut damage: Vec<(&Hex, &u32)> = self.depot_damage.iter().collect();
        damage.sort_by_key(|(h, _)| (h.r, h.q));
        for (h, v) in damage {
            out.push_str(&format!("damage={},{}=|{}\n", h.q, h.r, v));
        }
        let mut bombed: Vec<(i16, i16)> = self
            .depot_bombed_stage
            .iter()
            .map(|h| (h.r, h.q))
            .collect();
        bombed.sort_unstable();
        if !bombed.is_empty() {
            out.push_str(&format!("port_bombed={bombed:?}\n"));
        }

        let mut dumps: Vec<(&Hex, &ForwardDump)> = self.forward_dumps.iter().collect();
        dumps.sort_by_key(|(h, _)| (h.r, h.q));
        for (h, dump) in dumps {
            out.push_str(&format!(
                "forward_dump={},{}|{:?}|cap={}\n",
                h.q, h.r, dump.side, dump.capacity
            ));
        }

        let mut trucks: Vec<(&Side, &u32)> = self.trucks.iter().collect();
        trucks.sort_by_key(|(s, _)| format!("{s:?}"));
        for (s, v) in trucks {
            out.push_str(&format!("trucks={s:?}|{v}\n"));
        }

        for side in [Side::Allied, Side::Axis] {
            let order = self.supply_order(side);
            out.push_str(&format!("supply_order={side:?}|{order:?}\n"));
            let assignments = self.truck_assignments(side);
            if !assignments.is_empty() {
                out.push_str(&format!("truck_order={side:?}|{assignments:?}\n"));
            }
            let mut shortages = self
                .supply_shortages
                .get(&side)
                .cloned()
                .unwrap_or_default();
            shortages.sort_by_key(|s| s.unit);
            for s in shortages {
                out.push_str(&format!(
                    "shortage={side:?}|{}|{}|{:?}|demand={}|strength={}\n",
                    s.unit, s.name, s.reason, s.demand, s.strength_lost
                ));
            }
        }

        let mut recon: Vec<(String, Vec<(i16, i16)>)> = self
            .recon
            .iter()
            .map(|(side, hexes)| {
                let mut hexes: Vec<(i16, i16)> = hexes.iter().map(|h| (h.r, h.q)).collect();
                hexes.sort_unstable();
                (format!("{side:?}"), hexes)
            })
            .collect();
        recon.sort_by(|a, b| a.0.cmp(&b.0));
        for (side, hexes) in recon {
            out.push_str(&format!("recon={side}|{hexes:?}\n"));
        }

        out.push_str(&format!("reinforcements={}\n", self.reinforcements.len()));
        // Only where the state exists, so the older scenarios' digests stand.
        if self.rules.automatic.is_some() {
            out.push_str(&format!("city_stages={}\n", self.city_stages));
        }
        if self.rules.open_theatre {
            for side in [Side::Allied, Side::Axis] {
                let mut depots: Vec<(i16, i16)> =
                    self.depots_of(side).iter().map(|h| (h.r, h.q)).collect();
                depots.sort_unstable();
                out.push_str(&format!("depots={side:?}|{depots:?}\n"));
            }
        } else {
            // Defensive for states whose owners were changed without the
            // open-theatre rule: list only hands that differ, so legacy
            // scenarios' digests stand.
            let mut changed: Vec<(i16, i16, Side)> = self
                .map
                .depots
                .iter()
                .filter_map(|&hex| {
                    let starting = self
                        .map
                        .get(hex)
                        .and_then(|m| m.site.as_ref())
                        .and_then(|s| s.depot())
                        .map(|(side, _, _)| side);
                    let current = self.depot_owner(hex)?;
                    (Some(current) != starting).then_some((hex.r, hex.q, current))
                })
                .collect();
            changed.sort_unstable_by_key(|&(r, q, _)| (r, q));
            for (r, q, side) in changed {
                out.push_str(&format!("owner={q},{r}=|{side:?}\n"));
            }
        }
        out
    }
}
