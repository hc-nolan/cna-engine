//! What a rulebook scenario asks for beyond "hold more objectives": its own
//! victory conditions (§60.8, §63.9, §64.7), formations recalled from the
//! theatre, and ports that change hands.
//!
//! Every field defaults to the engine's original behaviour, so a scenario that
//! says nothing here plays — and a recorded game replays — exactly as before.

use crate::events::Event;
use crate::map::Hex;
use crate::side::Side;
use crate::state::GameState;
use crate::unit::{Organization, SupplyStatus, Unit, UnitType};
use crate::victory::{Grade, Outcome, VictoryReason};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CampaignRules {
    /// How the game is judged at the horizon.
    #[serde(default)]
    pub ending: Ending,
    /// §64.71 and §64.72: the wins that do not wait for the horizon.
    #[serde(default)]
    pub automatic: Option<Automatic>,
    /// Arrivals spill onto free ground beside a crowded entry port, and a depot
    /// belongs to whoever took it. A campaign of a hundred weeks needs both.
    #[serde(default)]
    pub open_theatre: bool,
    /// The on-map stand-in for the off-map Tripoli box, which cannot be captured.
    #[serde(default)]
    pub base: Option<Hex>,
    /// Formations recalled from the theatre.
    #[serde(default)]
    pub withdrawals: Vec<Withdrawal>,
    /// OB rows that split off an already-deployed parent when a sub-unit arrives.
    #[serde(default)]
    pub ob_splits: Vec<ObSplit>,
    /// Game-Turns of the war before the scenario's first: the §7.2 ratings and
    /// Rommel's arrival go by the printed Game-Turn.
    #[serde(default)]
    pub turns_elapsed: u32,
    /// §60.6, §61.5, §62.7, §63.6: the side the scenario gives the Initiative,
    /// and the last printed Game-Turn it holds it without a roll.
    #[serde(default)]
    pub opening_initiative: Option<(Side, u32)>,
}

/// A late-arriving sub-unit whose OB rows are already inside an active parent.
/// The parent counter is reduced by these ratings when the child lands.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ObSplit {
    pub turn: u32,
    pub side: Side,
    pub parent: String,
    pub child: String,
    pub strength: u8,
    pub aa: u8,
    pub raw_off: u16,
    pub raw_def: u16,
    #[serde(default)]
    pub raw_barrage: u16,
    #[serde(default)]
    pub line_battalions: u8,
    #[serde(default)]
    pub fuel_rate: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Withdrawal {
    pub turn: u32,
    pub side: Side,
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub enum Ending {
    /// More named objectives wins; a tie is a draw.
    #[default]
    Majority,
    /// Places are worth points to whoever holds them.
    Points {
        places: Vec<PlaceValue>,
        /// §63.92 scores only the Axis: any points at all are an Axis win, and
        /// none are a Commonwealth one.
        axis_only: bool,
    },
    /// §60.81: each side has a ladder of conditions, and the higher rung wins.
    Levels(Vec<Level>),
    /// §63.91: a foothold in the city wins; otherwise the strength each side has
    /// pushed past the line is compared.
    Breakthrough { city: Vec<Hex>, origin: (i16, i16) },
}

/// A place and the hexes that count as it (Halfaya Pass is printed on two).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub hexes: Vec<Hex>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlaceValue {
    pub place: Place,
    pub axis: u32,
    pub allied: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Level {
    pub side: Side,
    pub grade: Grade,
    /// Every one of these must be held.
    pub all_of: Vec<Place>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Automatic {
    /// Every hex here held and supplied for a full Game-Turn wins for the Axis.
    pub cities: Vec<Hex>,
    /// From this turn, an Axis with no unit in supply reach of a dump has lost.
    pub cut_off_from: u32,
}

/// Operations Stages in a Game-Turn: §64.71's "one full Game-Turn".
const STAGES_PER_TURN: u8 = 3;
/// §64.72: the truck CP an Axis unit must trace within to count as supplied.
const CUT_OFF_CP: u32 = 60;
/// How many free hexes have to join up before an arrival counts as able to leave.
const OPEN_GROUND: usize = 12;

/// The printed map sheet (A = 0 … E = 4) a normalized hex belongs to.
fn sheet_of(hex: Hex, origin: (i16, i16)) -> i16 {
    let (row, col) = hex.to_offset();
    let raw = Hex::from_offset(row + origin.0, col + origin.1);
    (raw.r + (raw.q + 1) / 2 - 1).div_euclid(33)
}

/// §64.76: even is a draw, then up to 1.5:1, up to 2.5:1, and beyond.
fn ratio_grade(winner: u32, loser: u32) -> Grade {
    if winner * 2 <= loser * 3 {
        Grade::Marginal
    } else if winner * 2 <= loser * 5 {
        Grade::Decisive
    } else {
        Grade::Smashing
    }
}

/// §63.92's scale for the Axis total.
fn retreat_grade(points: u32) -> Option<Grade> {
    match points {
        0 => None,
        1..=3 => Some(Grade::Marginal),
        4..=9 => Some(Grade::Substantive),
        _ => Some(Grade::Strategic),
    }
}

impl GameState {
    fn ground_units(&self, side: Side) -> impl Iterator<Item = &Unit> {
        self.units
            .values()
            .filter(move |u| u.side == side && !u.eliminated() && u.kind != UnitType::Air)
    }

    /// Occupied, in the sense every printed condition uses: a unit is on it and
    /// that unit is supplied.
    fn holds(&self, side: Side, hexes: &[Hex]) -> bool {
        self.ground_units(side).any(|u| {
            u.supply != SupplyStatus::OutOfSupply && u.hex.is_some_and(|h| hexes.contains(&h))
        })
    }

    /// (Axis, Commonwealth) points, or None when this scenario does not score them.
    pub(crate) fn place_points(&self) -> Option<(u32, u32)> {
        let Ending::Points { places, .. } = &self.rules.ending else {
            return None;
        };
        Some(places.iter().fold((0, 0), |(axis, allied), p| {
            if self.holds(Side::Axis, &p.place.hexes) {
                (axis + p.axis, allied)
            } else if self.holds(Side::Allied, &p.place.hexes) {
                (axis, allied + p.allied)
            } else {
                (axis, allied)
            }
        }))
    }

    fn best_level(&self, side: Side, levels: &[Level]) -> Option<Grade> {
        levels
            .iter()
            .filter(|l| l.side == side && l.all_of.iter().all(|p| self.holds(side, &p.hexes)))
            .map(|l| l.grade)
            .max_by_key(|g| g.rank())
    }

    /// Strength each side has beyond the line: (Axis on sheet E, Commonwealth on D).
    fn beyond_the_line(&self, origin: (i16, i16)) -> (i32, i32) {
        let on = |side: Side, sheet: i16| {
            self.ground_units(side)
                .filter(|u| u.hex.is_some_and(|h| sheet_of(h, origin) == sheet))
                .map(|u| i32::from(u.strength))
                .sum()
        };
        (on(Side::Axis, 4), on(Side::Allied, 3))
    }

    /// The horizon's verdict under the scenario's own conditions; None leaves it
    /// to the objective count.
    pub(crate) fn judge(&self) -> Option<Outcome> {
        let outcome = |winner: Option<Side>, reason, grade, allied: i32, axis: i32| Outcome {
            winner,
            reason: if winner.is_some() {
                reason
            } else {
                VictoryReason::Draw
            },
            allied_score: allied,
            axis_score: axis,
            grade: winner.and(grade),
        };
        let ahead = |axis: i32, allied: i32| match axis.cmp(&allied) {
            std::cmp::Ordering::Greater => Some(Side::Axis),
            std::cmp::Ordering::Less => Some(Side::Allied),
            std::cmp::Ordering::Equal => None,
        };
        match &self.rules.ending {
            Ending::Majority => None,
            Ending::Points { axis_only, .. } => {
                let (axis, allied) = self.place_points()?;
                // With no place held there is no score to win by.
                let reason = if *axis_only && axis == 0 {
                    VictoryReason::Conditions
                } else {
                    VictoryReason::Points
                };
                let (winner, grade) = if *axis_only {
                    let grade = retreat_grade(axis);
                    (
                        Some(if axis > 0 { Side::Axis } else { Side::Allied }),
                        grade,
                    )
                } else {
                    (
                        ahead(axis as i32, allied as i32),
                        Some(ratio_grade(axis.max(allied), axis.min(allied))),
                    )
                };
                Some(outcome(winner, reason, grade, allied as i32, axis as i32))
            }
            Ending::Levels(levels) => {
                let axis = self.best_level(Side::Axis, levels);
                let allied = self.best_level(Side::Allied, levels);
                let rank = |g: Option<Grade>| g.map_or(0, Grade::rank);
                let winner = ahead(rank(axis), rank(allied));
                let grade = if winner == Some(Side::Axis) {
                    axis
                } else {
                    allied
                };
                Some(outcome(
                    winner,
                    VictoryReason::Conditions,
                    grade,
                    rank(allied),
                    rank(axis),
                ))
            }
            Ending::Breakthrough { city, origin } => {
                let (axis, allied) = self.beyond_the_line(*origin);
                // §63.91 asks for a brigade-equivalent and waives supply.
                let foothold = self.ground_units(Side::Axis).any(|u| {
                    !matches!(
                        u.organization,
                        Organization::Battalion | Organization::Company
                    ) && u.hex.is_some_and(|h| city.contains(&h))
                });
                let (winner, grade) = if foothold {
                    (Some(Side::Axis), Grade::Strategic)
                } else {
                    (ahead(axis, allied), Grade::Tactical)
                };
                Some(outcome(
                    winner,
                    VictoryReason::Conditions,
                    Some(grade),
                    allied,
                    axis,
                ))
            }
        }
    }

    /// Run at the end of every Operations Stage: has either side already won?
    pub(crate) fn automatic_victory(&mut self) -> Option<Outcome> {
        let auto = self.rules.automatic.clone()?;
        let all_held =
            !auto.cities.is_empty() && auto.cities.iter().all(|&h| self.holds(Side::Axis, &[h]));
        self.city_stages = if all_held { self.city_stages + 1 } else { 0 };
        // The first reading only says the cities have just been taken, so a full
        // Game-Turn has passed once three more agree with it.
        let winner = if self.city_stages > STAGES_PER_TURN {
            Side::Axis
        } else if self.turn >= auto.cut_off_from && self.axis_cut_off() {
            Side::Allied
        } else {
            return None;
        };
        let (axis, allied) = self.place_points().unwrap_or((0, 0));
        Some(Outcome {
            winner: Some(winner),
            reason: VictoryReason::Automatic,
            allied_score: allied as i32,
            axis_score: axis as i32,
            grade: None,
        })
    }

    fn axis_cut_off(&self) -> bool {
        let standing: HashSet<Hex> = self
            .ground_units(Side::Axis)
            .filter_map(|u| u.hex)
            .collect();
        // Victory conditions count printed supply sources; a forward dump is
        // supplied onward from one of those, so it cannot by itself defeat the
        // cut-off.
        let blocked = self.supply_blocked(Side::Axis);
        !self
            .map
            .depots
            .iter()
            .copied()
            .filter(|&depot| self.depot_owner(depot) == Some(Side::Axis))
            .any(|depot| {
                let reach = self.truck_reach(depot, CUT_OFF_CP, &blocked);
                standing.iter().any(|h| reach.contains_key(h))
            })
    }

    /// Formations the high command recalls this week. One that has already been
    /// destroyed, or that this deployment never had, is simply not there to go.
    pub(crate) fn withdraw_formations(&mut self) {
        let due: Vec<Withdrawal> = self
            .rules
            .withdrawals
            .iter()
            .filter(|w| w.turn == self.turn)
            .cloned()
            .collect();
        for w in due {
            let found = self
                .units
                .values()
                .filter(|u| u.side == w.side && !u.eliminated() && u.name == w.name)
                .map(|u| u.id)
                .min();
            if let Some(id) = found {
                self.units.remove(&id);
                self.plans.remove(&id);
                self.log.push(Event::Withdrawal {
                    turn: self.turn,
                    unit: id,
                    name: w.name,
                    side: w.side,
                });
                self.release_from_contact(w.side.other());
            }
        }
    }

    /// A unit whose last neighbouring enemy has been recalled has nobody to
    /// break off from (§8.67).
    fn release_from_contact(&mut self, side: Side) {
        let enemies: HashSet<Hex> = self
            .ground_units(side.other())
            .filter_map(|u| u.hex)
            .collect();
        for unit in self.units.values_mut() {
            if unit.side == side
                && unit.contact
                && !unit
                    .hex
                    .is_some_and(|h| h.neighbors().iter().any(|n| enemies.contains(n)))
            {
                unit.contact = false;
            }
        }
    }

    /// A map depot an enemy ground unit is standing on becomes that enemy's,
    /// stock, damage and all. A forward dump on that hex is overrun instead and
    /// lost with whatever stock it held. Older reduced scenarios keep their
    /// printed owners so the records made on them replay unchanged.
    pub(crate) fn capture_depots(&mut self) {
        let mut lost_dump = false;
        for owner in [Side::Allied, Side::Axis] {
            let taker = owner.other();
            let standing: HashSet<Hex> = self.ground_units(taker).filter_map(|u| u.hex).collect();
            for hex in self.depots_of(owner) {
                if !standing.contains(&hex) || self.rules.base == Some(hex) {
                    continue;
                }
                if self.is_forward_dump(hex) {
                    let stock = self.depot_stock.remove(&hex).unwrap_or_default();
                    self.forward_dumps.remove(&hex);
                    self.depot_damage.remove(&hex);
                    self.log.push(Event::DumpLost {
                        turn: self.turn,
                        side: owner,
                        by: taker,
                        hex,
                        stock,
                    });
                    lost_dump = true;
                    continue;
                }
                if !self.rules.open_theatre {
                    continue;
                }
                let Some(name) = self
                    .map
                    .get(hex)
                    .and_then(|m| m.site.as_ref())
                    .and_then(|s| s.depot())
                    .map(|(_, name, _)| name.to_string())
                else {
                    continue;
                };
                self.depot_owners.insert(hex, taker);
                self.log.push(Event::DepotCaptured {
                    turn: self.turn,
                    hex,
                    name,
                    side: taker,
                });
            }
        }
        if self.rules.open_theatre || lost_dump {
            self.prune_truck_assignments();
        }
    }

    /// Where an arrival can stand: its entry hex, or the nearest free ground that
    /// is connected to it. Connected, because along the Delta the next hex over
    /// is often an island no unit can leave. Ground shut in by the units already
    /// standing around it is used only when there is nothing better.
    pub(crate) fn arrival_hex(&self, entry: Hex) -> Hex {
        if !self.rules.open_theatre {
            return entry;
        }
        let taken: HashSet<Hex> = self
            .units
            .values()
            .filter(|u| !u.eliminated())
            .filter_map(|u| u.hex)
            .collect();
        let passable = |h: Hex| self.map.standable(h);
        // A unit must be able to march off: at least two free enterable
        // neighbours, so the other arrivals of the same week cannot seal it in
        // the way a one-hex causeway or a coastal nub would.
        let has_exit = |hex: Hex| {
            hex.neighbors()
                .iter()
                .filter(|&&n| self.map.enterable(n) && !taken.contains(&n))
                .count()
                >= 2
        };
        // Free ground joined to `from`, counted only as far as it takes to know
        // that a unit there is not in a pocket.
        let has_room = |from: Hex| {
            let mut seen = HashSet::from([from]);
            let mut queue = vec![from];
            while let Some(hex) = queue.pop() {
                if seen.len() > OPEN_GROUND {
                    return true;
                }
                for next in hex.neighbors() {
                    if passable(next) && !taken.contains(&next) && seen.insert(next) {
                        queue.push(next);
                    }
                }
            }
            false
        };
        let mut shut_in = None;
        let mut seen = HashSet::from([entry]);
        let mut queue = std::collections::VecDeque::from([entry]);
        while let Some(hex) = queue.pop_front() {
            if !taken.contains(&hex) {
                if has_room(hex) && has_exit(hex) {
                    return hex;
                }
                shut_in = shut_in.or(Some(hex));
            }
            for next in hex.neighbors() {
                if passable(next) && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        shut_in.unwrap_or(entry)
    }

    /// The scenario's victory conditions as the commander on `side` reads them.
    /// None when the plain objective count applies.
    pub(crate) fn victory_text(&self, side: Side) -> Option<String> {
        let at = |hexes: &[Hex]| {
            hexes
                .iter()
                .map(|h| format!("{},{}", h.q, h.r))
                .collect::<Vec<_>>()
                .join("; ")
        };
        // Only one hex of a place is marked on the map, so the rest are given here.
        let list = |places: &[Place]| {
            places
                .iter()
                .map(|p| match p.hexes.len() {
                    1 => p.name.clone(),
                    _ => format!("{} (hexes {})", p.name, at(&p.hexes)),
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut text = match &self.rules.ending {
            Ending::Majority => return None,
            Ending::Points { places, axis_only } => {
                let (axis, allied) = self.place_points()?;
                if *axis_only {
                    let worth: Vec<String> = places
                        .iter()
                        .map(|p| format!("{} {}", p.place.name, p.axis))
                        .collect();
                    format!(
                        "The game ends after turn {}. Only the Axis scores, for each place an Axis unit in supply stands on: {}. 10 points or more is a strategic Axis victory, 4-9 substantive, 1-3 marginal; with none the Commonwealth wins. The Axis holds {axis} now.",
                        self.turn_horizon,
                        worth.join(", "),
                    )
                } else {
                    let worth: Vec<String> = places
                        .iter()
                        .map(|p| format!("{} {}/{}", p.place.name, p.axis, p.allied))
                        .collect();
                    let (mine, theirs) = match side {
                        Side::Axis => (axis, allied),
                        Side::Allied => (allied, axis),
                    };
                    format!(
                        "The game ends after turn {}. Each place a unit in supply stands on is worth points, listed as Axis/Commonwealth: {}. More points wins; the bigger the ratio the bigger the victory, and equal points are a draw. You hold {mine}, your opponent holds {theirs}.",
                        self.turn_horizon,
                        worth.join(", "),
                    )
                }
            }
            Ending::Levels(levels) => {
                let ladder = |s: Side| {
                    levels
                        .iter()
                        .filter(|l| l.side == s)
                        .map(|l| format!("{} - {}", l.grade.label(), list(&l.all_of)))
                        .collect::<Vec<_>>()
                        .join("; ")
                };
                format!(
                    "The game ends after turn {}. Each side is judged on the best level it has reached, by holding every place named with units in supply. Yours: {}. Your opponent's: {}. The higher level wins (strategic over decisive over tactical); equal levels, or none, are a draw.",
                    self.turn_horizon,
                    ladder(side),
                    ladder(side.other()),
                )
            }
            Ending::Breakthrough { origin, city } => {
                let (axis, allied) = self.beyond_the_line(*origin);
                let city = at(city);
                format!(
                    "The game ends after turn {}. The Axis wins a strategic victory if a brigade or larger stands in Alexandria (hexes {city}) then, supplied or not. Otherwise compare Axis strength east of the map D/E boundary with Commonwealth strength west of it: the larger wins a tactical victory, equal is a draw. It stands at {axis} Axis to {allied} Commonwealth.",
                    self.turn_horizon,
                )
            }
        };
        if let Some(auto) = &self.rules.automatic {
            text.push_str(&format!(
                " The Axis wins at once by holding all of Alexandria and Cairo (hexes {}) with units in supply for a full week. From turn {} the Commonwealth wins at once if no Axis ground unit is within supply reach of an Axis depot.",
                at(&auto.cities),
                auto.cut_off_from,
            ));
        }
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratios_grade_as_printed() {
        assert_eq!(ratio_grade(150, 100), Grade::Marginal);
        assert_eq!(ratio_grade(151, 100), Grade::Decisive);
        assert_eq!(ratio_grade(250, 100), Grade::Decisive);
        assert_eq!(ratio_grade(251, 100), Grade::Smashing);
        assert_eq!(ratio_grade(10, 0), Grade::Smashing);
    }

    #[test]
    fn the_long_retreat_scale() {
        assert_eq!(retreat_grade(0), None);
        assert_eq!(retreat_grade(3), Some(Grade::Marginal));
        assert_eq!(retreat_grade(9), Some(Grade::Substantive));
        assert_eq!(retreat_grade(10), Some(Grade::Strategic));
    }

    use crate::action::{Action, TruckAssignment};
    use crate::map::{Map, Terrain};
    use crate::scenario::{Scenario, UnitSpec};
    use crate::side::Nationality;
    use crate::unit::UnitId;

    fn game(id: &str) -> GameState {
        GameState::new(Scenario::by_id(id).unwrap(), 7)
    }

    /// A competent player's standing order: every live unit of both sides,
    /// in id order. Tests that advance weeks without playing orders use this so
    /// they do not starve the board just to exercise another rule.
    fn order_all_units(state: &mut GameState) {
        for side in [Side::Allied, Side::Axis] {
            let mut ids: Vec<UnitId> = state
                .units
                .values()
                .filter(|u| u.side == side && !u.eliminated())
                .map(|u| u.id)
                .collect();
            ids.sort_unstable();
            state.supply_orders.insert(side, ids);
            let pool = state.truck_pool_for(side);
            if pool > 0 {
                if let Some(depot) = state.depots_of(side).into_iter().next() {
                    state.truck_assignments.insert(
                        side,
                        vec![TruckAssignment {
                            unit: None,
                            route: Some(depot),
                            points: pool,
                        }],
                    );
                }
            }
        }
    }

    /// Clear the board, then stand one supplied unit of `side` on each hex, largest
    /// formations first: a battalion does not count as a foothold.
    fn garrison(state: &mut GameState, side: Side, hexes: &[Hex]) {
        let mut ids: Vec<_> = state
            .units
            .values()
            .filter(|u| u.side == side && u.kind != UnitType::Air)
            .map(|u| (u.organization != Organization::Division, u.id))
            .collect();
        ids.sort_unstable();
        for (i, (_, id)) in ids.into_iter().enumerate() {
            let unit = state.units.get_mut(&id).unwrap();
            unit.hex = hexes.get(i).copied();
            unit.supply = SupplyStatus::InSupply;
        }
    }

    fn place(state: &GameState, name: &str) -> Hex {
        let found = match &state.rules.ending {
            Ending::Points { places, .. } => places
                .iter()
                .find(|p| p.place.name == name)
                .map(|p| p.place.hexes[0]),
            Ending::Levels(levels) => levels
                .iter()
                .flat_map(|l| &l.all_of)
                .find(|p| p.name == name)
                .map(|p| p.hexes[0]),
            _ => None,
        };
        found
            .or_else(|| {
                state
                    .map
                    .hexes
                    .iter()
                    .find(|m| m.name.as_deref() == Some(name))
                    .map(|m| m.hex)
            })
            .unwrap_or_else(|| panic!("no place called {name}"))
    }

    #[test]
    fn the_campaign_scores_places_by_points() {
        let mut state = game("campaign");
        let (tobruk, matruh) = (place(&state, "Tobruk"), place(&state, "Mersa Matruh"));
        garrison(&mut state, Side::Axis, &[tobruk]);
        garrison(&mut state, Side::Allied, &[matruh]);
        assert_eq!(state.place_points(), Some((200, 10)));
        let verdict = state.judge().unwrap();
        assert_eq!(verdict.winner, Some(Side::Axis));
        assert_eq!(verdict.reason, VictoryReason::Points);
        assert_eq!(verdict.grade, Some(Grade::Smashing));

        for unit in state.units.values_mut().filter(|u| u.side == Side::Axis) {
            unit.supply = SupplyStatus::OutOfSupply;
        }
        assert_eq!(
            state.place_points(),
            Some((0, 10)),
            "an unsupplied garrison holds nothing"
        );
    }

    #[test]
    fn graziani_is_judged_on_the_highest_rung() {
        let mut state = game("graziani");
        let tactical: Vec<Hex> = ["Sidi Barrani", "Sollum", "Fort Maddalena", "Giarabub"]
            .iter()
            .map(|n| place(&state, n))
            .collect();
        garrison(&mut state, Side::Axis, &tactical);
        garrison(&mut state, Side::Allied, &[]);
        let verdict = state.judge().unwrap();
        assert_eq!(
            (verdict.winner, verdict.grade),
            (Some(Side::Axis), Some(Grade::Tactical))
        );

        let tobruk = place(&state, "Tobruk");
        garrison(&mut state, Side::Allied, &[tobruk]);
        let verdict = state.judge().unwrap();
        assert_eq!(
            (verdict.winner, verdict.grade),
            (Some(Side::Allied), Some(Grade::Strategic))
        );

        garrison(&mut state, Side::Axis, &tactical[..3]);
        garrison(&mut state, Side::Allied, &[]);
        assert_eq!(
            state.judge().unwrap().winner,
            None,
            "three places of four is no level"
        );
    }

    #[test]
    fn the_long_retreat_scores_only_the_axis() {
        let mut state = game("long-retreat");
        let (tobruk, benghazi) = (place(&state, "Tobruk"), place(&state, "Benghazi"));
        garrison(&mut state, Side::Allied, &[tobruk]);
        garrison(&mut state, Side::Axis, &[]);
        let verdict = state.judge().unwrap();
        assert_eq!(verdict.winner, Some(Side::Allied));
        // Points would read as a win by 0 to 0.
        assert_eq!(verdict.reason, VictoryReason::Conditions);
        garrison(&mut state, Side::Allied, &[]);
        garrison(&mut state, Side::Axis, &[tobruk, benghazi]);
        let verdict = state.judge().unwrap();
        assert_eq!(
            (verdict.winner, verdict.grade),
            (Some(Side::Axis), Some(Grade::Substantive))
        );
    }

    #[test]
    fn the_last_chance_turns_on_alexandria() {
        let mut state = game("last-chance");
        let Ending::Breakthrough { city, .. } = state.rules.ending.clone() else {
            panic!("the last chance is a breakthrough");
        };
        garrison(&mut state, Side::Axis, &[]);
        garrison(&mut state, Side::Allied, &[]);
        assert_eq!(state.judge().unwrap().winner, None);
        garrison(&mut state, Side::Axis, &city[..1]);
        for unit in state.units.values_mut() {
            unit.supply = SupplyStatus::OutOfSupply;
        }
        let verdict = state.judge().unwrap();
        assert_eq!(
            (verdict.winner, verdict.grade),
            (Some(Side::Axis), Some(Grade::Strategic))
        );
    }

    #[test]
    fn the_delta_must_be_held_for_a_full_week() {
        let mut state = game("campaign");
        let cities = state.rules.automatic.clone().unwrap().cities;
        assert!(
            !cities.is_empty(),
            "no Delta city can be reached on this map"
        );
        garrison(&mut state, Side::Axis, &cities);
        for _ in 0..STAGES_PER_TURN {
            assert!(state.automatic_victory().is_none());
        }
        let verdict = state.automatic_victory().unwrap();
        assert_eq!(
            (verdict.winner, verdict.reason),
            (Some(Side::Axis), VictoryReason::Automatic)
        );
    }

    #[test]
    fn an_axis_out_of_reach_of_every_dump_loses_from_week_35() {
        let mut state = game("campaign");
        let cairo = state.rules.automatic.clone().unwrap().cities[..1].to_vec();
        garrison(&mut state, Side::Axis, &cairo);
        state.turn = 34;
        assert!(state.automatic_victory().is_none());
        state.turn = 35;
        assert_eq!(
            state.automatic_victory().unwrap().winner,
            Some(Side::Allied)
        );
        let base = state.rules.base.unwrap();
        garrison(&mut state, Side::Axis, &[base]);
        assert!(state.automatic_victory().is_none());
    }

    #[test]
    fn a_forward_dump_does_not_defeat_the_axis_cut_off_victory() {
        let mut state = game("campaign");
        let axis_depots = state.depots_of(Side::Axis);
        let free = state
            .map
            .hexes
            .iter()
            .map(|cell| cell.hex)
            .find(|&hex| {
                state.map.standable(hex)
                    && !state.map.depots.contains(&hex)
                    && state.map.objectives.iter().all(|&o| o != hex)
                    && axis_depots
                        .iter()
                        .all(|&depot| {
                            !state
                                .truck_reach(depot, CUT_OFF_CP, &HashSet::new())
                                .contains_key(&hex)
                        })
            })
            .expect("a free land hex beyond Axis supply reach");
        garrison(&mut state, Side::Axis, &[free]);
        state.turn = 35;
        assert_eq!(
            state.automatic_victory().unwrap().winner,
            Some(Side::Allied)
        );
        state.forward_dumps.insert(
            free,
            crate::state::ForwardDump {
                side: Side::Axis,
                capacity: crate::supply::Stock::from_fn(|_| 1_000),
            },
        );
        state.depot_stock.insert(free, crate::supply::Stock::from_fn(|_| 50));
        assert_eq!(
            state.automatic_victory().unwrap().winner,
            Some(Side::Allied),
            "a forward dump is not a printed supply source for the cut-off"
        );
    }

    #[test]
    fn a_port_goes_to_whoever_stands_on_it_except_the_base() {
        let mut state = game("campaign");
        let (tobruk, base) = (place(&state, "Tobruk"), state.rules.base.unwrap());
        garrison(&mut state, Side::Axis, &[]);
        garrison(&mut state, Side::Allied, &[tobruk, base]);
        state.capture_depots();
        assert!(state.depots_of(Side::Allied).contains(&tobruk));
        assert!(state.depots_of(Side::Axis).contains(&base));
        assert_eq!(
            state.map.get(tobruk).unwrap().site.as_ref().unwrap().depot().unwrap().0,
            Side::Axis,
            "the map keeps the starting owner"
        );

        let mut old = game("compass-full");
        let old_digest = old.digest();
        garrison(&mut old, Side::Axis, &[]);
        garrison(&mut old, Side::Allied, &[tobruk]);
        let before_capture = old.digest();
        old.capture_depots();
        assert!(
            !old.depots_of(Side::Allied).contains(&tobruk),
            "recorded games replay unchanged"
        );
        assert_eq!(old.digest(), before_capture, "legacy digest must stand");
        assert_ne!(before_capture, old_digest, "the garrison is in the digest");
    }

    /// A single port between one unit of each side: whoever stands on it owns
    /// it, and the next supply phase feeds only that side.
    fn port_supply_game() -> (GameState, Hex, crate::unit::UnitId, crate::unit::UnitId) {
        let mut map = Map::new_grid(5, 5);
        map.fill_terrain(0..5, 0..5, Terrain::Desert);
        let port = map.add_depot(2, 2, Side::Axis, "Test Port", 100);
        let unit = |name: &str, side, nationality, row, col| UnitSpec {
            name: name.to_string(),
            side,
            nationality,
            kind: UnitType::Infantry,
            strength: 4,
            organization: Organization::Division,
            morale: 0,
            aa: 0,
            raw_off: 4,
            raw_def: 8,
            raw_barrage: 0,
            line_battalions: 0,
            fuel_rate: 0,
            ammo_rate: 0,
            infantry_toe: 0,
            battalions: 0,
            hq_toe: 0,
            row,
            col,
        };
        let scenario = Scenario {
            id: "port-supply-test".to_string(),
            name: "Port supply test".to_string(),
            turn_horizon: 4,
            start_year: 1940,
            start_month: 9,
            map,
            units: vec![
                unit("Allied probe", Side::Allied, Nationality::British, 2, 3),
                unit("Axis garrison", Side::Axis, Nationality::German, 2, 1),
            ],
            reinforcements: Vec::new(),
            trucks: Vec::new(),
            rules: CampaignRules {
                open_theatre: true,
                ..CampaignRules::default()
            },
        };
        let state = GameState::new(scenario, 7);
        let allied = state
            .units
            .values()
            .find(|u| u.side == Side::Allied)
            .unwrap()
            .id;
        let axis = state
            .units
            .values()
            .find(|u| u.side == Side::Axis)
            .unwrap()
            .id;
        (state, port, allied, axis)
    }

    #[test]
    fn capturing_a_port_flips_who_it_supplies_and_recapture_flips_it_back() {
        let (mut state, port, allied, axis) = port_supply_game();
        state.turn = 2;
        state.supply_orders.insert(Side::Allied, vec![allied]);
        state.supply_orders.insert(Side::Axis, vec![axis]);
        // Nothing sails for the Axis without an order.
        state.convoy_mix = Some(crate::supply::ConvoyMix {
            ammo_percent: 0,
            fuel_percent: 0,
            stores_percent: 100,
        });
        state.begin_week();
        assert_eq!(state.depot_owner(port), Some(Side::Axis));
        assert_eq!(state.units[&allied].supply, SupplyStatus::OutOfSupply);
        assert_eq!(state.units[&axis].supply, SupplyStatus::InSupply);

        // A state saved before owners were tracked still resolves to the map's
        // starting owner.
        state.depot_owners.clear();
        assert_eq!(state.depot_owner(port), Some(Side::Axis));

        state.units.get_mut(&allied).unwrap().hex = Some(port);
        let before_capture = state.digest();
        state.capture_depots();
        assert_eq!(state.depot_owner(port), Some(Side::Allied));
        assert_ne!(state.digest(), before_capture);
        state.replenish_depots();
        assert_eq!(
            state.depot_stock.get(&port),
            Some(&crate::supply::Stock {
                water: 0,
                ..crate::supply::Stock::from_fn(|r| r.points_in(100))
            }),
            "an Allied port is stocked to its full capacity"
        );
        state.begin_week();
        assert_eq!(state.units[&allied].supply, SupplyStatus::InSupply);
        assert_eq!(
            state.units[&axis].supply,
            SupplyStatus::OutOfSupply,
            "the old owner's units stop drawing from the captured port"
        );

        state.units.get_mut(&axis).unwrap().hex = Some(port);
        state.units.get_mut(&allied).unwrap().hex = Some(Hex::from_offset(2, 3));
        state.capture_depots();
        assert_eq!(state.depot_owner(port), Some(Side::Axis));
        let mix = crate::supply::ConvoyMix {
            ammo_percent: 0,
            fuel_percent: 0,
            stores_percent: 100,
        };
        state.convoy_mix = Some(mix);
        state.axis_convoy_tons = 80;
        state.depot_stock.clear();
        state.replenish_depots();
        assert_eq!(
            state.depot_stock.get(&port),
            Some(&mix.load(80)),
            "an Axis port draws its share of the convoy tonnage",
        );
        state.begin_week();
        assert_eq!(state.units[&axis].supply, SupplyStatus::InSupply);
        assert_eq!(state.units[&allied].supply, SupplyStatus::OutOfSupply);
    }

    #[test]
    fn recalled_formations_leave_on_their_week() {
        let mut state = game("campaign");
        let present = |s: &GameState| s.units.values().any(|u| u.name == "4th Indian Division");
        while state.turn < 15 {
            assert!(present(&state), "gone by turn {}", state.turn);
            order_all_units(&mut state);
            let side = state.active;
            state.apply(side, &Action::EndTurn).unwrap();
        }
        assert!(!present(&state));
        assert!(state.log.iter().any(
            |e| matches!(e, Event::Withdrawal { name, turn: 15, .. } if name == "4th Indian Division")
        ));
    }

    #[test]
    fn a_crowded_port_spills_arrivals_onto_free_ground() {
        let state = game("campaign");
        let base = state.rules.base.unwrap();
        let spill = state.arrival_hex(base);
        assert_ne!(spill, base, "the Tripoli garrison starts on the base");
        assert!(state.units.values().all(|u| u.hex != Some(spill)));
    }

    /// A withdrawal that matches nobody is silently skipped, so a misspelt name
    /// would leave a formation in the desert for the rest of the war.
    #[test]
    fn every_withdrawal_names_a_formation_that_serves() {
        for id in ["campaign", "campaign-rommel", "long-retreat"] {
            let s = Scenario::by_id(id).unwrap();
            let known: HashSet<&str> = s
                .units
                .iter()
                .chain(s.reinforcements.iter().map(|(_, u)| u))
                .map(|u| u.name.as_str())
                .collect();
            let unknown: Vec<_> = s
                .rules
                .withdrawals
                .iter()
                .filter(|w| !known.contains(w.name.as_str()))
                .map(|w| (w.turn, w.name.as_str()))
                .collect();
            // The spare names are the same formation under §60's or §61's label;
            // the rest are absent from §61's encoded deployment to begin with.
            let expected: &[(u32, &str)] = match id {
                "campaign" => &[
                    (53, "Tobruk Fortress (26th Aus Bde)"),
                    (63, "Polish Bde (Cairo)"),
                ],
                "campaign-rommel" => &[
                    (2, "6th Australian Division"),
                    (2, "19th Australian Bde"),
                    (21, "18th Australian Bde"),
                    (28, "26th Australian Bde"),
                    (38, "Polish (Carpathian) Brigade"),
                ],
                _ => &[],
            };
            assert_eq!(unknown, expected, "{id}");
        }
    }

    /// Every listed scenario played on the full transcribed map. `compass` is
    /// excluded: it has its own hand-built reduced map.
    const FULL_MAP: [&str; 8] = [
        "compass-full",
        "desert-fox",
        "crusader",
        "graziani",
        "last-chance",
        "long-retreat",
        "campaign",
        "campaign-rommel",
    ];

    /// Units settled before the coast was opened stood beside their own ports.
    #[test]
    fn garrisons_open_on_the_ports_they_are_printed_in() {
        for (id, name, port) in [
            ("compass-full", "Tobruk Garrison", "Tobruk"),
            ("compass-full", "Benghazi Garrison", "Benghazi"),
            ("compass-full", "Bardia Garrison", "Bardia"),
            ("compass-full", "Derna Garrison", "Derna"),
            ("compass-full", "Mersa Matruh Garrison", "Mersa Matruh"),
            ("desert-fox", "Tobruk Fortress (26th Aus Bde)", "Tobruk"),
            ("desert-fox", "Mersa Matruh Garrison", "Mersa Matruh"),
            ("crusader", "Bardia Garrison", "Bardia"),
            ("graziani", "Tobruk Garrison", "Tobruk"),
            ("campaign", "Tobruk Garrison", "Tobruk"),
            ("campaign", "Derna Garrison", "Derna"),
            ("campaign", "Benghazi Garrison", "Benghazi"),
            (
                "campaign-rommel",
                "Tobruk Fortress (26th Aus Bde)",
                "Tobruk",
            ),
        ] {
            let state = game(id);
            let unit = state.units.values().find(|u| u.name == name).unwrap();
            assert_eq!(unit.hex, Some(place(&state, port)), "{id}: {name}");
        }
    }

    /// A depot nobody can stand on supplies its first owner for the whole war.
    #[test]
    fn every_depot_stands_on_ground_a_unit_can_take() {
        for id in FULL_MAP {
            let state = game(id);
            for &hex in &state.map.depots {
                let cell = state.map.get(hex).unwrap();
                assert!(
                    state.map.standable(hex),
                    "{id}: {:?} is on {:?}",
                    cell.site,
                    cell.terrain
                );
            }
        }
    }

    #[test]
    fn objectives_have_names_of_their_own() {
        for id in FULL_MAP {
            let state = game(id);
            let mut seen = HashSet::new();
            for &hex in &state.map.objectives {
                let name = state.map.get(hex).unwrap().name.clone();
                assert!(seen.insert(name.clone()), "{id}: {name:?} is marked twice");
            }
        }
    }

    /// The opening garrisons never move, and each week's arrivals march off after
    /// they land. None may come ashore with nowhere to go.
    #[test]
    fn arrivals_can_leave_the_hex_they_land_on() {
        for id in ["campaign", "campaign-rommel"] {
            let mut state = game(id);
            let garrisons: HashSet<_> = state.units.keys().copied().collect();
            for _ in 0..40 * 2 * STAGES_PER_TURN as usize {
                if state.game_over {
                    break;
                }
                order_all_units(&mut state);
                let side = state.active;
                state.apply(side, &Action::EndTurn).unwrap();
                let landed: Vec<_> = state
                    .units
                    .values()
                    .filter(|u| !garrisons.contains(&u.id))
                    .map(|u| (u.id, u.name.clone(), u.hex.unwrap()))
                    .collect();
                for (_, name, hex) in landed {
                    let free =
                        hex.neighbors().into_iter().any(|n| {
                            state.map.enterable(n) && !state
                                .units
                                .values()
                                .any(|u| !u.eliminated() && u.hex == Some(n))
                        });
                    assert!(
                        free,
                        "{id}: {name} is shut in at {hex:?}, turn {}",
                        state.turn
                    );
                }
                state.units.retain(|id, _| garrisons.contains(id));
            }
            assert!(state.turn > 20, "{id} stopped at turn {}", state.turn);
        }
    }

    #[test]
    fn a_recall_frees_the_enemy_it_was_engaged_with() {
        let mut state = game("campaign");
        let tobruk = place(&state, "Tobruk");
        garrison(&mut state, Side::Allied, &[]);
        garrison(&mut state, Side::Axis, &[tobruk]);
        let beside = tobruk.neighbors()[0];
        let recalled = state
            .units
            .values()
            .find(|u| u.name == "4th Indian Division")
            .unwrap()
            .id;
        let stays = state
            .units
            .values()
            .find(|u| u.name == "7th Armoured Division")
            .unwrap()
            .id;
        let axis = state
            .units
            .values()
            .find(|u| u.side == Side::Axis && u.hex == Some(tobruk))
            .unwrap()
            .id;
        state.units.get_mut(&recalled).unwrap().hex = Some(beside);
        state.units.get_mut(&axis).unwrap().contact = true;
        state.turn = 15;

        let mut held = state.clone();
        held.units.get_mut(&stays).unwrap().hex = Some(tobruk.neighbors()[1]);
        held.withdraw_formations();
        assert!(held.units[&axis].contact, "another enemy is still there");

        state.withdraw_formations();
        assert!(!state.units.contains_key(&recalled));
        assert!(!state.units[&axis].contact);
    }

    /// No scenario awards a win for destroying the last enemy unit.
    #[test]
    fn a_side_with_no_units_left_has_not_lost_yet() {
        let mut state = GameState::new(Scenario::by_id("campaign").unwrap(), 7);
        state.units.retain(|_, u| u.side == Side::Axis);
        state.end_side_turn();
        state.end_side_turn();
        assert!(!state.is_over());
    }

    /// The transcription drew Tobruk, Benghazi and Alexandria as sea or island. A
    /// place no unit can walk to is points nobody can score.
    #[test]
    fn every_place_that_decides_a_game_can_be_walked_to() {
        for id in FULL_MAP.into_iter().chain(["el-alamein"]) {
            let state = game(id);
            let mut wanted: Vec<Hex> = match &state.rules.ending {
                Ending::Majority => state.map.objectives.clone(),
                Ending::Points { places, .. } => {
                    places.iter().flat_map(|p| p.place.hexes.clone()).collect()
                }
                Ending::Levels(levels) => levels
                    .iter()
                    .flat_map(|l| &l.all_of)
                    .flat_map(|p| p.hexes.clone())
                    .collect(),
                Ending::Breakthrough { city, .. } => city.clone(),
            };
            wanted.extend(state.rules.automatic.iter().flat_map(|a| a.cities.clone()));
            let start = wanted[0];
            let mut seen = HashSet::from([start]);
            let mut queue = vec![start];
            while let Some(hex) = queue.pop() {
                for next in hex.neighbors() {
                    let walkable = state.map.enterable(next);
                    if walkable && seen.insert(next) {
                        queue.push(next);
                    }
                }
            }
            let lost: Vec<_> = wanted
                .iter()
                .filter(|h| !seen.contains(h))
                .map(|h| h.to_offset())
                .collect();
            assert!(lost.is_empty(), "{id}: no way to walk to {lost:?}");
        }
    }
}
