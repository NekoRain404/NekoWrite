#!/usr/bin/env bash
# Reproduce the NKO-008 Wordcraft patched-kept validation entirely offline.
# The original fixed-revision evidence is left untouched; outputs go to
# evidence/patched-odt-kept/ (or NKO_WORDCRAFT_EVIDENCE_DIR).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SPIKE="$ROOT/spikes/nekooffice-wordcraft"
WORDCRAFT="$SPIKE/patched/wordcraft"
EVIDENCE="${NKO_WORDCRAFT_EVIDENCE_DIR:-$SPIKE/evidence/patched-odt-kept}"

# Rebuild the patched working copy from the pinned reference clone + tracked diff;
# the copy itself stays untracked (see .gitignore) to avoid vendoring upstream source.
if [ ! -f "$WORDCRAFT/Cargo.toml" ]; then
  mkdir -p "$WORDCRAFT"
  git -C "$ROOT/references/nekooffice/wordcraft" archive 03aa92e062aef3b340476a6aca43a7f24d775e37 |
    tar -x -C "$WORDCRAFT"
  patch -d "$WORDCRAFT" -p1 --quiet < "$SPIKE/patches/odt-kept-bridge.diff"
fi

export CARGO_HOME="$ROOT/references/nekooffice/.spike-wordcraft/cargo-home"
export CARGO_TARGET_DIR="$ROOT/apps/desktop/src-tauri/target/nekooffice-wordcraft-spike"
export CRAFT_I18N_DIR="$ROOT/references/nekooffice/.spike-wordcraft/craft-i18n"
export CARGO_INCREMENTAL=0
export NKO_WORDCRAFT_EVIDENCE_DIR="$EVIDENCE"

mkdir -p "$EVIDENCE"
LOG="$EVIDENCE/run-offline-patched.log"

{
  echo "### wordcraft-docx roundtrip:: (original baseline 72)"
  cargo test --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-docx --test it roundtrip::
  echo "### wordcraft-docx it (original baseline 470)"
  cargo test --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-docx --test it
  echo "### wordcraft-formats (original baseline 94 + 1 kept-bridge regression)"
  cargo test --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-formats
  echo "### wordcraft-docbin (original baseline 3 passed, 2 ignored)"
  cargo test --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-docbin
  echo "### wordcraft-validate (original baseline 352 + 606 + 4; 10 evidence_audit_tests need a git HEAD and are skipped in this .git-less copy)"
  cargo test --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-validate -- --skip evidence_audit_tests
  echo "### wordcraft-layout (original baseline 1219 + 8, 2 ignored)"
  cargo test --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-layout
  echo "### wordcraft-engine ODT empty-date refresh regression"
  cargo test --locked --offline --manifest-path "$WORDCRAFT/Cargo.toml" -p wordcraft-engine --test it date_fields::an_empty_odt_date_field_refreshes_on_open
  echo "### patched probe (external 10-samples + LO cross readback)"
  cargo run --locked --offline --manifest-path "$SPIKE/patched-probe/Cargo.toml"
} 2>&1 | tee "$LOG"
