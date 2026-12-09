# Engram — a second brain for agents

**Relate by Neo4j Hackathon 2026 entry.** Engram gives an agent a memory that outlives its
context window: an immutable transcript log of everything that happened, and a graph of what
it *learned* from it — with citations back to the events, and corrections that close old
beliefs instead of overwriting them.

The proving ground is a digital adaptation of SPI's *The Campaign for North Africa* (1978), the
logistics-obsessed monster wargame, in which LLM agents play each other over weekly turns. That
game is the ideal stress test for memory: it rewards doctrine ("never let armour outrun a depot
by more than one turn of fuel") far more than it rewards a large context window.

- **The demo is a real game.** `stores/demo/` is a committed brain built from a recorded match:
  the event log, one episode per game-turn, and the procedures reflection extracted from it. The
  record it was built from sits next to it, so the store can be rebuilt and diffed.
- **It is also a platform.** `engram serve` gives any harness an HTTP API; `src/mcp.ts` gives
  Claude Code, pi, or any MCP client the same brain as five tools.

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

1. **Procedures, not facts.** The valuable object is the *method* by which something was
   measured ("run the armour no further than one turn of fuel past the depot, then pause; fuel
   also evaporates 9% a week, so carry a 10% margin") and its caveats. Engram stores that as a
   `Procedure` with ordered steps, and `recall` renders it as instructions.
2. **Belief revision.** A memory that appends is a memory that contradicts itself. Every derived
   node carries `validFrom`/`validTo` and `recordedAt`/`closedAt` (bitemporal: when it was true
   vs when we knew it). Writing a claim into an occupied `slot` closes the predecessor and links
   `(new)-[:SUPERSEDES]->(old)`. Recall filters on `closedAt IS NULL`, so a correction changes
   what the agent believes without erasing what it used to believe — and the vector index is
   built with the same filter.
3. **Provenance.** Every fact, procedure and doctrine has exactly one `(:FROM)->(:Episode)`, and
   the episode carries `(session, seq)`. Any claim can be resolved back to the verbatim events
   behind it (that is what the inspector's side panel shows). An ungrounded "memory" is a
   hallucination with a timestamp.

Relate is what makes those three cheap: constraints and `MERGE` for identity, typed edges for
traversal, `datetime()` properties for the bitemporal fields, and a filtered vector index
(`SEARCH f IN (VECTOR INDEX fact_embedding FOR $v WHERE f.closedAt IS NULL)`) so superseded
knowledge is excluded *inside the index scan* rather than after it.

The log half is deliberately dumb: SQLite with FTS5. BM25 over a verbatim log beats a summary
of it, it costs nothing, and it cannot lie. Two stores, two jobs — the fusion happens in
`recall`, by reciprocal rank.

## Quickstart (offline, no key, no network)

```bash
cd memory
node src/cli.ts import-record axis-01 ../stores/records/compass-3.json   # a real match into L2 + L1
node src/cli.ts search axis-01 'convoy tons'                            # BM25 with citations
node src/cli.ts recall axis-01 'we ran out of fuel for the convoy to benghazi'
ENGRAM_EMBED=local node src/cli.ts serve                                 # http://127.0.0.1:4319
```

Open `http://127.0.0.1:4319/` for the inspector: nodes coloured by label, drag to move, scroll to
zoom, click any node to read the events it came from. A superseded belief is drawn struck through,
with the `SUPERSEDES` edge that closed it:

![the inspector, with a superseded belief](docs/img/inspector-supersession.png)

The committed records under `stores/records/` are the games `stores/demo/` was built from, so the
whole demo regenerates offline:

```bash
ENGRAM_EMBED=local scripts/build-demo-store.sh stores/records axis-01
```

Requires Node 24 (it runs TypeScript directly) and `npm install`. The `relate` binary comes from
the `@relate/relate` package; no server, no Docker.

## The three hooks

An agent needs memory at exactly three moments. Engram exposes nothing else.

| Hook | When | What it does | Cost |
| --- | --- | --- | --- |
| `recall(query, entities, session)` | before planning | entity traversal + BM25 + vector, fused by reciprocal rank, rendered as a ≤1600-char block with citations | milliseconds, no model |
| `note(text, entities, slot?)` | when something is worth keeping | episode + fact; fills a slot, closing its predecessor | milliseconds |
| `reflect(session, outcome)` | when a session ends | gated extraction: writes procedures/doctrines/facts, or nothing and a reason | one model call |

`reflect` is **gated, not scheduled**. It is not a nightly job that summarises everything; it is
asked "did anything reusable happen?", and most of the time the honest answer is no — which is
the answer that keeps a memory useful.

Extraction prefers the *method*: the digest it reads leads with the shape of the session (convoys
and tonnage, evaporation losses, refusals and their reasons) before individual moments, because
"what happened" is arithmetic and "what to do differently" is memory.

## The CNA harness

`crates/` is a deterministic, pure rules engine for the campaign (weekly turns, three
operations stages, fuel/ammo/stores/water, evaporation, the pasta-water rule, fog of war, a
differential CRT, strategic air, convoy supply) plus a benchmark runner that plays models against
each other and an Elo table over seeds.

Memory plugs into the harness at the seam that matters: `Agent::act_with_context`. A
`MemoryAgent` wraps any agent, recalls once per turn plan, and hands the block to the model as
"What you remember from your own past games". With `--memory-arm transcript|graph|both` the same
game can be played with the log only, the graph only, or both, which is what makes an ablation
possible rather than an anecdote.

`crates/models` also records every decision, including refused actions (`record.rs`), and
`replay.rs` re-simulates a record from `seed + decisions` and compares the event log
element-for-element. A benchmark whose games cannot be replayed is a story, not a measurement.

## API and MCP

HTTP, JSON, one brain per player: `docs/api.md`. The MCP server wraps the same four calls:

```json
{ "mcpServers": { "engram": { "command": "node",
    "args": ["/abs/path/memory/src/mcp.ts"],
    "env": { "ENGRAM_PLAYER": "hayden" } } } }
```

Tools: `engram_recall`, `engram_note`, `engram_reflect`, `engram_search`, `engram_stats`. If
`engram serve` is running the MCP server talks to it; a Relate store takes one writer, so it opens
the store itself only when no daemon is up.

## Configuration

| Variable | Meaning |
| --- | --- |
| `ENGRAM_ROOT` | where player brains live (`players/`, each a directory per player) |
| `ENGRAM_EMBED` | `none` \| `hash` \| `local` \| `openai` — `local` is bge-small-en-v1.5 in-process, 384d, ~6 ms per text |
| `ENGRAM_LLM_URL` / `_MODEL` / `_KEY` | any OpenAI-compatible endpoint for `reflect` |
| `ENGRAM_LLM_KEY_FILE` | path to a file holding the key (nothing on a command line) |

`reflect` with no model configured writes nothing and says so; nothing else needs a model.

## Layout

```
memory/            Engram: transcripts.ts, store.ts, brain.ts, embed.ts, llm.ts, server.ts, mcp.ts, cli.ts
memory/test/       11 tests: FTS citations, supersession, gated reflect, round-trip persistence
docs/api.md        the HTTP contract the harness codes against
docs/design.md     the longer argument: L0/L1/L2, procedures over facts, the ablation
docs/spikes/       what Relate actually does, from two working spikes (Rust and JS)
docs/overnight.md  a session log: what broke, in the order it broke
crates/            the CNA engine, models, benchmark, server, replay
stores/demo/       a committed brain: a real 12-turn game, inspectable and reproducible
```

## Results

`scripts/eval-arms.sh` plays every arm over the same seeds, keeping each arm's players alive across
its own games, so game 2 is played by a brain that remembers game 1. Numbers land in
`eval/summary.md`; the protocol and what would falsify it are in
[`docs/design.md`](docs/design.md#how-the-run-is-actually-set-up).

### What one real game produced

The committed store is one 12-turn game played by `deepseek-v4.1-flash` in both seats, with memory
on: **438 events, 12 turn episodes, 77 entities and 4 derived nodes** — 95 nodes and 175 edges after
a single reflection. The units and hexes a turn was about are nodes too (`unit/20`,
`hex/28,140`), which is what lets recall start from what is in play instead of from word overlap.
The models spent 100 plans and had **41 actions refused** — 14 `ImpassableHex`, 10
`NotEnoughMovement`, 9 `OutOfFuel`, 6 `PathDiscontinuous`, 2 `OutOfWater`. The log of that game is
noise with a lesson buried in it; the graph is the lesson:

> **Procedure — Diagnose a refused move from its refusal code before re-plotting**
> Read the refusal reason rather than retrying the same path. `ImpassableHex` → re-route, do not
> resend (the same coordinates are refused forever). `OutOfFuel`/`OutOfWater` → the stock is below
> the path cost; shorten the path or wait for resupply. `NotEnoughMovement` → the path exceeds the
> turn's CP budget; split it across turns.

> **Doctrine** — The rules engine is deterministic: a move refused for terrain, fuel, movement
> points or path discontinuity is refused identically forever, so treat every refusal as a signal
> to change the plan, never to resend the same order.

![the inspector showing a procedure and the refusals it came from](docs/img/inspector-demo.png)

That is the whole thesis of the project in one screenshot: the procedure was not in the prompt, it
was not in the context window, and it is not a summary of the game — it is what the agent worked
out, kept, and can now act on. `recall('my move was refused, what should I check')` returns it as
instructions, 227 tokens, with a citation to the events it came from.

### The ablation, first pair (not a result yet)

`scripts/eval-arms.sh` (protocol in `docs/design.md#how-the-run-is-actually-set-up`) is the
measurement: paired seeds, four arms, each arm's players kept across its own games. One game of
this length costs ~2–2.5 hours of model time, so this is one paired seed, and it is reported with
its confound rather than without it:

| arm | seed | turns | winner | real plans | actions proposed | refusals | refusals/plan | decisions lost to transport errors |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| both | 3 | 12 | Axis | 72 | 150 | 41 | 0.57 | 28 |
| none | 3 | 12 | draw | 72 | 106 | 9 | 0.12 | 53 |

Read it as a smoke pair, not as evidence: the arms differ by a factor of two in how many turns the
gateway dropped (28 vs 53 lost decisions), the memory arm therefore took ~40% more actions, and
no procedure existed *during* play — this project's memory only pays off across games, when a
reflection from game 1 is available in game 2. A single game per arm cannot show that. The
measured lesson is about the harness: a benchmark that cannot count its own lost turns will
attribute them to the arm that lost fewer.

What the pair does show is that the plumbing is real end to end: both arms played the same seed,
both recorded 72 plans, and the record's `model_error`/`rejected` fields make the difference
visible at all.

## Tests

```bash
cd memory && node --test            # 11 tests, no network
cargo test --workspace              # engine determinism, record round-trip, replay
```

## Attribution

The wargame harness is forked from [JacksonAHannan/cna-ai-benchmark](https://github.com/JacksonAHannan/cna-ai-benchmark)
(MIT) and keeps its licence and history. *The Campaign for North Africa* is © Decision Games;
this project implements the mechanics only, in original code, with no copied rulebook text,
counters or map art. Engram itself is new work for the Relate by Neo4j Hackathon.
