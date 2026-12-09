#!/usr/bin/env bash
# Build the brain committed to stores/demo from real game records.
#
#   scripts/build-demo-store.sh [records-dir] [player]
#
# Imports every record it finds, then asks the brain to reflect on each session
# (only when a model is configured: reflection is gated and gating needs
# something to ask). The store is reproducible from the records it ships beside
# it, with local embeddings and the same weights a judge runs.
set -euo pipefail
cd "$(dirname "$0")/.."

RECORDS="${1:-eval/both}"
PLAYER="${2:-axis-01}"
export ENGRAM_ROOT="${ENGRAM_ROOT:-$PWD/stores/demo}"
export ENGRAM_EMBED="${ENGRAM_EMBED:-local}"

if [ ! -d "$RECORDS" ]; then
  echo "no records at $RECORDS (run scripts/eval-arms.sh or scripts/real-game.sh first)" >&2
  exit 1
fi

rm -rf "$ENGRAM_ROOT"
mkdir -p "$ENGRAM_ROOT"
mkdir -p "stores/records"
cp "$RECORDS"/*.json "stores/records/" 2>/dev/null || true
echo "records: $(ls stores/records/*.json 2>/dev/null | wc -l)"

for record in stores/records/*.json; do
  node memory/src/cli.ts import-record "$PLAYER" "$record" | tail -3
done

if [ -n "${ENGRAM_LLM_URL:-}" ]; then
  for session in $(node memory/src/cli.ts sessions "$PLAYER" | awk '{print $1}'); do
    echo "== reflect $session"
    node memory/src/cli.ts reflect "$PLAYER" --session "$session" --outcome 'the game ran its course' | tail -8
  done
else
  echo "note: ENGRAM_LLM_URL is unset, so no reflection ran; the store holds the log and episodes"
fi

node memory/src/cli.ts stats "$PLAYER"
