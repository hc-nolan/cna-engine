# Devpost submission text

Ready to paste, with the numbers to be filled from `eval/summary.md` at the end. Keep the
sections short: judges read the video first and this second.

## Title

**Engram — a second brain for agents, with a wargame as its proving ground**

## Elevator pitch (280 chars)

Engram gives an agent memory that outlives its context window: an immutable transcript log of
everything that happened, and a graph of what it learned — procedures with caveats, beliefs that
close instead of overwriting, every claim traceable to the event behind it. Demoed by LLMs playing
*The Campaign for North Africa*.

## Inspiration

An agent that plays one game and forgets it is not improving, it is sampling. Everything an agent
learns today lives inside a context window that gets truncated, or a chat log that gets summarised
into platitudes. The interesting object was never a summary of what happened — it is the *method*
the agent worked out, with its caveats, so the next session can adapt it instead of rediscovering
it.

Wargames make this measurable. *The Campaign for North Africa* is the canonical case: a game whose
rules reward doctrine ("never let armour outrun a depot by more than a turn of fuel") far more than
a bigger context window.

## What it does

Three hooks, because an agent needs memory at exactly three moments:

- **recall** before planning: entities in play, BM25 over the verbatim log, and local embeddings,
  fused by reciprocal rank into a ≤1600-character briefing with citations.
- **note** when something is worth keeping: writes a fact into a slot; a later claim in the same
  slot *closes* the earlier one (`validTo`/`closedAt`, `SUPERSEDES`) instead of overwriting it, so
  recall only ever serves open beliefs and the correction history stays auditable.
- **reflect** when a session ends: gated extraction. Most sessions teach nothing and it writes
  nothing and says why. When it does fire, it keeps procedures (steps + caveats) and doctrine, not
  measurements.

Plus an inspector: a browser view of a brain where clicking any node shows the verbatim events it
came from.

## How we built it

TypeScript service, two stores with two jobs:

- **L2, the transcript**: SQLite with FTS5, one row per event, `(session, seq)` as identity, an
  append that is a no-op on a duplicate so retries are safe.
- **L1, the graph**: Relate. `Player → Session → Episode → Fact | Procedure | Doctrine`, with
  `MENTIONS`/`ABOUT` edges to `Entity` so recall can start from what is in play rather than from
  word overlap.
- **Bit‑temporal by construction**: `validFrom`/`validTo` (when it was true) beside
  `recordedAt`/`closedAt` (when we knew it), and a vector index built with
  `WHERE f.closedAt IS NULL` so superseded knowledge is excluded inside the index scan instead of
  after it.
- **Provenance**: every derived node has exactly one `(:FROM)->(:Episode)`, and the episode carries
  `(session, seq)`, which resolves to a window of the log.
- **Embeddings offline**: `bge-small-en-v1.5` in-process via ONNX, 384 dimensions, ~6 ms per text on
  CPU, so the store committed to the repo was built with the same weights a judge runs.

The harness is a deterministic Rust engine: `seed + decisions` reproduces a game event for event,
which is what makes an ablation possible instead of an anecdote.

## How we used Relate

- Node/relationship constraints and `MERGE` for identity across restarts.
- Typed edges for traversal (`recall` walks Entity → Fact/Procedure, and Episode for provenance).
- `datetime()` properties for the four temporal fields, with `SUPERSEDES` chains walked by the
  inspector.
- A filtered vector index per label: `SEARCH f IN (VECTOR INDEX fact_embedding FOR $v WHERE
  f.closedAt IS NULL) SCORE AS score`, fused by reciprocal rank with BM25 from the transcript.
- One store per player, so two agents in one game cannot leak knowledge to each other, and a
  player's brain is a directory you can copy.

## Challenges

- **Determinism, twice.** A `HashMap`'s iteration order decided ambiguous map cells, so two
  processes built different terrain and no two records could be compared. Before that was fixed,
  every number here would have been noise.
- **A memory bug that looked like a model bug.** Notes written before any event matched a Session
  that did not exist yet, and every entity link after that `MATCH` was silently dropped. It took an
  MCP round-trip test to see it.
- **Gateways.** A reasoning model spent its whole output budget thinking when we capped tokens, and
  one gateway stalls on `response_format: json_object`. Both are now configurable, with a timeout so
  a hung socket fails a call instead of a run.

## Accomplishments

- A memory service that runs offline, exposes HTTP *and* MCP, and ships an inspectable store.
- An ablation over paired seeds: no memory / log only / graph only / both, with each arm's players
  kept across its own games so later games are played by a brain that remembers the earlier ones.
- An inspectable store built from a real 12-turn game: 438 events, 41 refused actions and, after
  one reflection, a procedure for diagnosing a refusal from its code — the thing the models kept
  getting wrong.
- The ablation harness itself, with a first paired seed reported honestly (it exposes that the
  gateway, not the arm, decided who got to play).

## What's next

Longer campaigns (the full 111-turn game), a scrubbable replay UI, and treating procedures as
first-class objects an agent can *revise* rather than merely find.
