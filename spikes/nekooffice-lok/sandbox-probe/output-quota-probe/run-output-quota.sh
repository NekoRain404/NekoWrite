#!/usr/bin/env bash
# NKO-120 output-quota / FSIZE partial-output / output-claim boundary spike.
# Spike-only; reuses qualification-probe hardened supervisor modules (copied
# read-only) and never touches product/docs/other spikes.
set -u
W=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$W/../../../.." && pwd)
PB=$ROOT/references/nekooffice/elyoffice/engines/prebuilt
WORKER=$PB/worker-target/release/ely-lok-worker
INST=$PB/snapshot-ff46e5a6/engines/lo-src/instdir
FIXROOT=$PB/worker-sandbox-probe/fixtures
TARGET=$ROOT/apps/desktop/src-tauri/target/nko-lok-output-quota-probe
BIN=$TARGET/bin
PROBE=$BIN/output_quota_probe
EV=$W/evidence
WORK=$W/.work
CASES=$WORK/cases
mkdir -p "$BIN" "$EV"
rm -rf "$WORK"
mkdir -p "$WORK" "$CASES"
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

run_fail() {
  local name=$1 log=$2
  shift 2
  echo "CMD $name: $*" >> "$MAN"
  "$@" > "$log" 2>&1
  local rc=$?
  echo "RC $name=$rc (expected non-zero) log=$log" >> "$MAN"
  echo "$name rc=$rc (expected non-zero)"
  if [ "$rc" -eq 0 ]; then
    echo "EXPECTED_FAIL_GOT_ZERO $name" >> "$MAN"
    FAILS=$((FAILS + 1))
  fi
}

check_log() {
  local name=$1 log=$2
  shift 2
  local ok=1
  for pat in "$@"; do
    if ! grep -Fq -- "$pat" "$log"; then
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

# Fixed artifact hashes (must not change).
sha256sum "$WORKER" "$INST/program/libmergedlo.so" "$INST/program/ely-kernel-id" \
  "$FIXROOT/docx/input.docx" "$FIXROOT/xlsx/input.xlsx" "$FIXROOT/pptx/input.pptx" \
  > "$EV/fixed-hashes.out" 2>&1
prev_ifs=$IFS
IFS= read -r kernel_id_content < "$INST/program/ely-kernel-id"
IFS=$prev_ifs
printf '%s\n' "$kernel_id_content" > "$EV/kernel-id-content.out"
check_log fixed-hashes "$EV/fixed-hashes.out" \
  "29e40c9ccf714e5df8c5628305e502834cb0cbfb1760ff5c9238173e2b1585ee" \
  "9fcb878830e604803eec31d320c5cf712e263186332c2cfbe2249a3e0eeb395d" \
  "196a962c80d200e264bfb9e2cb742076f3600e80f5f78a130d5f99f67f425922" \
  "755d23d7481ca5e78900e31b0b5cdf829599240665cd111c8527b285ac6cbb9e" \
  "8a78b75275834a9f475015a943efcc265614e9a019bd95950d6020504d326723" \
  "8d182eae8a01b57b7a37045d513166ac250d14459fe05d4b1864b77a6f8b6912"
check_log kernel-id-content "$EV/kernel-id-content.out" \
  "6057ad265a11ebe27d9f84f0cbbad871646e70007fc5fcc9b9993fe04c7d47c4"
if [ "$FAILS" -ne 0 ]; then
  echo "FIXED_HASH_CHECK_FAILED" >> "$MAN"
  echo "RUN_FAILS=$FAILS" >> "$MAN"
  echo "fixed-hash check failed"
  exit 1
fi
echo "FIXED_HASHES_OK" >> "$MAN"

# Build the probe into the ignored target directory.
echo "CMD build: rustc --edition=2024 -O -D warnings $W/src/output_quota_probe.rs -o $PROBE" >> "$MAN"
rustc --edition=2024 -O -D warnings "$W/src/output_quota_probe.rs" -o "$PROBE" > "$EV/build.out" 2>&1
BUILD_RC=$?
echo "RC build=$BUILD_RC log=$EV/build.out" >> "$MAN"
echo "build rc=$BUILD_RC"
if [ "$BUILD_RC" -ne 0 ]; then
  FAILS=$((FAILS + 1))
  echo "RUN_FAILS=$FAILS" >> "$MAN"
  exit 1
fi

# 1. Deterministic scan_out / claim / publish selftest (no worker).
run quota-selftest "$EV/quota-selftest.out" \
  "$PROBE" quota-selftest "$WORK/selftest"
check_log quota-selftest "$EV/quota-selftest.out" \
  "SCAN_SELFTEST_OK cases=22" \
  "SCAN_SELFTEST_CLEANED root_exists=false" \
  "SCAN_CASE label=empty file_count=0 total_bytes=0 dir_count=0 accepted=true" \
  "SCAN_CASE label=mixed file_count=3 total_bytes=30 dir_count=1 max_files=4 max_total_bytes=31 accepted=true" \
  "SCAN_CASE label=exact_cap file_count=3 total_bytes=30 max_files=3 max_total_bytes=30 accepted=true" \
  "SCAN_CASE label=bytes_reject file_count=3 total_bytes=30 max_files=4 max_total_bytes=29 exceeded_files=false exceeded_bytes=true accepted=false" \
  "SCAN_CASE label=files_reject file_count=3 total_bytes=30 max_files=2 max_total_bytes=31 exceeded_files=true exceeded_bytes=false accepted=false" \
  "SCAN_CASE label=symlink_file kind=symlink rel=link fail_closed=true" \
  "SCAN_CASE label=symlink_dangling kind=symlink rel=dangling fail_closed=true" \
  "SCAN_CASE label=symlink_root kind=symlink rel=. fail_closed=true" \
  "SCAN_CASE label=nonregular kind=non_regular rel=s.sock fail_closed=true" \
  "SCAN_CASE label=unreadable_dir kind=unreadable rel=secret fail_closed=true" \
  "SCAN_CASE label=unreadable_file kind=unreadable rel=locked fail_closed=true" \
  "SCAN_CASE label=missing kind=missing rel=. fail_closed=true" \
  "SCAN_CASE label=not_dir kind=not_dir rel=. fail_closed=true" \
  "SCAN_CASE label=claim_accept decision=accept files=3 bytes=30" \
  "SCAN_CASE label=claim_worker_exit_reject decision=reject reason=worker_exit_not_success" \
  "SCAN_CASE label=claim_save_refused_reject decision=reject reason=save_reply_not_ok" \
  "SCAN_CASE label=claim_incomplete_reject decision=reject reason=output_incomplete_or_invalid" \
  "SCAN_CASE label=claim_scan_error_reject decision=reject reason=scan_fail_closed:symlink rel=link" \
  "SCAN_CASE label=claim_quota_bytes_reject decision=reject reason=quota_bytes_exceeded" \
  "SCAN_CASE label=claim_quota_files_reject decision=reject reason=quota_files_exceeded" \
  "SCAN_CASE label=publish_reject copied_bytes=0 publish_exists=false published_files=0" \
  "SCAN_CASE label=publish_accept copied_bytes=30 file_count=3 total_bytes=30 accepted=true"

# 2. Baseline /out facts + quota three-state check, DOCX/XLSX/PPTX with edit
#    and EXPORT_PDF under hardened supervisor + hard4096.
for fmt in docx xlsx pptx; do
  run "baseline-$fmt" "$EV/baseline-$fmt.out" \
    "$PROBE" baseline "$WORKER" "$INST" "$FIXROOT/$fmt" "$CASES" hard4096 "oq-baseline-$fmt" "$fmt" 1
  check_log "baseline-$fmt" "$EV/baseline-$fmt.out" \
    "BASELINE_LAUNCH case=oq-baseline-$fmt format=$fmt limits=hard4096 ready_ok=true" \
    "HANDSHAKE kernel_id=$kernel_id_content" \
    "FILTER spec=AllowClone bytes=1216 insns=152" \
    "WORKER_CHECK case=oq-baseline-$fmt format=$fmt limits=hard4096 phase=HELLO pid=" \
    "seccomp=2 filters=1 nnp=1 caps_zero=true" \
    "WORKER_LIMITS case=oq-baseline-$fmt format=$fmt limits=hard4096 phase=HELLO pid=" \
    "fsize=8388608:8388608" \
    "SAVE format=$fmt" \
    "zip_complete=true" \
    "EDIT_MARKER case=oq-baseline-$fmt format=$fmt saved_marker_present=true" \
    "EXPORT_PDF guest=/out/export.pdf" \
    "complete=true" \
    "OUT_INFO baseline label=oq-baseline-$fmt" \
    "out_cache_exists=false" \
    "OUT_SCAN baseline label=oq-baseline-$fmt file_count=2" \
    "accepted=true" \
    "OUT_FILE baseline label=oq-baseline-$fmt rel=saved.$fmt" \
    "OUT_FILE baseline label=oq-baseline-$fmt rel=export.pdf" \
    "mode=0o0644 uid=1000 gid=1000 xattr=none" \
    "RESULT case=oq-baseline-$fmt format=$fmt limits=hard4096 status=code=0" \
    "CLEANUP oq-baseline-$fmt token_pids=[] socket_exists=false temp_exists=false" \
    "QUOTA_SCAN label=sufficient case=oq-baseline-$fmt format=$fmt" \
    "CLAIM_DECISION label=sufficient case=oq-baseline-$fmt format=$fmt accept files=2" \
    "QUOTA_SCAN label=bytes_over_reject case=oq-baseline-$fmt format=$fmt" \
    "exceeded_files=false exceeded_bytes=true accepted=false" \
    "CLAIM_DECISION label=bytes_over_reject case=oq-baseline-$fmt format=$fmt reject reason=quota_bytes_exceeded" \
    "PUBLISH_MODEL label=bytes_over_reject case=oq-baseline-$fmt format=$fmt accepted=false copied_bytes=0 publish_dir_exists=false publish_entries=0" \
    "QUOTA_SCAN label=files_over_reject case=oq-baseline-$fmt format=$fmt" \
    "exceeded_files=true exceeded_bytes=false accepted=false" \
    "CLAIM_DECISION label=files_over_reject case=oq-baseline-$fmt format=$fmt reject reason=quota_files_exceeded" \
    "PUBLISH_MODEL label=files_over_reject case=oq-baseline-$fmt format=$fmt accepted=false copied_bytes=0 publish_dir_exists=false publish_entries=0" \
    "QUOTA_REJECT_COPY case=oq-baseline-$fmt format=$fmt" \
    "accepted=false publish_copied_bytes=0 publish_entries=0" \
    "UNCLAIMED_CLEANUP probe_only=true case=oq-baseline-$fmt format=$fmt" \
    "post_exists=false" \
    "ORIGINAL_OUT_KEPT case=oq-baseline-$fmt format=$fmt" \
    "accepted=true" \
    "BASELINE_OK case=oq-baseline-$fmt format=$fmt files=2"
done

if [ -f "$CASES/oq-baseline-docx/worker.seccomp.bpf" ]; then
  sha256sum "$CASES/oq-baseline-docx/worker.seccomp.bpf" > "$EV/filter-hash.out"
  check_log filter-hash "$EV/filter-hash.out" \
    "0082c432edcd2f54ebd0309b42c7dbbbabb12249ac878fed646ebbe3bf7fa57e"
else
  echo "FILTER_BPF_MISSING" >> "$MAN"
  FAILS=$((FAILS + 1))
fi

# 3. FSIZE overrun: too-small limits kill the worker early (Signal 25), a
#    feasible minimum is bounded (75000 fails / 80000 succeeds), and PPTX at
#    100000 leaves a partial tmp file + crash while 120000 is a clean refused
#    save and 140000 is the boundary positive control.
run_fail fsize-docx-1024 "$EV/fsize-docx-1024.out" \
  "$PROBE" fsize "$WORKER" "$INST" "$FIXROOT/docx" "$CASES" hard4096-fsize=1024 oq-fsize-docx-1024 docx
check_log fsize-docx-1024 "$EV/fsize-docx-1024.out" \
  "FSIZE_LAUNCH case=oq-fsize-docx-1024 format=docx limits=hard4096-fsize=1024 ready_ok=true" \
  "HANDSHAKE kernel_id=$kernel_id_content" \
  "WORKER_LIMITS case=oq-fsize-docx-1024 format=docx limits=hard4096-fsize=1024 phase=HELLO pid=" \
  "fsize=1024:1024" \
  "LOG_MARKERS oq-fsize-docx-1024" \
  "Signal 25" \
  "OUT_SCAN fsize label=oq-fsize-docx-1024 file_count=0 total_bytes=0" \
  "FAIL oq-fsize-docx-1024 error=worker closed its output exit=Ok(\"code=139\") token_left=[] pre_socket=false pre_temp=true post_socket=false post_temp=false"

run_fail fsize-docx-2048 "$EV/fsize-docx-2048.out" \
  "$PROBE" fsize "$WORKER" "$INST" "$FIXROOT/docx" "$CASES" hard4096-fsize=2048 oq-fsize-docx-2048 docx
check_log fsize-docx-2048 "$EV/fsize-docx-2048.out" \
  "FSIZE_LAUNCH case=oq-fsize-docx-2048 format=docx limits=hard4096-fsize=2048 ready_ok=true" \
  "HANDSHAKE kernel_id=$kernel_id_content" \
  "WORKER_LIMITS case=oq-fsize-docx-2048 format=docx limits=hard4096-fsize=2048 phase=HELLO pid=" \
  "fsize=2048:2048" \
  "LOG_MARKERS oq-fsize-docx-2048" \
  "Signal 25" \
  "OUT_SCAN fsize label=oq-fsize-docx-2048 file_count=0 total_bytes=0" \
  "FAIL oq-fsize-docx-2048 error=worker closed its output exit=Ok(\"code=139\") token_left=[] pre_socket=false pre_temp=true post_socket=false post_temp=false"

run_fail fsize-docx-75000 "$EV/fsize-docx-75000.out" \
  "$PROBE" fsize "$WORKER" "$INST" "$FIXROOT/docx" "$CASES" hard4096-fsize=75000 oq-fsize-docx-75000 docx
check_log fsize-docx-75000 "$EV/fsize-docx-75000.out" \
  "FSIZE_LAUNCH case=oq-fsize-docx-75000 format=docx limits=hard4096-fsize=75000 ready_ok=true" \
  "HANDSHAKE kernel_id=$kernel_id_content" \
  "LOG_MARKERS oq-fsize-docx-75000" \
  "Signal 25" \
  "OUT_SCAN fsize label=oq-fsize-docx-75000 file_count=0 total_bytes=0" \
  "FAIL oq-fsize-docx-75000 error=worker closed its output exit=Ok(\"code=139\") token_left=[] pre_socket=false pre_temp=true post_socket=false post_temp=false"

run fsize-docx-80000 "$EV/fsize-docx-80000.out" \
  "$PROBE" fsize "$WORKER" "$INST" "$FIXROOT/docx" "$CASES" hard4096-fsize=80000 oq-fsize-docx-80000 docx
check_log fsize-docx-80000 "$EV/fsize-docx-80000.out" \
  "FSIZE_LAUNCH case=oq-fsize-docx-80000 format=docx limits=hard4096-fsize=80000 ready_ok=true" \
  "HANDSHAKE kernel_id=$kernel_id_content" \
  "BUILD_ID" \
  "SAVE_REPLY case=oq-fsize-docx-80000 format=docx limits=hard4096-fsize=80000 ok=true" \
  "FSIZE_OUTPUT case=oq-fsize-docx-80000 format=docx limits=hard4096-fsize=80000 present=true" \
  "zip_complete=true" \
  "FSIZE_STOP case=oq-fsize-docx-80000 format=docx limits=hard4096-fsize=80000 status=code=0 token_left=[] clean=true" \
  "OUT_SCAN fsize label=oq-fsize-docx-80000 file_count=1" \
  "CLAIM_DECISION label=oq-fsize-docx-80000 case=oq-fsize-docx-80000 format=docx accept files=1" \
  "PUBLISH_MODEL label=oq-fsize-docx-80000 case=oq-fsize-docx-80000 format=docx limits=hard4096-fsize=80000 accepted=true" \
  "FSIZE_OK case=oq-fsize-docx-80000 format=docx limits=hard4096-fsize=80000"

run fsize-docx-262144 "$EV/fsize-docx-262144.out" \
  "$PROBE" fsize "$WORKER" "$INST" "$FIXROOT/docx" "$CASES" hard4096-fsize=262144 oq-fsize-docx-262144 docx
check_log fsize-docx-262144 "$EV/fsize-docx-262144.out" \
  "FSIZE_LAUNCH case=oq-fsize-docx-262144 format=docx limits=hard4096-fsize=262144 ready_ok=true" \
  "HANDSHAKE kernel_id=$kernel_id_content" \
  "SAVE_REPLY case=oq-fsize-docx-262144 format=docx limits=hard4096-fsize=262144 ok=true" \
  "FSIZE_OUTPUT case=oq-fsize-docx-262144 format=docx limits=hard4096-fsize=262144 present=true" \
  "zip_complete=true" \
  "FSIZE_STOP case=oq-fsize-docx-262144 format=docx limits=hard4096-fsize=262144 status=code=0 token_left=[] clean=true" \
  "OUT_SCAN fsize label=oq-fsize-docx-262144 file_count=1" \
  "CLAIM_DECISION label=oq-fsize-docx-262144 case=oq-fsize-docx-262144 format=docx accept files=1" \
  "FSIZE_OK case=oq-fsize-docx-262144 format=docx limits=hard4096-fsize=262144"

run_fail fsize-pptx-100000 "$EV/fsize-pptx-100000.out" \
  "$PROBE" fsize "$WORKER" "$INST" "$FIXROOT/pptx" "$CASES" hard4096-fsize=100000 oq-fsize-pptx-100000 pptx
check_log fsize-pptx-100000 "$EV/fsize-pptx-100000.out" \
  "FSIZE_LAUNCH case=oq-fsize-pptx-100000 format=pptx limits=hard4096-fsize=100000 ready_ok=true" \
  "HANDSHAKE kernel_id=$kernel_id_content" \
  "EDIT format=pptx command=notes.set" \
  "SAVE_REPLY case=oq-fsize-pptx-100000 format=pptx limits=hard4096-fsize=100000 ok=false io_error=worker closed its output" \
  "FSIZE_OUTPUT case=oq-fsize-pptx-100000 format=pptx limits=hard4096-fsize=100000 present=false bytes=0" \
  "STOP_CLEANUP oq-fsize-pptx-100000 status=code=139 token_left=[] pre_socket=false pre_temp=true post_socket=false post_temp=false" \
  "FSIZE_STOP case=oq-fsize-pptx-100000 format=pptx limits=hard4096-fsize=100000 status=code=139 token_left=[] clean=true" \
  "LOG_MARKERS oq-fsize-pptx-100000" \
  "NotConnectedException" \
  "OUT_SCAN fsize label=oq-fsize-pptx-100000 file_count=1 total_bytes=0 dir_count=0 out_cache_exists=false" \
  "OUT_FILE fsize label=oq-fsize-pptx-100000 rel=" \
  "bytes=0 mode=0o0600 uid=1000 gid=1000 xattr=none" \
  "CLAIM_DECISION label=oq-fsize-pptx-100000 case=oq-fsize-pptx-100000 format=pptx reject reason=worker_exit_not_success" \
  "PUBLISH_MODEL label=oq-fsize-pptx-100000 case=oq-fsize-pptx-100000 format=pptx limits=hard4096-fsize=100000 accepted=false copied_bytes=0 publish_dir_exists=false publish_entries=0" \
  "output_quota_probe: FSIZE_SAVE_REFUSED case=oq-fsize-pptx-100000 format=pptx limits=hard4096-fsize=100000"

run_fail fsize-pptx-120000 "$EV/fsize-pptx-120000.out" \
  "$PROBE" fsize "$WORKER" "$INST" "$FIXROOT/pptx" "$CASES" hard4096-fsize=120000 oq-fsize-pptx-120000 pptx
check_log fsize-pptx-120000 "$EV/fsize-pptx-120000.out" \
  "FSIZE_LAUNCH case=oq-fsize-pptx-120000 format=pptx limits=hard4096-fsize=120000 ready_ok=true" \
  "HANDSHAKE kernel_id=$kernel_id_content" \
  "EDIT format=pptx command=notes.set" \
  "SAVE_REPLY case=oq-fsize-pptx-120000 format=pptx limits=hard4096-fsize=120000 ok=false err=\"saveAs failed" \
  "FSIZE_OUTPUT case=oq-fsize-pptx-120000 format=pptx limits=hard4096-fsize=120000 present=false bytes=0" \
  "STOP_CLEANUP oq-fsize-pptx-120000 status=code=0 token_left=[] pre_socket=false pre_temp=false post_socket=false post_temp=false" \
  "FSIZE_STOP case=oq-fsize-pptx-120000 format=pptx limits=hard4096-fsize=120000 status=code=0 token_left=[] clean=true" \
  "OUT_SCAN fsize label=oq-fsize-pptx-120000 file_count=0 total_bytes=0 dir_count=0 out_cache_exists=false" \
  "CLAIM_DECISION label=oq-fsize-pptx-120000 case=oq-fsize-pptx-120000 format=pptx reject reason=save_reply_not_ok" \
  "PUBLISH_MODEL label=oq-fsize-pptx-120000 case=oq-fsize-pptx-120000 format=pptx limits=hard4096-fsize=120000 accepted=false copied_bytes=0 publish_dir_exists=false publish_entries=0" \
  "output_quota_probe: FSIZE_SAVE_REFUSED case=oq-fsize-pptx-120000 format=pptx limits=hard4096-fsize=120000"

run fsize-pptx-140000 "$EV/fsize-pptx-140000.out" \
  "$PROBE" fsize "$WORKER" "$INST" "$FIXROOT/pptx" "$CASES" hard4096-fsize=140000 oq-fsize-pptx-140000 pptx
check_log fsize-pptx-140000 "$EV/fsize-pptx-140000.out" \
  "FSIZE_LAUNCH case=oq-fsize-pptx-140000 format=pptx limits=hard4096-fsize=140000 ready_ok=true" \
  "HANDSHAKE kernel_id=$kernel_id_content" \
  "EDIT format=pptx command=notes.set" \
  "SAVE_REPLY case=oq-fsize-pptx-140000 format=pptx limits=hard4096-fsize=140000 ok=true" \
  "FSIZE_OUTPUT case=oq-fsize-pptx-140000 format=pptx limits=hard4096-fsize=140000 present=true" \
  "zip_complete=true" \
  "FSIZE_STOP case=oq-fsize-pptx-140000 format=pptx limits=hard4096-fsize=140000 status=code=0 token_left=[] clean=true" \
  "OUT_SCAN fsize label=oq-fsize-pptx-140000 file_count=1" \
  "OUT_FILE fsize label=oq-fsize-pptx-140000 rel=saved.pptx" \
  "CLAIM_DECISION label=oq-fsize-pptx-140000 case=oq-fsize-pptx-140000 format=pptx accept files=1" \
  "PUBLISH_MODEL label=oq-fsize-pptx-140000 case=oq-fsize-pptx-140000 format=pptx limits=hard4096-fsize=140000 accepted=true" \
  "FSIZE_OK case=oq-fsize-pptx-140000 format=pptx limits=hard4096-fsize=140000"

# 4. Pre-existing SAVE_AS target in /out: overwrite + mode/xattr behavior.
for fmt in docx xlsx pptx; do
  run "target-exists-$fmt" "$EV/target-exists-$fmt.out" \
    "$PROBE" target-exists "$WORKER" "$INST" "$FIXROOT/$fmt" "$CASES" hard4096 "oq-target-$fmt" "$fmt"
  check_log "target-exists-$fmt" "$EV/target-exists-$fmt.out" \
    "TARGET_PRE rel=saved.$fmt bytes=29 mode=0o0600 uid=1000 gid=1000 xattr_set=Ok(()) xattr=user.nko_probe=\"pre\"" \
    "TARGET_LAUNCH case=oq-target-$fmt format=$fmt limits=hard4096 ready_ok=true" \
    "TARGET_RESULT case=oq-target-$fmt format=$fmt save_reply_ok=true overwritten=true" \
    "mode_preserved=true" \
    "xattr_preserved=false" \
    "zip_complete=true" \
    "edit_marker=true" \
    "TARGET_STOP case=oq-target-$fmt format=$fmt status=code=0 token_left=[] clean=true" \
    "TARGET_OK case=oq-target-$fmt format=$fmt"
done

# Cleanup / residual checks.
{
  echo "LEFTOVER_WORKERS:"
  ps -eo pid,ppid,args | grep -E 'ely-lok-worker.*lok-sec-.*-oq-' | grep -v grep || true
  echo "LEFTOVER_PROBE:"
  ps -eo pid,ppid,args | grep -E 'output_quota_probe' | grep -v grep || true
  echo "LEFTOVER_SOCKETS:"
  find "$WORK" -type s 2>/dev/null || true
  echo "LEFTOVER_TEMP:"
  find "$CASES" -path '*/profile/tmp/lok-sec-*' 2>/dev/null || true
} > "$EV/cleanup-check.out" 2>&1
if grep -qE 'ely-lok-worker.*lok-sec-.*-oq-|output_quota_probe|/lok-sec-|\.sock$' "$EV/cleanup-check.out"; then
  echo "LEFTOVER_RESIDUAL_FOUND" >> "$MAN"
  FAILS=$((FAILS + 1))
fi
check_log cleanup-check "$EV/cleanup-check.out" \
  "LEFTOVER_WORKERS:" "LEFTOVER_PROBE:" "LEFTOVER_SOCKETS:" "LEFTOVER_TEMP:"

{
  echo "PROBE_DIR_BYTES=$(du -sb "$W" | cut -f1)"
  echo "EVIDENCE_BYTES=$(du -sb "$EV" | cut -f1)"
  echo "CASES_BYTES=$(du -sb "$CASES" | cut -f1)"
  echo "WORK_BYTES=$(du -sb "$WORK" | cut -f1)"
} > "$EV/disk-delta.out"
rm -rf "$WORK"
if [ -e "$WORK" ]; then
  echo "CLEANUP_WORK_FAILED" >> "$MAN"
  FAILS=$((FAILS + 1))
fi
echo "CLEANUP_WORK_ABSENT=$(test ! -e "$WORK" && echo true || echo false)" >> "$MAN"
echo "CLEANUP_WORK_ABSENT=$(test ! -e "$WORK" && echo true || echo false)" >> "$EV/disk-delta.out"
echo "RUN_FAILS=$FAILS" >> "$MAN"
echo "RUN_FAILS=$FAILS"

# Source + evidence hashes (excluding hashes.out and SUMMARY.txt).
(
  cd "$W" || exit 1
  find run-output-quota.sh src evidence -maxdepth 2 -type f ! -name hashes.out ! -name SUMMARY.txt -exec sha256sum {} + | sort -k2
  sha256sum "$PROBE"
) > "$EV/hashes.out" 2>&1
[ "$FAILS" -eq 0 ]
