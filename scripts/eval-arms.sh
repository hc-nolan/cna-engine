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
. scripts/env.sh

ARMS="${ARMS:-none transcript graph both}"
GAMES="${GAMES:-3}"
TURNS="${TURNS:-6}"
SEED="${SEED:-1}"
[ "$ARMS" = "none" ] || need MEMORY_URL
MEMORY="${MEMORY_URL:-}"
BIN="${BIN:-target/release/cna-bench}"

if [ ! -f agents.json ]; then
  echo "no agents.json: run scripts/agents-deepseek.sh first" >&2
  exit 1
fi
if [ "$ARMS" != "none" ] && ! curl -sf -m 2 "$MEMORY/health" >/dev/null; then
  echo "the memory service is not answering at $MEMORY; start it from memory/ in this checkout" >&2
  exit 1
fi
if [ ! -x "$BIN" ]; then
  echo "building $BIN" >&2
  cargo build --release -p cna-bench
fi

mkdir -p eval

run_arm() {
  arm="$1"
  out="eval/$arm"
  if [ -f "$out/game_$GAMES.json" ]; then
    echo "skip $arm (already has $GAMES games)"
    return 0
  fi
  # Never silently delete records: they cost hours of model time. An interrupted
  # arm resumes; a *finished* one is only redone when FORCE=1 says so.
  if ls "$out"/*.json >/dev/null 2>&1 && [ "${FORCE:-0}" != "1" ]; then
    echo "skip $arm (has records but not $GAMES games; FORCE=1 to redo)"
    return 0
  fi
  rm -rf "$out"
  mkdir -p "$out"
  echo "== arm=$arm games=$GAMES seed=$SEED turns=$TURNS $(date +%H:%M)"
  started=$(date +%s)
  args=(--games "$GAMES" --seed "$SEED" --compass --turns "$TURNS" --config agents.json
        --out "$out" --player-prefix "ep-$arm-")
  if [ "$arm" != "none" ]; then
    args+=(--memory "$MEMORY" --memory-arm "$arm")
  fi
  # Each arm writes into its own directory: arms run in parallel, and a shared
  # `games/` was a race that silently lost whole games.
  "$BIN" "${args[@]}" > "$out/bench.log" 2>&1 || echo "bench exited $? (kept in $out/bench.log)"
  echo "   $arm: $(( $(date +%s) - started ))s, $(ls "$out"/*.json 2>/dev/null | wc -l) records"
}

# Arms are independent (their own player ids, their own brains, their own
# records), so PARALLEL=1 runs them at once: four arms in the wall-clock time of
# one, which is what makes a matrix possible on a flaky remote model.
if [ "${PARALLEL:-0}" = "1" ]; then
  for arm in $ARMS; do run_arm "$arm" & done
  wait
else
  for arm in $ARMS; do run_arm "$arm"; done
fi

node --experimental-strip-types scripts/summarize-records.ts eval
