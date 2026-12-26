#!/usr/bin/env bash
# NKO-120 worker-hardening spike: isolated snapshot worker patches for EPIPE
# teardown, Listener::close inode/owner guard, and bounded inbound queue.
set -u
W=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$W/../../../.." && pwd)
PB=$ROOT/references/nekooffice/elyoffice/engines/prebuilt
SNAP=$PB/snapshot-ff46e5a6
FIXED_WORKER=$PB/worker-target/release/ely-lok-worker
INST=$SNAP/engines/lo-src/instdir
FIXROOT=$PB/worker-sandbox-probe/fixtures
SRC=$W/src-copy
TARGET=$ROOT/apps/desktop/src-tauri/target
PATCHED=$W/build/ely-lok-worker-patched
WORK=$W/.work
BIN=$WORK/bin
CASES=$WORK/cases
EV=$W/evidence
PROBE=$BIN/worker_probe
EVAL=allow-clone
mkdir -p "$EV"
rm -rf "$WORK"
mkdir -p "$BIN" "$CASES"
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
  echo "$name check_ok=$ok"
  if [ "$ok" -ne 1 ]; then
    FAILS=$((FAILS + 1))
  fi
}

# 1. Offline locked build of the patched worker from the isolated snapshot copy.
# Use a private CARGO_HOME under this probe's .work (registry/git symlinked
# read-only to the host cache) so an unrelated cargo process holding the shared
# ~/.cargo/.package-cache lock cannot block or be modified by this probe.
CH=$WORK/cargo-home
mkdir -p "$CH"
[ -e "$CH/registry" ] || ln -s "${CARGO_HOME:-$HOME/.cargo}/registry" "$CH/registry"
[ -e "$CH/git" ] || ln -s "${CARGO_HOME:-$HOME/.cargo}/git" "$CH/git"
if [ -f "${CARGO_HOME:-$HOME/.cargo}/.global-cache" ]; then
  cp "${CARGO_HOME:-$HOME/.cargo}/.global-cache" "$CH/.global-cache"
fi
echo "CMD build: CARGO_HOME=$CH CARGO_TARGET_DIR=$TARGET cargo build --release --locked --offline -p ely-lok --bin ely-lok-worker" >> "$MAN"
( cd "$SRC" && CARGO_HOME="$CH" CARGO_TARGET_DIR="$TARGET" cargo build --release --locked --offline -p ely-lok --bin ely-lok-worker ) > "$EV/build.out" 2>&1
BUILD_RC=$?
echo "RC build=$BUILD_RC log=$EV/build.out" >> "$MAN"
echo "build rc=$BUILD_RC"
if [ "$BUILD_RC" -ne 0 ]; then
  FAILS=$((FAILS + 1))
fi
if [ -f "$TARGET/release/ely-lok-worker" ]; then
  cp "$TARGET/release/ely-lok-worker" "$PATCHED"
fi
if [ ! -x "$PATCHED" ]; then
  echo "PATCHED_WORKER_MISSING" >> "$MAN"
  echo "NO_PATCHED_WORKER"
  exit 1
fi

# 2. Compile the probe against the fixed snapshot harness.
echo "CMD rustc-probe: rustc --edition=2024 -O -D warnings $W/probe/src/qualification_probe.rs" >> "$MAN"
rustc --edition=2024 -O -D warnings "$W/probe/src/qualification_probe.rs" -o "$PROBE" > "$EV/rustc-probe.out" 2>&1
RUSTC_RC=$?
echo "RC rustc-probe=$RUSTC_RC log=$EV/rustc-probe.out" >> "$MAN"
echo "rustc-probe rc=$RUSTC_RC"
if [ "$RUSTC_RC" -ne 0 ]; then
  FAILS=$((FAILS + 1))
fi
if [ ! -x "$PROBE" ]; then
  echo "PROBE_MISSING" >> "$MAN"
  echo "NO_PROBE"
  exit 1
fi

# Fixed/patched artifact and patch hashes.
sha256sum "$FIXED_WORKER" "$INST/program/libmergedlo.so" "$INST/program/ely-kernel-id" \
  "$FIXROOT/docx/input.docx" "$FIXROOT/xlsx/input.xlsx" "$FIXROOT/pptx/input.pptx" \
  "$PATCHED" "$W/patches/worker-hardening.diff" \
  "$SRC/crates/ely-lok/src/endpoint/unix.rs" "$SRC/crates/ely-lok/src/endpoint.rs" \
  "$SRC/crates/ely-lok/src/worker.rs" "$SRC/crates/ely-lok/src/worker/events.rs" \
  "$SRC/crates/ely-lok/src/worker/teardown.rs" "$SRC/crates/ely-lok/src/worker/unipoll.rs" \
  > "$EV/fixed-hashes.out" 2>&1

# 3. Teardown: fixed legacy defect vs patched self-clean; SIGKILL supervisor control.
run teardown-legacy "$EV/teardown-legacy.out" \
  "$PROBE" teardown "$FIXED_WORKER" "$INST" "$FIXROOT/docx" "$CASES" hard4096 wh-teardown-legacy legacy "$EVAL"
check_log teardown-legacy "$EV/teardown-legacy.out" \
  "TEARDOWN_HARDENED hangup pass=true" \
  "worker_exit=code=1 worker_self_clean=false" \
  "pre_temp=true" \
  "event_failed=true" \
  "TEARDOWN_HARDENED kill pass=true" \
  "worker_self_clean=false supervisor_clean=true" \
  "TEARDOWN_HARDENED shutdown pass=true" \
  "TEARDOWN_OK expectation=legacy"

run teardown-patched "$EV/teardown-patched.out" \
  "$PROBE" teardown "$PATCHED" "$INST" "$FIXROOT/docx" "$CASES" hard4096 wh-teardown-patched patched "$EVAL"
check_log teardown-patched "$EV/teardown-patched.out" \
  "TEARDOWN_HARDENED hangup pass=true" \
  "worker_exit=code=0 worker_self_clean=true" \
  "pre_socket=false pre_temp=false" \
  "event_failed=true" \
  "torn_down=true" \
  "TEARDOWN_HARDENED kill pass=true" \
  "worker_self_clean=false supervisor_clean=true" \
  "TEARDOWN_HARDENED shutdown pass=true" \
  "TEARDOWN_OK expectation=patched"

# 4. Listener::close: normal close, replacement path and race negative controls.
run listener-close-legacy "$EV/listener-close-legacy.out" \
  "$PROBE" listener-close "$FIXED_WORKER" "$INST" "$FIXROOT/docx" "$CASES" hard4096 wh-close-legacy legacy "$EVAL"
check_log listener-close-legacy "$EV/listener-close-legacy.out" \
  "LISTENER_CLOSE scenario=normal pass=true" \
  "scenario=replace-socket pass=true" \
  "scenario=replace-file pass=true" \
  "scenario=replace-symlink pass=true" \
  "replacement_preserved=false" \
  "LISTENER_CLOSE_OK expectation=legacy"

run listener-close-patched "$EV/listener-close-patched.out" \
  "$PROBE" listener-close "$PATCHED" "$INST" "$FIXROOT/docx" "$CASES" hard4096 wh-close-patched patched "$EVAL"
check_log listener-close-patched "$EV/listener-close-patched.out" \
  "LISTENER_CLOSE scenario=normal pass=true" \
  "scenario=replace-socket pass=true" \
  "scenario=replace-file pass=true" \
  "scenario=replace-symlink pass=true" \
  "replacement_preserved=true" \
  "log_not_unlinked=true" \
  "replacement_connect_ok=true" \
  "LISTENER_CLOSE_OK expectation=patched"

# 5. Inbound queue: legacy unbounded 2048 POST_TEXT vs patched bounded overflow.
run queue-legacy "$EV/queue-legacy.out" \
  "$PROBE" backpressure "$FIXED_WORKER" "$INST" "$FIXROOT/docx" "$CASES" hard4096 wh-queue-legacy "$EVAL"
check_log queue-legacy "$EV/queue-legacy.out" \
  "BACKPRESSURE send count=2048 sent=2048" \
  "BACKPRESSURE drain replies=2048/2048 reply_tags={101: 2048}" \
  "BACKPRESSURE_RESULT status=code=0 token_left=[] socket=false temp=false" \
  "BACKPRESSURE_OK"

run queue-patched "$EV/queue-patched.out" \
  "$PROBE" backpressure-bounded "$PATCHED" "$INST" "$FIXROOT/docx" "$CASES" hard4096 wh-queue-patched "$EVAL"
check_log queue-patched "$EV/queue-patched.out" \
  "BACKPRESSURE_BOUNDED count=2048" \
  "send_error=Some(" \
  "overflow_log=true" \
  "inbound queue over limit" \
  "status=code=1 token_left=[] socket=false temp=false" \
  "QUEUE_BOUNDED_OK"

# 6. One hardened DOCX lifecycle sanity check (not a full qualification matrix).
run lifecycle-docx "$EV/lifecycle-docx.out" \
  "$PROBE" lifecycle "$PATCHED" "$INST" "$FIXROOT/docx" "$CASES" hard4096 wh-lifecycle-docx docx hardened "$EVAL"
check_log lifecycle-docx "$EV/lifecycle-docx.out" \
  "FORMAT_OK" \
  "SHUTDOWN exit=code=0" \
  "CLEANUP wh-lifecycle-docx token_pids=[] socket_exists=false temp_exists=false"

# BPF hash for the extended allowlist (shutdown(48) added for queue overflow hangup).
find "$CASES" -name worker.seccomp.bpf -type f -print0 | sort -z | xargs -0 sha256sum > "$EV/filter-hash.out" 2>&1
check_log filter-hash "$EV/filter-hash.out" "worker.seccomp.bpf"
check_log filter-shape "$EV/queue-patched.out" \
  "FILTER spec=AllowClone bytes=1232 insns=154"

# Cleanup/residual checks.
{
  echo "LEFTOVER_WORKERS:"
  ps -eo pid,ppid,args | grep -E 'ely-lok-worker.*lok-sec-' | grep -v grep || true
  echo "LEFTOVER_PROBE:"
  ps -eo pid,ppid,args | grep -E 'worker_probe' | grep -v grep || true
} > "$EV/cleanup-check.out" 2>&1
if grep -q 'ely-lok-worker.*lok-sec-' "$EV/cleanup-check.out" || grep -q 'worker_probe' "$EV/cleanup-check.out"; then
  echo "LEFTOVER_RESIDUAL_FOUND" >> "$MAN"
  FAILS=$((FAILS + 1))
fi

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
[ "$FAILS" -eq 0 ]
