#!/usr/bin/env bash
# Prepare the two-minute demo: a throwaway copy of the committed brain, a daemon
# that logs every call (so the recording can show how often the agent asked), and
# the commands to run in the order the shot list wants them.
#
#   scripts/video-setup.sh          # sets up, then prints the runbook
#   scripts/video-setup.sh --stop   # stops the daemon holding the copy
set -euo pipefail
cd "$(dirname "$0")/.."

BRAIN="${BRAIN:-/tmp/video-brain}"
PORT="${ENGRAM_PORT:-4399}"

stop() {
  local pid
  pid=$(ss -ltnp 2>/dev/null | grep ":$PORT" | grep -o 'pid=[0-9]*' | cut -d= -f2 | head -1 || true)
  [ -n "$pid" ] && kill "$pid" && echo "stopped the demo daemon (:${PORT})"
  return 0
}

if [ "${1:-}" = "--stop" ]; then
  stop
  exit 0
fi

stop
rm -rf "$BRAIN"
mkdir -p "$BRAIN"
cp -r stores/demo/axis-01 "$BRAIN/axis-01"
echo "copied the committed brain to $BRAIN (recording mutates the copy, not the repo)"

ENGRAM_ROOT="$BRAIN" ENGRAM_EMBED=local ENGRAM_HOST=0.0.0.0 ENGRAM_PORT="$PORT" \
  ENGRAM_LOG_REQUESTS=1 nohup node memory/src/server.ts > /tmp/video-daemon.log 2>&1 &
for _ in $(seq 1 40); do
  curl -sf -m 1 "http://127.0.0.1:$PORT/health" >/dev/null && break
  sleep 1
done
curl -s "http://127.0.0.1:$PORT/health"; echo

cat <<TXT

────────────────────────────────────────────────────────────────────
  Two-minute demo — run these in this order, in a 1280x720 window
────────────────────────────────────────────────────────────────────

  0:00  Browser:  http://192.168.0.10:${PORT}/
        Drag to arrange, then click the node "Diagnose a refused move".
        The side panel shows the refusal events it came from.

  0:30  Terminal (font 16+, dark). The daemon owns the store, so the CLI talks
        to it rather than opening a second writer:
          cd memory
          export ENGRAM_URL=http://127.0.0.1:${PORT}
          node src/cli.ts search axis-01 'convoy tons'
          node src/cli.ts read axis-01 italian-campaign-full-map--3 104 105
          node src/cli.ts recall axis-01 'my move was refused, what should I check'

  1:10  Supersession, same terminal:
          node src/cli.ts note axis-01 'Fuel evaporates at 6 percent a week.' \\
            --session video --slot fuel-evaporation-rate
          node src/cli.ts note axis-01 'Commonwealth fuel evaporates at 9 percent a week.' \\
            --session video --slot fuel-evaporation-rate
        Browser: reload, the old fact is struck through with a dotted SUPERSEDES edge.
        (Both notes go to the daemon; nothing in the repository changes.)

  1:40  Show how often the brain was consulted, and close:
          tail -20 /tmp/video-daemon.log
        (each line is a recall the agent made during the recorded game)

  Stop the daemon when done:  scripts/video-setup.sh --stop
TXT
