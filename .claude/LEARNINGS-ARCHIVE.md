# Learnings archive — cna-engine

Dated history, oldest first. The hot rules live in `LEARNINGS.md`; search this file with
`rg -n -i '<area>'`.

- 2026-12-11 [scenarios] The three later scenario groups were transcribed from the page
  images (leaves 79-86, plus leaf 144 for §61's German forces which come from the
  reinforcement schedule, not the deployment table). Detail that mattered: §62's `Det:`
  entries are HQ remnants whose brigades are printed at their own hexes; Italian
  divisions carry fewer TOE points than British/German ones of the same counter size
  (`compass_scenario` rates them 4-5).
- 2026-12-11 [map] `full_map_cells` resolved an ambiguous `?` cell to Sea when *any*
  neighbour was Sea, which walled off the Nile Delta and left one-hex land islands at
  Alexandria and Tobruk. A garrison there can never sortie; a vehicle there can never
  move. Now Sea only when most of what is known about the cell is Sea.
- 2026-12-11 [engine] `begin_week` ran `weekly_attrition` on turn 1, so an Italian
  motorized division out of supply lost both water points before either player moved,
  and a vehicle with no water cannot move — a permanent `Blocked` loop. Attrition starts
  on turn 2 now.
- 2026-12-11 [bench] `--balance` measured the state after week 1's supply phase, so it
  judged supply reach rather than the setup, and a scenario could look balanced only
  because its deployment was starving. It reads the printed roster now.
- 2026-12-11 [tooling] `scripts/scenario-balance.sh` reuses an existing
  `target/release/cna-bench`; I read a stale binary's "axis_holds 0" as a placement bug
  for a while. Rebuild the workspace first.
- 2026-12-11 [workflow] The Hyperfix MCP tools' output is truncated by context-mode;
  read it back with `ctx_search` using the `source` id the truncation names. Calls that
  return under ~6 KB come through intact.
