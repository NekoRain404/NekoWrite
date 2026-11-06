#!/usr/bin/env bash
set -euo pipefail

# Publish the portable Linux executable from a release build. There is one
# edition: the ACP-only build discovers the user's own agents from PATH and
# carries no engine beside the application.
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
VERSION="$(node -p "require('./apps/desktop/src-tauri/tauri.conf.json').version")"
BIN="${BIN:-$ROOT/apps/desktop/src-tauri/target/release/nekowite}"
OUT="$ROOT/release"
DEST="$OUT/nekowite_${VERSION}_x64"

[ -x "$BIN" ] || { echo "FAIL: executable not found: $BIN" >&2; exit 1; }
mkdir -p "$OUT"

staged="$(mktemp "$OUT/.nekowite-publish.XXXXXX")"
if ! cp -p "$BIN" "$staged"; then
  rm -f "$staged"
  exit 1
fi
mv -f "$staged" "$DEST"
sha256sum "$DEST"
echo "Published ACP edition: $DEST"
