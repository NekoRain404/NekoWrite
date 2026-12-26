#!/usr/bin/env bash
# Build the fixed minimal offline Tectonic bundle from the pinned manifest.
#
# Scope: spike evidence only. Writes under apps/desktop/src-tauri/target/nko018-tex.
# The manifest pins every TeX Live file by SHA-256 and source-relative path.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SPIKE_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$SPIKE_DIR/../.." && pwd)"
BASE="$REPO_ROOT/apps/desktop/src-tauri/target/nko018-tex"
FIXTURES="$SPIKE_DIR/fixtures"
MANIFEST="$SPIKE_DIR/bundle-files.tsv"
TEXMFDIST="${TEXMFDIST:-/usr/share/texmf-dist}"
BIN="${TECTONIC_BIN:-$BASE/bin/tectonic-0.17.0-x86_64-unknown-linux-musl}"

BUNDLE_DIR="$BASE/bundle/minimal-tex"
STAGE_DIR="$BASE/bundle/minimal-tex-ttb-stage"
TTB_OUT="$BASE/bundle/nekooffice-minimal-tex.ttb"
FORMAT_CACHE="$BASE/bundle/format-cache"
SPEC_DIR="$BASE/work/bundle-spec"
TTB_BUILD_DIR="$BASE/work/ttb-build"
FORMAT_BUILD_DIR="$BASE/work/format-build"
EVIDENCE="$BASE/evidence"

if [ ! -x "$BIN" ]; then
  echo "error: missing Tectonic 0.17.0 binary at $BIN" >&2
  exit 1
fi
if [ ! -f "$MANIFEST" ]; then
  echo "error: missing manifest $MANIFEST" >&2
  exit 1
fi

rm -rf "$BUNDLE_DIR" "$STAGE_DIR" "$SPEC_DIR" "$TTB_BUILD_DIR" "$FORMAT_BUILD_DIR" "$FORMAT_CACHE"
mkdir -p "$BUNDLE_DIR" "$STAGE_DIR" "$SPEC_DIR" "$FORMAT_BUILD_DIR" "$EVIDENCE"

copied=0
while IFS=$'\t' read -r hash src name; do
  [ -n "${name:-}" ] || continue
  dest="$BUNDLE_DIR/$name"
  if [ "${src#TECTONIC_INCLUDE:}" != "$src" ]; then
    # The format driver shipped by Tectonic's official texlive2024-0312 bundle.
    printf '\\input xelatex.ini\n' > "$dest"
  else
    source_file="$TEXMFDIST/$src"
    if [ ! -f "$source_file" ]; then
      echo "error: missing TeX Live source file $source_file for $name" >&2
      exit 1
    fi
    cp -L "$source_file" "$dest"
  fi
  actual="$(sha256sum "$dest" | cut -d' ' -f1)"
  if [ "$actual" != "$hash" ]; then
    echo "error: hash mismatch for $name: expected $hash got $actual" >&2
    exit 1
  fi
  cp -L "$dest" "$STAGE_DIR/$name"
  copied=$((copied + 1))
done < "$MANIFEST"

if [ "$copied" -ne "$(grep -c . "$MANIFEST")" ]; then
  echo "error: copied $copied files but manifest has $(grep -c . "$MANIFEST") lines" >&2
  exit 1
fi

# Directory-bundle integrity manifest: sorted per-file SHA-256, then digest the manifest.
(
  cd "$BUNDLE_DIR"
  while IFS=$'\t' read -r hash src name; do
    [ -n "${name:-}" ] || continue
    printf '%s  %s\n' "$hash" "$name"
  done < "$MANIFEST" | LC_ALL=C sort -k2
) > "$BUNDLE_DIR/FILELIST"
BUNDLE_DIGEST="$(sha256sum "$BUNDLE_DIR/FILELIST" | cut -d' ' -f1)"
printf '%s\n' "$BUNDLE_DIGEST" > "$BUNDLE_DIR/SHA256SUM"

# Native TTBv1 bundle. The stage tree excludes FILELIST/SHA256SUM so the bundle
# contains only payload files (directory bundles read the flat root).
{
  printf '[bundle]\n'
  printf 'name = "nekooffice-minimal-tex"\n'
  printf 'expected_hash = "d2c1eb0a9e43bbf1ec3128802a489138e630c6023afe7c5e36ffebab761e601b"\n'
  printf 'search_order = [{ input = "files" }]\n'
  printf 'ignore = []\n\n'
  printf '[inputs."files"]\n'
  printf 'source.dir.path = "%s"\n' "$STAGE_DIR"
  printf 'search_order = ["/"]\n'
} > "$SPEC_DIR/bundle.toml"

TECTONIC_CACHE_DIR="$BASE/work/ttb-create-cache" \
  "$BIN" -X bundle create --build-dir "$TTB_BUILD_DIR" "$SPEC_DIR/bundle.toml" v1 \
  > "$EVIDENCE/bundle-ttb-create.log" 2>&1
TTB_BUILT="$TTB_BUILD_DIR/nekooffice-minimal-tex/nekooffice-minimal-tex.ttb"
if [ ! -f "$TTB_BUILT" ]; then
  echo "error: tectonic bundle create did not produce $TTB_BUILT" >&2
  exit 1
fi
cp "$TTB_BUILT" "$TTB_OUT"

# Pre-generate the format cache for the TTB digest; it is mounted read-only in
# the sandbox. Tectonic tries create_dir_all(TECTONIC_CACHE_DIR/formats), so
# the /cache mount must contain an existing formats directory.
rm -rf "$FORMAT_BUILD_DIR" "$BASE/work/format-run"
mkdir -p "$FORMAT_BUILD_DIR" "$BASE/work/format-run/in" "$BASE/work/format-run/out"
cp "$FIXTURES/minimal/main.tex" "$BASE/work/format-run/in/main.tex"
(
  cd "$BASE/work/format-run/in"
  TECTONIC_CACHE_DIR="$FORMAT_BUILD_DIR" "$BIN" --untrusted --only-cached --keep-logs \
    -b "$TTB_OUT" -o "$BASE/work/format-run/out" main.tex \
    > "$EVIDENCE/format-build.log" 2>&1
)
mkdir -p "$FORMAT_CACHE"
cp -a "$FORMAT_BUILD_DIR/formats" "$FORMAT_CACHE/formats"
FMT_FILE="$(find "$FORMAT_CACHE/formats" -maxdepth 1 -type f | head -n 1)"
if [ -z "$FMT_FILE" ]; then
  echo "error: no format cache file was produced" >&2
  exit 1
fi

TTB_BYTES="$(stat -c%s "$TTB_OUT")"
DIR_BYTES="$(du -sb "$BUNDLE_DIR" | cut -f1)"
DIR_PAYLOAD_BYTES="$(find "$BUNDLE_DIR" -maxdepth 1 -type f ! -name FILELIST ! -name SHA256SUM -printf '%s\n' | awk '{s+=$1} END{print s}')"
FMT_BYTES="$(stat -c%s "$FMT_FILE")"
{
  echo "manifest=$MANIFEST"
  echo "manifest_sha256=$(sha256sum "$MANIFEST" | cut -d' ' -f1)"
  echo "payload_files=$copied"
  echo "dir_bundle=$BUNDLE_DIR"
  echo "dir_bundle_bytes=$DIR_BYTES"
  echo "dir_payload_bytes=$DIR_PAYLOAD_BYTES"
  echo "dir_bundle_digest=$BUNDLE_DIGEST"
  echo "ttb_bundle=$TTB_OUT"
  echo "ttb_bytes=$TTB_BYTES"
  echo "ttb_sha256=$(sha256sum "$TTB_OUT" | cut -d' ' -f1)"
  echo "format_cache=$FORMAT_CACHE"
  echo "format_cache_bytes=$FMT_BYTES"
  echo "format_cache_file=$(basename "$FMT_FILE")"
  echo "format_cache_sha256=$(sha256sum "$FMT_FILE" | cut -d' ' -f1)"
  echo "budget_bytes=$((300 * 1024 * 1024))"
} | tee "$EVIDENCE/bundle-build.txt"

if [ "$TTB_BYTES" -gt $((300 * 1024 * 1024)) ]; then
  echo "error: TTB bundle exceeds 300 MiB budget" >&2
  exit 1
fi

# Build intermediates are reproducible; keep only the final bundle artifacts.
rm -rf "$BASE/work" "$STAGE_DIR"
