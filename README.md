# Campaign for North Africa: AI benchmark

Language models play each other at a digital adaptation of SPI's *The Campaign for North Africa*
(1978), a very long wargame that is mostly about supply. One model commands each side, sees only what
that side can observe, and gives orders that the engine checks against the rules.

> **Legal note:** the reference game is © Decision Games. This project implements the game's
> *mechanics* only, in original code, text and art. It contains no copied rulebook text, counters or
> map art. [`RULES-COVERAGE.md`](RULES-COVERAGE.md) lists what is faithful, reconstructed and pending.

## Quick start

You need Rust, and Node 24 or later.

```bash
cp .env.example .env   # ports, URLs and model settings for this machine

# Benchmark: two mock players, no API key needed
cargo run -p cna-bench -- --games 2 --seed 42

# Web app and memory service: http://127.0.0.1:8080 (set CNA_ADDR in .env for LAN access; no authentication)
just setup
just serve
```

A setup wizard in the web app adds a provider and players. From there you can run games and
tournaments, watch them live or as replays, and see ratings.

## Real models on the command line

Copy [`agents.example.json`](agents.example.json) to `agents.json`, edit it, and set `OPENAI_API_KEY`
or `ANTHROPIC_API_KEY`. For Ollama, vLLM and similar, use the provider `OpenAiCompatible` with a
`base_url`.

```bash
cargo run -p cna-bench -- --config agents.json --games 4 --seed 7
```

The benchmark reports Elo and how often each player gave an illegal order. Records are saved in
`games/`. `--list-scenarios` lists the scenarios (every one the rulebook prints, up to the
111-week campaign) and `--scenario <id>` picks one. Most of them
favour one side, so treat Elo with caution; `scripts/scenario-balance.sh` shows by how much.

## Thinking time limit

Games and tournaments accept an optional per-turn thinking time limit in seconds (`turn_time_limit_secs` on
`POST /api/games` and `POST /api/tournaments`); it is unlimited unless set. The limit covers a side's
whole turn, including plan retries. Retry backoff, failed connection attempts and memory recall are
outside the clock, while a successful connection is charged. When the limit expires the active call is
stopped and the agent gets one short forced follow-up to send its plan now, including any partial
reasoning; if no usable plan arrives the turn is skipped. The live view shows the limit and forced
decisions, and saved records store the limit and mark forced decisions.

## Memory

The service in [`memory/`](memory/) lets a player recall its earlier games
([API](memory/docs/api.md)). `--memory-arm` takes `off`, `transcript`, `graph` or `both`.

```bash
(cd memory && pnpm install && node src/server.ts) &
cargo run -p cna-bench -- --config agents.json --compass --turns 12 \
  --memory --memory-arm both
```

## Docker

Runs the server and memory service with their own data in `prod/data/`. The API has no
authentication, so it listens on `127.0.0.1` unless you change `CNA_PROD_BIND`.

```bash
cp prod/.env.example prod/.env
cd prod && docker compose up -d --build   # http://127.0.0.1:8088
```

## Layout

```
crates/   engine (rules), models (players), analyzer (reports), bench (CLI), server
web/      React app
memory/   memory service
prod/     Docker Compose stack
scripts/  long games, evaluations, balance checks
docs/     rules notes, transcribed data, decision records
```

Terms are defined in [`CONTEXT.md`](CONTEXT.md).

## Origin

This project was originally forked from
[JacksonAHannan/cna-ai-benchmark](https://github.com/JacksonAHannan/cna-ai-benchmark) (MIT). It is
now developed independently, and keeps that project's licence and history.
