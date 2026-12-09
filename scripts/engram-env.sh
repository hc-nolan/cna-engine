# Source me: the environment Engram and the harness share for a real run.
#
#   . scripts/engram-env.sh
#
# The model key lives in a file, never in the repository and never on a command
# line. Embeddings are local, so a store built here can be rebuilt offline.
export ENGRAM_ROOT="${ENGRAM_ROOT:-$PWD/players}"
export ENGRAM_EMBED="${ENGRAM_EMBED:-local}"
export ENGRAM_HOST="${ENGRAM_HOST:-127.0.0.1}"
export ENGRAM_PORT="${ENGRAM_PORT:-4319}"

if [ -f "$HOME/.config/engram/key" ]; then
  export ENGRAM_LLM_KEY_FILE="$HOME/.config/engram/key"
  export ENGRAM_LLM_URL="${ENGRAM_LLM_URL:-https://opencode.ai/zen/go/v1}"
  export ENGRAM_LLM_MODEL="${ENGRAM_LLM_MODEL:-deepseek-v4.1-flash}"
fi
