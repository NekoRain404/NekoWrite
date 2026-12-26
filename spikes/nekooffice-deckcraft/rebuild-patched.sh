#!/usr/bin/env bash
# Rebuild the ignored spikes/nekooffice-deckcraft/patched/ copy from the read-only pin
# archives (deckcraft cf4aeb02, craft-libs c7f3ca30) and the source patches in patches/.
# The two repositories under references/ are only read by `git archive`; nothing there changes.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SPIKE="$ROOT/spikes/nekooffice-deckcraft"
PATCHED="$SPIKE/patched"
DECKCRAFT_REV="cf4aeb02a34afd3d2a900f551ec5d454497c9920"
CRAFT_LIBS_REV="c7f3ca30aba60683533097983e3a3a18eace6348"

case "$PATCHED" in
  "$ROOT"/spikes/nekooffice-deckcraft/patched) ;;
  *) echo "refusing unexpected patched path: $PATCHED" >&2; exit 1 ;;
esac

rm -rf "$PATCHED/deckcraft" "$PATCHED/craft-libs" "$PATCHED/probe"
mkdir -p "$PATCHED/deckcraft" "$PATCHED/craft-libs"

git -C "$ROOT/references/nekooffice/deckcraft" archive "$DECKCRAFT_REV" | tar -x -C "$PATCHED/deckcraft"
git -C "$ROOT/references/nekooffice/craft-libs" archive "$CRAFT_LIBS_REV" | tar -x -C "$PATCHED/craft-libs"

patch -p1 -d "$PATCHED/craft-libs" < "$SPIKE/patches/craft-libs-loss-fixes.diff"
patch -p1 -d "$PATCHED/deckcraft" < "$SPIKE/patches/deckcraft-loss-fixes.diff"

# Local-build plumbing for the scratch copy only: point deckcraft's craft-libs dependencies
# (and the krilla patch) at the patched checkout, and keep only the UI-independent workspace
# members so the pinned offline cache is enough. The repository manifests and locks are untouched.
python3 - "$PATCHED" <<'PY'
import re
import sys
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
lines = deck.read_text().splitlines(keepends=True)
out = []
for line in lines:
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
           '"crates/render", "crates/pdf", "crates/pptx", "crates/ppt", "crates/format", "crates/anim", '
           '"crates/engine", "crates/media"]')
text = re.sub(r'^members = \[.*\]$', members, text, flags=re.M)
text = re.sub(r'^default-members = \[.*\]$', 'default-members = ' + members[len('members = '):], text, flags=re.M)
deck.write_text(text)
PY

# Scratch probe workspace (same probe sources as the spike, pointed at the patched crates,
# plus diagnostics for the patched fields). It stays under the ignored patched/ directory.
mkdir -p "$PATCHED/probe/src"
cp -R "$SPIKE/src/." "$PATCHED/probe/src/"
python3 - "$SPIKE" "$PATCHED" <<'PY'
import sys
from pathlib import Path

spike = Path(sys.argv[1])
patched = Path(sys.argv[2])
text = (spike / "Cargo.toml").read_text()
text = text.replace('../../references/nekooffice/deckcraft/', '../deckcraft/')
text = text.replace(
    'krilla = { git = "https://github.com/storytold/craft-libs", rev = "c7f3ca30aba60683533097983e3a3a18eace6348", version = "=0.8.2" }',
    'krilla = { path = "../craft-libs/vendor/krilla", version = "=0.8.2" }',
)
(patched / "probe" / "Cargo.toml").write_text(text)
PY
patch -p1 -d "$PATCHED/probe" < "$SPIKE/patches/patched-probe-diagnostics.diff"
cp "$SPIKE/Cargo.lock" "$PATCHED/probe/Cargo.lock"

echo "patched copy rebuilt at $PATCHED"
