#!/usr/bin/env bash
# Write agents.json for a real DeepSeek game, reading the key from its file so it
# never appears in shell history, `ps`, or this repository (agents.json is ignored).
#
#   scripts/agents-deepseek.sh            # two seats, same model
#   scripts/agents-deepseek.sh allied axis
set -euo pipefail
cd "$(dirname "$0")/.."
. scripts/env.sh
need MEMORY_LLM_URL MEMORY_LLM_MODEL MEMORY_LLM_KEY_FILE

KEY_FILE="${MEMORY_LLM_KEY_FILE/#\~/$HOME}"
BASE_URL="$MEMORY_LLM_URL"
MODEL="$MEMORY_LLM_MODEL"
ALLIED_NAME="${1:-deepseek-allied}"
AXIS_NAME="${2:-deepseek-axis}"

if [ ! -f "$KEY_FILE" ]; then
  echo "no key at $KEY_FILE (MEMORY_LLM_KEY_FILE)" >&2
  exit 1
fi

KEY="$(cat "$KEY_FILE")"
OUT="${AGENTS_OUT:-agents.json}"
umask 077
cat > "$OUT" <<JSON
[
  { "provider": "OpenAiCompatible", "name": "$ALLIED_NAME", "model": "$MODEL",
    "base_url": "$BASE_URL", "api_key": "$KEY", "temperature": 0.0, "json_mode": false, "max_tokens": 4000,
    "reasoning_effort": "${CNA_REASONING_EFFORT:-minimal}",
    "headers": { "x-opencode-session": "cna-bench-allied" } },
  { "provider": "OpenAiCompatible", "name": "$AXIS_NAME", "model": "$MODEL",
    "base_url": "$BASE_URL", "api_key": "$KEY", "temperature": 0.0, "json_mode": false, "max_tokens": 4000,
    "reasoning_effort": "${CNA_REASONING_EFFORT:-minimal}",
    "headers": { "x-opencode-session": "cna-bench-axis" } }
]
JSON
# max_tokens, not a cap on the answer: this model spends most of its budget on
# reasoning tokens, and without room the plan comes back empty with
# finish_reason=length. 4000 leaves space for both.
echo "wrote $OUT: $ALLIED_NAME vs $AXIS_NAME on $MODEL"
