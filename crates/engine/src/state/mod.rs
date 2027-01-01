//! Game state and turn sequencing. The engine owns all mutation; agents only
//! submit [`Action`]s via [`GameState::apply`].

use crate::fog::Sighting;
use crate::action::TruckAssignment;
use crate::campaign::CampaignRules;
use crate::charts::{DUMP_MAXIMA, TRUCK_CAPACITY};
use crate::events::{Event, EventLog};
use crate::map::{Hex, Map, Terrain};
use crate::rng::Rng;
use crate::scenario::{Scenario, UnitSpec};
use crate::side::Side;
use crate::supply::{ConvoyMix, Resource, Stock};
use crate::wells::{well_at, Well, BIR_YIELD, UNLIMITED_WATER, VILLAGE_YIELD};
use crate::unit::{SupplyShortageReason, SupplyStatus, Unit, UnitId, UnitType};
use crate::victory::{Outcome, VictoryReason};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

mod attrition;
mod depots;
mod digest;
mod sequence;
mod supply_run;
mod trucks;

use supply_run::within_tonnage;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Phase {
    Supply,
    Attrition,
    Movement,
    Combat,
    Air,
    RearArea,
    GameOver,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameState {
    /// Stable scenario id — what a replay needs to reconstruct the game.
    pub scenario_id: String,
    pub scenario_name: String,
    pub turn_horizon: u32,
    pub start_year: u32,
    pub start_month: u32,
    pub seed: u64,
    pub map: Map,
    pub units: HashMap<UnitId, Unit>,
    pub turn: u32,
    pub stage: u8,
    pub phase: Phase,
    pub active: Side,
    pub(crate) first_this_turn: Side,
    /// §7.12: who holds the Initiative this Game-Turn.
    pub(crate) initiative: Side,
    /// §7.11: the holder has not yet said whether it moves first or last in
    /// this Operations Stage.
    pub(crate) declaring: bool,
    pub winner: Option<Side>,
    pub game_over: bool,
    pub log: EventLog,
    pub(crate) rng: Rng,
    pub(crate) next_unit_id: UnitId,
    /// What each side's air reconnaissance last reported of enemy units.
    pub(crate) sightings: HashMap<Side, BTreeMap<UnitId, Sighting>>,
    /// Port efficiency levels lost (or, for a plain supply dump, capacity
    /// points lost). A port heals one level per undamaged Operations Stage.
    pub(crate) depot_damage: HashMap<Hex, u32>,
    /// Ports bombed during the current Operations Stage; they do not heal at
    /// its end.
    #[serde(default)]
    pub(crate) depot_bombed_stage: HashSet<Hex>,
    /// Tons landed by this week's Axis convoy.
    pub(crate) axis_convoy_tons: u32,
    /// Standing Axis order; nothing sails until one is given.
    pub(crate) convoy_mix: Option<ConvoyMix>,
    /// Capacity left this Game-Turn at each Commonwealth port, in 24ths of a
    /// ton, shared by everything drawn through it (§55.16).
    #[serde(default)]
    pub(crate) port_tonnage: HashMap<Hex, u64>,
    /// The side each depot currently supplies. The map keeps the starting
    /// owner, so a captured port can be handed back and the scenario stays the
    /// same for every game reconstructed from it.
    #[serde(default)]
    pub(crate) depot_owners: HashMap<Hex, Side>,
    /// Hexes the enemy left in the last Combat Segment, which may be advanced
    /// into from one enemy zone of control to another (§10.24).
    #[serde(default)]
    pub(crate) vacated: Vec<Hex>,
    /// Hexes Close Assaulted in the current Combat Segment (§15.23).
    #[serde(default)]
    pub(crate) assaulted: Vec<Hex>,
    /// Hexes Close Assaulted since the Phasing side last moved (§10.31).
    #[serde(default)]
    pub(crate) close_assaulted: Vec<Hex>,
    /// Close Assaults waiting on a player's choice of losses.
    #[serde(default)]
    pub(crate) battle: Option<Box<crate::rules::Battle>>,
    pub(crate) depot_stock: HashMap<Hex, Stock>,
    /// Forward supply dumps built by the sides. Map depots keep their printed
    /// owners in `depot_owners`/the map; these are player-built and disappear when
    /// the enemy overruns their hex. Stock lives in `depot_stock`.
    #[serde(default)]
    pub(crate) forward_dumps: HashMap<Hex, ForwardDump>,
    /// Each side's standing supply priority. Units are fed in list order;
    /// units left out go short.
    #[serde(default)]
    pub(crate) supply_orders: HashMap<Side, Vec<UnitId>>,
    /// Each side's standing truck point assignments: formations and depot
    /// routes, with the points each can draw on in a supply phase.
    #[serde(default)]
    pub(crate) truck_assignments: HashMap<Side, Vec<TruckAssignment>>,
    /// This week's shortage report per side, filled in with costs by attrition.
    #[serde(default)]
    pub(crate) supply_shortages: HashMap<Side, Vec<SupplyShortage>>,
    pub(crate) trucks: HashMap<Side, u32>,
    /// The week's truck allowance per side, from the scenario's printed lorries.
    pub(crate) truck_pool: [(Side, u32); 2],
    pub(crate) reinforcements: Vec<(u32, UnitSpec)>,
    /// The standing intent each unit is executing, as the side that owns it wrote
    /// it. Ordered by unit id so the observation is byte-identical across runs.
    pub(crate) plans: BTreeMap<UnitId, Plan>,
    /// The scenario's own rules beyond the engine's defaults.
    #[serde(default)]
    pub(crate) rules: CampaignRules,
    /// Consecutive stage ends at which the Axis held every Delta city hex.
    #[serde(default)]
    pub(crate) city_stages: u8,
    /// Static terrain reach from each depot, keyed by (depot, budget). The map
    /// never changes during a game, so the costly per-phase Dijkstra is shared
    /// by supply, attrition, observations and forecasts.
    #[serde(skip)]
    pub(crate) reach_cache: ReachCache,
}

type ReachMap = HashMap<Hex, u32>;
type ReachCache = Arc<Mutex<HashMap<(Hex, u32), Arc<ReachMap>>>>;

/// A player-built forward supply dump. Unlike a map port it is not replenished
/// weekly; stock arrives only through `stockDump` and is lost if the dump is
/// overrun.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForwardDump {
    pub side: Side,
    pub capacity: Stock,
}

/// One unit that went short in a supply phase, why, and what the week cost it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupplyShortage {
    pub unit: UnitId,
    pub name: String,
    pub reason: SupplyShortageReason,
    /// Supply points the unit needed in the week it went short.
    pub demand: u32,
    /// The commodities that did not arrive.
    #[serde(default)]
    pub missing: Vec<Resource>,
    /// Strength steps lost when the week's attrition ran.
    #[serde(default)]
    pub strength_lost: u32,
}

/// One unit's outcome in a supply allocation pass.
struct SupplyDecision {
    unit: UnitId,
    name: String,
    supplied: bool,
    by_truck: bool,
    reason: Option<SupplyShortageReason>,
    demand: u32,
    missing: Vec<Resource>,
    /// Fuel Points delivered into the unit's tanks.
    fuel: u32,
    /// Whether an Italian unit got its pasta water; `None` for others.
    pasta: Option<bool>,
    /// Water Points a delivery brings.
    water: u32,
}

/// What a supply phase leaves behind in the depots and the truck pool.
struct Allocation {
    decisions: Vec<SupplyDecision>,
    stocks: HashMap<Hex, Stock>,
    tonnage: HashMap<Hex, u64>,
    trucks: u32,
}

/// Convoy fuel share until the Axis player orders otherwise.
pub const DEFAULT_FUEL_PERCENT: u8 = 50;

/// A unit's standing intent. It is the model's own sentence about what it is doing,
/// not the engine's guess: the engine only remembers it, echoes it, and points the
/// move menu at it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plan {
    pub goal: Hex,
    #[serde(default)]
    pub note: Option<String>,
    /// The week it was written, so a stale plan is visible as stale.
    pub turn: u32,
}

/// Supply reach, in truck CP.
///
/// The rulebook puts no radius on a depot — delivery is physical (§49.15-18,
/// 50.15-17, 51.12-17): cargo has to be hauled to the consumer's hex by truck,
/// rail or aircraft. The only numbers it puts on a supply route are in the
/// victory clauses, which require a side to trace "≤ 60 truck CP" (Commonwealth)
/// or "≤ 90" (Axis) to be considered supplied to the Delta or to Alexandria.
/// Those are the haul budgets here, and terrain costs are the ones movement
/// already uses, so a hex of desert costs a truck the same 4 CP it costs a tank.
///
/// It replaces a flat 4-hex off-road / 12-hex truck range, which starved every
/// deployment fought away from the coast road — which, in this theatre, is all of
/// them — and a unit that runs dry cannot move to reach supply, so the board
/// froze one hex at a time.
const SUPPLY_ROUTE_CP: [(Side, u32); 2] = [(Side::Allied, 60), (Side::Axis, 90)];

/// How far a unit is fed without a lorry being spent on it: the depot's own
/// delivery, or the unit's attached first-line transport. 16 CP is four hexes of
/// desert for a motorized column, which is the radius the engine used before it
/// had a haul budget at all. Beyond that the cargo has to be carried, so it
/// costs a truck point — and a side with no lorries left is as far as its depots
/// reach, no further.
const FOOT_HAUL_CP: u32 = 16;
/// Per-side truck points a week, when the scenario does not print its own totals
/// (§54). Scenarios transcribed from the rulebook carry the printed lorry counts.
const TRUCK_POOL: [(Side, u32); 2] = [(Side::Allied, 6), (Side::Axis, 4)];
/// Operations Stages in a Game-Turn of one week.
const STAGES_PER_WEEK: u32 = 3;

impl GameState {
    pub fn new(scenario: Scenario, seed: u64) -> Self {
        // A scenario transcribed from the print carries that print's lorry count;
        // the reduced scenarios fall back to the engine's own allowance.
        let pool: [(Side, u32); 2] = if scenario.trucks.iter().any(|(_, n)| *n > 0) {
            [
                (Side::Allied, scenario.trucks.iter().filter(|(s, _)| *s == Side::Allied).map(|(_, n)| *n).sum()),
                (Side::Axis, scenario.trucks.iter().filter(|(s, _)| *s == Side::Axis).map(|(_, n)| *n).sum()),
            ]
        } else {
            TRUCK_POOL
        };
        let mut units = HashMap::new();
        let mut next_id: UnitId = 1;
        for spec in &scenario.units {
            let hex = Hex::from_offset(spec.row, spec.col);
            let unit = Unit::rated(
                next_id,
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
            )
            .with_fuel_rate(spec.fuel_rate)
            .with_make_up(spec.ammo_rate, spec.infantry_toe, spec.battalions, spec.hq_toe)
            .with_barrage(spec.raw_barrage, spec.line_battalions);
            units.insert(next_id, unit);
            next_id += 1;
        }

        let rng = Rng::new(seed);

        let depot_owners = scenario
            .map
            .depots
            .iter()
            .filter_map(|&hex| {
                scenario
                    .map
                    .get(hex)
                    .and_then(|m| m.site.as_ref())
                    .and_then(|s| s.depot())
                    .map(|(side, _, _)| (hex, side))
            })
            .collect();

        let mut state = GameState {
            scenario_id: scenario.id,
            scenario_name: scenario.name,
            turn_horizon: scenario.turn_horizon,
            start_year: scenario.start_year,
            start_month: scenario.start_month,
            seed,
            map: scenario.map,
            units,
            turn: 1,
            stage: 1,
            phase: Phase::Supply,
            // Settled by `begin_week` below.
            active: Side::Allied,
            first_this_turn: Side::Allied,
            initiative: Side::Allied,
            declaring: false,
            winner: None,
            game_over: false,
            vacated: Vec::new(),
            battle: None,
            assaulted: Vec::new(),
            close_assaulted: Vec::new(),
            log: EventLog::default(),
            rng,
            next_unit_id: next_id,
            sightings: HashMap::new(),
            depot_damage: HashMap::new(),
            depot_bombed_stage: HashSet::new(),
            axis_convoy_tons: 0,
            convoy_mix: None,
            port_tonnage: HashMap::new(),
            depot_owners,
            forward_dumps: HashMap::new(),
            depot_stock: HashMap::new(),
            supply_orders: HashMap::new(),
            truck_assignments: HashMap::new(),
            supply_shortages: HashMap::new(),
            trucks: HashMap::from(pool),
            truck_pool: pool,
            reinforcements: scenario.reinforcements,
            plans: BTreeMap::new(),
            rules: scenario.rules,
            city_stages: 0,
            reach_cache: Arc::new(Mutex::new(HashMap::new())),
        };

        state.log.push(Event::GameStart {
            scenario: state.scenario_name.clone(),
            seed,
            turn_horizon: state.turn_horizon,
        });
        state.begin_week();
        state
    }

    // ---- turn sequencing (also called from rules on EndTurn) ----

    // ---- supply ----

    // ---- victory ----

}

impl GameState {
}

#[cfg(test)]
mod tests;
