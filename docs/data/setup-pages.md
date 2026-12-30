# Where each scenario's deployment lives in the scan

The rulebook's scenario groups are the only place the later scenarios' starting
positions exist. Their text is in the OCR (`setup-desert-fox.md`,
`setup-crusader.md`, `setup-el-alamein.md`), but the OCR is not good enough to encode
coordinates from: `C4iil`, `84004`, `/4/7/`, `[7Spt/7))` are all real examples, and a
unit placed one sheet-column wrong is a unit in the sea. **The page images are the
authority.**

Scan: <https://archive.org/details/campaign-for-north-africa>

Image URL pattern: `https://archive.org/download/campaign-for-north-africa/page/n<leaf>.jpg`
where `leaf = printed page + 50` (the OCR carries the printed page numbers, which is
how the offset was found: printed "28" is leaf `0078`).

| printed page | leaf | what is on it |
|---|---|---|
| 25–28 | 75–78 | §60 The Italians: deployments, §60.44 supply, §60.8 victory |
| 29 | 79 | §61.31 Commonwealth land forces deployment (Desert Fox) |
| 30 | 80 | §61.41 Axis land forces deployment |
| 31 | 81 | §62.31 Commonwealth deployment (Crusader) |
| 32 | 82 | §62.41 Axis deployment, §62.34 trucks |
| 33 | 83 | §63.3 Commonwealth forces (El Alamein) |
| 34 | 84 | §63.31 Commonwealth deployment continued |
| 35 | 85 | §63.4 Axis forces |
| 36 | 86 | §63.41 Axis deployment, §63.43 air |
| 38 | 88 | §64 the Campaign: spans, withdrawal rules, §64.7 victory |

## Game-Turn is a week

The spans only make sense that way, and it settles the horizons:

| group | span as printed | turns | calendar |
|---|---|---|---|
| §60 The Italians | GT1 → GT20 | 20 | Sep 1940 – Jan 1941 |
| §61 The Desert Fox | GT26 OS3 → GT38 OS3 | 13 | Mar – Jun 1941 (covers Brevity and Battleaxe) |
| §62 Operation Crusader | GT57 OS3 → GT65 OS1 | 8 | Nov 1941 – Jan 1942 |
| §63 El Alamein | GT102 OS1 → GT111 OS1 | 10 | Oct – Nov 1942 |

GT1 = Sep III 1940, and 26 weeks later is March 1941, which is when Rommel's first
offensive actually began. The engine already models a week as three Operations
Stages, so a scenario's horizon is its printed turn span and nothing else.

## The scenario set

Every scenario the rulebook prints is playable, under these ids:

| id | print | turns | how it is won |
|---|---|---|---|
| `graziani` | §60 Graziani's Offensive, GT1–6 | 6 | §60.81's ladder of tactical, decisive and strategic conditions |
| `compass-full` | §60 The Italians, GT1–20 | 20 | objective count |
| `desert-fox` | §61 The Desert Fox, GT26–38 | 13 | objective count |
| `crusader` | §62 Operation Crusader, GT57–65 | 8 | objective count |
| `last-chance` | §63 The Last Chance, GT102 | 1 | §63.91: the Axis breaks through to Alexandria or does not |
| `long-retreat` | §63 The Long Retreat, GT102–111 | 10 | §63.92: Axis points for what it still holds |
| `campaign` | §64 the Campaign, GT1–111 | 111 | §64.73's points, or an automatic victory (§64.71–72) |
| `campaign-rommel` | §64 from Rommel's arrival, GT26–111 | 86 | as `campaign` |

`compass` is a short teaching cut of §60 and is not in the print. `el-alamein` is the
old single reading of §63; `last-chance` and `long-retreat` replace it. It is no longer
listed, but it still loads under its old id on the same opened coast as the listed
scenarios. There is no Gazala: the rulebook prints no such scenario.

## What each scenario needs before it can be played

1. The deployment read off the image: name, hex (`sheet cc rr`), and the counters
   assigned to it (the parenthesised `Assg:`/`Less:`/`Att:` clauses).
2. Strength, morale, AA and close-assault ratings from the counter roster
   (`docs/data/ob-map.md`, `ob-sample*.md`), aggregated onto one engine counter per
   formation by `crates/engine/src/ob.rs`; strengths are published TOE points, not the
   old 1–10 placeholder bands.
3. Objectives: the group's victory condition (§61.8, §62.8, §63.9) names the hexes
   that decide it, so the objective list is the condition, not a guess.
4. `scripts/scenario-balance.sh --strict` before it goes into a series.

## What is encoded, and what is not

§61 to §63's deployments are in `crates/engine/src/scenario.rs`, read off leaves 79–86 (and the reinforcement schedule on leaf 144,
which is where §61's German land forces actually come from). How they were reduced to
this engine, and where they still are not the print:

- **One counter per formation a player orders.** A formation's assigned sub-units —
  AT and AA regiments, artillery battalions, tank battalions on loan — are folded into
  the parent; a battery does not get an order of its own, and the engine's counters are
  not batteries. Headquarters counters are not modelled at all.
- **A counter whose combat sub-units are all printed somewhere else is a headquarters
  remnant**, not a division: §62's `4th Indian Division (Det: all three Inf Bdes and
  the Recce Regt)`, `1st South African Division (Det: the three Inf Bdes …)` and
  `90th Light Div (… Ergo, the counter consists of the HQ and the 613th Flak Bn)` are
  their brigades' HQs, and their brigades are already on the map at their own hexes.
  Counting both double-books the same troops.
- **Published ratings replace the placeholder bands.** Each scenario lists the elements
  in each counter in `crates/engine/data/scenarios/<id>.tsv`. Strength is total TOE points; close
  assault carries raw assault points (`sum(TOE × rating)`); AA is summed flak-capable
  `TOE × AA`; morale is the TOE-weighted basic morale. Ratings use the counters actually on
  the map at that deployment/arrival (honouring withdrawals), tracking each OB row to one live
  counter: a later sub-unit splits its rows from every parent holding them and inherits the
  parent's loss ratio, while a later parent excludes rows an active child already holds.
  Ground fallbacks take a peer average of the same side/organization/type so they stay on the TOE
  scale; air groups keep their aircraft counts (see `RULES-COVERAGE.md`). The printed `Sabratha`
  reduction (§61.41) is kept.
- **The Tripoli holding box is off the map.** In `desert-fox` the divisions printed as
  being in Tripoli (Trento, Sabratha, XXI Corps Arty) stand at the western map edge, and
  their supply is the nearest on-map port, Ras el Ali.
- **Deep-desert raiders are not encoded**: the LRDG at Jalo (B0513) and the two 300
  Oasis companies at Maaten Groter (A1318) and Magadah (A0817). The engine has no raid
  mechanic, and it supplies a unit only by tracing to a depot, so as ordinary counters
  they would wither inside a week.
- **Supply is the print's dumps, placed as depots**, and the printed lorry counts are
  each scenario's weekly truck allowance: §61.35/§61.43 (Desert Fox), §62.34/§62.44
  (Crusader) and §63.34/§63.44 (El Alamein). Reach is a haul budget in truck CP, not a
  radius — the rulebook gives no radius, but its victory clauses do put a number on a
  supply route ("≤ 60 truck CP" for the Commonwealth, "≤ 90" for the Axis), and terrain
  costs are the ones movement already uses. Ground near a depot (16 CP) is fed without
  spending a lorry; past that, each unit drawing supply costs a truck point, and those
  points are spent only through the side's standing `truckOrder` assignments to formations
  or depot routes; an unassigned truck delivery goes short with `noTrucks`.
- **Three scenarios are still won on objective count at the horizon**: `compass-full`,
  `desert-fox` and `crusader`. They do not implement §61.8's ladder or §62.8's point
  differential.

## How the campaign is encoded

`crates/engine/src/scenario/campaign.rs` holds the tables and
`crates/engine/src/campaign.rs` the rules that read them.

- **§64 prints no deployment.** `campaign` opens on §60's and `campaign-rommel` on
  §61's. `campaign` adds the smaller §60 garrisons `compass-full` leaves out, because
  Giarabub and Fort Maddalena are named in the victory conditions.
- **Arrivals and withdrawals follow the printed schedules**, folded to one counter per
  formation as above. Commonwealth formations enter at the Delta, Axis ones at Ras el
  Ali, the on-map stand-in for Tripoli, which cannot be captured. A name that appears
  twice is a formation that left and came back.
- **A withdrawal whose formation is not in play does nothing.** This happens where §60,
  §61 and the schedule name the same troops differently; the test
  `every_withdrawal_names_a_formation_that_serves` lists each case.
- **Captured ports change hands**, so a side can supply itself forward.
- **The coast is opened by hand** in every scenario played on the full transcribed map
  (`Theatre::open_the_coast`, reached through `Theatre::opened`). The terrain
  transcription once made sea of Tobruk, Derna, Benghazi and Alexandria, so nobody
  could stand there to win, and left Alexandria behind swamp. Those towns and the two
  dumps that once fell on sea hexes (Mersa Brega and the Axis dump at A2110) are kept
  land, and the coast road west of Alexandria is carried across the swamp. This covers
  the five scenarios won by the printed conditions and the three older objective-count
  scenarios (`compass-full`, `desert-fox`, `crusader`), plus the retired `el-alamein`.
  It happens before units are placed, so garrisons start in their own towns. `compass`
  keeps its own hand-built reduced map. This is an engine judgement, not a reading of
  the print.
- **Commonwealth arrivals land just west of Alexandria**, on the nearest open ground. The
  town is at the end of a causeway one hex wide, where arrivals would shut each other in.
- **Alexandria and Cairo are each marked once** as objectives. The victory text lists the
  other hexes that count.

Left out, or uncertain in the print:

- replacement points and voluntary withdrawals (§64), headquarters-only entries, the
  32nd Army Tank Brigade's return at GT76, and 42 and 44 RTR;
- the 22nd Armoured Brigade is `3/20` in the OA sheets and `2/51` in the schedule; the
  22nd Guards Brigade is `3/20` in the OA sheets and `3/21` in the schedule;
- no return for the 5th Indian Brigade was found;
- the Axis schedule around GT34–35 and GT74–82 was read from a poor part of the scan
  and should be checked again.

## Terrain transcription, 2026-12

All 7,010 in-zone hexes now carry base terrain read from the map image, and the named
ports and objectives were pinned to land. `full_map_cells` still resolves an ambiguous
`?` cell with the neighbour rule (Sea only when most known neighbours are Sea), and the
swamp hexes crossed by a road or railway are recorded in `Map::roads`; the rest of the
road, railway, escarpment and river overlays are not encoded. `Theatre::open_the_coast`
makes the named coast hexes land and lays the road west of Alexandria, and every
full-map scenario calls it before placing units, so every objective is land and can be
reached, and garrisons start in their printed ports.
