#!/usr/bin/env bash
# One long game, in its own config, so nothing else can rewrite the opponents
# underneath it. Launched detached; the record lands in $OUT.
#
#   scripts/long-game.sh [turns] [seed] [prefix] [model]
#
# A 111-turn long game is ~1,500 model calls; run it in the background and read
# /tmp/long.log for progress.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
need MEMORY_URL

TURNS="${1:-111}"
SEED="${2:-7}"
PREFIX="${3:-long-}"
MODEL="${4:-${MEMORY_LLM_MODEL:?set it in .env, or pass a model}}"
OUT="${OUT:-/tmp/long}"

[ -x ./target/release/cna-bench ] || cargo build --release -p cna-bench
mkdir -p "$OUT"

AGENTS_OUT="$OUT/agents.json" MEMORY_LLM_MODEL="$MODEL" \
  ./scripts/agents-deepseek.sh "${PREFIX}allied" "${PREFIX}axis" >/dev/null

echo "long game: $TURNS turns, seed $SEED, $MODEL, prefix $PREFIX -> $OUT"
./target/release/cna-bench --games 1 --seed "$SEED" --compass --turns "$TURNS" \
  --config "$OUT/agents.json" --memory "$MEMORY_URL" \
  --memory-arm "${ARM:-graph}" --player-prefix "$PREFIX" --out "$OUT"
