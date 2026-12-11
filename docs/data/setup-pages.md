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
| 28 | 78 | §60.44 initial supply status (Compass, already encoded) |
| 29 | 79 | §61.31 Commonwealth land forces deployment (Desert Fox) |
| 30 | 80 | §61.41 Axis land forces deployment |
| 31 | 81 | §62.31 Commonwealth deployment (Crusader) |
| 32 | 82 | §62.41 Axis deployment, §62.34 trucks |
| 33 | 83 | §63.3 Commonwealth forces (El Alamein) |
| 34 | 84 | §63.31 Commonwealth deployment continued |
| 35 | 85 | §63.4 Axis forces |
| 36 | 86 | §63.41 Axis deployment, §63.43 air |
| 38 | 88 | §64 the Campaign |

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

## What each scenario needs before it can be played

1. The deployment read off the image: name, hex (`sheet cc rr`), and the counters
   assigned to it (the parenthesised `Assg:`/`Less:`/`Att:` clauses).
2. Strength and organisation from the counter roster (`docs/data/ob-map.md`,
   `ob-sample*.md`), rounded the way `compass_scenario` does: division 7–8, brigade
   4–5.
3. Objectives: the group's victory condition (§61.8, §62.8, §63.9) names the hexes
   that decide it, so the objective list is the condition, not a guess.
4. `scripts/scenario-balance.sh --strict` before it goes into a series.

## What is encoded, and what is not

All three groups are in `crates/engine/src/scenario.rs` as `desert-fox`, `crusader`
and `el-alamein`, read off leaves 79–86 (and the reinforcement schedule on leaf 144,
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
- **Strength is a placeholder on `compass_scenario`'s bands** — division 7–8, brigade
  4–5, independent regiment 2–3, the bottom of each band for Italian infantry, and the
  printed reduction for `Sabratha`. The authoritative per-counter TOE points are in the
  OA sheets (`ob-sample*.md`), and nothing yet derives strength from them.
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
  spending a lorry; past that, each unit drawing supply costs a truck point.
- **Victory is objective control at the horizon.** The engine scores who holds more of
  the named objectives; it does not implement §61.8's four-step ladder, §62.8's point
  differential, or §63.9's TOE-point tiebreak.

## Known gaps in the transcription, 2026-12

`full_map_cells` resolves an ambiguous `?` cell to Sea when *any* neighbour is Sea,
which walled off the Nile Delta and left one-hex land islands at Alexandria and
Tobruk. A garrison in one of those cannot sortie, and a vehicle that runs dry there
cannot move at all, so it is refused every order it is given. A coastal `?` is now
Sea only when most of what is known about it is Sea, which fixed the refusals but not
the coast: the Delta around Alexandria is still a strip of islands, and two units
(the 2nd NZ Division and the Polish Brigade, both supplied through Alexandria) are
out of reach of their depot. The fix is to re-read sheets D–E of the terrain
transcription against the page images, not to tune supply again.
