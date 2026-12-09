# Two-minute demo, shot by shot

Record at 1280×720 or larger. Terminal font big enough to read at 1080p (16pt+). Nothing
below needs a network if `ENGRAM_EMBED=local`, which is the point.

| Time | On screen | Say |
| --- | --- | --- |
| 0:00–0:12 | The inspector, a small graph settling | "An LLM plays a wargame. When the game ends, everything it saw is gone — that is the problem this is about." |
| 0:12–0:30 | `README.md` top, then the diagram | "Engram is a second brain: an immutable transcript log of every event, and a graph of what the agent *learned* — with procedures, not just facts." |
| 0:30–0:55 | `node src/cli.ts search axis-01 'convoy tons'` → hits with citations | "The log is SQLite FTS5. BM25 over what actually happened; a citation resolves to the event." |
| 0:55–1:20 | `recall ... 'we ran out of fuel for the convoy to benghazi'` then a recall about evaporation in different words | "Recall is three signals fused: the entities in play, word overlap, and embeddings. This one shares no words with the fact it finds — that is the local bge model, in-process, no key." |
| 1:20–1:40 | Inspector: click a Procedure, side panel shows source events | "Every node points at the episode it came from. Nothing in this graph is unattributable." |
| 1:40–1:55 | `note` into an occupied slot, then click the old node: `closedAt` set, `SUPERSEDES` edge | "A correction closes the old belief and links to it. Recall only ever sees open beliefs; the history stays auditable." |
| 1:55–2:10 | `reflect` returning a procedure, then a recall of it next session | "Reflection is gated: most sessions teach nothing and it writes nothing. When it does fire, it keeps the method and its caveats." |
| 2:10–2:20 | The three-arm tournament table | "Same seeds, same engine: no memory, log only, log plus graph. That is the number." |

Cut anything that runs long before cutting the ablation table or the supersession click — those
are the two claims that need to be seen rather than asserted.
