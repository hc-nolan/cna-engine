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
