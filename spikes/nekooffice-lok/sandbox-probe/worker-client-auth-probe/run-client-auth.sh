#!/usr/bin/env bash
# NKO-120 worker-side client-auth spike: offline locked patched worker build +
# peer-identity positive/negative controls + original hardened lifecycle.
set -u
W=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$W/../../../.." && pwd)
PB=$ROOT/references/nekooffice/elyoffice/engines/prebuilt
FIXED_WORKER=$PB/worker-target/release/ely-lok-worker
INST=$PB/snapshot-ff46e5a6/engines/lo-src/instdir
FIXROOT=$PB/worker-sandbox-probe/fixtures
SRC=$W/src-copy
TARGET=$ROOT/apps/desktop/src-tauri/target
PATCHED=$W/build/ely-lok-worker-patched
WORK=$W/.work
BIN=$WORK/bin
CASES=$WORK/cases
EV=$W/evidence
PEER=$BIN/peer_probe
QUAL=$BIN/qual_probe
mkdir -p "$EV" "$BIN" "$CASES"
rm -rf "$WORK" "$W/peer-probe/.work"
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
echo "CMD build: CARGO_TARGET_DIR=$TARGET cargo build --release --locked --offline -p ely-lok --bin ely-lok-worker" >> "$MAN"
( cd "$SRC" && CARGO_TARGET_DIR="$TARGET" cargo build --release --locked --offline -p ely-lok --bin ely-lok-worker ) > "$EV/build.out" 2>&1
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

for pair in "peer_probe:$W/peer-probe/src/peer_probe.rs" "qual_probe:$W/lifecycle-probe/src/qualification_probe.rs"; do
  name=${pair%%:*}
  src=${pair#*:}
  echo "CMD rustc-$name: rustc --edition=2024 -O -D warnings $src" >> "$MAN"
  rustc --edition=2024 -O -D warnings "$src" -o "$BIN/$name" > "$EV/rustc-$name.out" 2>&1
  rc=$?
  echo "RC rustc-$name=$rc log=$EV/rustc-$name.out" >> "$MAN"
  echo "rustc-$name rc=$rc"
  if [ "$rc" -ne 0 ]; then
    FAILS=$((FAILS + 1))
  fi
done

# Fixed/patched hashes.
sha256sum "$FIXED_WORKER" "$INST/program/libmergedlo.so" "$INST/program/ely-kernel-id" \
  "$FIXROOT/docx/input.docx" "$FIXROOT/xlsx/input.xlsx" "$FIXROOT/pptx/input.pptx" \
  "$PATCHED" "$W/patches/worker-client-auth.diff" \
  "$SRC/crates/ely-lok/src/endpoint/unix.rs" "$SRC/crates/ely-lok/src/endpoint.rs" \
  > "$EV/fixed-hashes.out" 2>&1

# 2. Peer identity positive/negative controls with the patched worker.
run positive "$EV/positive.out" \
  "$PEER" positive "$PATCHED" "$INST" "$FIXROOT/docx" "$CASES" hard4096 positive
check_log positive "$EV/positive.out" "POSITIVE_OK" "HELLO ok=true" "BUILD_ID ok=true" \
  "peer cred pid=0 uid=1000 gid=1000 expected_uid=1000 expected_gid=1000 expected_pid=None"

run positive-token "$EV/positive-token.out" \
  env PROBE_EXPECT_TOKEN=secret-token-1 "$PEER" positive "$PATCHED" "$INST" "$FIXROOT/docx" "$CASES" hard4096 positive-token
check_log positive-token "$EV/positive-token.out" "POSITIVE_OK" "HELLO ok=true" "BUILD_ID ok=true" \
  "peer cred pid=0 uid=1000 gid=1000 expected_uid=1000 expected_gid=1000 expected_pid=None"

run client-check "$EV/client-check.out" \
  "$PEER" client-check "$PATCHED" "$INST" "$FIXROOT/docx" "$CASES" hard4096 client-check
check_log client-check "$EV/client-check.out" "CLIENT_CHECK_OK" "worker_validates_client=false" \
  "raw_client_ok=true" "peer cred pid=0 uid=1000 gid=1000"

run client-reject-token "$EV/client-reject-token.out" \
  env PROBE_EXPECT_TOKEN=secret-token-1 "$PEER" client-reject "$PATCHED" "$INST" "$FIXROOT/docx" "$CASES" hard4096 client-reject-token
check_log client-reject-token "$EV/client-reject-token.out" "CLIENT_REJECT_OK" \
  "rejected_log=true" "raw_client_ok=false" "valid_accepted=Some(true)" \
  "rejected client handshake: client token missing or wrong"

run client-reject-uid "$EV/client-reject-uid.out" \
  env PROBE_EXPECT_UID=1001 "$PEER" client-reject "$PATCHED" "$INST" "$FIXROOT/docx" "$CASES" hard4096 client-reject-uid
check_log client-reject-uid "$EV/client-reject-uid.out" "CLIENT_REJECT_OK" \
  "rejected_log=true" "raw_client_ok=false" "peer uid 1000 != expected 1001"

run client-reject-gid "$EV/client-reject-gid.out" \
  env PROBE_EXPECT_GID=1001 "$PEER" client-reject "$PATCHED" "$INST" "$FIXROOT/docx" "$CASES" hard4096 client-reject-gid
check_log client-reject-gid "$EV/client-reject-gid.out" "CLIENT_REJECT_OK" \
  "rejected_log=true" "raw_client_ok=false" "peer gid 1000 != expected 1001"

run client-reject-pid "$EV/client-reject-pid.out" \
  env PROBE_EXPECT_PID=auto "$PEER" client-reject "$PATCHED" "$INST" "$FIXROOT/docx" "$CASES" hard4096 client-reject-pid
check_log client-reject-pid "$EV/client-reject-pid.out" "CLIENT_REJECT_OK" \
  "rejected_log=true" "raw_client_ok=false" "rejected client: peer pid 0 != expected"

run negatives "$EV/negatives.out" \
  "$PEER" negatives "$PATCHED" "$INST" "$FIXROOT/docx" "$CASES" hard4096 negatives
check_log negatives "$EV/negatives.out" "NEGATIVES_OK" "NEG_PATH_SUMMARY failures=[]" \
  "PRE_CONNECT_REPLACEMENT" "FAKE_SERVER" "POST_CONNECT_REPLACEMENT" "TOCTOU after_worker_exit"

# 3. Original hardened lifecycle (DOCX/XLSX/PPTX) with the patched worker.
for f in docx xlsx pptx; do
  run "lifecycle-$f" "$EV/lifecycle-$f.out" \
    "$QUAL" lifecycle "$PATCHED" "$INST" "$FIXROOT/$f" "$CASES" hard4096 "patched-$f" "$f" hardened allow-clone
  check_log "lifecycle-$f" "$EV/lifecycle-$f.out" "FORMAT_OK" "SHUTDOWN exit=code=0" \
    "CLEANUP patched-$f token_pids=[] socket_exists=false temp_exists=false"
done

# Capture the new allow-clone BPF hashes (get sockopt/getgid/getegid added).
{
  for f in positive patched-docx patched-xlsx patched-pptx; do
    p="$CASES/$f/worker.seccomp.bpf"
    if [ -f "$p" ]; then
      sha256sum "$p"
    fi
  done
} > "$EV/filter-hash.out" 2>&1
check_log filter-hash "$EV/filter-hash.out" "worker.seccomp.bpf"

# Cleanup/residual checks.
{
  echo "LEFTOVER_WORKERS:"
  ps -eo pid,ppid,args | grep -E 'ely-lok-worker.*lok-peer-' | grep -v grep || true
  echo "LEFTOVER_PROBE:"
  ps -eo pid,ppid,args | grep -E 'peer_probe|qual_probe' | grep -v grep || true
} > "$EV/cleanup-check.out" 2>&1
if grep -q 'ely-lok-worker.*lok-peer-' "$EV/cleanup-check.out" || grep -q 'peer_probe.*--' "$EV/cleanup-check.out"; then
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
