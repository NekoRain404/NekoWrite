#!/usr/bin/env bash
# Verify pinned build outputs for the NKO-018 minimal bundle spike.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SPIKE_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$SPIKE_DIR/../.." && pwd)"
BASE="$REPO_ROOT/apps/desktop/src-tauri/target/nko018-tex"
MANIFEST="$SPIKE_DIR/bundle-files.tsv"
OUT="$BASE/evidence/artifact-verification.txt"

fail() { echo "VERIFY FAIL: $*" >&2; exit 1; }

check_sha() {
  local path="$1" expected="$2" actual
  [ -f "$path" ] || fail "missing $path"
  actual="$(sha256sum "$path" | cut -d' ' -f1)"
  [ "$actual" = "$expected" ] || fail "sha mismatch $path: expected $expected got $actual"
}

[ -f "$MANIFEST" ] || fail "missing manifest $MANIFEST"
[ "$(sha256sum "$MANIFEST" | cut -d' ' -f1)" = "a2ce33a6e2b4f9263ccf2331c8f7950d35110f9e01e0f9cacce1b2a7b9001a0a" ] \
  || fail "manifest sha mismatch"
[ "$(grep -c . "$MANIFEST")" -eq 153 ] || fail "manifest line count"

# Verify every directory-bundle payload file against the pinned manifest.
DIR_BUNDLE="$BASE/bundle/minimal-tex"
[ -d "$DIR_BUNDLE" ] || fail "missing directory bundle"
while IFS=$'\t' read -r hash src name; do
  [ -n "${name:-}" ] || continue
  actual="$(sha256sum "$DIR_BUNDLE/$name" | cut -d' ' -f1)"
  [ "$actual" = "$hash" ] || fail "payload sha mismatch $name"
done < "$MANIFEST"
[ "$(cat "$DIR_BUNDLE/SHA256SUM")" = "9848ad2ed3247f3c1d8a1dd5733bb710b7d34823fa9bcd028d3331bbdeccb2bd" ] \
  || fail "dir bundle digest mismatch"

check_sha "$BASE/bundle/nekooffice-minimal-tex.ttb" "932d46629df8aab45eaa5021324d5c1fb31fcabc140ab3767b73b90911032fb1"
FMT="$BASE/bundle/format-cache/formats/d2c1eb0a9e43bbf1ec3128802a489138e630c6023afe7c5e36ffebab761e601b-latex-33.fmt"
check_sha "$FMT" "90c30fb362eef3ae2b41095c347411fa00355cc097e8c90fcb1a0ff31657658a"

TTB_BYTES="$(stat -c%s "$BASE/bundle/nekooffice-minimal-tex.ttb")"
[ "$TTB_BYTES" -le $((300 * 1024 * 1024)) ] || fail "TTB over 300 MiB"

{
  echo "NKO-018 minimal bundle artifact verification"
  echo "manifest_sha256=$(sha256sum "$MANIFEST" | cut -d' ' -f1)"
  echo "payload_files=153"
  echo "dir_bundle_bytes=$(du -sb "$DIR_BUNDLE" | cut -f1)"
  echo "dir_bundle_digest=9848ad2ed3247f3c1d8a1dd5733bb710b7d34823fa9bcd028d3331bbdeccb2bd"
  echo "ttb_bundle_bytes=$TTB_BYTES ($(awk -v b="$TTB_BYTES" 'BEGIN{printf "%.2f", b/1048576}') MiB)"
  echo "ttb_sha256=$(sha256sum "$BASE/bundle/nekooffice-minimal-tex.ttb" | cut -d' ' -f1)"
  echo "format_cache_bytes=$(stat -c%s "$FMT")"
  echo "format_cache_sha256=$(sha256sum "$FMT" | cut -d' ' -f1)"
  echo "budget_300MiB_bytes=$((300 * 1024 * 1024))"
  echo "RESULT=OK"
} | tee "$OUT"
