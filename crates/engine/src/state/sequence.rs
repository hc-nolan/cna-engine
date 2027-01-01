//! Turn sequence, arrivals, elimination and the end of the game.

use super::*;
use crate::side::Nationality;

impl GameState {
    /// §7.12–7.14: once a Game-Turn each side adds its §7.2 rating to a die,
    /// and the higher total holds the Initiative; ties roll again.
    fn determine_initiative(&mut self) -> Side {
        let game_turn = self.turn + self.rules.turns_elapsed;
        if let Some((side, through)) = self.rules.opening_initiative {
            if game_turn <= through {
                return side;
            }
        }
        let allied = crate::charts::commonwealth_initiative(game_turn);
        let axis = self.axis_initiative(game_turn);
        loop {
            let allied_total = allied + self.rng.between(1, 6) as u8;
            let axis_total = axis + self.rng.between(1, 6) as u8;
            if allied_total != axis_total {
                return if allied_total > axis_total {
                    Side::Allied
                } else {
                    Side::Axis
                };
            }
        }
    }

    /// §7.2. Rommel has no counter here, so he is on the map from his arrival,
    /// except for the Game-Turns §31 sends him to Germany (12 on two dice).
    pub(super) fn axis_initiative(&mut self, game_turn: u32) -> u8 {
        if game_turn >= crate::charts::ROMMEL_ARRIVES {
            let dice = self.rng.between(1, 6) + self.rng.between(1, 6);
            return if dice == 12 { 3 } else { 6 };
        }
        let germans = self.units.values().any(|u| {
            u.nationality == Nationality::German && u.kind != UnitType::Air && u.hex.is_some()
        });
        if germans {
            3
        } else {
            1
        }
    }

    /// Open an Operations Stage: the initiative holder is to act, and may
    /// still hand the first move to the enemy.
    fn open_stage(&mut self) {
        self.first_this_turn = self.initiative;
        self.declaring = true;
        self.active = self.initiative;
    }

    /// §7.11: settle who moves first in this Operations Stage.
    pub(crate) fn declare_initiative(&mut self, move_first: bool) {
        self.declaring = false;
        self.first_this_turn = if move_first {
            self.initiative
        } else {
            self.initiative.other()
        };
        self.log.push(Event::InitiativeDeclared {
            turn: self.turn,
            stage: self.stage,
            side: self.initiative,
            move_first,
        });
        if !move_first {
            self.active = self.first_this_turn;
            self.reset_stage();
        }
    }

    /// Start a new Game-Turn (week): initiative, weekly supply and attrition
    /// for both sides, reinforcements, then the first Operations Stage. New
    /// arrivals land after supply with their own stocks; they are not added to
    /// the supply order, so the side must list them before their first weekly
    /// supply phase.
    pub(crate) fn begin_week(&mut self) {
        self.withdraw_formations();
        self.prune_truck_assignments();
        self.stage = 1;
        self.initiative = self.determine_initiative();
        let (year, month) = self.current_month();
        let tons = crate::charts::monthly_tonnage(year, month, self.rng.between(1, 6) as u8)
            .unwrap_or(0);
        // §56.21: the table gives the tonnage for one Game-Turn.
        self.axis_convoy_tons = tons;
        self.log.push(Event::Convoy {
            turn: self.turn,
            tons,
            mix: self.convoy_mix,
        });
        self.replenish_depots();
        for (s, n) in self.truck_pool {
            self.trucks.insert(s, n);
        }
        self.log.push(Event::TurnStart {
            turn: self.turn,
            side: self.initiative,
        });
        for side in [Side::Allied, Side::Axis] {
            self.active = side;
            // The opening week deploys with full stocks and no previous supply
            // order to apply. Attrition is the price of a week without supply,
            // and the opening week has no previous week: charging it on turn 1
            // punished a scenario's own deployment before either player moved.
            if self.turn > 1 {
                self.run_supply();
                self.weekly_attrition();
            } else {
                self.supply_shortages.insert(side, Vec::new());
            }
        }
        self.place_reinforcements();
        self.start_stage_water();
        self.open_stage();
        self.renew_cp();
        self.reset_stage();
    }

    pub(crate) fn end_side_turn(&mut self) {
        self.log.push(Event::TurnEnd {
            turn: self.turn,
            side: self.active,
        });
        self.end_stage_water();
        self.capture_depots();
        if self.active == self.first_this_turn.other() {
            // §15.81: Engaged markers come off at the end of the Operations Stage.
            for unit in self.units.values_mut() {
                unit.contact = false;
            }
            self.recover_ports();
            if let Some(outcome) = self.automatic_victory() {
                self.finish(outcome);
                return;
            }
            // Both sides have acted this Operations Stage.
            if self.stage >= 3 {
                if self.turn >= self.turn_horizon {
                    self.resolve_horizon();
                    return;
                }
                self.turn += 1;
                self.begin_week();
            } else {
                self.stage += 1;
                self.open_stage();
                self.start_stage_water();
                self.renew_cp();
                self.reset_stage();
            }
        } else {
            self.active = self.first_this_turn.other();
            self.reset_stage();
        }
    }

    pub(super) fn place_reinforcements(&mut self) {
        let mut to_place = Vec::new();
        let mut remaining = Vec::new();
        for (turn, spec) in std::mem::take(&mut self.reinforcements) {
            if turn <= self.turn {
                to_place.push(spec);
            } else {
                remaining.push((turn, spec));
            }
        }
        self.reinforcements = remaining;

        for spec in to_place {
            let hex = self.arrival_hex(Hex::from_offset(spec.row, spec.col));
            let id = self.next_unit_id;
            self.next_unit_id += 1;
            let splits: Vec<crate::campaign::ObSplit> = self
                .rules
                .ob_splits
                .iter()
                .filter(|s| {
                    s.turn == self.turn && s.side == spec.side && s.child == spec.name
                })
                .cloned()
                .collect();
            let mut overlap_max: u32 = 0;
            let mut overlap_current: u32 = 0;
            let mut detached = Vec::new();
            let mut eliminated_parents = Vec::new();
            for split in splits {
                let Some((parent_id, parent)) = self.units.iter_mut().find(|(_, u)| {
                    !u.eliminated() && u.side == split.side && u.name == split.parent
                }) else {
                    continue;
                };
                let parent_id = *parent_id;
                let removed_max = u32::from(split.strength).min(u32::from(parent.max_strength));
                let moved = if parent.max_strength > 0 {
                    let scaled = (u32::from(parent.strength) * removed_max
                        + u32::from(parent.max_strength) / 2)
                        / u32::from(parent.max_strength);
                    scaled.min(u32::from(parent.strength))
                } else {
                    0
                };
                parent.max_strength -= removed_max as u8;
                parent.strength -= moved as u8;
                parent.fuel_rate = parent.fuel_rate.saturating_sub(split.fuel_rate);
                parent.sync_fuel();
                parent.raw_off = parent.raw_off.saturating_sub(split.raw_off);
                parent.raw_def = parent.raw_def.saturating_sub(split.raw_def);
                parent.raw_barrage = parent.raw_barrage.saturating_sub(split.raw_barrage);
                parent.line_battalions =
                    parent.line_battalions.saturating_sub(split.line_battalions);
                parent.aa = parent.aa.saturating_sub(split.aa);
                overlap_max += removed_max;
                overlap_current += moved;
                detached.push((
                    parent_id,
                    parent.name.clone(),
                    moved as u8,
                    removed_max as u8,
                ));
                if parent.strength == 0 && !eliminated_parents.contains(&parent_id) {
                    eliminated_parents.push(parent_id);
                }
            }
            for (parent_id, parent_name, strength, max_strength) in detached {
                self.log.push(Event::Detached {
                    turn: self.turn,
                    parent: parent_id,
                    parent_name,
                    child: id,
                    child_name: spec.name.clone(),
                    strength,
                    max_strength,
                });
            }
            for parent_id in eliminated_parents {
                self.eliminate_unit(parent_id, "OB split");
            }
            let child_strength = {
                let full = u32::from(spec.strength);
                let detached_full = overlap_max.min(full);
                (full - detached_full + overlap_current).min(full) as u8
            };
            let mut unit = Unit::rated(
                id,
                &spec.name,
                spec.side,
                spec.nationality,
                spec.kind,
                spec.strength,
                spec.organization,
                spec.morale,
                spec.aa,
                spec.raw_off,
                spec.raw_def,
                hex,
            );
            unit = unit
                .with_fuel_rate(spec.fuel_rate)
                .with_make_up(spec.ammo_rate, spec.infantry_toe, spec.battalions, spec.hq_toe)
                .with_barrage(spec.raw_barrage, spec.line_battalions);
            unit.strength = child_strength;
            unit.refill_tanks();
            self.log.push(Event::Reinforcement {
                turn: self.turn,
                unit: id,
                name: unit.name.clone(),
                side: unit.side,
                kind: unit.kind,
                strength: unit.strength,
                max_strength: unit.max_strength,
                hex,
            });
            self.units.insert(id, unit);
        }
    }

    /// §6.14: CPA covers both players' portions of an Operations Stage, so both
    /// sides' points come back together when the stage starts.
    fn renew_cp(&mut self) {
        for unit in self.units.values_mut().filter(|u| !u.eliminated()) {
            // §6.24: a stage with no CP spent earns five RP, up to zero.
            let rested = unit.movement == unit.movement_allowance && unit.overrun == 0;
            if rested && unit.cohesion < 0 {
                unit.cohesion = (unit.cohesion + 5).min(0);
            }
            unit.overrun = 0;
            unit.movement_allowance = unit.kind.movement_allowance();
            unit.movement = unit.movement_allowance;
        }
    }

    /// Start the active side's Movement and Combat Phase.
    pub(crate) fn reset_stage(&mut self) {
        self.phase = Phase::Movement;
        self.vacated.clear();
        let side = self.active;
        for unit in self.units.values_mut() {
            unit.defence_cp = 0;
            unit.attack_cp = 0;
            unit.has_attacked = false;
            unit.assaulted = false;
            unit.halted = false;
            unit.zoc_stopped = false;
            unit.close_assaulted = false;
            unit.barraged = 0;
            if unit.side == side && !unit.eliminated() {
                unit.missions = unit.missions_allowance;
            }
        }
    }

    /// End the Movement Segment and open a Combat Segment (§8.22). Phasing units
    /// more than two hexes from every enemy combat unit move no more this phase
    /// (§8.23), and each side's combat limits start again.
    pub(crate) fn open_combat_segment(&mut self) {
        // A hex the enemy left is open until the next Movement Segment is over
        // (§10.24), however many Combat Segments come before it.
        if self.phase != Phase::Combat {
            self.vacated.clear();
        }
        self.phase = Phase::Combat;
        let side = self.active;
        let enemies: Vec<Hex> = self
            .units
            .values()
            .filter(|u| u.side != side && u.kind != UnitType::Air)
            .filter_map(|u| u.hex)
            .collect();
        for unit in self.units.values_mut() {
            unit.defence_cp = 0;
            unit.attack_cp = 0;
            unit.has_attacked = false;
            unit.assaulted = false;
            unit.zoc_stopped = false;
            if unit.side == side && unit.kind != UnitType::Air {
                if let Some(hex) = unit.hex {
                    unit.halted |= !enemies.iter().any(|enemy| enemy.distance(hex) <= 2);
                }
            }
        }
    }

    pub(crate) fn eliminate_unit(&mut self, id: UnitId, _cause: &str) {
        let unit = self.units.get_mut(&id).unwrap();
        unit.hex = None;
        unit.strength = 0;
        unit.movement = 0;
        let name = unit.name.clone();
        let side = unit.side;
        self.log.push(Event::Elimination {
            turn: self.turn,
            unit: id,
            name,
            side,
        });
    }

    pub fn objectives_controlled(&self, side: Side) -> i32 {
        let mut score = 0;
        for &hex in &self.map.objectives {
            let occupant = self
                .units
                .values()
                .find(|u| !u.eliminated() && u.hex == Some(hex));
            if let Some(u) = occupant {
                if u.side == side {
                    score += 1;
                }
            }
        }
        score
    }

    pub(super) fn resolve_horizon(&mut self) {
        if let Some(outcome) = self.judge() {
            self.finish(outcome);
            return;
        }
        let allied = self.objectives_controlled(Side::Allied);
        let axis = self.objectives_controlled(Side::Axis);
        let (winner, reason) = if allied > axis {
            (Some(Side::Allied), VictoryReason::ObjectiveControl)
        } else if axis > allied {
            (Some(Side::Axis), VictoryReason::ObjectiveControl)
        } else {
            (None, VictoryReason::Draw)
        };
        self.finish(Outcome {
            winner,
            reason,
            allied_score: allied,
            axis_score: axis,
            grade: None,
        });
    }

    pub(super) fn finish(&mut self, outcome: Outcome) {
        self.winner = outcome.winner;
        self.game_over = true;
        self.phase = Phase::GameOver;
        if let Some(w) = outcome.winner {
            self.log.push(Event::Victory {
                turn: self.turn,
                side: w,
                reason: outcome.reason,
            });
        }
        self.log.push(Event::GameOver { outcome });
    }

    pub fn is_over(&self) -> bool {
        self.game_over
    }
}
