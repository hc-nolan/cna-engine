#!/usr/bin/env bash
# Regenerate the demo's map from the engine in the parent repository.
#
#   scripts/export-scene.sh [scenario-id]
#
# The demo draws terrain and the opening roster from this file, so it never links
# the engine and never needs a running server.
set -euo pipefail
cd "$(dirname "$0")/.."

SCENARIO="${1:-compass-full}"
mkdir -p demo/data
cargo run --quiet --release --manifest-path ../Cargo.toml -p cna-engine \
  --example export-scene -- "$SCENARIO" | python3 -c \
  'import json,sys; json.dump(json.load(sys.stdin), open("demo/data/scene.json","w"), separators=(",",":"))'
echo "demo/data/scene.json: $(wc -c < demo/data/scene.json) bytes ($SCENARIO)"
