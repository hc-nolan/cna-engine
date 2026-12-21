# Campaign for North Africa — AI Benchmark

A benchmark for pitting different AI models against each other in a **model-playable,
faithful-in-spirit digital adaptation of SPI's *The Campaign for North Africa*** (1978) —
the famously longest, most logistics-obsessed wargame ever published. It ships a headless
benchmark runner (round-robin + Elo) and a live **spectator UI** with a running report of
everything that happens.

> **Legal note:** the reference game is © Decision Games. This project implements the game's
> *mechanics* only, in original code/text/art — no copied rulebook text, counters, or map art.
> See [`RULES-COVERAGE.md`](RULES-COVERAGE.md) for exactly what is faithful, reconstructed, and pending.

## The memory service

The benchmark's memory service lives in [`memory/`](memory/): an immutable transcript log over SQLite
FTS5 plus a bitemporal belief graph over Relate, served over HTTP (contract:
[`memory/docs/api.md`](memory/docs/api.md)). What is here is the harness that makes memory
measurable: a deterministic engine (`seed + decisions` reproduces a game event for event), records
that keep every decision and every refusal, and a `MemoryAgent` that recalls once per turn plan and
hands the model a briefing as "What you remember from your own past games". `--memory`,
`--memory-arm off|transcript|graph|both` and `--player-prefix` drive it.

To play a game with memory on:

```bash
cd memory && MEMORY_EMBED=local node src/server.ts &                # the brain
cargo build --release -p cna-bench
./target/release/cna-bench --games 1 --seed 3 --compass --turns 12 \
  --config agents.json --memory http://127.0.0.1:4319 --memory-arm both
```

## What's inside

- **A pure, deterministic rules engine** (`crates/engine`) — 3-Operations-Stage weekly turns with
  per-stage initiative, 4-resource supply (fuel/ammo/stores/water) with fuel **evaporation**
  (6%, 9% for Commonwealth) and the Italian **pasta-water rule**, a differential CRT, strategic
  air (recon/bombing/interception), naval convoy supply, and **fog of war**.
- **Provider-agnostic model adapter** (`crates/models`) — OpenAI, Anthropic, any OpenAI-compatible
  endpoint (open weights via Ollama/vLLM), plus a deterministic offline `Mock` baseline.
- **Headless benchmark** (`crates/bench`) — concurrent round-robin games, Elo ratings, and
  per-game event logs persisted to `games/`.
- **Live-spectate server + UI** (`crates/server`, `web/`) — a war-room-themed React UI streaming
  the game state and an event ticker over WebSocket; replays completed games as a broadcast, with
  a scoreboard, a per-week commentary and the orders on the board.

The shared domain glossary lives in [`CONTEXT.md`](CONTEXT.md); architecture decisions are in
[`docs/adr/`](docs/adr/).

## Quick start

```bash
# 1) Headless benchmark (two mock agents, side-swapped round-robin)
cargo run -p cna-bench -- --games 2 --seed 42

# 2) Spectator: build the UI once, then run the server
cd web && npm install && npm run build && cd ..
cargo run -p cna-server
# open http://127.0.0.1:8080  →  "▶ Start new game" and watch it unfold
```

The server serves `web/dist` and streams games over `ws://…/ws/spectate/{id}`. For UI hot-reload
during development, run `cd web && npm run dev` instead (Vite proxies `/api` and `/ws` to `:8080`).
A new game starts paused at week 1 stage 1 on the 111-turn long game (the Compass full-map scenario
with the horizon raised); pick the two players from
`players.json` (or the fallback `agents.json` / mock agents), choose a **Step** size (week, stage,
one decision) and press **Step**, or press **Play** to let it run with a short pause at each stage
and turn boundary so fast models remain watchable. Pause stops at the next checkpoint.

## Watching a replay as a broadcast

Pick a file under **Replays** and the spectator stops being a ticker. Three things appear, all of
them arithmetic over the record:

- **A scoreboard** — objectives held of those on the map, strength, units in supply, the week of
  the horizon. A hex both sides stand on is reported *contested*: the engine awards a shared hex to
  whichever unit its map iterator reaches first, and which side a coin toss picked is not
  information.
- **A commentary**, one paragraph per week — objectives changing hands, losses, the first two
  attacks with odds and losses, convoy tonnage, refusals in English with counts (*"Axis: 4 orders
  refused — all because it did not have the movement points"*), and how long a goal has stood
  unchanged. A refusal is narrated by the `code` the record carries, not by the error string the
  player was shown: `InvalidTarget` covers three different mistakes. Deterministic: the same record always narrates the same way, every sentence can be
  checked against the log, and no model answers while the replay runs. Click a week in the
  timetable to seek there.
- **The orders, on the map** — each unit's last ordered destination as a dashed line to a diamond,
  labelled with the place and `· wN` for how many weeks the goal has stood unchanged (labels appear
  when there are few enough to read). A declared `SetPlan` is a filled diamond, because that is
  state the engine keeps; an inferred one is hollow. A refused goal is cased red.

The WebSocket stream carries engine events, unit state and — for live games — each submitted plan as
a `decision` message, so the broadcast updates while the campaign is still being played. The server
keeps the events and decisions so far and sends them as a `history` message to a spectator who joins
or refreshes mid-game. A finished replay still fetches the record in one request:

```
GET /api/replay/:file      # the saved record: decisions, refusals, accepted orders, events
```

`web/src/story.ts` cuts that record into weeks (`buildStory`), and `web/src/commentary.ts` writes
each week's paragraph (`createCommentator`). Both are pure functions over the record and the
replay's opening board, tested with `cd web && npm test`.

## Running real models against each other

Write an agent config (a JSON array of [`AgentConfig`] objects):

```json
[
  { "provider": "OpenAi",   "name": "gpt-6-luna",   "model": "gpt-6-luna", "temperature": 0.0 },
  { "provider": "Anthropic","name": "claude-haiku-5-5", "model": "claude-haiku-5-5", "temperature": 0.0 }
]
```

```bash
export OPENAI_API_KEY=...      # used by OpenAI agents
export ANTHROPIC_API_KEY=...   # used by Anthropic agents
cargo run -p cna-bench -- --config agents.json --games 4 --seed 7
```

The server keeps saved provider profiles in `providers.json` next to the roster
(or `$PROVIDERS_CONFIG`); `GET /api/providers`, `POST /api/providers`,
`PUT /api/providers/:id` and `DELETE /api/providers/:id` manage them, and
`POST /api/provider/models` lists a provider's catalog from its `/models`
endpoint. A player can reference a saved profile with `provider_id` instead of
repeating `provider`, `base_url` and `api_key`. The first-run setup wizard in
the UI uses these endpoints to save a provider profile, pick model IDs from the
catalog (or type one in when the catalog is unreachable), and add any number of
players to the roster.

`OpenAiCompatible` agents read `base_url` from config (default `https://api.openai.com/v1`) and
`api_key` from config or `OPENAI_API_KEY` — point it at an Ollama/vLLM endpoint to benchmark
local models. See [`agents.example.json`](agents.example.json).

The spectator server prefers a **`players.json`** roster in the repo root (or `$PLAYERS_CONFIG`),
falling back to `agents.json` for the bench format, then to the offline `mock-a`/`mock-b` baseline.
Copy [`players.example.json`](players.example.json) to `players.json` (gitignored) to seed named
players, or build them from **＋ Construct a player** in the new-game dialog. The builder posts to
`POST /api/players`, which validates the slug and writes the roster atomically (mode 600);
`DELETE /api/players/:id` removes one. Each entry adds a display `name` and optional memory over
`AgentConfig`; its `memory` is a memory player name (`memory_mode`: `off`, `transcript`, `graph`,
`both`). The server wraps that player in `MemoryAgent` / `MemorySession`, starting a session at
kick-off, recalling prior games while it plans, and posting the finished game back to the memory
service. Set `MEMORY_URL` if memory is not at `http://127.0.0.1:4319`. `api_key_file` takes a path (`~/`
expands) and reads the key without putting it in the roster; keys are never returned by
`GET /api/players`. That endpoint reports each player's memory reachability and prior game count.

## Isolated prod stack

The local dev server and `prod/` share code but not data. `prod/compose.yml` runs `cna-server`
and the memory service on this machine with isolated persistent volumes under `prod/data/`
(gitignored): `roster/players.json` (the roster you construct in the UI), `memory/` (per-player
memories) and `games/`. Only the memory service mounts `memory/`; the server only sees `roster/` and
`games/`. It starts with an **empty roster** because `PLAYERS_CONFIG` points at
`/data/roster/players.json`, so no local test players appear in the prod menu. Create two players
in the builder to play.

```bash
cp prod/.env.example prod/.env
cd prod && docker compose up -d --build
# open http://127.0.0.1:8088  (set CNA_PROD_BIND=0.0.0.0 for LAN access)
```

The memory service mounts this repo's `memory/` directory read-only; `memory` is private to the
compose network. The spectator server binds to `127.0.0.1` by default because the builder API
is unauthenticated; `CNA_PROD_BIND` and `CNA_PROD_PORT` move it. The local dev server still uses
the repo's `players.json`, `players/` and `games/`.

## How a game plays

Each side is controlled by one model (all five of CNA's staff roles are its observation
partitions). A **Game-Turn = one week = three Operations Stages**, with initiative rolled per
stage; supply/attrition are weekly, movement/combat CP reset per stage. The model sees only what
its side can observe (fog of war) and submits **strictly validated actions** — `move`, `attack`,
`airRecon`, `bomb`, `pass`, `endTurn`. Illegal actions are rejected with feedback and logged
(legality is a tracked metric). Games terminate at a scenario horizon or when a side is
eliminated, so Elo is always computable.

The shipped scenario, **"Operation Compass (reduced)"**, is a coastal-desert slice of the Via
Balbia with a reduced but real order of battle — faithful in *mechanics*, reduced in *scale*.

## What the benchmark measures

- **Elo** (primary) — round-robin, sides swapped, K=32.
- **Legality rate** (secondary) — how often a model emits an action the rules reject.
- Per-game telemetry — turns, winner, illegal-action counts, and the full event log.

Two caveats, both earned by running it. Elo says little here: the scenario is unbalanced (the Axis
starts winning and usually keeps it), so a 12-turn game can be lost by a better player. And the
refusal count stopped being an interesting signal once the engine started offering a legal-move menu
— refusals are now 3–6% of orders, and nearly all of them are one mistake (`InvalidTarget`, moving
into an occupied hex).

## The scenario set

Five scenarios ship, and `--list-scenarios` names them. The last three are the rulebook's own
scenario groups, transcribed from the page images of the scan (`docs/data/setup-pages.md` says which
leaf carries which deployment) rather than from its OCR, which cannot be encoded from.

| id | group | printed span | horizon | start |
|---|---|---|---|---|
| `compass` | reduced teaching slice of the Via Balbia | — | 12 | 1940-12 |
| `compass-full` | §60 The Italians (Operation Compass) | GT1–GT20 | 20 | 1940-09 |
| `desert-fox` | §61 The Desert Fox (Brevity, Battleaxe) | GT26 OS3–GT38 OS3 | 13 | 1941-03 |
| `crusader` | §62 Operation Crusader | GT57 OS3–GT65 OS1 | 8 | 1941-11 |
| `el-alamein` | §63 El Alamein (The Last Chance) | GT102–GT111 | 10 | 1942-10 |

The three transcribed groups also carry the rulebook's own lorry counts, which are the
scenario's weekly truck allowance. Supply reach is a haul budget in truck CP rather than a
radius — the rulebook gives no radius, but its victory clauses do put a number on a supply
route (≤ 60 truck CP for the Commonwealth, ≤ 90 for the Axis) — so a deployment fought away
from the coast road is fed by lorry instead of starving in place, which is what a flat
four-hex radius did.

Each is encoded at the engine's granularity: one counter per formation a player orders, with a
formation's assigned sub-units (AT/AA/artillery regiments, tank battalions on loan) folded into the
parent, headquarters counters left out, and strength following `compass_scenario`'s bands — division
7–8, brigade 4–5, independent regiment 2–3, the bottom of each band for Italian infantry. The
victory objectives are the group's own victory condition: §61.8's Tobruk/Bardia/Benghazi plus two
places in Egypt, §62.8's points table, §63.9's "at least one hex of Alexandria".

`scripts/scenario-balance.sh` reads the deployment — not the state a week later, because supply reach
is a property of the map and not of the odds — and refuses a series across a setup that hands either
side the game:

```
scenario         allies     axis  ratio   task  held  verdict
compass              42       41   1.02      3     0  fair
compass-full         34       46   0.74      8     2  lopsided
desert-fox           37       49   0.76      5     0  lopsided
crusader            107       79   1.35      9     0  lopsided
el-alamein          110      106   1.04      2     0  fair
```

The verdicts are the honest ones and half of them are hostile to the benchmark. Compass and Compass
Full are *not* balanced and no amount of encoding changes that: in September 1940 the Western Desert
Force attacked a larger, static Italian army, and in March 1941 the Axis had six Italian divisions
against two Commonwealth divisions' worth of troops. A series across `desert-fox` or `compass-full`
measures who handles the weaker side, not who plays better, and the gate says so before the games.
`crusader` reads 1.35 because CNA prints the Commonwealth deployment as ~22 brigade-sized groups
against the Axis's ~17 brigade-and-division groups; whether that gap is real or an artefact of
placeholder strengths is a question for the OA sheets' TOE points, not for this table.

### The 111-turn long game

Raise the horizon on the full map with `--turns 111` (`--compass`, or `--scenario compass-full
--turns 111`): `scripts/long-game.sh 111 7 long-` runs one game with the graph memory arm. This is a
long game, **not the historical campaign**: the map and the weekly turn loop run for 111 weeks, but
the order of battle is the `compass-full` deployment and its reinforcement schedule ends at GT20
(week 20), so no new formations arrive for the remaining 91 weeks, and the campaign's separate
Logistics and Air games are not simulated. It exists to measure memory over a horizon where
retrieval matters, at roughly 666 LLM decisions per game on a cheap model.

## The long game, and what a model does with one

`scripts/real-game.sh 111 7 campaign-` played the 111-turn long game with memory on, and the
record (`campaign-111.json`, 5,272 events) is the honest picture of a model playing CNA: **1,660
orders, 671 of them moves, 666 end-turns, 9 attacks, 5 recon flights, 52 refusals (3%)**. Three
attacks in a war that lasts two years, all in week 1. The Axis won because it starts ahead.

`memory/scripts/chronicle.ts` turns a record into prose phase by phase — with each phase's numbers
above the paragraph that narrates them, so a claim can be checked — and the result reads like what
happened: a hundred weeks of careful shipping, and a front that never broke. The engine can tell a
story; it just is not the story the rulebook is about.

### What it took to stop the shuffling

Four changes, each measured on 12-turn games against the same agents (glm-5.3-flash, two seeds per
row). The first two fixed the harness; the last two fixed the play.

| change | refusals/game | attacks | moves | direction reversals |
|---|---|---|---|---|
| briefing (campaign, victory, theatre map) | 18–22 | 3 / 2 | 171–175 | 71 |
| move options: 12 destinations, not paths | 41–68 | 1–2 | ~180 | 79–84 |
| resolve the route from the live board | 16–30 | 2 / 1 | ~190 | 98–106 |
| **a standing plan per unit** | **2–27** | **2–7** | **109–148** | **29–67** |

The middle rows are not a regression, they are a measurement moving: once a move could be executed,
the refusals that remained were about the *plan* (a hex that had since been occupied) rather than
about arithmetic (a hex in the sea). Refusals per game are now in single digits.

What made the difference was not more map, or a cheaper model, or a longer prompt. It was giving the
model somewhere to keep a decision: `{"type":"plan","unit":7,"goal":{…},"note":"7th Armoured:
Sidi Barrani, then hold"}`, echoed every week, with the move menu aimed at it. The plans it writes
are the ones the briefing asks for — "Arty: hold Halfaya Pass; fix supply", "Poles: hold Alexandria"
— one to three goals per unit over twelve weeks, revised when the situation changes.

This is also the argument for the memory layer next to it: a plan is memory with a destination, and
the difference between a model that shuffles and a model that marches is whether last week's decision
survives the week.

## Repository layout

```
crates/
  engine/    pure deterministic rules (no I/O)
  models/    Agent trait + providers + the shared game-driving loop
  analyzer/  post-game stats + LLM strategy narrative
  bench/     headless round-robin + Elo + event-log persistence
  server/    Axum + WebSocket live stream, replay record, analysis, static UI
web/         React + Vite spectator UI (broadcast: scoreboard, commentary, orders)
docs/adr/    architecture decision records
```
