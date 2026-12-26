#!/usr/bin/env bash
set -u
W=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$W/../../../.." && pwd)
PB=$ROOT/references/nekooffice/elyoffice/engines/prebuilt
WORKER=$PB/worker-target/release/ely-lok-worker
INST=$PB/snapshot-ff46e5a6/engines/lo-src/instdir
FIX=$PB/worker-sandbox-probe/fixtures/docx
LIMITS=${LIMITS:-hard4096}
BIN=$W/.work/bin/peer_probe
CASES=$W/.work/cases
EV=$W/evidence
mkdir -p "$W/.work/bin" "$CASES" "$EV"
rustc --edition=2024 -O -D warnings "$W/src/peer_probe.rs" -o "$BIN" || exit 1
MAN=$EV/run-manifest.txt
: > "$MAN"
run() {
  local name=$1
  local log=$2
  shift 2
  echo "CMD $name: $*" >> "$MAN"
  "$@" > "$log" 2>&1
  local rc=$?
  echo "RC $name=$rc log=$log" >> "$MAN"
  echo "$name rc=$rc"
}
run positive "$EV/positive.out" \
  "$BIN" positive "$WORKER" "$INST" "$FIX" "$CASES" "$LIMITS" positive
run client-check "$EV/client-check.out" \
  "$BIN" client-check "$WORKER" "$INST" "$FIX" "$CASES" "$LIMITS" client-check
run negatives "$EV/negatives.out" \
  "$BIN" negatives "$WORKER" "$INST" "$FIX" "$CASES" "$LIMITS" negatives
