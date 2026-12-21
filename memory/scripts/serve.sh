#!/usr/bin/env bash
# The service the harness and the demo talk to.
#
#   scripts/serve.sh            # foreground, this host only
#   scripts/serve.sh --lan      # foreground, every interface
#   scripts/serve.sh --detach   # as a systemd user unit, which survives the shell
#
# Add --lan with --detach to serve the demo to the rest of the network.
#
# A `nohup … &` started from an agent's tool call is killed with the process group
# when the call returns, and the run looks like a crash. systemd keeps it.
set -euo pipefail
cd "$(dirname "$0")/.."

export MEMORY_ROOT="${MEMORY_ROOT:-/../players}"
export MEMORY_PORT="${MEMORY_PORT:-4319}"
export MEMORY_HOST="${MEMORY_HOST:-127.0.0.1}"
export MEMORY_EMBED="${MEMORY_EMBED:-local}"
export MEMORY_LLM_URL="${MEMORY_LLM_URL:-https://opencode.ai/zen/go/v1}"
export MEMORY_LLM_MODEL="${MEMORY_LLM_MODEL:-glm-5.3-flash}"
export MEMORY_LLM_KEY_FILE="${MEMORY_LLM_KEY_FILE:-$HOME/.config/memory/key}"
export MEMORY_LLM_HEADERS="${MEMORY_LLM_HEADERS:-{\"x-opencode-session\":\"memory\"\}}"
export MEMORY_DEMO_RECORDS="${MEMORY_DEMO_RECORDS:-$PWD/stores/records}"

detach=false
for arg in "$@"; do
  case "$arg" in
    --detach) detach=true ;;
    --lan) export MEMORY_HOST=0.0.0.0 ;;
    *) echo "unknown argument: $arg" >&2; exit 2 ;;
  esac
done

if $detach; then
  unit="memory-${MEMORY_PORT}"
  systemctl --user stop "$unit" 2>/dev/null || true
  systemd-run --user --unit="$unit" --collect --working-directory="$PWD" \
    --setenv=MEMORY_ROOT --setenv=MEMORY_PORT --setenv=MEMORY_HOST --setenv=MEMORY_EMBED \
    --setenv=MEMORY_LLM_URL --setenv=MEMORY_LLM_MODEL --setenv=MEMORY_LLM_KEY_FILE \
    --setenv=MEMORY_LLM_HEADERS --setenv=MEMORY_DEMO_RECORDS \
    /bin/bash -c "node src/server.ts > /tmp/memory-${MEMORY_PORT}.log 2>&1"
  sleep 3
  if [ "$MEMORY_HOST" = "0.0.0.0" ]; then
    ip=$(ip route get 1.1.1.1 2>/dev/null | awk '{print $7; exit}')
    echo "serving on every interface: http://${ip:-<this-host>}:${MEMORY_PORT}/demo/"
  else
    echo "serving on ${MEMORY_HOST}:${MEMORY_PORT}"
  fi
  exit 0
fi

exec node src/server.ts
