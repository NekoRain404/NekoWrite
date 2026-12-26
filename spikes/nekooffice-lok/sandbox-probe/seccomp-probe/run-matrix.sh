#!/usr/bin/env bash
set -u
W=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$W/../../../.." && pwd)
PB=$ROOT/references/nekooffice/elyoffice/engines/prebuilt
WORKER=$PB/worker-target/release/ely-lok-worker
INST=$PB/snapshot-ff46e5a6/engines/lo-src/instdir
FIX=$PB/worker-sandbox-probe/fixtures
PROBE=$W/.work/bin/seccomp_probe
CHECK=$W/.work/bin/syscall_check
CASES=$W/.work/cases
TRACES=$W/.work/traces
EV=$W/evidence
mkdir -p "$CASES" "$TRACES" "$EV" "$W/.work/bin"
rustc --edition=2024 -O -D warnings "$W/src/seccomp_probe.rs" -o "$PROBE" || exit 1
rustc --edition=2024 -O -D warnings "$W/src/syscall_check.rs" -o "$CHECK" || exit 1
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

for f in docx xlsx pptx; do
  run trace-$f "$EV/trace-$f.out" \
    "$PROBE" trace "$WORKER" "$INST" "$FIX/$f" /usr/bin/strace "$TRACES" hard4096 trace-$f $f hardened
done

for spec in none allow allow-eperm allow-clone allow-inet; do
  run probe-$spec "$EV/probe-$spec.out" \
    "$PROBE" probe "$WORKER" "$INST" "$FIX/docx" "$CHECK" "$CASES" hard4096 probe-$spec hardened $spec
done

run lifecycle-docx-hardened-none "$EV/lifecycle-docx-hardened-none.out" \
  "$PROBE" lifecycle "$WORKER" "$INST" "$FIX/docx" "$CASES" hard4096 docx-hardened-none docx hardened none
run lifecycle-docx-deny "$EV/lifecycle-docx-deny.out" \
  "$PROBE" lifecycle "$WORKER" "$INST" "$FIX/docx" "$CASES" hard4096 docx-deny docx hardened deny
for spec in allow allow-clone; do
  for f in docx xlsx pptx; do
    run lifecycle-$f-$spec "$EV/lifecycle-$f-$spec.out" \
      "$PROBE" lifecycle "$WORKER" "$INST" "$FIX/$f" "$CASES" hard4096 $f-$spec $f hardened $spec
  done
done
run lifecycle-docx-allow-eperm "$EV/lifecycle-docx-allow-eperm.out" \
  "$PROBE" lifecycle "$WORKER" "$INST" "$FIX/docx" "$CASES" hard4096 docx-allow-eperm docx hardened allow-eperm
