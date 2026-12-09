#!/usr/bin/env bash
# The ablation: the same games, played three ways.
#
#   arm A  none        no memory at all
#   arm B  transcript  BM25 over the verbatim log only
#   arm C  graph       entities + procedures + doctrine only
#   arm D  both        the whole brain (what the demo uses)
#
# Paired seeds, so a difference between arms is not a difference between games.
# Records land in eval/<arm>/<seed>/ and scripts/summarize-records.ts turns them
# into a table.
#
#   scripts/eval-arms.sh                     # 8 seeds, compass (12 turns)
#   SEEDS="1 2 3" TURNS=20 scripts/eval-arms.sh
#   ARMS="none both" scripts/eval-arms.sh
set -euo pipefail
cd "$(dirname "$0")/.."

ARMS="${ARMS:-none transcript graph both}"
SEEDS="${SEEDS:-1 2 3 4 5 6 7 8}"
TURNS="${TURNS:-12}"
MEMORY="${ENGRAM_URL:-http://127.0.0.1:4319}"
SCENARIO_FLAG="${SCENARIO_FLAG:---compass}"
BIN="${BIN:-target/release/cna-bench}"

if [ "$ARMS" != "none" ] || [ "${FORCE_DAEMON:-0}" = "1" ]; then
  if ! curl -sf -m 2 "$MEMORY/health" >/dev/null; then
    echo "engram is not answering at $MEMORY; start it with: node memory/src/cli.ts serve" >&2
    exit 1
  fi
fi

if [ ! -x "$BIN" ]; then
  echo "building $BIN" >&2
  cargo build --release -p cna-bench
fi

mkdir -p eval
for arm in $ARMS; do
  for seed in $SEEDS; do
    out="eval/$arm/$seed"
    if [ -f "$out/game_1.json" ]; then
      echo "skip $arm/$seed (done)"
      continue
    fi
    rm -rf "$out"
    mkdir -p "$out"
    rm -f games/*.json
    echo "== arm=$arm seed=$seed turns=$TURNS"
    args=(--games 1 --seed "$seed" "$SCENARIO_FLAG" --turns "$TURNS")
    if [ -f agents.json ]; then args+=(--config agents.json); fi
    if [ "$arm" != "none" ]; then
      args+=(--memory "$MEMORY" --memory-arm "$arm")
    fi
    # The bench writes its records into games/; move them so the next arm cannot
    # overwrite this one, which is how an ablation quietly becomes one game.
    "$BIN" "${args[@]}" > "$out/bench.log" 2>&1 || echo "bench exited $? (kept in $out/bench.log)"
    mv games/*.json "$out"/ 2>/dev/null || true
  done
done

node --experimental-strip-types scripts/summarize-records.ts eval
