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
CASES=$W/.work/coverage/cases
TRACES=$W/.work/coverage/traces
EV=$W/evidence/coverage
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

# New-operation traces (no seccomp filter) for syscall discovery.
run trace-viewinput "$EV/trace-viewinput.out" \
  "$PROBE" coverage "$WORKER" "$INST" "$FIX/docx" "$TRACES" hard4096 trace-viewinput viewinput hardened none /usr/bin/strace
run trace-media "$EV/trace-media.out" \
  "$PROBE" coverage "$WORKER" "$INST" "$FIX/docx" "$TRACES" hard4096 trace-media media hardened none /usr/bin/strace

# Positive/negative helper controls under the new allowlist filters.
for spec in none allow allow-eperm allow-clone allow-inet; do
  run probe-$spec "$EV/probe-$spec.out" \
    "$PROBE" probe "$WORKER" "$INST" "$FIX/docx" "$CHECK" "$CASES" hard4096 probe-$spec hardened $spec
done

# Existing lifecycle matrix under the extended allow-clone filter.
for f in docx xlsx pptx; do
  run lifecycle-$f-allow-clone "$EV/lifecycle-$f-allow-clone.out" \
    "$PROBE" lifecycle "$WORKER" "$INST" "$FIX/$f" "$CASES" hard4096 $f-allow-clone $f hardened allow-clone
done

# New coverage operations under allow-clone (font/cache redirected into /profile).
run coverage-viewinput-allow-clone "$EV/coverage-viewinput-allow-clone.out" \
  "$PROBE" coverage "$WORKER" "$INST" "$FIX/docx" "$CASES" hard4096 viewinput-allow-clone viewinput hardened allow-clone
run coverage-media-allow-clone "$EV/coverage-media-allow-clone.out" \
  "$PROBE" coverage "$WORKER" "$INST" "$FIX/docx" "$CASES" hard4096 media-allow-clone media hardened allow-clone

# Font/cache redirection negative control: baseline keeps HOME=/out (no redirect).
run coverage-viewinput-baseline "$EV/coverage-viewinput-baseline.out" \
  "$PROBE" coverage "$WORKER" "$INST" "$FIX/docx" "$CASES" hard4096 viewinput-baseline viewinput baseline none
