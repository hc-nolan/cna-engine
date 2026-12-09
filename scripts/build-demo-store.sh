#!/usr/bin/env bash
# Build the brain committed to stores/demo, from real game records.
#
# Reproducible: same records, same scenario, local embeddings, so a judge who runs
# this gets the store the repository ships. Reflection is included only when a
# model is configured, because reflect is gated and gating needs something to ask.
set -euo pipefail
cd "$(dirname "$0")/.."

PLAYER="${PLAYER:-axis-01}"
export ENGRAM_ROOT="${ENGRAM_ROOT:-$PWD/stores/demo}"
export ENGRAM_EMBED="${ENGRAM_EMBED:-local}"

rm -rf "$ENGRAM_ROOT"
mkdir -p "$ENGRAM_ROOT"

node memory/src/cli.ts import-record "$PLAYER" games/game_42.json
node memory/src/cli.ts import-record "$PLAYER" games/game_43.json

if [ -n "${ENGRAM_LLM_URL:-}" ]; then
  for session in operation-compass-reduced--42 operation-compass-reduced--43; do
    node memory/src/cli.ts reflect "$PLAYER" --session "$session" --outcome 'dry on supply'
  done
else
  echo "note: ENGRAM_LLM_URL unset, so no reflection ran; the store has the log and episodes only"
fi

node memory/src/cli.ts stats "$PLAYER"
