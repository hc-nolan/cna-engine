#!/usr/bin/env bash
# A tournament: every model plays every memory arm on the same seeds, so the
# arms differ only in what the player remembers. Players persist per
# (model, arm) across games, which is the only way memory can show up at all.
#
#   scripts/tournament.sh                # 3 games per arm, all models, 12 turns
#   GAMES=5 TURNS=20 scripts/tournament.sh
#   MODELS="glm-5.3-flash" ARMS="none graph" scripts/tournament.sh 2
#
# `none` means no memory at all (the bench spells it `off`).
#
# Results land in eval/ (records) and in the league store at $MEMORY_URL, so
# `scripts/leaderboard.sh` can print the table afterwards.
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
need MEMORY_URL

GAMES="${1:-${GAMES:-3}}"
TURNS="${TURNS:-12}"
ARMS="${ARMS:-none transcript graph both}"
MODELS="${MODELS:-${MEMORY_LLM_MODEL:?set it in .env, or set MODELS}}"
SEED_BASE="${SEED_BASE:-100}"
OUT_ROOT="${OUT_ROOT:-eval/tournament}"

[ -x ./target/release/cna-bench ] || cargo build --release -p cna-bench

curl -sf -m 3 "$MEMORY_URL/health" >/dev/null || {
  echo "the memory service is not up at $MEMORY_URL; the league posts will be dropped" >&2
}

mkdir -p "$OUT_ROOT"
for model in $MODELS; do
  slug="$(echo "$model" | tr -c 'a-zA-Z0-9' '-' | sed 's/-*$//')"
  for arm in $ARMS; do
    prefix="$arm-"
    # Same seeds for every arm and model: paired comparison, not a coin flip.
    for i in $(seq 1 "$GAMES"); do
      seed=$((SEED_BASE + i))
      out="$OUT_ROOT/$slug/$arm"
      mkdir -p "$out"
      [ -f "$out/game_$seed.json" ] && { echo "skip $slug/$arm seed $seed"; continue; }
      arm_flag="$arm"
      [ "$arm" = "none" ] && arm_flag="off"
      # Seat names carry the model, the prefix carries the arm: the player id is
      # "<arm>-<model>-<side>", unique per arm and never doubled.
      # A config per model: a shared agents.json is rewritten under any other
      # run's feet, and a bench that reloads it mid-game changes opponent.
      config="$OUT_ROOT/$slug/agents.json"
      AGENTS_OUT="$config" MEMORY_LLM_MODEL="$model" ./scripts/agents-deepseek.sh "$slug-allied" "$slug-axis" >/dev/null
      started=$(date +%s)
      ./target/release/cna-bench --games 1 --seed "$seed" --compass --turns "$TURNS" \
        --config "$config" --memory "$MEMORY_URL" --memory-arm "$arm_flag" \
        --player-prefix "$prefix" --out "$out" >> "$out/bench.log" 2>&1 || true
      took=$(( $(date +%s) - started ))
      echo "$(date +%H:%M) $model $arm seed $seed ${took}s"
    done
  done
done

echo
./scripts/leaderboard.sh
