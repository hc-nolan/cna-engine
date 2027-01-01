//! Fog-of-war observations: what a side may see.

use crate::events::Event;
use crate::map::{Hex, Terrain};
use crate::side::{Nationality, Side};
use crate::state::{GameState, SupplyShortage};
use crate::supply::{ConvoyMix, Resource, Stock};
use crate::unit::{Organization, SupplyShortageReason, Unit, UnitId, UnitType, DISORGANIZED};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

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

    /// In 5v5 play only the CinC sets the side's standing supply order.
    pub fn sets_supply_order(self) -> bool {
        matches!(self, Role::CinC)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoleView {
    pub role: Role,
    pub note: String,
    pub units: Vec<UnitId>,
}

/// A constructed fortification, which both sides can see.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FortView {
    pub hex: Hex,
    pub level: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DepotView {
    pub hex: Hex,
    pub name: String,
    pub side: Side,
    /// §3.62: absent for an enemy forward dump, whose contents are secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capacity: Option<u32>,
    /// True for a player-built forward supply dump rather than a printed port.
    #[serde(default, skip_serializing_if = "is_false")]
    pub forward: bool,
}

/// An enemy counter as it lies on the map (§3.62): anyone may look at it, so
/// its face is public. What is in it is not (§3.61, §11.36).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EnemyCounter {
    pub id: UnitId,
    pub name: String,
    pub side: Side,
    pub nationality: Nationality,
    pub kind: UnitType,
    pub organization: Organization,
    pub hex: Hex,
    /// What the viewer's reconnaissance last learned about it, if anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sighting: Option<Sighting>,
}

/// A reconnaissance report: true as of its week and possibly wrong by up to two
/// points (§42.24).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Sighting {
    /// Reported TOE strength.
    pub strength: u8,
    pub turn: u32,
}

/// The viewer's supply picture: standing order, trucks, depot stocks and the
/// shortages already suffered this week or forecast for next week.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SupplyView {
    /// Standing priority order, highest priority first. Units not listed get
    /// no supply next week.
    pub orders: Vec<UnitId>,
    /// Standing truck point assignments: formations and depot routes, with the
    /// points each is allowed in a supply phase.
    pub truck_assignments: Vec<TruckAssignmentView>,
    /// Total points tied up by the standing truck assignments.
    pub trucks_assigned: u32,
    /// Points left in this week's pool after the supply phase.
    pub trucks_free: u32,
    pub trucks_weekly: u32,
    /// Axis only: the standing convoy order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub convoy_mix: Option<ConvoyMix>,
    pub depots: Vec<DepotStockView>,
    /// Units that will go short next week under the current orders.
    pub shortages_next_week: Vec<SupplyShortageView>,
    /// Units that went short in this week's supply phase, and what it cost.
    pub shortages_this_week: Vec<SupplyShortageView>,
    /// Staff role receiving this observation in 5v5 play; None for a side-level agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DepotStockView {
    pub hex: Hex,
    pub name: String,
    pub stock: Stock,
    /// The most this depot may hold of each commodity.
    pub capacity: Stock,
    /// Commonwealth ports: tons still movable through the port this Game-Turn,
    /// shared by ammo, fuel and stores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tonnage_left: Option<u32>,
    /// True for a player-built forward supply dump rather than a printed port.
    #[serde(default, skip_serializing_if = "is_false")]
    pub forward: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TruckAssignmentView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<UnitId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<Hex>,
    /// The depot's name when the assignment names a route, so the model does
    /// not have to decode the hex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route_name: Option<String>,
    pub points: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SupplyShortageView {
    pub unit: UnitId,
    pub name: String,
    pub reason: SupplyShortageReason,
    pub demand: u32,
    #[serde(default)]
    pub missing: Vec<Resource>,
    #[serde(default)]
    pub strength_lost: u32,
}

impl From<SupplyShortage> for SupplyShortageView {
    fn from(shortage: SupplyShortage) -> Self {
        SupplyShortageView {
            unit: shortage.unit,
            name: shortage.name,
            reason: shortage.reason,
            demand: shortage.demand,
            missing: shortage.missing,
            strength_lost: shortage.strength_lost,
        }
    }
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

/// Observations recorded before the Initiative was held by the week.
fn allied() -> Side {
    Side::Allied
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Observation {
    pub scenario: String,
    pub turn: u32,
    pub horizon: u32,
    pub active: Side,
    pub viewer: Side,
    /// §7.12: who holds the Initiative this week.
    #[serde(default = "allied")]
    pub initiative: Side,
    /// §7.11: the viewer holds it and may still choose to move last this stage.
    #[serde(default)]
    pub can_declare: bool,
    /// §10.31: enemy hexes the viewer must attack before it moves again after
    /// combat or ends its turn. Those with no `attackers` will make the units
    /// listed retreat.
    #[serde(default)]
    pub must_attack: Vec<crate::rules::MustAttack>,
    /// §15.83: losses the viewer must share among its units now, with
    /// `allocateLosses`; nothing else is accepted until it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loss_request: Option<crate::rules::LossRequest>,
    pub game_over: bool,
    pub winner: Option<Side>,
    /// Compact terrain grid (offset rows, char codes). Fog-of-war hides units,
    /// not geography; terrain is public and cheap to serialize.
    pub terrain: Vec<String>,
    /// Top-left origin of the terrain window, in offset (row, col) coordinates.
    pub terrain_origin: [i16; 2],
    /// The viewer's own units, in full.
    pub units: Vec<Unit>,
    /// Every enemy counter on the map.
    #[serde(default)]
    pub enemy: Vec<EnemyCounter>,
    pub depots: Vec<DepotView>,
    /// Constructed fortifications (§25); major cities are not listed.
    #[serde(default)]
    pub fortifications: Vec<FortView>,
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
    /// Supply orders, trucks, depot stocks and shortages for the viewer.
    pub supply: SupplyView,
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
    /// Disorganization Points the move earns by exceeding the CPA (§6.21).
    pub dp: u32,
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
    /// A recent event as this side may read it, or `None` to hide it (§3.61).
    /// Every visible kind is listed, so a new event type starts hidden.
    fn event_for(&self, event: &Event, viewer: Side) -> Option<Event> {
        let owns = |id: &UnitId| self.units.get(id).is_some_and(|u| u.side == viewer);
        let visible = match event {
            Event::TurnStart { .. }
            | Event::PhaseStart { .. }
            | Event::TurnEnd { .. }
            | Event::DepotCaptured { .. }
            | Event::Victory { .. }
            | Event::GameOver { .. }
            | Event::InitiativeDeclared { .. } => true,
            Event::Supply { side, .. }
            | Event::SupplyOrder { side, .. }
            | Event::TruckOrder { side, .. }
            | Event::DumpBuilt { side, .. }
            | Event::DumpStocked { side, .. }
            | Event::DumpStock { side, .. }
            | Event::SupplyCost { side, .. }
            | Event::Evaporation { side, .. }
            | Event::Elimination { side, .. }
            | Event::Reinforcement { side, .. }
            | Event::Withdrawal { side, .. }
            | Event::IllegalAction { side, .. } => *side == viewer,
            Event::DumpLost { side, by, .. } => *side == viewer || *by == viewer,
            Event::Convoy { .. } | Event::ConvoyOrder { .. } => viewer == Side::Axis,
            Event::Move { unit, .. } | Event::Pasta { unit, .. } => owns(unit),
            Event::Detached { parent, .. } => owns(parent),
            Event::AirSupport { squadron, .. } | Event::AirRecon { squadron, .. } => owns(squadron),
            Event::Bomb { squadron, target, .. } => {
                owns(squadron) || self.depot_owner(*target) == Some(viewer)
            }
            // Both sides fought, but each learns only its own losses (§3.62).
            Event::Attack { attacker, defender, .. }
            | Event::AirCombat { attacker, defender, .. } => owns(attacker) || owns(defender),
            Event::Retreat { .. } => true,
            // The seed would let a side predict every die.
            Event::GameStart { .. } => false,
        };
        if !visible {
            return None;
        }
        let mut event = event.clone();
        if let Event::Attack { losses, .. } = &mut event {
            losses.retain(|l| owns(&l.unit));
        }
        if let Event::Attack { attacker, defender, attacker_losses, defender_losses, .. }
        | Event::AirCombat { attacker, defender, attacker_losses, defender_losses, .. } = &mut event
        {
            if !owns(attacker) {
                *attacker_losses = None;
            }
            if !owns(defender) {
                *defender_losses = None;
            }
        }
        Some(event)
    }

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
        let mut enemy = Vec::new();
        for u in self.units.values() {
            if u.eliminated() {
                continue;
            }
            if u.side == side {
                units.push(u.clone());
            } else if let Some(hex) = u.hex {
                enemy.push(EnemyCounter {
                    id: u.id,
                    name: u.name.clone(),
                    side: u.side,
                    nationality: u.nationality,
                    kind: u.kind,
                    organization: u.organization,
                    hex,
                    sighting: self.sightings.get(&side).and_then(|s| s.get(&u.id)).copied(),
                });
            }
        }
        units.sort_by_key(|u| u.id);
        enemy.sort_by_key(|u| u.id);

        let mut depots = Vec::new();
        for &h in &self.map.depots {
            if let (Some(owner), Some((_, name, capacity))) = (
                self.depot_owner(h),
                self.map.get(h).and_then(|m| m.site.as_ref()).and_then(|s| s.depot()),
            ) {
                depots.push(DepotView {
                    hex: h,
                    name: name.to_string(),
                    side: owner,
                    // Damage to an enemy port is not on the map.
                    capacity: Some(if owner == side { self.depot_limit(h) } else { capacity }),
                    forward: false,
                });
            }
        }
        for (hex, owner) in self.forward_dumps() {
            depots.push(DepotView {
                hex,
                name: "Forward dump".to_string(),
                side: owner,
                capacity: (owner == side).then(|| self.depot_limit(hex)),
                forward: true,
            });
        }

        let mut recent_events: Vec<Event> = self
            .log
            .events
            .iter()
            .rev()
            .filter_map(|event| self.event_for(event, side))
            .take(12)
            .collect();
        recent_events.reverse();

        let mut cinc = Vec::new();
        let mut air = Vec::new();
        let mut front = Vec::new();
        let mut logistics = Vec::new();
        for u in &units {
            cinc.push(u.id);
            logistics.push(u.id);
            if u.kind == UnitType::Air {
                air.push(u.id);
            } else {
                front.push(u.id);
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
        // Nothing moves while a combat waits on a choice of losses.
        let waiting = self.loss_request().is_some();
        for u in self.units.values().filter(|_| !waiting) {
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
            initiative: self.initiative,
            can_declare: self.declaring && side == self.active,
            loss_request: self.loss_request().filter(|r| r.side == side).cloned(),
            must_attack: if side == self.active && !waiting {
                self.must_attack(side)
            } else {
                Vec::new()
            },
            game_over: self.game_over,
            winner: self.winner,
            terrain,
            terrain_origin: [tr, tc],
            units,
            enemy,
            depots,
            fortifications: self.map.forts.iter().map(|&(hex, level)| FortView { hex, level }).collect(),
            objectives: self.objective_views(side),
            victory: self.victory_view(side),
            theatre: self.theatre_map(side),
            recent_events,
            role_views,
            moves,
            plans: self.plan_views(side),
            supply: self.supply_view(side),
        }
    }

    fn supply_view(&self, side: Side) -> SupplyView {
        let orders: Vec<UnitId> = self
            .supply_order(side)
            .iter()
            .copied()
            .filter(|id| {
                self.units
                    .get(id)
                    .is_some_and(|u| u.side == side && !u.eliminated())
            })
            .collect();
        let depots = self
            .depots_of(side)
            .into_iter()
            .filter_map(|hex| {
                let name = self.depot_name(hex)?;
                Some(DepotStockView {
                    hex,
                    name,
                    stock: Stock::from_fn(|r| self.available(hex, r)),
                    tonnage_left: self.port_tonnage.get(&hex).map(|t| (t / 24) as u32),
                    capacity: self.stock_limit(hex),
                    forward: self.is_forward_dump(hex),
                })
            })
            .collect();
        let truck_assignments: Vec<TruckAssignmentView> = self
            .truck_assignments(side)
            .iter()
            .filter(|assignment| match (assignment.unit, assignment.route) {
                (Some(id), None) => self
                    .units
                    .get(&id)
                    .is_some_and(|u| u.side == side && !u.eliminated()),
                (None, Some(route)) => self.depots_of(side).contains(&route),
                _ => false,
            })
            .map(|assignment| {
                let route_name = assignment.route.and_then(|hex| self.depot_name(hex));
                TruckAssignmentView {
                    unit: assignment.unit,
                    route: assignment.route,
                    route_name,
                    points: assignment.points,
                }
            })
            .collect();
        let trucks_assigned = truck_assignments.iter().map(|a| a.points).sum();
        SupplyView {
            orders,
            truck_assignments,
            trucks_assigned,
            trucks_free: self.trucks.get(&side).copied().unwrap_or(0),
            trucks_weekly: self.truck_pool_for(side),
            convoy_mix: self.convoy_mix.filter(|_| side == Side::Axis),
            depots,
            shortages_next_week: self
                .supply_forecast(side)
                .into_iter()
                .map(SupplyShortageView::from)
                .collect(),
            shortages_this_week: self
                .supply_shortages
                .get(&side)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(SupplyShortageView::from)
                .collect(),
            role: None,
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
            condition: self.victory_text(side).unwrap_or_else(|| format!(
                "The game ends after turn {}. Whoever holds more named objectives then wins; a tie is a draw.                  Objectives change hands only when a unit stands on the hex. You hold {lead}, your opponent holds {behind}.",
                self.turn_horizon
            )),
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
        if u.eliminated() {
            return None;
        }
        let start = u.hex?;
        if start == destination {
            return Some(vec![start]);
        }
        let mobile = u.kind.is_mobile();
        // The menu is where a route that exceeds the CPA is offered, with its
        // price; any other order stays within it.
        if let Some(option) = self.move_menu(u).into_iter().find(|o| o.to == destination) {
            return Some(option.path);
        }
        let break_off = self.break_off_cost(u);
        if u.disorganized() || u.movement <= break_off || (mobile && u.dry) {
            return None;
        }
        let budget = u32::from(u.movement - break_off);
        let mut best: std::collections::HashMap<Hex, (u32, Vec<Hex>)> = std::collections::HashMap::new();
        let mut queue = std::collections::VecDeque::from([(start, 0u32, vec![start])]);
        best.insert(start, (0, vec![start]));
        // A plan is a batch: by the time the third order is applied, the hex the
        // menu offered may be occupied by the first. Stopping as close as possible
        // to the named hex keeps the intent ("go there") and turns a refusal into a
        // partial move, which is what a staff officer would do.
        let mut closest: Option<(i32, u32, Vec<Hex>)> = None;
        let controlled = self.movement_zoc(u);
        while let Some((hex, cp, path)) = queue.pop_front() {
            if hex == destination && self.fits(u, hex) {
                return Some(path);
            }
            // Falling short must not put a unit in an enemy zone it did not ask
            // for.
            if hex != start
                && self.fits(u, hex)
                && (!controlled.contains(&hex) || controlled.contains(&destination))
            {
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
                if !self.map.enterable(next)
                    || self.enemy_occupies(next, u.side)
                    || self.zoc_bars(u, &controlled, hex, next).is_some()
                {
                    continue;
                }
                let total = cp + u32::from(self.step_cost(u, next));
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
                focus.push(px(hex));
            }
        }
        for &hex in &self.map.objectives {
            focus.push(px(hex));
        }
        for &hex in &self.map.depots {
            focus.push(px(hex));
        }
        for (hex, _) in self.forward_dumps() {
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
        for (dump, _) in self.forward_dumps() {
            let (x, y) = px(dump);
            put(&mut grid, x, y, '$');
        }
        for u in self.units.values() {
            if u.eliminated() {
                continue;
            }
            let Some(hex) = u.hex else { continue };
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
        let break_off = u32::from(self.break_off_cost(unit));
        // Vehicles need water to move (§52.4); infantry can march dry. Fuel only
        // applies to vehicles - an infantry unit with zero fuel can still walk.
        let mobile = unit.kind.is_mobile();
        if unit.halted || unit.zoc_stopped || unit.disorganized() || (mobile && unit.dry) {
            return Vec::new();
        }
        // Cheapest route first, so each hex is settled once. A step's cost
        // depends only on the hex entered, so the cheapest route is also the one
        // the CP limits are most likely to allow.
        let enemies: HashSet<Hex> = self
            .units
            .values()
            .filter(|u| u.side != unit.side)
            .filter_map(|u| u.hex)
            .collect();
        // Each hex's cost, hexes marched and the hex before it.
        let mut best: HashMap<Hex, (u32, u32, Hex)> = HashMap::from([(start, (0, 0, start))]);
        let mut queue = BinaryHeap::from([Reverse((0u32, 0u32, start.q, start.r))]);
        let controlled = self.movement_zoc(unit);
        while let Some(Reverse((cp, len, q, r))) = queue.pop() {
            let hex = Hex { q, r };
            if best[&hex].0 < cp {
                continue;
            }
            for next in hex.neighbors() {
                if !self.map.enterable(next)
                    || enemies.contains(&next)
                    || self.zoc_bars(unit, &controlled, hex, next).is_some()
                {
                    continue;
                }
                let step = self.step_cost(unit, next);
                let total = cp + u32::from(step);
                if step == u8::MAX
                    || best.get(&next).is_some_and(|&(known, ..)| known <= total)
                    || !unit.may_spend(total + break_off, u32::from(step))
                {
                    continue;
                }
                best.insert(next, (total, len + 1, hex));
                queue.push(Reverse((total, len + 1, next.q, next.r)));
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
        let mut reached: Vec<(MoveOption, u32)> = best
            .iter()
            .filter(|&(&hex, &(cp, ..))| {
                hex != start && self.fits(unit, hex) && (!mobile || unit.fuel_for(cp) <= unit.fuel)
            })
            .map(|(&hex, &(cp, len, _))| {
                let option = MoveOption {
                    to: hex,
                    path: Vec::new(),
                    cp: cp + break_off,
                    dp: (cp + break_off).saturating_sub(u32::from(unit.movement)),
                    fuel: unit.fuel_for(cp),
                    toward: None,
                    gain: target.map_or(0, |(goal, from)| from - hex.distance(goal)),
                };
                (option, len)
            })
            .collect();
        // Progress first, then cheapness. Ties broken by the hex itself, not by
        // HashMap iteration order: the observation is hashed into every record, so
        // two identical games must produce byte-identical menus. (Determinism bug #3.)
        reached.sort_by_key(|(o, len)| (-o.gain, o.cp, *len, o.to.q, o.to.r));
        let options = reached.into_iter().map(|(option, _)| option);
        // A dozen, not six: six was an arbitrary cap that hid most of the map from a
        // model that could not see the map anyway. Up to three of them exceed the
        // CPA, to get further than staying within it can without disorganizing
        // the unit for good; they must not crowd out the moves that cost no DP.
        let (mut within, mut over): (Vec<_>, Vec<_>) = options.partition(|o| o.dp == 0);
        let furthest = within.iter().map(|o| o.gain).max();
        let room = i32::from(unit.effective_cohesion()) - i32::from(DISORGANIZED);
        over.retain(|o| (o.dp as i32) < room && furthest.is_none_or(|gain| o.gain > gain));
        over.truncate(if within.is_empty() { 12 } else { 3 });
        within.truncate(12 - over.len());
        within.extend(over);
        let toward = target.and_then(|(goal, _)| self.map.get(goal).and_then(|cell| cell.name.clone()));
        for option in &mut within {
            option.toward = toward.clone();
            let mut hex = option.to;
            while hex != start {
                option.path.push(hex);
                hex = best[&hex].2;
            }
            option.path.push(start);
            option.path.reverse();
        }
        within
    }

    /// Whether any neighbouring hex is one the unit may move into.
    pub(crate) fn can_step(&self, unit: &Unit) -> bool {
        let Some(start) = unit.hex else {
            return false;
        };
        let mobile = unit.kind.is_mobile();
        let break_off = u32::from(self.break_off_cost(unit));
        let controlled = self.movement_zoc(unit);
        !(mobile && unit.dry)
            && start.neighbors().into_iter().any(|next| {
                let step = self.step_cost(unit, next);
                self.map.enterable(next)
                    && !self.enemy_occupies(next, unit.side)
                    && self.zoc_bars(unit, &controlled, start, next).is_none()
                    && step != u8::MAX
                    && (!mobile || unit.fuel_for(u32::from(step)) <= unit.fuel)
                    && unit.may_spend(u32::from(step) + break_off, u32::from(step))
            })
    }

    /// Role-scoped observation for 5v5 play: the role sees its own controlled
    /// units (own side only) plus every enemy counter for targeting.
    pub fn role_observation(&self, role: Role, side: Side) -> Observation {
        let mut obs = self.observation(side);
        obs.units.retain(|u| role.controls(u));
        obs.must_attack.retain(|owed| {
            let mine = |id: &UnitId| self.units.get(id).is_some_and(|u| role.controls(u));
            owed.units.iter().chain(&owed.attackers).any(mine)
        });
        obs.supply.role = Some(role);
        obs
    }
}

#[cfg(test)]
mod event_visibility_tests {
    use super::*;
    use crate::scenario::Scenario;
    use serde_json::json;

    #[test]
    fn each_event_type_is_shown_only_to_who_may_see_it() {
        let state = GameState::new(Scenario::by_id("compass").unwrap(), 7);
        let first = |side| state.units.values().filter(|u| u.side == side).map(|u| u.id).min().unwrap();
        let (allied, axis) = (first(Side::Allied), first(Side::Axis));
        let hex = json!({"q": 0, "r": 0});
        let stock = serde_json::to_value(crate::supply::Stock::default()).unwrap();
        let both = (true, true);
        let allied_only = (true, false);
        let axis_only = (false, true);
        let neither = (false, false);
        // Every unit and side field below is the Allied player's unless the row
        // is shared or Axis-only.
        let cases = [
            (json!({"type":"gameStart","scenario":"x","seed":1,"turn_horizon":1}), neither),
            (json!({"type":"turnStart","turn":1,"side":"Allied"}), both),
            (json!({"type":"phaseStart","turn":1,"side":"Allied","phase":"movement"}), both),
            (json!({"type":"turnEnd","turn":1,"side":"Allied"}), both),
            (json!({"type":"supply","turn":1,"side":"Allied","unit":allied,"name":"a","status":"ok"}), allied_only),
            (json!({"type":"supplyOrder","turn":1,"side":"Allied","units":[allied]}), allied_only),
            (json!({"type":"truckOrder","turn":1,"side":"Allied","assignments":[]}), allied_only),
            (json!({"type":"dumpBuilt","turn":1,"side":"Allied","hex":hex,"capacity":stock}), allied_only),
            (json!({"type":"dumpStocked","turn":1,"side":"Allied","from":hex,"to":hex,"amount":1,"stock":1}), allied_only),
            (json!({"type":"dumpStock","turn":1,"side":"Allied","hex":hex,"stock":stock}), allied_only),
            (json!({"type":"dumpLost","turn":1,"side":"Allied","by":"Axis","hex":hex,"stock":stock}), both),
            (json!({"type":"supplyCost","turn":1,"side":"Allied","unit":allied,"name":"a","strength_lost":1}), allied_only),
            (json!({"type":"convoy","turn":1,"tons":1}), axis_only),
            (json!({"type":"convoyOrder","turn":1,"mix":json!({"ammoPercent":0,"fuelPercent":0,"storesPercent":100})}), axis_only),
            (json!({"type":"evaporation","turn":1,"side":"Allied","subject":"a","amount":1,"rate_percent":6}), allied_only),
            (json!({"type":"pasta","turn":1,"unit":axis,"name":"a","note":"n"}), axis_only),
            (json!({"type":"move","turn":1,"unit":allied,"from":hex,"to":hex,"mp_spent":1,"fuel_spent":1}), allied_only),
            (json!({"type":"attack","turn":1,"attacker":allied,"defender":axis,"odds_numerator":1,"odds_denominator":1,"result":"","attacker_losses":1,"defender_losses":2}), both),
            (json!({"type":"retreat","turn":1,"unit":allied,"from":hex,"to":hex}), both),
            (json!({"type":"elimination","turn":1,"unit":allied,"name":"a","side":"Allied"}), allied_only),
            (json!({"type":"airSupport","turn":1,"squadron":allied,"target":hex}), allied_only),
            (json!({"type":"airRecon","turn":1,"squadron":allied,"target":hex,"revealed":[axis]}), allied_only),
            (json!({"type":"bomb","turn":1,"squadron":allied,"target":hex,"intercepted":false,"supply_hit":0}), allied_only),
            (json!({"type":"airCombat","turn":1,"attacker":allied,"defender":axis,"attacker_losses":1,"defender_losses":2}), both),
            (json!({"type":"reinforcement","turn":1,"unit":allied,"name":"a","side":"Allied","kind":"Infantry","strength":1,"hex":hex}), allied_only),
            (json!({"type":"detached","turn":1,"parent":allied,"parent_name":"a","child":99,"child_name":"b","strength":1,"max_strength":1}), allied_only),
            (json!({"type":"withdrawal","turn":1,"unit":allied,"name":"a","side":"Allied"}), allied_only),
            (json!({"type":"depotCaptured","turn":1,"hex":hex,"name":"a","side":"Allied"}), both),
            (json!({"type":"illegalAction","turn":1,"side":"Allied","action":{"type":"pass"},"error":"no"}), allied_only),
            (json!({"type":"victory","turn":1,"side":"Allied","reason":"Draw"}), both),
            (json!({"type":"gameOver","outcome":{"winner":null,"reason":"Draw","allied_score":0,"axis_score":0}}), both),
        ];
        for (value, (to_allied, to_axis)) in cases {
            let event: Event = serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(state.event_for(&event, Side::Allied).is_some(), to_allied, "allied: {value}");
            assert_eq!(state.event_for(&event, Side::Axis).is_some(), to_axis, "axis: {value}");
        }
    }

    #[test]
    fn a_side_reads_only_its_own_combat_losses() {
        let state = GameState::new(Scenario::by_id("compass").unwrap(), 7);
        let first = |side| state.units.values().filter(|u| u.side == side).map(|u| u.id).min().unwrap();
        let attack = Event::Attack {
            turn: 1,
            attacker: first(Side::Allied),
            defender: first(Side::Axis),
            odds_numerator: 1,
            odds_denominator: 1,
            result: String::new(),
            attacker_losses: Some(1),
            defender_losses: Some(2),
            attackers: vec![first(Side::Allied)],
            defenders: vec![first(Side::Axis)],
            losses: vec![],
        };
        let Some(Event::Attack { attacker_losses, defender_losses, .. }) =
            state.event_for(&attack, Side::Axis)
        else {
            panic!("the defender sees the attack");
        };
        assert_eq!((attacker_losses, defender_losses), (None, Some(2)));
    }
}
