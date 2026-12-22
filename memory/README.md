# Memory — a second brain for agents

The memory service of the CNA benchmark (`../`). It gives an agent a memory that outlives its
context window: an immutable transcript log of everything that happened, and a graph of what it
*learned* from it — with citations back to the events, and corrections that close old beliefs
instead of overwriting them.

It is a TypeScript service: one HTTP API, one MCP server, one CLI, one inspector, and a store you
can copy. The demo that proves it out is a digital adaptation of SPI's *The Campaign for North
Africa* (1978), the logistics-obsessed monster wargame, in which LLM agents play each other over
weekly turns. That game rewards doctrine — "never let armour outrun a depot by more than one turn
of fuel" — far more than it rewards a larger context window.

- **The demo is a real game.** `stores/demo/` is a committed brain built from a 12-turn match
  between two `deepseek-v4.1-flash` seats: **438 events, 97 nodes, 176 edges**, and the procedure
  reflection extracted from the refusals that game produced.
- **It is also a platform.** `memory serve` gives any harness an HTTP API; `src/mcp.ts` gives Claude
  Code, pi, or any MCP client the same brain as five tools.
- **The wargame harness lives in the parent repository** (`../`) — this directory is only the
  memory.

```
                                     ┌────────────────────────────┐
  events ──append──▶  L2 transcript  │  SQLite FTS5, one row per  │──read──▶ verbatim window
                      (immutable)    │  event, (session,seq) = id │          (a citation resolves)
                                     └─────────────┬──────────────┘
                                                   │  gated reflect (a model, once per session)
                                                   ▼
                                     ┌────────────────────────────┐
  recall ◀──entity ────▶  L1 graph  │  Relate: Player · Session  │──▶ Fact / Procedure / Doctrine
            BM25 · vector            │  Episode · Entity · Meta   │      each (:FROM)-▶ Episode
                                     └────────────────────────────┘
```

## Why a graph, and why Relate

A vector store answers "what text is near this text". An agent at a wargame table needs three
things that are not text similarity:

1. **Procedures, not facts.** The valuable object is the *method* by which something was measured
   ("run the armour no further than one turn of fuel past the depot, then pause; fuel also
   evaporates 9% a week, so carry a 10% margin") and its caveats. Memory stores that as a
   `Procedure` with ordered steps, and `recall` renders it as instructions.
2. **Belief revision.** A memory that appends is a memory that contradicts itself. Every derived
   node carries `validFrom`/`validTo` and `recordedAt`/`closedAt` (bitemporal: when it was true vs
   when we knew it). Writing a claim into an occupied `slot` closes the predecessor and links
   `(new)-[:SUPERSEDES]->(old)`. Recall filters on `closedAt IS NULL`, so a correction changes what
   the agent believes without erasing what it used to believe — and the vector index is built with
   the same filter.
3. **Provenance.** Every fact, procedure and doctrine has exactly one `(:FROM)->(:Episode)`, and the
   episode carries `(session, seq)`. Any claim can be resolved back to the verbatim events behind
   it — what the inspector's side panel shows. An ungrounded "memory" is a hallucination with a
   timestamp.

Relate is what makes those three cheap: constraints and `MERGE` for identity, typed edges for
traversal, `datetime()` properties for the bitemporal fields, and a filtered vector index
(`SEARCH f IN (VECTOR INDEX fact_embedding FOR $v WHERE f.closedAt IS NULL)`) so superseded
knowledge is excluded *inside the index scan* rather than after it.

The log half is deliberately dumb: SQLite with FTS5. BM25 over a verbatim log beats a summary of
it, it costs nothing, and it cannot lie. Two stores, two jobs — the fusion happens in `recall`, by
reciprocal rank.

## Quickstart (offline, no key, no network)

```bash
pnpm install
node src/cli.ts import-record axis-01 stores/records/compass-3.json   # a real match into L2 + L1
node src/cli.ts search axis-01 'convoy tons'                          # BM25 with citations
node src/cli.ts recall axis-01 'my move was refused, what should I check'
cp ../.env.example ../.env                                            # sets MEMORY_PORT and MEMORY_EMBED
node src/cli.ts serve                                                 # http://127.0.0.1:$MEMORY_PORT
```

Requires Node 24, which runs TypeScript directly. The `relate` binary arrives with `@relate/relate`
— no server, no Docker.

Open `http://127.0.0.1:$MEMORY_PORT/` for the inspector: drag to arrange, scroll to zoom, click any node to
read the events it came from. A superseded belief is drawn struck through, with the `SUPERSEDES`
edge that closed it:

![the inspector, with a superseded belief](docs/img/inspector-supersession.png)

The committed store is rebuilt offline from the records beside it:

```bash
MEMORY_EMBED=local scripts/build-demo-store.sh stores/records axis-01
```

(The committed store is served read-only by the inspector; `serve` takes the write lock, so run the
build script against a copy — `scripts/video-setup.sh` does exactly that.)

## Watch a game from memory

`memory serve` also serves the demo at **`/demo`**: one real 12-turn match replayed at 1×–16×, with
the brain's recall for the current week beside it. The camera holds a readable hex size and follows
the front (the full map is 20,406 hexes — fit-the-theatre makes every counter a pixel), counters
tween between hexes so a replay reads as movement, and refusals flash where they happened.

![the demo: week 3 of the compass game, with the procedure recall for that week](docs/img/demo.png)

Under the map, four charts over the same weeks, built from the log's own events — fuel burned,
Axis convoys delivered, units lost, orders refused — with the playhead's week at full strength and
the rest dimmed. They answer the questions the board raises but cannot: who is running out of fuel,
whose supply line is working, whether the refusals are falling off as the brain learns.

Click a citation in the memory panel and the replay seeks to the event that taught it. The recall
printed there is the same block the harness injects into the agent's prompt — the demo is not a
mock-up of the memory, it *is* the memory, asked the same way the agent asks.

The map, roster and sites come from `demo/data/scene.json`, regenerated from the engine with
`scripts/export-scene.sh`; the game comes from `stores/records/`. Neither the demo nor the
inspector needs the harness to run.

## The three hooks

An agent needs memory at exactly three moments. Memory exposes nothing else.

| Hook | When | What it does | Cost |
| --- | --- | --- | --- |
| `recall(query, entities, session)` | before planning | entity traversal + BM25 + vector, fused by reciprocal rank, rendered as a ≤1600-char block with citations | milliseconds, no model |
| `note(text, entities, slot?)` | when something is worth keeping | episode + fact; fills a slot, closing its predecessor | milliseconds |
| `reflect(session, outcome)` | when a session ends | gated extraction: writes procedures/doctrines/facts, or nothing and a reason | one model call |

`reflect` is **gated, not scheduled**. It is not a nightly job that summarises everything; it is
asked "did anything reusable happen?", and most of the time the honest answer is no — which is the
answer that keeps a memory useful.

Episodes are the layer that makes the graph worth having: a turn episode mentions the units and
hexes it involved (`unit/20`, `hex/28,140`), so recall can start from what is in play instead of
from word overlap, and the inspector shows the board inside the memory.

## API and MCP

HTTP, JSON, one brain per player: [`docs/api.md`](docs/api.md). The MCP server wraps the same calls:

```json
{ "mcpServers": { "memory": { "command": "node",
    "args": ["/abs/path/memory/src/mcp.ts"],
    "env": { "MEMORY_PLAYER": "hayden" } } } }
```

Tools: `memory_recall`, `memory_note`, `memory_reflect`, `memory_search`, `memory_stats`. If
`memory serve` is running the MCP server talks to it; a Relate store takes one writer, so it opens
the store itself only when no daemon is up. The CLI does the same when `MEMORY_URL` is set in the shell; it ignores the one in `.env`.

**A brain is per player, and it is the player's.** `players/<player>/` holds one graph and one
transcript log; naming a different player opens a different brain, with no path between them. The
harness relies on this: each seat gets `--player-prefix <run>-` plus its own name, so a model
remembers its own past games across matches and never sees the opponent's. `test/brain.test.ts`
asserts both halves of that claim.

## Configuration

| Variable | Meaning |
| --- | --- |
| `MEMORY_ROOT` | where player brains live (`players/`, a directory per player) |
| `MEMORY_EMBED` | `none` \| `hash` \| `local` \| `openai` — `local` is bge-small-en-v1.5 in-process, 384d, ~6 ms per text |
| `MEMORY_EMBED_URL` / `_MODEL` / `_DIM` / `_KEY` | `openai` only: any OpenAI-compatible embeddings endpoint, Ollama included |
| `MEMORY_EMBED_FLOOR` | `openai` only: minimum score (0–1, unrelated text is at least ~0.5) for a fact or procedure to be recalled; default `0.65`, `0.72` suits `bge-m3` |
| `MEMORY_EMBED_QUERY_PREFIX` | `openai` only: text put before a search query but not before stored text, for models trained that way, such as `qwen3-embedding`; `\n` means a newline |
| `MEMORY_LLM_URL` / `_MODEL` / `_KEY` | any OpenAI-compatible endpoint for `reflect` |
| `MEMORY_LLM_KEY_FILE` | path to a file holding the key (nothing on a command line) |
| `MEMORY_URL` | when set, the CLI and MCP server act as clients of a running daemon |

`reflect` with no model configured writes nothing and says so; nothing else needs a model.

## What one real game produced

The committed store is one 12-turn game played with memory on: 438 events, 12 turn episodes, 77
entities and 4 derived nodes — 95 nodes and 175 edges after a single reflection. The models spent
100 plans and had **41 actions refused**: 14 `ImpassableHex`, 10 `NotEnoughMovement`, 9 `OutOfFuel`,
6 `PathDiscontinuous`, 2 `OutOfWater`. The log of that game is noise with a lesson buried in it;
the graph is the lesson:

> **Procedure — Diagnose a refused move from its refusal code before re-plotting**
> Read the refusal reason rather than retrying the same path. `ImpassableHex` → re-route, do not
> resend (the same coordinates are refused forever). `OutOfFuel`/`OutOfWater` → the stock is below
> the path cost; shorten the path or wait for resupply. `NotEnoughMovement` → the path exceeds the
> turn's CP budget; split it across turns.

> **Doctrine** — The rules engine is deterministic: a move refused for terrain, fuel, movement
> points or path discontinuity is refused identically forever, so treat every refusal as a signal
> to change the plan, never to resend the same order.

![the inspector showing a procedure and the refusals it came from](docs/img/inspector-demo.png)

That is the thesis in one screenshot: the procedure was not in the prompt, it was not in the context
window, and it is not a summary of the game — it is what the agent worked out, kept, and can now
act on. `recall('my move was refused, what should I check')` returns it as instructions, 227 tokens,
cited to the events it came from — with one example refusal beside it and nothing else, because a
memory that answers everything answers nothing. Ask it something it has no business knowing
(`'does heat quietly shrink my stockpile of petrol'` against this store) and it says *nothing
recalled* rather than returning the nearest four facts; the embedding floor is what makes "nearest"
mean "related".

## What the evaluation measured

Wins are the wrong metric: the scenario is unbalanced, and a model that plays badly can still win a
12-turn game by accident. What memory can be scored on is **continuity** — questions about a game
that is already over, whose answers are in the record and nowhere else.

`scripts/continuity-probe.ts` generates those questions from a finished record (what the convoy
landed in a given week, which unit was lost, how many orders were refused and why, where a unit
stood), shuffles them deterministically, and asks each arm for an answer. Score is correct answers
against the record:

| arm | correct of 16 |
| --- | --- |
| no memory | 6 |
| transcripts (raw log, searched) | 12 |
| graph (entities, facts, procedures, episodes) | **15** |
| both | 15 |

(Measured on the committed 111-turn campaign, seed 7, after the fourth fix below. The probe skips
the one question it generates that the record cannot answer, which is why it is 16 items.)

The raw log is better than nothing and worse than a graph, which is the expected shape: a search
over 5,000 events finds the line but not the answer. Four things had to be fixed before the graph
arm got there, and each one is a general lesson rather than a CNA quirk:

1. **A summary that drops the numbers cannot answer questions about the numbers.** The first
   episode per turn was prose — "the Axis advanced toward Sollum" — and the probe asked how many tons
   landed in week 19. Episodes now carry a `TurnDigest`: tonnage, evaporation, supply state,
   refusals by code, losses, moves per side, rendered as a table ahead of the narrative.
2. **A node type without a vector index is invisible.** Episodes were written and never indexed, so
   recall could return facts and procedures but never a week. `episode_embedding` is now a vector
   index like any other.
3. **A relevance floor tuned for facts kills episodes.** Long, numeric text pools near the middle of
   similarity space: the right week scored 0.62–0.70 against its own query, under the 0.76 floor that
   suits short factual statements. Episodes get their own floor (0.60) and margin (0.05).
4. **An identifier is not a meaning.** Cosine similarity put week 17 above week 19 for the query
   "week 19" (0.700 vs 0.639) — a week number is an identifier, and asking an embedding to rediscover
   a number is a category error. Episodes store their turn, and recall matches
   `(?:week|turn)\s*(\d+)` directly, falling back to similarity for everything else.
5. **A field the transport drops is a field that does not exist.** Identifier recall was written,
   tested through the importer, and dead in every live game: the daemon's `/episode` route never read
   `turn` off the request, so all 939 episodes of a finished campaign had `turn: null`. The importer
   passes the field itself, which is why the probe looked healthy and the games did not — a reminder
   that a path exercised only by the test fixture proves nothing about the path in production. Two
   tests now cover the route, not the importer.

Two negative results are worth as much as the positive one.

**Twelve-turn games teach nothing, and the memory says so.** Five games in a row for one persistent
player, each ending in a reflection: ten reflections across both sides, every one of them concluding
"routine supply and refusals, nothing transferable", zero procedures, doctrines or facts written.
That is the extractor doing its job — those games had no refusal the player adapted to. The loop
closed earlier (and in the 111-turn campaign) precisely where play contained a lesson. Memory
compounds from episodes with consequences, not from turns.

**A model plays this game as a logistics exercise.** The committed 111-turn campaign
(`stores/records/campaign-111.json`, seed 7) is 809 decisions and 1,660 orders: 671 moves, 666
end-turns, 9 attacks, 5 recon flights. Three attacks in the whole war, all in week 1; 52 refusals
(3%). The Axis won because the scenario starts won. `docs/chronicle-111.md` is that game written up
from the record — phase by phase, with the numbers the prose is answerable to — and it reads as what
it was: a hundred weeks of careful shipping.

**The reflector was being asked about one mistake, eighty times.** `reflect` is shown a digest of
the session: a header of counts, then "moments". Moments were "rows worth reading first, then the
rest, until 8,000 characters run out", and a long game produces hundreds of refusals whose
explanations are long. Run against a 111-week record the digest spent its entire budget on 30-80
copies of the same `Blocked: unit has no legal move this week`, and stopped before the attacks, the
plans or the outcome — so "routine full-session event log, nothing beyond standard game mechanics"
was a fair answer to the question it was actually given. A moment is now emitted once per gist (kind
plus its words with the numbers taken out) and says how often it recurred, and the budget is spread
across the session rather than spent on its first minutes. On a transcript shaped like the 111-turn
plan run, the digest went from 149 lines with 30 refusal copies and no attacks to 11 moments with one
refusal marked `×30` and the attacks and the result visible.

**Reasoning effort is a cost knob, not a quality knob, but it is not free either.** On glm-5.3-flash
a trivial JSON request spends ~500 reasoning tokens by default and 6 at `reasoning_effort: minimal`;
the harness now defaults to `minimal` for play agents (`CNA_REASONING_EFFORT`) and leaves the
gateway default for reflection, because "is anything here reusable" is a judgement. Measured: the
same session judged "nothing reusable" at both settings, so effort was not what made reflection
quiet — but starving a judgement of thinking tokens is the wrong default to bake in.

## The wargame harness

The wargame harness is the parent repository (`../`, `cna-engine`): a deterministic Rust engine
where `seed + decisions` reproduces a game event for event, a benchmark runner, and a spectator
UI. Its `MemoryAgent` wraps any agent, recalls once per turn plan, and hands the block to the model
as "What you remember from your own past games"; `--memory-arm transcript|graph|both` is what
makes an ablation possible rather than an anecdote.

The ablation script lives there (`../scripts/eval-arms.sh`): paired seeds, four arms, each arm's
players kept across its own games so game 2 is played by a brain that remembers game 1. A first
paired seed is reported with its confound in `docs/design.md`; the honest finding was that the
gateway, not the arm, decided who got to play, which is why the matrix is run deliberately rather
than quoted.

The demo (`/demo` on the service, or `pnpm demo`) plays any record in `MEMORY_DEMO_RECORDS` back —
map, per-side resources, the memory panel that shows what the player recalled that week — with a
game picker, a memory picker for the player behind each side, and the league table from `/v1/league`.
It opens paused on week 1 on purpose: a replay that starts playing itself is a video, and the point
is that you can stop it and ask what the player knew.

A finished game names its own memory session (`session` in the record, `<scenario>--<seed>-<start>`),
so two runs of the same seed cannot be paired with each other's memories. `GET /v1/find?session=…`
answers which player holds a session, which is how the demo knows whose recall to replay.

## Layout

```
src/               brain.ts (recall/note/reflect), transcripts.ts (FTS5 log), store.ts (Relate),
                   schema.ts, embed.ts, llm.ts, client.ts, server.ts, mcp.ts, cli.ts, inspector.ts
test/              16 tests: citations, supersession, gated reflect, MCP round trip, client/server
docs/api.md        the HTTP contract
docs/design.md     the longer argument: L0/L1/L2, procedures over facts, the ablation
docs/overnight.md  a session log: what broke, in the order it broke
stores/demo/       a committed brain (Relate store + transcript log), inspectable and reproducible
stores/records/    the game records it was built from
scripts/           build-demo-store.sh, video-setup.sh, export-scene.sh, demo-script.md
demo/              the demo app: replay + memory, served at /demo (no build step)
```

(One level up is the wargame harness that uses this service.)

## Tests

```bash
node --test            # 16 tests, no network
npx tsc --noEmit       # clean
```

## Attribution

The wargame harness in the parent repository is forked from
[JacksonAHannan/cna-ai-benchmark](https://github.com/JacksonAHannan/cna-ai-benchmark) (MIT) and
keeps its licence and history. *The Campaign for North Africa* is © Decision Games; that project
implements the mechanics only, in original code, with no copied rulebook text, counters or map art.
The memory service began as the Relate by Neo4j Hackathon 2026 entry and is MIT licensed.
