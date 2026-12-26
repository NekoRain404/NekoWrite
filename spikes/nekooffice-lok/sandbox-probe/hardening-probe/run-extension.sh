#!/usr/bin/env bash
# NKO-120 hardening extension matrix: media-in-worker, timeout/tree cleanup,
# /in noexec + fontconfig profile cache. Run from worker-hardening-probe/.
set -u
W=$PWD
PB=$(dirname "$W")
WORKER=$PB/worker-target/release/ely-lok-worker
INST=$PB/snapshot-ff46e5a6/engines/lo-src/instdir
FIX=$PB/worker-sandbox-probe/fixtures/docx
WBIN=$W/bin
OUT=$W/results/extension
MAN=$OUT/run-manifest-extension.txt
FAILS=0
mkdir -p "$OUT"
: > "$MAN"

run() {
  local name=$1
  shift
  local log=$1
  shift
  echo "CMD $name: $*" >> "$MAN"
  "$@" > "$log" 2>&1
  local rc=$?
  echo "RC $name=$rc log=$log" >> "$MAN"
  echo "$name rc=$rc"
  if [ "$rc" -ne 0 ]; then
    FAILS=$((FAILS + 1))
  fi
}

run helper-baseline-in "$OUT/helper-baseline-in.out" \
  "$WBIN/hardening_probe" helper "$WORKER" "$INST" "$FIX" "$WBIN/hardening_check" "$OUT" hard4096 helper-baseline-in baseline
run helper-hardened-in "$OUT/helper-hardened-in.out" \
  "$WBIN/hardening_probe" helper "$WORKER" "$INST" "$FIX" "$WBIN/hardening_check" "$OUT" hard4096 helper-hardened-in hardened
run docx-baseline-cache "$OUT/docx-baseline-cache.out" \
  "$WBIN/hardening_probe" format "$WORKER" "$INST" "$FIX" "$OUT" hard4096 docx-baseline-cache docx baseline
run docx-hardened-cache "$OUT/docx-hardened-cache.out" \
  "$WBIN/hardening_probe" format "$WORKER" "$INST" "$FIX" "$OUT" hard4096 docx-hardened-cache docx hardened
run xlsx-hardened "$OUT/xlsx-hardened.out" \
  "$WBIN/hardening_probe" format "$WORKER" "$INST" "$PB/worker-sandbox-probe/fixtures/xlsx" "$OUT" hard4096 xlsx-hardened-ext xlsx hardened
run pptx-hardened "$OUT/pptx-hardened.out" \
  "$WBIN/hardening_probe" format "$WORKER" "$INST" "$PB/worker-sandbox-probe/fixtures/pptx" "$OUT" hard4096 pptx-hardened-ext pptx hardened
run media-hardened "$OUT/media-hardened.out" \
  "$WBIN/hardening_probe" media "$WORKER" "$INST" "$OUT" hard4096 hardened
run media-direct "$OUT/media-direct.out" \
  "$WBIN/hardening_probe" media "$WORKER" "$INST" "$OUT" hard4096 direct
run timeout-hardened "$OUT/timeout-hardened.out" \
  "$WBIN/hardening_probe" timeout "$WORKER" "$INST" "$FIX" "$WBIN/hardening_check" "$OUT" hard4096 hardened
run teardown-hardened "$OUT/teardown-hardened.out" \
  "$WBIN/hardening_probe" teardown "$WORKER" "$INST" "$FIX" "$OUT" hardened
run media-verify "$OUT/media-verify.out" \
  python3 "$W/verify-media.py" "$OUT"
echo "EXTENSION_FAILS=$FAILS" | tee -a "$MAN"
[ "$FAILS" -eq 0 ]
