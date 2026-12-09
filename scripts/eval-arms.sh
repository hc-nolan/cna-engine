#!/usr/bin/env bash
# The ablation: the same games, played four ways.
#
#   arm A  none        no memory at all
#   arm B  transcript  BM25 over the verbatim log only
#   arm C  graph       entities + procedures + doctrine only
#   arm D  both        the whole brain (what the demo uses)
#
# Two design choices that matter more than the flags:
#
# 1. Seeds are paired: every arm plays the same seeds, so a difference between
#    arms is not a difference between games.
# 2. Each arm keeps its *own* players across its games (`ep-<arm>-<seat>`), so the
#    second game is played by a brain that remembers the first. Learning across
#    games is the claim; a fresh brain per game would test nothing.
#
#   scripts/eval-arms.sh                        # 3 games per arm, 6 turns
#   GAMES=2 TURNS=12 scripts/eval-arms.sh
#   ARMS="none both" scripts/eval-arms.sh
set -euo pipefail
cd "$(dirname "$0")/.."

ARMS="${ARMS:-none transcript graph both}"
GAMES="${GAMES:-3}"
TURNS="${TURNS:-6}"
SEED="${SEED:-1}"
MEMORY="${ENGRAM_URL:-http://127.0.0.1:4319}"
BIN="${BIN:-target/release/cna-bench}"

if [ ! -f agents.json ]; then
  echo "no agents.json: run scripts/agents-deepseek.sh first" >&2
  exit 1
fi
if [ "$ARMS" != "none" ] && ! curl -sf -m 2 "$MEMORY/health" >/dev/null; then
  echo "engram is not answering at $MEMORY; start it with: (cd memory && node src/server.ts)" >&2
  exit 1
fi
if [ ! -x "$BIN" ]; then
  echo "building $BIN" >&2
  cargo build --release -p cna-bench
fi

mkdir -p eval
for arm in $ARMS; do
  out="eval/$arm"
  if [ -f "$out/game_$GAMES.json" ]; then
    echo "skip $arm (already has $GAMES games)"
    continue
  fi
  # Never silently delete records: they cost hours of model time. An interrupted
  # arm resumes; a *finished* one is only redone when FORCE=1 says so.
  if ls "$out"/*.json >/dev/null 2>&1 && [ "${FORCE:-0}" != "1" ]; then
    echo "skip $arm (has records but not $GAMES games; FORCE=1 to redo)"
    continue
  fi
  rm -rf "$out"
  mkdir -p "$out"
  rm -f games/*.json
  echo "== arm=$arm games=$GAMES seed=$SEED turns=$TURNS $(date +%H:%M) "
  started=$(date +%s)
  args=(--games "$GAMES" --seed "$SEED" --compass --turns "$TURNS" --config agents.json
        --player-prefix "ep-$arm-")
  if [ "$arm" != "none" ]; then
    args+=(--memory "$MEMORY" --memory-arm "$arm")
  fi
  # Records land in games/; move them so the next arm cannot overwrite this one,
  # which is how an ablation quietly becomes a single game played four times.
  "$BIN" "${args[@]}" 2>&1 | tee "$out/bench.log" || echo "bench exited ${PIPESTATUS[0]} (kept in $out/bench.log)"
  mv games/*.json "$out"/ 2>/dev/null || true
  echo "   $(( $(date +%s) - started ))s, $(ls "$out"/*.json 2>/dev/null | wc -l) records"
done

node --experimental-strip-types scripts/summarize-records.ts eval
