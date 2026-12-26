#!/usr/bin/env bash
# NKO-120 qualification-probe: /cache canonical, cgroup TasksMax, multi-session/health/backpressure.
# Spike-only; never touches product/docs or the three earlier probes.
set -u
W=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$W/../../../.." && pwd)
PB=$ROOT/references/nekooffice/elyoffice/engines/prebuilt
WORKER=$PB/worker-target/release/ely-lok-worker
INST=$PB/snapshot-ff46e5a6/engines/lo-src/instdir
FIXROOT=$PB/worker-sandbox-probe/fixtures
EV=$W/evidence
WORK=$W/.work
BIN=$WORK/bin
CASES=$WORK/cases
PROBE=$BIN/qualification_probe
CHECK=$BIN/hardening_check
rm -rf "$WORK"
mkdir -p "$BIN" "$CASES" "$EV"
rustc --edition=2024 -O -D warnings "$W/src/qualification_probe.rs" -o "$PROBE" || exit 1
rustc --edition=2024 -O -D warnings "$W/src/hardening_check.rs" -o "$CHECK" || exit 1
MAN=$EV/run-manifest.txt
: > "$MAN"
FAILS=0

run() {
  local name=$1 log=$2
  shift 2
  echo "CMD $name: $*" >> "$MAN"
  "$@" > "$log" 2>&1
  local rc=$?
  echo "RC $name=$rc log=$log" >> "$MAN"
  echo "$name rc=$rc"
  if [ "$rc" -ne 0 ]; then
    FAILS=$((FAILS + 1))
  fi
}

run_expected_fail() {
  local name=$1 log=$2 pattern1=$3 pattern2=$4 pattern3=$5 pattern4=$6
  shift 6
  echo "CMD $name: $*" >> "$MAN"
  "$@" > "$log" 2>&1
  local rc=$?
  echo "RC $name=$rc (expected non-zero) log=$log" >> "$MAN"
  local ok=1
  for pat in "$pattern1" "$pattern2" "$pattern3" "$pattern4"; do
    if ! grep -Fq "$pat" "$log"; then
      ok=0
      echo "EXPECTED_FAIL_MISS pattern=[$pat] log=$log" >> "$MAN"
    fi
  done
  echo "EXPECTED_FAIL_CHECK $name rc=$rc ok=$ok patterns=[$pattern1|$pattern2|$pattern3|$pattern4]" >> "$MAN"
  echo "$name rc=$rc expected_fail_ok=$ok"
  if [ "$rc" -eq 0 ] || [ "$ok" -ne 1 ]; then
    FAILS=$((FAILS + 1))
  fi
}

check_log() {
  local name=$1 log=$2
  shift 2
  local ok=1
  for pat in "$@"; do
    if ! grep -Fq "$pat" "$log"; then
      ok=0
      echo "CHECK_MISS $name pattern=[$pat] log=$log" >> "$MAN"
    fi
  done
  echo "CHECK $name ok=$ok patterns=$*" >> "$MAN"
  echo "CHECK $name ok=$ok"
  if [ "$ok" -ne 1 ]; then
    FAILS=$((FAILS + 1))
  fi
}

# Fixed artifact hashes (worker/libmergedlo/kernel-id/fixtures).
sha256sum "$WORKER" "$INST/program/libmergedlo.so" "$INST/program/ely-kernel-id" \
  "$FIXROOT/docx/input.docx" "$FIXROOT/xlsx/input.xlsx" "$FIXROOT/pptx/input.pptx" \
  > "$EV/fixed-hashes.out" 2>&1
prev_ifs=$IFS
IFS= read -r kernel_id_content < "$INST/program/ely-kernel-id"
IFS=$prev_ifs
printf '%s\n' "$kernel_id_content" > "$EV/kernel-id-content.out"

# 1. /cache canonical path: flags helper, three formats, media, all allow-clone/hardened.
run cache-helper "$EV/cache-helper.out" \
  "$PROBE" cache-helper "$WORKER" "$INST" "$FIXROOT/docx" "$CHECK" "$CASES" hard4096 cache-helper
check_log cache-helper "$EV/cache-helper.out" "CACHE_HELPER_OK" "exec_cache=err:13" "MOUNT /cache options=rw,nosuid,nodev,noexec"
run cache-docx "$EV/cache-docx.out" \
  "$PROBE" coverage "$WORKER" "$INST" "$FIXROOT/docx" "$CASES" hard4096 cache-docx cache-docx hardened allow-clone
check_log cache-docx "$EV/cache-docx.out" "COVERAGE_OK" 'xdg_cache=Some("/cache")' "canonical_cache_bytes=346176" "CACHE_MOUNT" "hardened=true"
if [ -f "$CASES/cache-docx/worker.seccomp.bpf" ]; then
  sha256sum "$CASES/cache-docx/worker.seccomp.bpf" > "$EV/filter-hash.out"
  check_log filter-hash "$EV/filter-hash.out" "0082c432edcd2f54ebd0309b42c7dbbbabb12249ac878fed646ebbe3bf7fa57e"
fi
run cache-xlsx "$EV/cache-xlsx.out" \
  "$PROBE" coverage "$WORKER" "$INST" "$FIXROOT/xlsx" "$CASES" hard4096 cache-xlsx cache-xlsx hardened allow-clone
check_log cache-xlsx "$EV/cache-xlsx.out" "COVERAGE_OK" 'xdg_cache=Some("/cache")' "canonical_cache_bytes=346176" "CACHE_MOUNT"
run cache-pptx "$EV/cache-pptx.out" \
  "$PROBE" coverage "$WORKER" "$INST" "$FIXROOT/pptx" "$CASES" hard4096 cache-pptx cache-pptx hardened allow-clone
check_log cache-pptx "$EV/cache-pptx.out" "COVERAGE_OK" 'xdg_cache=Some("/cache")' "canonical_cache_bytes=346176" "CACHE_MOUNT"
run cache-media "$EV/cache-media.out" \
  "$PROBE" coverage "$WORKER" "$INST" "$FIXROOT/docx" "$CASES" hard4096 cache-media cache-media hardened allow-clone
check_log cache-media "$EV/cache-media.out" "COVERAGE_OK" "MEDIA_OPS_OK" "image_objects=2" "canonical_cache_bytes=346176"

# 2. Multi-doc / session / idle / health, and slow-consumer backpressure.
run multi "$EV/multi.out" \
  "$PROBE" multi "$WORKER" "$INST" "$FIXROOT" "$CASES" hard4096 multi allow-clone
check_log multi "$EV/multi.out" "MULTI_OK" "MULTI_SESSION active_second_connect_ok=false" "MULTI_DOC" "IDLE_RELEASE" "HEALTH wait_no_reply=true"
run backpressure "$EV/backpressure.out" \
  "$PROBE" backpressure "$WORKER" "$INST" "$FIXROOT/docx" "$CASES" hard4096 backpressure allow-clone
check_log backpressure "$EV/backpressure.out" "BACKPRESSURE_OK" "sent=2048" "replies=2048/2048" "reply_tags={101: 2048}"

# 3. cgroup v2 / systemd user scope.
run cgroup-info-tasks32 "$EV/cgroup-info-tasks32.out" \
  systemd-run --user --scope --quiet -p TasksMax=32 -- /bin/sh -c \
  'echo CGROUP_INFO; cat /proc/self/cgroup; cg=$(cut -d: -f3 /proc/self/cgroup); echo PIDS_MAX=$(cat /sys/fs/cgroup$cg/pids.max); echo MEMORY_MAX=$(cat /sys/fs/cgroup$cg/memory.max)'
check_log cgroup-info-tasks32 "$EV/cgroup-info-tasks32.out" "PIDS_MAX=32"

run cgroup-docx-tasks32 "$EV/cgroup-docx-tasks32.out" \
  systemd-run --user --scope --quiet -p TasksMax=32 -- \
  "$PROBE" lifecycle "$WORKER" "$INST" "$FIXROOT/docx" "$CASES" hard4096 cgroup-docx-tasks32 docx hardened allow-clone
check_log cgroup-docx-tasks32 "$EV/cgroup-docx-tasks32.out" "FORMAT_OK" "WORKER_CGROUP"

# XLSX at TasksMax=32 reproducibly crashes (exit 139); expect fail-closed cleanup and record it.
run_expected_fail cgroup-xlsx-tasks32 "$EV/cgroup-xlsx-tasks32.out" \
  'code=139' 'token_left=[]' 'post_socket=false' 'post_temp=false' \
  systemd-run --user --scope --quiet -p TasksMax=32 -- \
  "$PROBE" lifecycle "$WORKER" "$INST" "$FIXROOT/xlsx" "$CASES" hard4096 cgroup-xlsx-tasks32 xlsx hardened allow-clone
if [ -f "$CASES/cgroup-xlsx-tasks32/worker.log" ]; then
  cp "$CASES/cgroup-xlsx-tasks32/worker.log" "$EV/cgroup-xlsx-tasks32-worker.log"
fi

run cgroup-xlsx-tasks40 "$EV/cgroup-xlsx-tasks40.out" \
  systemd-run --user --scope --quiet -p TasksMax=40 -- \
  "$PROBE" lifecycle "$WORKER" "$INST" "$FIXROOT/xlsx" "$CASES" hard4096 cgroup-xlsx-tasks40 xlsx hardened allow-clone
check_log cgroup-xlsx-tasks40 "$EV/cgroup-xlsx-tasks40.out" "FORMAT_OK"

run cgroup-xlsx-tasks64 "$EV/cgroup-xlsx-tasks64.out" \
  systemd-run --user --scope --quiet -p TasksMax=64 -- \
  "$PROBE" lifecycle "$WORKER" "$INST" "$FIXROOT/xlsx" "$CASES" hard4096 cgroup-xlsx-tasks64 xlsx hardened allow-clone
check_log cgroup-xlsx-tasks64 "$EV/cgroup-xlsx-tasks64.out" "FORMAT_OK"

run cgroup-pptx-tasks32 "$EV/cgroup-pptx-tasks32.out" \
  systemd-run --user --scope --quiet -p TasksMax=32 -- \
  "$PROBE" lifecycle "$WORKER" "$INST" "$FIXROOT/pptx" "$CASES" hard4096 cgroup-pptx-tasks32 pptx hardened allow-clone
check_log cgroup-pptx-tasks32 "$EV/cgroup-pptx-tasks32.out" "FORMAT_OK"

run cgroup-negative-tasks32 "$EV/cgroup-negative-tasks32.out" \
  systemd-run --user --scope --quiet -p TasksMax=32 -- "$CHECK" spawn-test 64
check_log cgroup-negative-tasks32 "$EV/cgroup-negative-tasks32.out" \
  "children_spawned=31" 'first_failure=Some((31, 11, "wouldblock"))' "threads_spawned=31"

run memorymax-info "$EV/memorymax-info.out" \
  systemd-run --user --scope --quiet -p TasksMax=64 -p MemoryMax=268435456 -- /bin/sh -c \
  'cg=$(cut -d: -f3 /proc/self/cgroup); echo PIDS_MAX=$(cat /sys/fs/cgroup$cg/pids.max); echo MEMORY_MAX=$(cat /sys/fs/cgroup$cg/memory.max); echo MEMORY_SWAP_MAX=$(cat /sys/fs/cgroup$cg/memory.swap.max 2>/dev/null || echo na)'
check_log memorymax-info "$EV/memorymax-info.out" "MEMORY_MAX=268435456"

# Optional/inconclusive MemoryMax pressure probe; recorded, not used as a pass gate.
run memorymax-pressure "$EV/memorymax-pressure.out" \
  systemd-run --user --scope --quiet -p MemoryMax=268435456 -- /bin/bash -c \
  'cg=$(cut -d: -f3 /proc/self/cgroup); python3 -c "b=bytearray(400*1024*1024); [b.__setitem__(i,1) for i in range(0,len(b),4096)]; print(\"py_ready\", flush=True); import time; time.sleep(2)" & p=$!; sleep 1; echo MEM_CUR_DURING=$(cat /sys/fs/cgroup$cg/memory.current 2>/dev/null || echo na); echo MEM_SWAP_DURING=$(cat /sys/fs/cgroup$cg/memory.swap.current 2>/dev/null || echo na); wait $p; echo PY_STATUS=$?'

# Cleanup / residual checks.
{
  echo "LEFTOVER_WORKERS:"
  ps -eo pid,ppid,args | grep -E 'ely-lok-worker.*lok-sec-' | grep -v grep || true
  echo "LEFTOVER_PROBE:"
  ps -eo pid,ppid,args | grep -E 'qualification_probe|hardening_check.*spawn-test' | grep -v grep || true
  echo "LEFTOVER_SYSTEMD_SCOPES:"
  systemctl --user list-units --type=scope --all --no-legend 2>/dev/null | grep -E 'run-p' | tail -10 || true
} > "$EV/cleanup-check.out" 2>&1
if grep -q 'ely-lok-worker.*lok-sec-' "$EV/cleanup-check.out" || grep -q 'hardening_check.*spawn-test' "$EV/cleanup-check.out"; then
  echo "LEFTOVER_RESIDUAL_FOUND" >> "$MAN"
  FAILS=$((FAILS + 1))
fi

{
  echo "PROBE_DIR_BYTES=$(du -sb "$W" | cut -f1)"
  echo "EVIDENCE_BYTES=$(du -sb "$EV" | cut -f1)"
  echo "CASES_BYTES=$(du -sb "$CASES" | cut -f1)"
  echo "WORK_BYTES=$(du -sb "$WORK" | cut -f1)"
} > "$EV/disk-delta.out"
# Remove the transient work/build/case directory after evidence capture.
rm -rf "$WORK"
if [ -e "$WORK" ]; then
  echo "CLEANUP_WORK_FAILED" >> "$MAN"
  FAILS=$((FAILS + 1))
fi
echo "CLEANUP_WORK_ABSENT=$(test ! -e "$WORK" && echo true || echo false)" >> "$MAN"
echo "CLEANUP_WORK_ABSENT=$(test ! -e "$WORK" && echo true || echo false)" >> "$EV/disk-delta.out"
echo "RUN_FAILS=$FAILS" >> "$MAN"
echo "RUN_FAILS=$FAILS"
[ "$FAILS" -eq 0 ]
