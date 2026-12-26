#!/usr/bin/env bash
# Run the NKO-010 Deckcraft external fixture probe offline, then the system LO reference step.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SPIKE="$ROOT/spikes/nekooffice-deckcraft"

export CARGO_HOME="$ROOT/references/nekooffice/.spike-deckcraft/cargo-home"
export CARGO_TARGET_DIR="$ROOT/apps/desktop/src-tauri/target/nekooffice-deckcraft-spike"
export CARGO_INCREMENTAL=0

cargo run --locked --offline --manifest-path "$SPIKE/Cargo.toml" -- \
  external "$SPIKE/samples" "$SPIKE/evidence/external"
"$SPIKE/run-lo-reference.sh"
