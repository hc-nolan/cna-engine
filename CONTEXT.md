# CONTEXT.md — Domain Model

The shared glossary for the **Campaign for North Africa AI Benchmark** (`cna-ai-benchmark`).
Terms here are canonical; if you see a word used differently in code or docs, the code is wrong and
must be brought in line with this file.

## Core entities

- **Game**: one playthrough of a **Scenario**, from its start state until a **Victory** condition or the
  **Turn Horizon** is reached. A Game is fully determined by its seed and the actions submitted.
- **Scenario**: a bounded configuration — map layout, unit roster, supply layout, reinforcement schedule,
  victory objectives, and turn horizon. This project ships scenarios that are faithful-in-mechanics but
  reduced in scale; see `RULES-COVERAGE.md`.
- **Turn** (a.k.a. **Game Turn**, **Week**): one full cycle in which *each side* acts once. Represents one
  week of game time (faithful to CNA, where 111 turns = 111 weeks).
- **Phase**: a subdivision of a side's turn. Order: `Supply` → `Attrition` → `Movement` → `Combat` →
  `Air` → `RearArea`. The engine runs all phases deterministically; the model does not choose phase order.
- **Side** (a.k.a. **Faction**): `Allied` (British & Commonwealth) or `Axis` (German & Italian).
- **Role** (a.k.a. **Command**): CNA's five staff roles — `CinC`, `Logistics`, `RearArea`, `Air`,
  `FrontLine`. A Role is an **observation partition**: it determines which subset of the state a
  **Player** may see, not a separate competing agent.
- **Player**: one model controlling one entire Side (all five Roles). Elo is per-Player (1v1).
- **Agent**: the LLM-backed thing that receives **Observations** and emits **Actions**. A Player is
  implemented by one Agent. The term "Agent" and "Model" are interchangeable in this repo.
- **Model Adapter**: provider-agnostic interface (`ModelAdapter`) that turns an Observation + action
  schema into a requested Action. Implementations: OpenAI, Anthropic, any OpenAI-compatible endpoint,
  and a deterministic `Mock` agent used for offline smoke tests.

## World / units

- **Map**: a hex grid over a coastal-desert slice of the North African theatre. Hexes carry **Terrain**
  (`Road`, `Coast`, `Desert`, `Escarpment`, `Oasis`, `Port`, `Depot`, `Village`).
- **Depot** (a.k.a. **Port**): a supply source and objective. Supplies flow outward from Depots along
  `Road`/`Coast` hexes.
- **Unit** (a.k.a. **Counter**): a formation on the map. Fields: Side, Nationality (`British`,
  `Commonwealth`, `German`, `Italian`), Type (`Armor`, `Motorized`, `Infantry`, `Artillery`, `Air`),
  Strength (steps), movement allowance, fuel capacity (mobile units), and water demand.
- **Strength** / **Step**: a unit's combat power / remaining step losses.
- **Supply Status**: `InSupply` when a unit's week of stores and water arrived (or an oasis or well
  provides them), else `OutOfSupply`. Units not listed in the standing order go short. Missing ammo alone
  stops a unit fighting but leaves it in supply.
- **Supply Order**: a side's standing priority list of unit ids (`Action::SupplyOrder`), highest first.
  It lasts until replaced; unlisted units go short with a reported reason (`noOrder`, `noStock`,
  `noTrucks`, `outOfReach`). Depot stock is spent in priority order; truck points are spent where
  the standing **Truck Assignment** directs.
- **Truck Assignment**: a side's standing allocation of weekly truck points (`Action::TruckOrder`) to
  formations (unit ids) or depot routes. A truck-delivered unit spends one point from its formation
  assignment first, then from a route assignment for the depot feeding it. A delivery costs one point, plus one per 120 Fuel Points hauled. Assigned points cannot exceed the weekly pool, and a unit
  with no covering assignment goes short with `noTrucks`.
- **Forward Supply Dump**: a player-built depot on an own ground unit's hex (`Action::BuildDump`). Stock is
  moved into it from an owned depot within haul reach (`Action::StockDump`) and persists weekly until used;
  an enemy ground unit overrunning the hex destroys the dump and its stock, reported as a loss in events,
  the observation, live view and digest.
- **Fuel**: counted in **Fuel Points** (1/8 ton), a stock apart from other supply, held in vehicle tanks, depots and dumps. A move burns the unit's **fuel rate** per 5 movement points; **Evaporation** reduces tanks each turn.
- **Ammo**, **Stores**, **Water**: with **Fuel**, the four commodities, each its own stock. A unit carries ammo to fire once; infantry without stores waste away; water comes from **Wells** and is drunk each **Operations Stage**. Axis convoys carry ammo, fuel and stores as the **Convoy Order** sets.
  *pasta rule*.

## Rules concepts

- **Evaporation**: per-turn percentage loss of fuel — **6%** baseline, **9% for British and Commonwealth units** through August 1941, rounded down (original §49.3; see `docs/cna-rules.md`).
- **Pasta Rule**: each Italian battalion wants one extra Water Point with its weekly stores (§52.6).
- **Supply Line**: a traced path from a unit to a friendly Depot over `Road`/`Coast` hexes; determines
  Supply Status.
- **CRT** (Combat Results Table): odds-ratio combat resolution. Deterministic given the game seed.
- **Fog-of-War** (a.k.a. **Intel**): what a Side may see. A Side always sees its own units fully, and
  where every enemy counter stands, with its name, type and size. Enemy strength is learned only from
  **Air** reconnaissance, and may be out by 2.

## Actions & correctness

- **Action**: a structured, JSON-serializable instruction submitted by an Agent. Variants: `Move`,
  `Attack`, `AirSupport`, `AirRecon`, `SetPlan`, `SupplyOrder`, `TruckOrder`, `BuildDump`, `StockDump`,
  `Pass`, `EndTurn`.
- **Legality**: whether an Action passes engine validation. Illegal actions are rejected with an error
  that is fed back to the Agent (bounded retries). Legality rate is benchmark telemetry.
- **Validation**: the engine is the *sole authority* on game truth. Agents cannot mutate state directly;
  every Action is validated against ground-truth state (including fog-of-war: an Agent may not act on
  units it cannot see).

## Benchmark

- **Elo**: the headline rating. Updated after every completed Game via standard Elo (round-robin).
- **Event Log**: the append-only, ordered record of every Action, validation result, and resolution.
  It is the replay source and the substrate for the live spectator report.
- **Turn Horizon**: the scenario-defined maximum number of turns. Guarantees Games terminate so Elo is
  always computable (resolves the "full CNA never finishes" problem).
