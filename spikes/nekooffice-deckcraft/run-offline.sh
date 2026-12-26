#!/usr/bin/env bash
# Reproduce the NKO-010 Deckcraft probe entirely offline with a repo-local Cargo home.
# Requires the pinned cache (references/nekooffice/.spike-deckcraft/cargo-home) to be populated.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
DECKCRAFT="$ROOT/references/nekooffice/deckcraft"

export CARGO_HOME="$ROOT/references/nekooffice/.spike-deckcraft/cargo-home"
export CARGO_TARGET_DIR="$ROOT/apps/desktop/src-tauri/target/nekooffice-deckcraft-spike"
export CARGO_INCREMENTAL=0

# Fixed deckcraft cf4aeb0 with craft-libs c7f3ca30 (pinned in its Cargo.lock).
for crate in \
  deckcraft-geom deckcraft-color deckcraft-model deckcraft-anim deckcraft-format \
  deckcraft-text deckcraft-fonts deckcraft-pptx deckcraft-ppt \
  deckcraft-render deckcraft-pdf deckcraft-media deckcraft-engine; do
  cargo test --locked --offline --manifest-path "$DECKCRAFT/Cargo.toml" -p "$crate"
done
cargo run --locked --offline --manifest-path "$ROOT/spikes/nekooffice-deckcraft/Cargo.toml"
