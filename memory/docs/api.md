# Memory HTTP API

One brain per **player**. A player is a seat in a game, an agent, or a person — the store
lives at `$MEMORY_ROOT/<player>/` (`players/axis-01/`, `players/allied-british/`).

All endpoints are JSON. Base URL in the harness comes from `--memory <url>`
(`MEMORY_PORT` in the repository's `.env`). Times are UTC ISO-8601. Sequence numbers are per session
and monotonic; `(session, seq)` is the identity of an event.

| Method | Path | Purpose |
| --- | --- | --- |
| GET | `/health` | liveness, configured embedder and LLM |
| GET | `/v1/players` | players opened since start |
| POST | `/v1/:player/session` | open a session (a game, a task, a sitting) |
| POST | `/v1/:player/events` | append events to the transcript (L2) |
| POST | `/v1/:player/recall` | what this player knows that bears on a situation |
| POST | `/v1/:player/note` | keep something in the graph (L1) |
| POST | `/v1/:player/reflect` | gated extraction: did anything reusable happen? |
| POST | `/v1/:player/end` | close a session with its outcome |
| POST | `/v1/:player/search` | full-text search over the log only (`{query,limit}` → `{hits,text}`) |
| GET | `/v1/:player/read?session=…&from=…&to=…` | a verbatim window of the log |
| GET | `/v1/:player/sessions` | sessions this player has, newest first |
| GET | `/v1/:player/graph?limit=400` | nodes and edges for the inspector |
| GET | `/v1/:player/node?id=…` | one node plus the verbatim events behind it |
| GET | `/v1/:player/stats` | counts, and LLM usage if configured |

## POST /v1/:player/session

```json
{ "id": "operation-compass-reduced--42", "scenario": "Operation Compass (reduced)", "seed": 42 }
```

`id` is optional; it defaults to `<scenario-slug>--<seed>`. Response `{ "session": "<id>" }`.
Opening an existing id resumes it.

## POST /v1/:player/events

```json
{ "session": "operation-compass-reduced--42",
  "events": [ { "seq": 0, "kind": "refusal", "turn": 3, "side": "Axis",
                "text": "Axis tried to move 5th Light Division C4022→C5031 and the rules refused it: no fuel for the move",
                "ref": "insufficient-fuel" } ] }
```

`seq` is required (the log's identity is `(session, seq)`); a duplicate pair is a no-op, which
makes retries safe. Response `{ "written": <number of newly stored events> }`.

Kinds in use: `turn`, `refusal`, `move`, `attack`, `retreat`, `elimination`, `convoy`,
`supply`, `evaporation`, `airRecon`, `bomb`, `airCombat`, `reinforcement`, `pasta`, `note`,
`victory`, `gameOver`.

## POST /v1/:player/recall

```json
{ "query": "how far can armour run past a depot break", "entities": ["unit/5th-light", "hex/C4022"],
  "session": "operation-compass-reduced--42", "limit": 6, "mode": "both" }
```

`mode` selects the arm the evaluation compares:

- `"transcript"` — FTS5 over the verbatim log only.
- `"graph"` — entities, facts, procedures and doctrine only.
- `"both"` — fused by reciprocal rank (default; what the harness uses).

Response:

```json
{ "block": "…≤1600 chars, ready to paste into a prompt…",
  "pointers": [ { "id": "fact/…", "label": "Procedure", "text": "…",
                  "session": "…", "seq": 812, "score": 0.031, "via": "entity" } ],
  "approxTokens": 391 }
```

`block` is the only thing a consumer has to use. `pointer.citation` is `session#seq` (or a node id
when the pointer is not from the log); `via` is `entity` | `transcript` | `vector`, which is how
the arms differ. Omitting `session` searches across every session this player has played —
cross-game recall is the point of a brain, so a harness should usually omit it.

## POST /v1/:player/note

```json
{ "session": "…", "text": "Fuel evaporates at ~9% a week in the desert; plan a 10% margin.",
  "entities": ["unit/5th-light"], "slot": "fuel-evaporation-rate" }
```

`slot` names the claim. A later note in the same slot closes the earlier one
(`validTo`/`closedAt`, `SUPERSEDES`) instead of overwriting it, so recall only ever returns open
facts and the correction history survives. Response `{ "id", "label", "superseded": ["fact/…"] }`.

## POST /v1/:player/reflect

```json
{ "session": "…", "outcome": "Axis lost on supply", "maxChars": 6000 }
```

Gated, not scheduled: with no LLM configured it writes nothing and says why. With one, it reads
the session window and returns

```json
{ "reusable": true, "why": "…one line on what was learned…",
  "written": { "procedures": 2, "doctrines": 1, "facts": 0 },
  "episode": "…--42/reflect/115" }
```

`reusable: false` plus a `why` is the common case, and the point: most sessions teach nothing
reusable, and a memory that says so stays trustworthy.

## One writer

A Relate store takes an exclusive lock, so exactly one process owns a player's brain. Run
`memory serve` and point everything at it; the MCP server does this automatically when `/health`
answers, and only opens the store itself when no daemon is running. The CLI does the same when
`MEMORY_URL` is set, which is how a shell session can read the brain the harness is writing.

## Errors

`{ "error": "…" }` with 400 for a bad request, 404 for an unknown route or node, 500 for a store
failure. The harness should log and continue: memory is an advantage, never a dependency.

## Provenance model

Every derived node (`Fact`, `Procedure`, `Doctrine`) has exactly one `(:FROM)->(:Episode)` and the
episode carries `(session, seq)`. `/v1/:player/node?id=…` resolves that back to a window of
verbatim events, so any claim in the graph can be audited against what actually happened.
