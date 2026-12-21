# Two-minute demo, shot by shot

Setup first (it copies the committed brain to `/tmp/video-brain`, starts a daemon on
`:4399` that owns the copy, and prints the same list below):

```bash
scripts/video-setup.sh
```

Record at 1280×720 or larger, terminal at 16pt+, dark theme. Everything here is offline — the
embeddings run in-process, the brain is the committed one, the game already happened.

| Time | On screen | Say |
| --- | --- | --- |
| 0:00–0:12 | Browser: `http://192.168.0.10:4399/` | "An LLM plays a wargame. When the game ends, everything it saw is gone. This is about keeping what it learned." |
| 0:12–0:30 | The graph settling; point at labels | "Engram is a second brain: an immutable log of every event, and a graph of what the agent took from it — procedures, doctrines, facts, each with a citation." |
| 0:30–0:55 | Click **"Diagnose a refused move from its refusal code"**; the side panel opens | "This is the procedure the agent extracted after a game. Every claim points at the events behind it: here are the refusals it came from — impassable hex, out of fuel, not enough movement." |
| 0:55–1:15 | Terminal: `export ENGRAM_URL=http://127.0.0.1:4399`, `node src/cli.ts search axis-01 'convoy tons'` | "The log half is SQLite FTS5 — BM25 over what actually happened, with citations, no model, no key." |
| 1:15–1:35 | `node src/cli.ts recall axis-01 'my move was refused, what should I check'` | "Recall fuses three signals — the entities in play, word overlap, and local embeddings — and returns the procedure as instructions, 227 tokens. This sentence shares almost no words with it." |
| 1:35–1:55 | Two `note` commands into the same slot, then reload the browser | "A correction doesn't overwrite. It closes the old belief and links to it; recall only ever serves what is currently believed, and the history stays auditable." |
| 1:55–2:10 | `node src/cli.ts stats axis-01` | "Four hundred and thirty-eight events, twelve turns, one procedure, two doctrines — from one game, and it's a directory you can copy." |

Cut anything that runs long before cutting the procedure click or the supersession beat: those are
the two claims that need to be seen rather than asserted.

## The exact commands

```bash
# 1. browser
#    http://192.168.0.10:4399/

# 2. terminal
cd memory
export ENGRAM_URL=http://127.0.0.1:4399
node src/cli.ts search axis-01 'convoy tons'
node src/cli.ts read  axis-01 italian-campaign-full-map--3 104 105
node src/cli.ts recall axis-01 'my move was refused, what should I check'

# 3. supersession, then reload the browser
node src/cli.ts note axis-01 'Fuel evaporates at 6 percent a week.' \
  --session video --slot fuel-evaporation-rate
node src/cli.ts note axis-01 'Commonwealth fuel evaporates at 9 percent a week.' \
  --session video --slot fuel-evaporation-rate

# 4. close
node src/cli.ts stats axis-01
```

`scripts/video-setup.sh --stop` releases the daemon when the recording is done.
