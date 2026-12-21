# Night shift, 2026-12-08 → 09

A log of one long unattended session, kept because the interesting part of a project like this is
usually the part that went wrong. Times are local-ish and approximate; the commits are the record.

## What existed when the shift started

The Rust harness forked from `cna-ai-benchmark` (deterministic engine, records, replay, bench,
spectator UI), the Relate spikes, and a memory service with `schema.ts`, `store.ts`,
`transcripts.ts` written but nothing running.

## What exists now

- **Engram** (`memory/`): transcript log over SQLite FTS5, graph over Relate, three hooks
  (`recall`/`note`/`reflect`), HTTP API, MCP server, CLI, inspector, local ONNX embeddings.
- **Harness wiring** (`crates/models/src/memory.rs`): a client, a per-player recorder and a
  `MemoryAgent` wrapper, driven by `--memory`, `--memory-arm`, `--player-prefix`.
- **A committed brain** (`stores/demo/`) built from a real 12-turn game, with the record beside it.
- **An ablation runner** (`scripts/eval-arms.sh`) and a table summariser.
- 16 TypeScript tests, 34 Rust tests, everything green.

## Timeline of the parts that mattered

**~00:30 — the tests that found the first two bugs.** The memory service passed 8 of 11 tests on
the first run. The three failures were real: (1) a fact's id was derived from its slot, so a
correction wrote over its own predecessor instead of closing it; (2) `close()` threw on a second
call, which made every cleanup path fragile. Fixing ids per write and making close idempotent took
the suite to 11/11.

**~01:00 — importing a real game.** `import-record` turned a v2 record into 1,151 events plus one
episode per game-turn, which is what made the inspector worth looking at: a session in the middle,
twelve turns radiating out, and a click that resolves any node back to the verbatim window.

**~01:20 — recall that failed on a sentence.** `recall('we ran out of fuel for the convoy to
benghazi')` returned nothing, because every term was ANDed and "benghazi" never appears in a
convoy event. Recall now matches on any term and lets BM25 rank; a person searching still gets
AND. Deduping by *shape* (digits stripped, highlight brackets removed) collapsed five near-identical
convoy lines into one.

**~01:40 — the subagent.** One `worker` child wired the Rust side against a frozen `docs/api.md`
while I kept the TypeScript. It came back with 10 offline tests, a live smoke run, and a finding
worth keeping: two runs of the same seed did not produce the same record.

**~02:00 — determinism, the second time.** Ambiguous map cells were resolved by
`HashMap::into_iter().max_by_key`, i.e. by an iteration order Rust randomises per process. Two
processes therefore built different terrain, and no two records could be compared. Ties now break
on count, then on a stable name. Two runs are byte-identical, and a benchmark that is not the same
game four times over is not a benchmark.

**~02:10 — the model.** The first real game hung. It took an hour to learn three things: the
gateway needs `x-opencode-session`; it stalls forever on `response_format: json_object` for this
model; and a reasoning model spends its entire output budget thinking if you cap `max_tokens`, so
the reply arrives empty and every plan is a parse error. All three are now configuration, and the
client has a timeout so a hung socket fails a call instead of a run.

**~02:15 — the demo game.** Twelve turns, both seats on `deepseek-v4.1-flash`, memory on. It took
2h20m and 26 dropped connections. 100 plans, 41 refusals (`ImpassableHex` 14,
`NotEnoughMovement` 10, `OutOfFuel` 9, `PathDiscontinuous` 6, `OutOfWater` 2), 438 events.

**~14:00 — the graph was thin because the entity layer was missing.** 24 nodes felt (and was) low:
the events carried no anchors, so nothing in the graph could link a turn to the unit or hex it was
about, and entity recall had almost nothing to start from. Turn episodes now mention the units and
hexes they involve (155 `MENTIONS` edges on the demo game), and derived knowledge is still only
four nodes — which is the right order of things: the structure is cheap, the lesson is not.

**~04:40 — reflection.** One `reflect` call over that game's digest produced a procedure —
*"Diagnose a refused move from its refusal code before re-plotting"* — two doctrines and a fact.
The digest matters here: it leads with the shape of the session (convoys and tonnage, evaporation
losses, refusal kinds) before the moments, because "what happened" is arithmetic and "what to do
differently" is memory. The demo store is committed, and the inspector screenshot shows the
procedure beside the three refusals it came from.

**~05:30 — a memory bug that looked like a model bug.** An MCP round-trip test showed that a note
written before any event kept no entity links: `WRITE_EPISODE` matched the Session with `MATCH`,
and a `MATCH` that finds nothing silently kills everything after it in the statement. Sessions now
exist from their first write.

**~05:50 — recall contradicting itself.** Superseding a fact closed the fact but left open the
event that taught the old value, so a recall served both "6 percent" and "9 percent". Superseding
now closes the log rows behind the predecessor (`closed_at`, nothing rewritten), recall asks for
open beliefs only, and an explicit search can still read the history.

**~07:30 — the paired seed.** `none` finished: draw, 347 events, 9 refusals — but 53 decisions lost
to dropped connections against 28 in the memory arm. The memory arm took 40% more actions because
it got more turns, and no procedure existed *during* play, so the pair cannot show learning. It is
in the README as a smoke pair with that confound spelled out, because the alternative is a number
that flatters the wrong thing.

**~09:00 — push.** GitHub refused: the commits were authored by a private address. Rewrote the 20
unpushed commits to the noreply address (re-signed), pushed, and set the repo-local email so it
does not recur.

## Numbers worth quoting

| | |
| --- | --- |
| demo game | 12 turns, 100 plans, 41 refusals, 438 events, 2h20m |
| derived from it | 95 nodes (77 entities, 13 episodes, 1 procedure, 2 doctrines, 1 fact), 175 edges |
| recall of the procedure | 227 tokens, cited to `…--3#104` |
| embeddings | bge-small-en-v1.5, 384d, ~6 ms/text on CPU, no key |
| tests | 16 TS, 34 Rust |

## Left undone

- The clean ablation: `ARMS="none both" GAMES=2 TURNS=6` was running at the end of the shift; the
  full four-arm matrix needs ~6–8 hours of model time and a healthier gateway.
- The 1–2 minute video (a human with a screen and a voice; `scripts/demo-script.md` is ready).
- The long game (111 turns on the full map) is still a ticket, not a run.
