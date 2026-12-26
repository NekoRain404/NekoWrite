#!/usr/bin/env bash
# Rebuild the ignored patched copy from pin archives + patches and validate it offline:
# patched crate tests, external fixtures, LO reference readback, and before/after comparison.
# All Rust commands use the existing repo-local CARGO_HOME and the spike target directory.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SPIKE="$ROOT/spikes/nekooffice-deckcraft"
EVIDENCE="$SPIKE/evidence/patched"
DECKCRAFT="$SPIKE/patched/deckcraft"
PROBE="$SPIKE/patched/probe"

export CARGO_HOME="$ROOT/references/nekooffice/.spike-deckcraft/cargo-home"
export CARGO_TARGET_DIR="$ROOT/apps/desktop/src-tauri/target/nekooffice-deckcraft-spike/patched"
export CARGO_INCREMENTAL=0

mkdir -p "$EVIDENCE"
"$SPIKE/rebuild-patched.sh" > "$EVIDENCE/rebuild.log" 2>&1

# The scratch copy's manifest points at the patched local craft-libs tree, so Cargo must
# update only the scratch Cargo.lock offline once; the repository and spike locks are untouched.
cargo test --offline --manifest-path "$DECKCRAFT/Cargo.toml" -p deckcraft-pptx --no-run > "$EVIDENCE/lock-sync-deckcraft.log" 2>&1
cargo test --locked --offline --manifest-path "$DECKCRAFT/Cargo.toml" -p deckcraft-pptx > "$EVIDENCE/patched-pptx-test.log" 2>&1
cargo test --locked --offline --manifest-path "$DECKCRAFT/Cargo.toml" -p deckcraft-model > "$EVIDENCE/patched-model-test.log" 2>&1
cargo test --locked --offline --manifest-path "$DECKCRAFT/Cargo.toml" -p deckcraft-engine > "$EVIDENCE/patched-engine-test.log" 2>&1

cargo build --offline --manifest-path "$PROBE/Cargo.toml" > "$EVIDENCE/lock-sync-probe.log" 2>&1
rm -rf "$EVIDENCE/external" "$EVIDENCE/lo"
mkdir -p "$EVIDENCE/external"
cargo run --locked --offline --manifest-path "$PROBE/Cargo.toml" -- \
  external "$SPIKE/samples" "$EVIDENCE/external" > "$EVIDENCE/external-run.log" 2>&1

DECKCRAFT_EVIDENCE_DIR="$EVIDENCE" "$SPIKE/run-lo-reference.sh" > "$EVIDENCE/lo-reference-run.log" 2>&1
python3 "$SPIKE/compare-patched.py" "$SPIKE" > "$EVIDENCE/compare-patched.log" 2>&1
cat "$EVIDENCE/compare-patched.log"
