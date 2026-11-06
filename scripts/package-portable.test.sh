#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mkdir -p "$ROOT/target"
FIXTURE="$(mktemp -d "$ROOT/target/package-portable-test.XXXXXX")"
trap 'rm -rf "$FIXTURE"' EXIT

mkdir -p "$FIXTURE/scripts" "$FIXTURE/apps/desktop/src-tauri/target/release"
cp "$ROOT/scripts/package-portable.sh" "$FIXTURE/scripts/package-portable.sh"
printf '{"version":"1.2.3"}\n' > "$FIXTURE/apps/desktop/src-tauri/tauri.conf.json"
printf '#!/usr/bin/env bash\nexit 0\n' > "$FIXTURE/apps/desktop/src-tauri/target/release/nekowite"
chmod +x "$FIXTURE/apps/desktop/src-tauri/target/release/nekowite"
# A stale engine left in the build tree must never be picked up by the ACP-only edition.
printf '#!/usr/bin/env bash\nexit 0\n' > "$FIXTURE/apps/desktop/src-tauri/target/release/opencode"
chmod +x "$FIXTURE/apps/desktop/src-tauri/target/release/opencode"

"$FIXTURE/scripts/package-portable.sh"
ARTIFACT="$FIXTURE/release/nekowite_1.2.3_x64"
test -f "$ARTIFACT" || { echo 'FAIL: portable artifact is not a file' >&2; exit 1; }
test -x "$ARTIFACT" || { echo 'FAIL: portable artifact is not executable' >&2; exit 1; }
test ! -d "$ARTIFACT" || { echo 'FAIL: portable artifact is a directory' >&2; exit 1; }
test ! -e "$FIXTURE/release/opencode" || { echo 'FAIL: portable edition shipped OpenCode' >&2; exit 1; }
test ! -e "$FIXTURE/release/nekowite-acp_1.2.3_x64-standalone" || {
  echo 'FAIL: the retired ACP standalone name is still published' >&2; exit 1;
}
echo 'PASS: the single portable edition is a standalone executable without OpenCode'
