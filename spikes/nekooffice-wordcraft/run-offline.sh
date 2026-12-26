#!/usr/bin/env bash
# Reproduce the NKO-008 Wordcraft probe entirely offline with a repo-local Cargo home.
# Requires the pinned cache (references/nekooffice/.spike-wordcraft) to be populated.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
WORDCRAFT="$ROOT/references/nekooffice/wordcraft"

export CARGO_HOME="$ROOT/references/nekooffice/.spike-wordcraft/cargo-home"
export CARGO_TARGET_DIR="$ROOT/apps/desktop/src-tauri/target/nekooffice-wordcraft-spike"
export CRAFT_I18N_DIR="$ROOT/references/nekooffice/.spike-wordcraft/craft-i18n"
export CARGO_INCREMENTAL=0

# Fixed wordcraft 03aa92e with craft-libs c09cc994 (pinned in its Cargo.lock).
cargo test --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-docx --test it roundtrip::
cargo test --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-docx --test it
cargo test --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-formats
cargo test --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-docbin
cargo test --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-validate
cargo test --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-layout
cargo build --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-cli
cargo run --locked --offline --manifest-path "$ROOT/spikes/nekooffice-wordcraft/Cargo.toml"
