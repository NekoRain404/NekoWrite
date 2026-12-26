#!/usr/bin/env bash
# Isolated NKO-009 proof for the craft-xlsx underscore cell-ref (tdf122336.xlsx) fix.
# The reference clones under references/nekooffice stay untouched: the spike workspace patches
# craft-xlsx from patched/craft-libs/crates/xlsx (same craft-libs d525cf04 dependencies).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SPIKE="$ROOT/spikes/nekooffice-gridcraft"
PATCHED="$SPIKE/patched/craft-libs/crates/xlsx"

export CARGO_HOME="$ROOT/references/nekooffice/.spike-gridcraft/cargo-home"
export CARGO_TARGET_DIR="$ROOT/apps/desktop/src-tauri/target/nekooffice-gridcraft-spike"
export CARGO_INCREMENTAL=0

# 1. Patched craft-xlsx sheet unit tests. Seed the standalone manifest with the spike lock so
# offline resolution keeps the pinned registry versions (serde 1.0.229 is now yanked upstream).
cp "$SPIKE/Cargo.lock" "$PATCHED/Cargo.lock"
trap 'rm -f "$PATCHED/Cargo.lock"' EXIT
cargo test --offline --manifest-path "$PATCHED/Cargo.toml" --lib sheet::

# 2. The full spike probe, pinned workspace build, --locked --offline. Evidence is redirected to
# a new directory so the original evidence/ files stay untouched.
mkdir -p "$SPIKE/evidence/patched-xlsx-rowcol"
NKOOFFICE_GRIDCRAFT_EVIDENCE_DIR="evidence/patched-xlsx-rowcol" \
  cargo run --locked --offline --manifest-path "$SPIKE/Cargo.toml" \
  2>&1 | tee "$SPIKE/evidence/patched-xlsx-rowcol/run.log"
