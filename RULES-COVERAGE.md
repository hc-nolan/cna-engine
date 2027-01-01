# RULES-COVERAGE.md

Honest accounting of what the engine implements, relative to SPI's *The Campaign for North Africa*
(1978). The reference game is under copyright (Decision Games); this project implements **mechanics**
only, in original expression, with original map/counter art and no copied rulebook text.

The published-rules reference (`docs/cna-rules.md`) and the extracted chart data (`docs/data/*.md`)
are the authority for the numeric values below.

**Coverage status:** `faithful` = mechanic structurally matches CNA and uses the published chart
values; `reconstructed` = implemented from public descriptions where exact chart values were not
available, marked and judgment-filled; `approximated` = deliberately simplified; `pending` = not yet
implemented.

## Implemented

| Subsystem | Status | Notes |
|---|---|---|
| Turn = 1 week = 3 Operations Stages | faithful | Weekly supply/attrition, per-stage CP reset |
| Initiative (§7.1–7.2) | partial | One die plus rating per Game-Turn, held for all three stages; holder moves first or last each stage; scenario openings. No Rommel counter: he is on the map from GT26 except on a §31 roll of 12. Crusader rolls once per Game-Turn (CNA-105) |
| Phase order: Supply → Attrition → Movement → Combat → Air → RearArea | faithful | Order fixed by engine |
| Movement and combat segments (§8.2, §15.23) | partial | read from the order of a side's actions: a move after an attack, or a repeat attack, starts the next segment; all of a segment's assaults may be announced at once (§15.22); units more than two hexes from the enemy when combat begins halt for the stage. No reaction (§8.5), reserves (§18) or separate barrage, anti-armour and retreat-before-assault steps |
| Stacking (§9) | partial | 6 points a hex, 3 in mountains, 8 in a major city, by counter size; checked where a move or retreat ends. Friends are moved through freely; a motorized unit gets no road benefit entering a hex where it would make over 5 points (§9.33). At most five loose companies outside a major city. Garrisons, AA in cities and airfields and unmotorised guns are not zero-point (§9.16), shells count at full size (§9.26–9.28), and scenario setups still spread counters one to a hex (CNA-102) |
| Close assault (§15) | partial | A hex is assaulted once a segment by any adjacent units, which may split TOE between adjacent hexes; every unit in it defends. Under half committed is a Probe (2 CP, no Engaged). Tanks unsupported by infantry from their hex lose up to 4 points (§15.4), judged by each counter's single type. No terrain bar (§15.34), hexside terrain, gun vulnerability (§15.84), overrun rounding (§15.77), parenthesized ratings (§15.17–15.18) or zero-rated defender shift (§15.54); guns cannot join an assault (CNA-61) |
| Losses (§15.83) | partial | Each player chooses which units in a hex lose TOE, the defender first, then the attacker; attacker losses are shared between attacking hexes in proportion. A player who gives no valid answer twice has them shared in proportion to strength. Captured TOE is reported, not transferred |
| Close-assault CRT | faithful | Exact 18-column table + dice-sum effects: capture, Engaged, 1/2/3-hex retreat (`charts.rs`, `docs/data/crt.md`) |
| Combat column modifiers | approximated | Terrain and major-city shifts, largest organization on each side (§15.52–15.53) and its average morale (§15.61, §15.63), 2:1 raw strength (§15.51), air support; applied as column shifts (§15.27). Hexside terrain is not modelled |
| Fortifications (§25) | partial | Major cities shift 3 columns (Cairo and Alexandria 4) and their garrisons ignore retreats (§15.82). Forts fixed by print start around Tobruk and Bardia (§62.5, §63.75) and add their shift to the terrain's (§15.35). Forts the player places (§61.6, §63.75; CNA-83), construction and rebuilding (CNA-72), and reduction by barrage or bombing (CNA-61, CNA-19) are not modelled; barrage still uses the close-assault shift (CNA-61) |
| Capability Points and cohesion (§§6, 8.16–8.17, 11.2) | partial | One allowance per unit per Operations Stage; CP over it earn Disorganization Points (CPA ≤ 10 stops at 150% voluntarily); defenders pay 3, or 1 at −4 or worse; 30% losses cost 3; −17 surrenders when assaulted and −26 stops the unit; rest (+5) and vacated hexes (+3) recover. Morale does not change with cohesion yet (§17), combat charges every unit in the hex (§11.25), and reaction and retreat before assault are not modelled |
| Retreats (§15.82) | partial | The defender goes the full distance if it can, never closer to the attacker and never into an enemy ZOC (§10.23), towards its nearest dump or city, paying CP and fuel; each hex it cannot make adds 10% loss. The owner cannot choose to stand yet; a stack may split up, and stacking limits bar the way (§9.35) |
| Prisoners / capture | faithful | Shared §15.89 table (10/25/33/50/50/75%) resolves captured fraction of losses |
| Contact and Engaged (§8.6, §15.81) | partial | Leaving an enemy zone costs 2 CP, or 4 when Engaged. Engaged marks both units and clears at the end of the Operations Stage |
| Zones of control (§10.1-10.2) | partial | A hex holding over one stacking point and 10 raw defensive points, counting units with ammunition, controls its neighbours; a friendly unit negates an enemy zone for movement (§10.26). Entering stops the unit; no zone-to-zone moves except into a hex just vacated; no retreat into a zone. Escarpment and river hexsides are not on the map (CNA-51); supply lines ignore zones (§32.16) |
| Mandatory combat (§10.3) | partial | Enemy hexes holding friendly units must be assaulted or held off by barrage before moving again or ending the turn, else the units retreat three hexes with 3 DP, surrendering if enemy zones are what stop them. Where the rules are silent: a retreat cut short by terrain, fuel or water costs 10% a hex not made, as after combat (§15.82); a player who never makes an owed attack is re-prompted twice if a model, then the forced end of turn applies the retreat. The duty is judged over all combat since the last move, so a counter may assault two hexes in two segments at full strength instead of splitting its TOE. The terrain ban and one-hex retreat of §15.34 are not modelled (CNA-123). Only artillery counters can barrage; pins are not modelled |
| Hex movement + terrain costs | faithful | Exact §8.37 chart: full terrain set (clear/gravel, desert, rough, mountain, salt marsh, heavy vegetation, delta, swamp, escarpment) + motorized/non-motorized costs + assault-defense shifts |
| Vehicle fuel (§49.11–49.14) | approximated | Fuel Points with per-weapon rates (§4.47–4.49): burn per 5 CP and tank capacity scale with surviving TOE; engine movement allowance per unit type stands in for vehicle CPA; guns and artillery do not burn fuel (§49.12 says they should) |
| Fuel supply (§49.15–49.18, §54, §56) | approximated | Separate depot/dump fuel stock (8 points a ton), Axis sets the convoy fuel share a week ahead, trucks haul 120 points each; not the in-hex physical delivery of §49.15 |
| Fuel evaporation per turn | faithful | 6% baseline / 9% Commonwealth through Aug 1941, rounded down (research-corrected §49.3); hot-weather +5% and depot-stock evaporation not modeled |
| Italian pasta water (§52.6) | partial | One extra Water Point per battalion with the weekly stores; an unfed battalion may not exceed its CPA, and at cohesion −10 or worse counts as disorganized until fed |
| Supply: fuel/ammo/stores/water (§§49–52) | partial | Four separate stocks. Stores 4 per TOE point a week (HQ/engineers 1); ammo per TOE point to fire once (barrage 4; assault 2 for armour, guns, MG and heavy weapons, 1 for other infantry); water per Operations Stage per infantry battalion and per other TOE point that moves or fights. No ammo: cannot attack, and surrenders if assaulted (not if barraged). No stores: infantry lose 2%, 4%, 6%… every second week. Dry: no close assault, half defence, vehicles immobile, infantry lose a TOE point per further stage. Delivery is still weekly and by supply order rather than in-hex; Disorganization Points for missing stores, half rations, anti-armour ammo and stored-water evaporation are not modelled |
| Player-directed supply orders | approximated | Standing per-side ordered list of units; units left out go short with reason (`noOrder`, `noStock`, `noTrucks`, `outOfReach`), weekly forecast, and cost report; the opening week and new arrivals start with full stocks |
| Forward supply dumps | approximated | A side builds a dump on one of its ground units' hexes (`buildDump`) and moves one commodity at a time into it from an owned depot within haul reach (`stockDump`); dump stock persists across weeks, is reported in the observation/live view, and is destroyed when an enemy ground unit overruns the hex; each commodity is capped at its §54 dump maximum, no construction-unit requirement |
| Water sources (§52) | partial | Wells in major cities, villages, birs and oases, classified from `docs/data/map-features.md`; village and bir ports roll a weekly yield; oases also supply stores. Depletion, poisoning, pipelines, rail water and the 1 CP draw cost are not modelled |
| Truck delivery | approximated | Standing per-side truck assignments give weekly points to formations or depot routes; truck-served units spend one point, plus one per 120 Fuel Points hauled (formation assignment before route), replenished weekly, and unassigned truck deliveries go short with `noTrucks`; no physical load or route-movement model yet |
| Air: squadrons, refit, sorties | faithful | Squadron ready/reserve capacities (§35.23), refit table (§38.37), per-turn sorties |
| Air: air-to-air, scramble, bombing, AA | faithful | TacAir kill table (§45.5), scramble by distance (§40.4), supply-dump bombing table (§41.5), flak bands + destroyed/aborted (§46) |
| Naval: convoy tonnage + lanes | approximated | The §56.4–5 tonnage arrives each Game-Turn, loaded to the Axis order of fuel, ammo and stores (nothing sails without one), split between ports by capacity and accumulating there; port efficiency follows §55.3. Lane and port choice, interdiction and shipping losses are not modelled |
| Rear-area reinforcements on schedule | faithful | Reinforcement schedule is scenario data |
| Limited intelligence (§3.6) | approximated | Every enemy counter shows its hex, name, type and size; strength, morale and supply are secret. Air recon reports strength within 2 (§42.24), rolled by the engine where the owner would choose. It still covers a hex and its neighbours and every unit there (§42.23 not applied). Combat adds nothing beyond the counter face. Ground patrols (§16) and hidden desert raiders (§27.3) are not modelled |
| Team play (5v5) | faithful | Five roles per side (`Role::controls`), role-scoped observations, `run_streaming_team` loop |
| Victory: §60.81, §63.91–92, §64.71–73 conditions | faithful | `graziani`, `last-chance`, `long-retreat`, `campaign`, `campaign-rommel` |
| Victory: objective control at horizon | reconstructed | The other scenarios; §61.8 and §62.8 are not implemented |
| Campaign arrivals and withdrawals (§64) | partial | Printed schedules, one counter per formation; no replacement points or voluntary withdrawal |

## Not yet implemented (later phases)

| Subsystem | Status |
|---|---|
| Full ~1,800-counter roster and 9.5-ft map | faithful (full map loaded — 7,010/7,010 hexes — + playable `compass_scenario`; OB 1,162 named counters reconciled; non-combat markers remain as low-value refinement) |
| Physical truck/dump/well/pipeline delivery | partial (priority supply orders, per-depot stock, water sources, truck assignments and forward dumps done; in-hex consumption, truck cargo and movement, wells and pipeline construction pending) |
| Dynamic morale check (§17.4 disorganization table) | pending (static per-unit morale −3..+3; shift = difference is wired) |
| Per-role *agents* (5v5 Elo) | partial (role partition + team loop + `--teams` done; per-role Elo round-robin config pending) |
| Client-side WASM engine for interactive replay | pending (Phase 1 = server-authoritative spectator) |

## Order-of-battle ratings

- **Strength, morale, anti-aircraft and close-assault ratings** for every scenario counter with a
  published roster row come from the order of battle (`crates/engine/data/elements.tsv`) through
  `crates/engine/src/ob.rs` and the per-scenario lists in `crates/engine/data/scenarios/`. One engine counter covers a
  formation, so its ratings are aggregated over the listed elements: strength is total TOE points,
  close-assault carries raw assault points (`sum(TOE × rating)`), AA is summed flak-capable
  `TOE × AA` (tank/infantry/recce/HQ AA is not used against bombing), and morale is the
  TOE-weighted average of basic morale. Ratings are resolved against counters on the map at that
  deployment or arrival, honouring withdrawals and tracking each OB row to one live counter.
  A later sub-unit splits its overlapping rows from every parent that still holds them, moving
  the same fraction of current TOE so it inherits the parent's loss ratio; a parent left at zero
  is eliminated, and the split is logged with a `Detached` event. A larger parent arriving later
  excludes rows an active child already holds. The same rule applies to both sides. Combat uses
  published actual strength `round(raw / 10)` (§3.5), scales raw/AA totals by surviving TOE, and
  applies losses as TOE percentages (§15.83).
- Nine counters have no usable published row: `10th Army Infantry`, `22nd Guards Bde`,
  `22nd Guards Brigade`, `32nd Army Tank Bde`, `61st Sirte Division`, `62nd Marmarica Division`,
  `63rd Cirene Division`, `RAF No.202 Group` and `Regia Aeronautica`. Ground counters take a peer
  average of the same side/organization/type, keeping them on the TOE scale; the two air groups
  keep their aircraft-count placeholders.
- **Reduced teaching scenario (`compass`)**: uses hand-picked weekly port capacities; the full-map
  scenarios use the published §55.3 chart (tons per Operations Stage × 3 stages/week, with
  efficiency scaling, bomb damage and recovery).

## Reconstruction log

- **Scenario rosters**: real formation names (e.g. 7th Armoured, Afrika Korps) at reduced counter
  counts; published OB ratings are aggregated onto one counter per formation. The nine unresolved
  names above use peer TOE averages on the ground and aircraft counts for the two air groups.
- **Tonnage**: the monthly chart gives tons per Game-Turn, converted to points at the §54.5 weights. Full-map
  port capacities use the published §55.3 per-stage tonnage multiplied by three Operations Stages. A
  Commonwealth port has unlimited supplies but that tonnage limits what moves through it in a week.
- **Supply orders**: the printed game delivers supply physically from dumps, trucks, rail and aircraft.
  The engine's standing unit priority order is an abstraction: unlisted units go short, and depot
  reach is a truck-CP haul budget rather than a full route plan.
- **Truck assignments**: truck points are an abstraction of the printed lorry counters. A side assigns
  its weekly pool to formations or to a depot's route; a truck-reached unit
  beyond foot haul spends one point, and an unassigned delivery reports `noTrucks` instead of using the
  pool automatically.
- **Forward supply dumps**: a player-built dump is an abstraction of the printed dump counters and
  construction rules. `buildDump` places one on an own ground unit's hex at the §54.5 terrain capacity
  (ammo, fuel, stores and water each up to its own §54 maximum); `stockDump` moves
  one of them into it from an owned depot within the side's haul reach; enemy ground overrun destroys the
  dump and its stock, and the loss is reported in the digest and live view.
