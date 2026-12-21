# Source me: the environment Memory and the harness share for a real run.
#
#   . scripts/memory-env.sh
#
# The model key lives in a file, never in the repository and never on a command
# line. Embeddings are local, so a store built here can be rebuilt offline.
export MEMORY_ROOT="${MEMORY_ROOT:-$PWD/../players}"
export MEMORY_EMBED="${MEMORY_EMBED:-local}"
export MEMORY_HOST="${MEMORY_HOST:-127.0.0.1}"
export MEMORY_PORT="${MEMORY_PORT:-4319}"

if [ -f "$HOME/.config/memory/key" ]; then
  export MEMORY_LLM_KEY_FILE="$HOME/.config/memory/key"
  export MEMORY_LLM_URL="${MEMORY_LLM_URL:-https://opencode.ai/zen/go/v1}"
  export MEMORY_LLM_MODEL="${MEMORY_LLM_MODEL:-deepseek-v4.1-flash}"
fi
