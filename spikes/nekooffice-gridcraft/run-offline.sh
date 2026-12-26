#!/usr/bin/env bash
# Reproduce the NKO-009 Gridcraft probe and UI-independent test suites offline.
# Requires the pinned repo-local cache (references/nekooffice/.spike-gridcraft) to be populated.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
GRIDCRAFT="$ROOT/references/nekooffice/gridcraft"

export CARGO_HOME="$ROOT/references/nekooffice/.spike-gridcraft/cargo-home"
export CARGO_TARGET_DIR="$ROOT/apps/desktop/src-tauri/target/nekooffice-gridcraft-spike"
export CARGO_INCREMENTAL=0

# Fixed gridcraft 04a1d839 with craft-libs d525cf04 (pinned in its Cargo.lock).
for crate in \
  gridcraft-core gridcraft-numfmt gridcraft-formula gridcraft-dax gridcraft-functions \
  gridcraft-model gridcraft-calc gridcraft-math gridcraft-chart gridcraft-xlsx \
  gridcraft-sandbox gridcraft-pdf gridcraft-mcp gridcraft-engine
do
  cargo test --locked --offline --manifest-path "$GRIDCRAFT/Cargo.toml" -p "$crate"
done

cargo run --locked --offline --manifest-path "$ROOT/spikes/nekooffice-gridcraft/Cargo.toml"
