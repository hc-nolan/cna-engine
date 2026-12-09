#!/usr/bin/env bash
# One real game, played by a real model, with memory on. The record it leaves
# behind is what stores/demo is built from.
#
#   scripts/real-game.sh [turns] [seed] [player-prefix]
set -euo pipefail
cd "$(dirname "$0")/.."

TURNS="${1:-12}"
SEED="${2:-3}"
PREFIX="${3:-demo-}"
OUT="${OUT:-/tmp/real-game-$SEED.log}"

[ -f agents.json ] || { echo "run scripts/agents-deepseek.sh first" >&2; exit 1; }
curl -sf -m 2 "${ENGRAM_URL:-http://127.0.0.1:4319}/health" >/dev/null || {
  echo "engram is not up; start it from the engram checkout (submodule 'cna/' sits inside it):" >&2
  echo "  cd .. && ENGRAM_EMBED=local node src/server.ts" >&2
  exit 1
}

rm -f games/*.json
echo "game: seed $SEED, $TURNS turns, prefix $PREFIX, log $OUT"
started=$(date +%s)
./target/release/cna-bench --games 1 --seed "$SEED" --compass --turns "$TURNS" \
  --config agents.json --memory "${ENGRAM_URL:-http://127.0.0.1:4319}" --memory-arm both \
  --player-prefix "$PREFIX" 2>&1 | tee "$OUT"
echo "wall clock: $(( $(date +%s) - started ))s"
ls -l games/*.json 2>/dev/null || echo "no record written"
