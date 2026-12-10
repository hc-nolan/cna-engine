#!/usr/bin/env bash
# Print every scenario's setup, and say whether a series across them is a fair check.
#
#   scripts/scenario-balance.sh            # table + verdict
#   scripts/scenario-balance.sh --strict   # exit 1 if any scenario is lopsided
#
# A scenario is a fair check when neither side is handed the game: comparable
# strength (within RATIO), and a task the attacker could plausibly finish in the
# horizon. "The Axis wins every game" is only a result about the players if the
# setup does not already decide it, so this runs before the games, not after.
set -euo pipefail
cd "$(dirname "$0")/.."

RATIO="${RATIO:-1.25}"
STRICT=0
[ "${1:-}" = "--strict" ] && STRICT=1

BIN=./target/release/cna-bench
[ -x "$BIN" ] || cargo build --release -p cna-bench

status=0
printf '%-14s %8s %8s %6s %6s %5s  %s\n' scenario allies axis ratio task held verdict
for id in $("$BIN" --list-scenarios); do
  line=$("$BIN" --balance --scenario "$id" | grep '^balance: ')
  eval "$(echo "$line" | sed 's/^balance: //' | tr ' ' '\n' | sed 's/^/B_/')"

  allies=$B_allied_strength
  axis=$B_axis_strength
  [ "$axis" -eq 0 ] && ratio=0 || ratio=$(awk -v a="$allies" -v x="$axis" 'BEGIN{printf "%.2f", a/x}')
  verdict="fair"
  awk -v r="$ratio" -v lim="$RATIO" 'BEGIN{exit !(r==0 || r>lim || r<(1/lim))}' && verdict="lopsided"
  [ "$B_allied_task" -eq 0 ] && verdict="nothing to do"

  printf '%-14s %8s %8s %6s %6s %5s  %s\n' "$id" "$allies" "$axis" "$ratio" "$B_allied_task" "$B_axis_holds" "$verdict"
  [ "$verdict" = "fair" ] || status=1
done

if [ "$status" -ne 0 ]; then
  echo
  echo "at least one scenario is not a fair check (strength ratio beyond $RATIO, or no task)"
  [ "$STRICT" -eq 1 ] && exit 1
fi
exit 0
