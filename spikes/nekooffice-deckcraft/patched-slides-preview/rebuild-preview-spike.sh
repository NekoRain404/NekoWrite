#!/usr/bin/env bash
# Rebuild the isolated Slides preview patch tree from the recorded upstream archives and patches.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
OUT="$ROOT/spikes/nekooffice-deckcraft/patched-slides-preview"
BUILD="$OUT/build"
DECKCRAFT_REV="cf4aeb02a34afd3d2a900f551ec5d454497c9920"
CRAFT_LIBS_REV="c7f3ca30aba60683533097983e3a3a18eace6348"
case "$BUILD" in
  "$ROOT"/spikes/nekooffice-deckcraft/patched-slides-preview/build) ;;
  *) echo "refusing unexpected build path: $BUILD" >&2; exit 1 ;;
esac
rm -rf "$BUILD"
mkdir -p "$BUILD/deckcraft" "$BUILD/craft-libs"
git -C "$ROOT/references/nekooffice/deckcraft" archive "$DECKCRAFT_REV" | tar -x -C "$BUILD/deckcraft"
git -C "$ROOT/references/nekooffice/craft-libs" archive "$CRAFT_LIBS_REV" | tar -x -C "$BUILD/craft-libs"
patch -p1 -d "$BUILD/craft-libs" < "$OUT/patches/craft-libs-preview-limits.diff"
patch -p1 -d "$BUILD/deckcraft" < "$OUT/patches/deckcraft-render-fallible.diff"
patch -p1 -d "$BUILD/deckcraft" < "$OUT/patches/deckcraft-preview-limits.diff"
patch -p1 -d "$BUILD/deckcraft" < "$OUT/patches/deckcraft-isolated-fonts.diff"
cp "$OUT/.pristine/deckcraft/Cargo.lock" "$BUILD/deckcraft/Cargo.lock"
python3 - "$BUILD" <<'PY'
import re, sys
from pathlib import Path
patched = Path(sys.argv[1])
craft = patched / "craft-libs"
manifest = (craft / "Cargo.toml").read_text()
paths = {}
for line in manifest.splitlines():
    m = re.match(r'^([a-zA-Z0-9_-]+)\s*=\s*\{\s*path\s*=\s*"([^"]+)"', line)
    if m:
        paths[m.group(1)] = m.group(2)
deck = patched / "deckcraft" / "Cargo.toml"
out = []
for line in deck.read_text().splitlines(keepends=True):
    m = re.match(r'^([a-zA-Z0-9_-]+)\s*=\s*\{.*https://github\.com/storytold/craft-libs.*\}\s*$', line)
    if m and m.group(1) in paths:
        name = m.group(1)
        rest = re.sub(r'git\s*=\s*"https://github\.com/storytold/craft-libs",\s*', '', line, count=1)
        rest = re.sub(r'rev\s*=\s*"[0-9a-f]+",\s*', '', rest, count=1)
        rest = re.sub(r'version\s*=\s*"(?:=|)[^"]*",\s*', '', rest, count=1)
        rest = rest.replace('{ ', '{ path = "../craft-libs/%s", ' % paths[name], 1)
        out.append(rest)
    elif line.strip().startswith('krilla = { git = "https://github.com/storytold/craft-libs"'):
        out.append('krilla = { path = "../craft-libs/vendor/krilla", version = "=0.8.2" }\n')
    else:
        out.append(line)
text = ''.join(out)
members = ('members = ["crates/geom", "crates/color", "crates/model", "crates/fonts", "crates/text", '
           '"crates/render", "crates/pptx", "crates/anim"]')
text = re.sub(r'^members = \[.*\]$', members, text, flags=re.M)
text = re.sub(r'^default-members = \[.*\]$', 'default-members = ' + members[len('members = '):], text, flags=re.M)
deck.write_text(text)
PY
echo "rebuilt $BUILD"
