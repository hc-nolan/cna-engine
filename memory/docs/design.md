# Second brain: memory for agents that have to get better

A standalone memory service for LLM agents, with *The Campaign for North Africa*
as the proving ground. It combines the two things that currently beat everything
else in public benchmarks: **lossless transcript search** over an immutable event
log, and a **graph of derived knowledge** that acts as an index over that log.

The design follows the hierarchy proposed in ["The bitter lesson for agent
memory"](https://hatchery.build/blog/the-bitter-lesson-for-agent-memory), which
showed that plain SQL/FTS5 retrieval over raw logs beats specialised memory
systems on the accuracy/cost frontier and that "dreaming" (wiki consolidation)
adds nothing for strong models. The post proposes L0/L1/L2 and does not build
L1. That is the gap this project fills.

## Why memory at all

Agents have anterograde amnesia: an agent that worked out how to measure
something on Monday has forgotten the method by Friday, and pays to derive it
again. Told to keep notes in `AGENTS.md` or `LEARNINGS.md`, it maintains
documents that (a) are manual overhead, (b) record only the *kinds* of thing it
was told to record, and (c) lose everything that lives in the transcript and
nowhere else. So sessions get longer and more expensive to keep context alive.

## The three tiers

| Tier | What it holds | Cost to reach | Store |
|---|---|---|---|
| **L0 — hot cache** | Materialised answers: procedures, doctrines, facts with provenance | zero hops | Relate, one `.rl` file per player |
| **L1 — index** | The graph: entities, sessions, episodes, typed edges — each a *high-scent pointer* into the log | one hop | the same Relate file |
| **L2 — event log** | Verbatim turns, decisions, refusals, observations, outcomes | search | SQLite + FTS5, append-only |

L2 is never rewritten. L1 can always be rebuilt from it. L0 is L1 queried with a
narrow, cached intention. Nothing is ever deleted: a corrected fact closes its
predecessor (`validTo`, `closedAt`) and links `(:Fact)-[:SUPERSEDES]->(:Fact)`,
which is already how Relate's agent-memory model behaves.

## Procedures over facts

The rule that shapes the schema: **do not store a measurement, store how it was
derived.**

A fact like "7th Armoured's supply range is 3 hexes" is worthless next game and
wrong next terrain. The durable knowledge is the *method*: which tool to run,
which columns to read, which caveats apply. So `(:Procedure)` outranks
`(:Fact)`:

```
(:Procedure {id, title, steps: [...], caveats: [...], evidence: [...], embedding})
(:Procedure)-[:DERIVED_IN]->(:Episode)
(:Procedure)-[:ABOUT]->(:Entity)
```

A later session that needs "how do I measure X" recalls the procedure, adapts
its inputs, and cites where it came from. Facts stay, but they are the cheap
tier and are expected to be superseded; procedures are the asset.

## The graph (one schema, documented extension points)

```
(:Player {id, name, config})
(:Session {id, scenario, seed, startedAt, turns, outcome})
(:Episode {id, session, kind, at, text})            // L2 pointer: a transcript slice
(:Entity {key, name, kind})                          // unit / hex / formation / concept
(:Fact {id, text, slot, validFrom, validTo, recordedAt, closedAt, embedding})
(:Procedure {id, title, steps, caveats, embedding})
(:Doctrine {id, text, embedding})                    // heuristics: "hold armour near depots"

(:Player)-[:PLAYED]->(:Session)
(:Session)-[:HAS_EPISODE]->(:Episode)
(:Episode)-[:MENTIONS]->(:Entity)
(:Fact|:Procedure|:Doctrine)-[:FROM]->(:Episode)      // provenance: every node traces to a session
(:Fact)-[:ABOUT]->(:Entity)
(:Procedure)-[:ABOUT]->(:Entity)
(:Fact)-[:SUPERSEDES]->(:Fact)
(:Doctrine)-[:SUPPORTED_BY]->(:Fact|:Procedure)
```

`validFrom/validTo` is when the thing was true; `recordedAt/closedAt` is when
the agent believed it. For a wargame that distinction is the whole point: "true
on Game-Turn 5" vs "believed at Game-Turn 5".

Extension points (for other domains) are documented, not configurable in v1: a
new domain adds entity `kind`s and `Procedure` titles, and reuses the same five
edge types.

## Hooks

The service is not a library the agent must be written against. It is three
calls any harness can make:

1. **`recall(query | entities)` — before the prompt.**
   Entity-anchored traversal (unit/hex/concept → open facts, procedures,
   doctrines) fused with FTS5 over the same text, plus optional vector search on
   the embedding. Returns a compact block of pointers with citations, not a wall
   of prose. The *agent* decides whether a lookup is worth making; the harness
   may also auto-inject a one-line summary of what it already knows.
2. **`note(text, entities)` — during the session.**
   A cheap write for "this is worth keeping": an observation, a refused action's
   cause, a number the agent had to pay to derive.
3. **`reflect(session record)` — at the end.**
   Extraction is *gated*, not scheduled: a cheap model is asked whether anything
   reusable happened, and only then does it propose procedures/doctrines/facts
   with citations. The post's own data says unconditional consolidation buys
   nothing on strong models, so the gate has to be able to say no.

Everything above is exposed twice: an **MCP server** (so any agent can use it as
tools) and an **HTTP API** (so a harness in another language can call it — which
is how the Rust CNA harness uses it).

## Isolation and storage

One Relate store (`.rl` file) and one SQLite file per player, under
`players/<player-id>/`. Two agents in the same game have separate brains: they
can be compared, and one cannot leak knowledge to the other. A store is portable
— copy the directory and the player keeps its memory.

## Proving it helps

Three arms, same scenarios, same seeds, paired:

| Arm | Sees | Purpose |
|---|---|---|
| A | observation only | baseline |
| B | + SQLite FTS5 over its own past transcripts | the bitter-lesson result, reproduced locally |
| C | + graph recall over transcripts **and** derived knowledge | this project's claim |

Metrics: objective margin (VP/score), legality rate (rejected actions per 100),
tokens and wall-clock per decision (cost overhead), and **procedural transfer** —
does a session-2 agent recall and adapt a procedure it learned in session 1 —
graded by a cheap judge model ad hoc.

The honest expectation, stated up front in the submission: on a small sample
arm C may not beat arm B on objective margin. Procedural transfer and cost per
session are where the design should show a difference, and a null result on
margin is a result — it is the post's own conclusion, measured in a new domain.

### How the run is actually set up

`scripts/eval-arms.sh` plays every arm over the *same seeds*, and keeps each
arm's players alive across its own games (`ep-<arm>-<seat>`). That second choice
is the experiment: game 1 is played by a blank brain, game 2 by a brain that
remembers game 1, game 3 by one that remembers both. A fresh brain per game
would measure nothing but the dice.

The arms differ only in `recall.mode`, so a difference cannot come from the
engine, the prompts, the seeds or the model. `--memory-arm off` is verified to
make zero HTTP calls, which is what makes arm A a clean baseline rather than a
disabled-memory-shaped arm.

Metrics come from the records, not from the harness's opinion of itself: winner,
refusals (`decisions[].rejected`), and — the one that matters most for a wargame
— **illegal actions per game**, because a model that remembers the rules and the
map spends its turns playing instead of being corrected.

### Determinism was a prerequisite, not a detail

The first cross-process comparison failed: two runs of the same seed produced
different terrain. Ambiguous map cells were resolved by the iteration order of a
`HashMap`, which Rust randomises per process. Until that was fixed, no two
records could be compared and no ablation could be believed — a benchmark whose
games are not the same game four times over is an anecdote with a table. Fixed
in `scenario.rs` (ties break on count, then on a stable name), and two runs are
now byte-identical.

## What CNA gives us that a chat log does not

A deterministic engine (`seed + decisions` reproduces a game byte for byte), a
record of every plan, refusal and observation hash, and a hard, adversarial
metric that no judge model can flatter. If memory helps an agent here, it is not
because the evaluation was generous.
