#!/usr/bin/env bash
# NKO-120 cgroup evidence spike: MemoryMax+swap=0 OOM proof and non-systemd
# delegated cgroup v2 enforcement. Spike-only; does not touch product code,
# docs, other probes or the fixed worker/kernel/fixtures.
set -u

W=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$W/../../../.." && pwd)
PB=$ROOT/references/nekooffice/elyoffice/engines/prebuilt
WORKER=$PB/worker-target/release/ely-lok-worker
INST=$PB/snapshot-ff46e5a6/engines/lo-src/instdir
FIXROOT=$PB/worker-sandbox-probe/fixtures
EV=$W/evidence
TARGET=$ROOT/apps/desktop/src-tauri/target/nko-lok-cgroup-probe
BIN=$TARGET/bin
WORK=$W/.work
CASES=$WORK/cases
PROBE=$BIN/qualification_probe
CHECK=$BIN/hardening_check
LAUNCHER=$BIN/cgroup_launcher
APP_SLICE=/sys/fs/cgroup/user.slice/user-1000.slice/user@1000.service/app.slice
USER_SERVICE=/sys/fs/cgroup/user.slice/user-1000.slice/user@1000.service
TAG=$$
DELEGATED_PARENT=$APP_SLICE/nko-lok-cgroup-probe-$TAG
MAN=$EV/run-manifest.txt
FAILS=0

cleanup() {
  if [ -d "$DELEGATED_PARENT" ]; then
    for child in pids32 pidsmax memoom memok worker-docx worker-xlsx; do
      if [ -d "$DELEGATED_PARENT/$child" ]; then
        rmdir "$DELEGATED_PARENT/$child" 2>/dev/null || true
      fi
    done
    rmdir "$DELEGATED_PARENT" 2>/dev/null || true
  fi
  # Reset only our own failed transient scopes (the OOM scope ends as failed).
  if command -v systemctl >/dev/null 2>&1; then
    for unit in $(systemctl --user list-units --type=scope --all --no-legend 2>/dev/null \
      | awk '{print $1}' | grep '^nko-cgprobe-' || true); do
      systemctl --user reset-failed "$unit" >/dev/null 2>&1 || true
    done
  fi
  rm -rf "$WORK" 2>/dev/null || true
  true
}
trap cleanup EXIT

mkdir -p "$EV" "$BIN" "$TARGET"
rm -rf "$WORK"
mkdir -p "$WORK" "$CASES"
: > "$MAN" 2>/dev/null || true
: > "$EV/fixed-hashes-check.out"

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

finish_block() {
  local name=$1 log=$2 rc=$3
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

check_ge() {
  local name=$1 log=$2 key=$3 min=$4
  local val
  val=$(awk -v k="$key" '$1 == k { print $2; exit }' "$log" 2>/dev/null || true)
  if [ -n "$val" ] && [ "$val" -ge "$min" ] 2>/dev/null; then
    echo "CHECK $name ok=1 $key=$val min=$min" >> "$MAN"
    echo "CHECK $name ok=1 $key=$val"
  else
    echo "CHECK_MISS $name key=$key val=[$val] min=$min log=$log" >> "$MAN"
    echo "CHECK $name ok=0 $key=$val"
    FAILS=$((FAILS + 1))
  fi
}

check_le() {
  local name=$1 log=$2 key=$3 max=$4
  local val
  val=$(awk -v k="$key" '$1 == k { print $2; exit }' "$log" 2>/dev/null || true)
  if [ -n "$val" ] && [ "$val" -le "$max" ] 2>/dev/null; then
    echo "CHECK $name ok=1 $key=$val max=$max" >> "$MAN"
    echo "CHECK $name ok=1 $key=$val"
  else
    echo "CHECK_MISS $name key=$key val=[$val] max=$max log=$log" >> "$MAN"
    echo "CHECK $name ok=0 $key=$val"
    FAILS=$((FAILS + 1))
  fi
}

check_fixed_hash() {
  local name=$1 file=$2 expected=$3
  local actual
  actual=$(sha256sum "$file" 2>/dev/null | cut -d' ' -f1)
  if [ "$actual" = "$expected" ]; then
    echo "HASH_OK $name sha256=$actual path=$file" >> "$EV/fixed-hashes-check.out"
    echo "CHECK_HASH $name ok=1 sha256=$actual" >> "$MAN"
    echo "CHECK_HASH $name ok=1"
  else
    echo "HASH_MISMATCH $name expected=$expected actual=$actual path=$file" >> "$EV/fixed-hashes-check.out"
    echo "CHECK_HASH $name ok=0 expected=$expected actual=$actual" >> "$MAN"
    echo "CHECK_HASH $name ok=0"
    FAILS=$((FAILS + 1))
  fi
}

check_scope_absent() {
  local name=$1 unit=$2
  sleep 0.05
  if systemctl --user list-units --type=scope --all --no-legend 2>/dev/null | grep -Fq -- "$unit"; then
    systemctl --user reset-failed "$unit.scope" >/dev/null 2>&1 || true
    if systemctl --user list-units --type=scope --all --no-legend 2>/dev/null | grep -Fq -- "$unit"; then
      echo "SCOPE_RESIDUE $name unit=$unit" >> "$MAN"
      echo "SCOPE_RESIDUE $name unit=$unit"
      FAILS=$((FAILS + 1))
    else
      echo "SCOPE_RESET_CLEAN $name unit=$unit" >> "$MAN"
    fi
  else
    echo "SCOPE_CLEAN $name unit=$unit" >> "$MAN"
  fi
}

# ---------------------------------------------------------------------------
# 0. Build helpers with rustc (private target dir, no cargo, no host ~/.cargo).
# ---------------------------------------------------------------------------
: > "$EV/build.out"
for tool in cgroup_launcher qualification_probe hardening_check; do
  if [ "$tool" = "cgroup_launcher" ]; then
    src=$W/src/cgroup_launcher.rs
  else
    src=$W/src/$tool.rs
  fi
  echo "CMD build-$tool: rustc --edition=2024 -O -D warnings $src -o $BIN/$tool" >> "$MAN"
  rustc --edition=2024 -O -D warnings "$src" -o "$BIN/$tool" >> "$EV/build.out" 2>&1
  rc=$?
  echo "RC build-$tool=$rc" >> "$MAN"
  echo "build-$tool rc=$rc"
  if [ "$rc" -ne 0 ]; then
    FAILS=$((FAILS + 1))
  fi
done

# Read-only copies of qualification-probe modules must stay byte-identical.
{
  sha256sum "$W"/src/*.rs "$W/run-cgroup-probe.sh"
  for f in allowlist.rs bpf.rs bwrap.rs hardening_check.rs media_fixture.rs qualification_probe.rs wire.rs; do
    if cmp -s "$W/src/$f" "$ROOT/spikes/nekooffice-lok/sandbox-probe/qualification-probe/src/$f"; then
      echo "COPY_MATCH $f ok=true"
    else
      echo "COPY_MATCH $f ok=false"
    fi
  done
} > "$EV/source-hashes.out" 2>&1
check_log source-hashes "$EV/source-hashes.out" \
  "COPY_MATCH allowlist.rs ok=true" "COPY_MATCH bpf.rs ok=true" "COPY_MATCH bwrap.rs ok=true" \
  "COPY_MATCH hardening_check.rs ok=true" "COPY_MATCH media_fixture.rs ok=true" \
  "COPY_MATCH qualification_probe.rs ok=true" "COPY_MATCH wire.rs ok=true"

# ---------------------------------------------------------------------------
# 1. Fixed artifact hashes (same objects and expected digests as qualification-probe).
# ---------------------------------------------------------------------------
sha256sum "$WORKER" "$INST/program/libmergedlo.so" "$INST/program/ely-kernel-id" \
  "$FIXROOT/docx/input.docx" "$FIXROOT/xlsx/input.xlsx" "$FIXROOT/pptx/input.pptx" \
  > "$EV/fixed-hashes.out" 2>&1
check_fixed_hash worker "$WORKER" 29e40c9ccf714e5df8c5628305e502834cb0cbfb1760ff5c9238173e2b1585ee
check_fixed_hash libmergedlo "$INST/program/libmergedlo.so" 9fcb878830e604803eec31d320c5cf712e263186332c2cfbe2249a3e0eeb395d
check_fixed_hash ely-kernel-id "$INST/program/ely-kernel-id" 196a962c80d200e264bfb9e2cb742076f3600e80f5f78a130d5f99f67f425922
check_fixed_hash fixture-docx "$FIXROOT/docx/input.docx" 755d23d7481ca5e78900e31b0b5cdf829599240665cd111c8527b285ac6cbb9e
check_fixed_hash fixture-xlsx "$FIXROOT/xlsx/input.xlsx" 8a78b75275834a9f475015a943efcc265614e9a019bd95950d6020504d326723
check_fixed_hash fixture-pptx "$FIXROOT/pptx/input.pptx" 8d182eae8a01b57b7a37045d513166ac250d14459fe05d4b1864b77a6f8b6912

# ---------------------------------------------------------------------------
# 2. Read-only cgroup v2 layout + delegation availability.
# ---------------------------------------------------------------------------
OWN_SERVICE=$(cut -d: -f3 /proc/self/cgroup)
OWN_SERVICE_DIR=/sys/fs/cgroup$OWN_SERVICE
{
  echo "KERNEL $(uname -a)"
  echo "IDENTITY $(id)"
  echo "CGROUP_MOUNT"
  mount | grep cgroup || true
  echo "PROC_SELF_CGROUP"
  cat /proc/self/cgroup
  echo "SYSTEMD_VERSION $(systemd-run --version | head -1)"
  echo "ROOT_CONTROLLERS $(cat /sys/fs/cgroup/cgroup.controllers)"
  echo "ROOT_SUBTREE_CONTROL $(cat /sys/fs/cgroup/cgroup.subtree_control)"
  echo "PATH /sys/fs/cgroup/user.slice/user-1000.slice/user@1000.service"
  stat -c 'STAT %A %u:%g %n' \
    /sys/fs/cgroup \
    /sys/fs/cgroup/user.slice \
    /sys/fs/cgroup/user.slice/user-1000.slice \
    "$USER_SERVICE" \
    "$APP_SLICE" \
    "$OWN_SERVICE_DIR"
  for d in "$USER_SERVICE" "$APP_SLICE" "$OWN_SERVICE_DIR"; do
    echo "DIR $d"
    echo "  cgroup.controllers=$(cat "$d/cgroup.controllers" 2>&1)"
    echo "  cgroup.subtree_control=$(cat "$d/cgroup.subtree_control" 2>&1)"
    echo "  cgroup.type=$(cat "$d/cgroup.type" 2>&1)"
    echo "  writable=$(test -w "$d" && echo true || echo false)"
    echo "  procs_count=$(wc -l < "$d/cgroup.procs" 2>/dev/null || echo na)"
  done
  echo "USER_SERVICE_MEMORY_MAX=$(cat "$USER_SERVICE/memory.max" 2>&1)"
  echo "USER_SERVICE_MEMORY_SWAP_MAX=$(cat "$USER_SERVICE/memory.swap.max" 2>&1)"
  echo "USER_SERVICE_PIDS_MAX=$(cat "$USER_SERVICE/pids.max" 2>&1)"
  echo "APP_SLICE_MEMORY_MAX=$(cat "$APP_SLICE/memory.max" 2>&1)"
  echo "APP_SLICE_PIDS_MAX=$(cat "$APP_SLICE/pids.max" 2>&1)"
  echo "DELEGATION_TARGET $APP_SLICE"
} > "$EV/cgroup-layout.out" 2>&1
check_log cgroup-layout "$EV/cgroup-layout.out" \
  "cgroup2 on /sys/fs/cgroup" \
  "DELEGATION_TARGET $APP_SLICE" \
  "cgroup.controllers=cpu memory pids" \
  "cgroup.subtree_control=cpu memory pids" \
  "PROC_SELF_CGROUP"

# ---------------------------------------------------------------------------
# 3. systemd-run --user --scope MemoryMax=256MiB + MemorySwapMax=0.
# ---------------------------------------------------------------------------
U_INFO=nko-cgprobe-info-$TAG
echo "CMD memorymax-info: systemd-run --user --scope --quiet --unit=$U_INFO -p TasksMax=64 -p MemoryMax=268435456 -p MemorySwapMax=0 -- /bin/sh -c (read cgroup props)" >> "$MAN"
timeout 30 systemd-run --user --scope --quiet --unit="$U_INFO" \
  -p TasksMax=64 -p MemoryMax=268435456 -p MemorySwapMax=0 -- /bin/sh -c \
  'cg=$(cut -d: -f3 /proc/self/cgroup); echo CGROUP=$cg; echo PIDS_MAX=$(cat /sys/fs/cgroup$cg/pids.max); echo MEMORY_MAX=$(cat /sys/fs/cgroup$cg/memory.max); echo MEMORY_SWAP_MAX=$(cat /sys/fs/cgroup$cg/memory.swap.max); echo MEMORY_SWAP_CURRENT=$(cat /sys/fs/cgroup$cg/memory.swap.current)' \
  > "$EV/memorymax-info.out" 2>&1
finish_block memorymax-info "$EV/memorymax-info.out" "$?"
check_log memorymax-info "$EV/memorymax-info.out" \
  "PIDS_MAX=64" "MEMORY_MAX=268435456" "MEMORY_SWAP_MAX=0" "MEMORY_SWAP_CURRENT=0" "CGROUP=/user.slice/"
check_scope_absent memorymax-info "$U_INFO"

# OOM pressure: 400MiB touched under 256MiB / swap 0 must be SIGKILLed by the
# kernel OOM killer and record memory.events oom_kill=1 in the scope cgroup.
# OOMPolicy=continue keeps the observing parent alive after the kernel OOM
# kill: the default (stop) races systemd stopping the scope and can SIGTERM
# the observer before it prints memory.events.
U_OOM=nko-cgprobe-oom-$TAG
echo "CMD memorymax-oom: timeout 120 systemd-run --user --scope --quiet --unit=$U_OOM -p TasksMax=64 -p MemoryMax=268435456 -p MemorySwapMax=0 -p OOMPolicy=continue -- $LAUNCHER run-watch -- $LAUNCHER mem-stress 400 16 0" >> "$MAN"
timeout 120 systemd-run --user --scope --quiet --unit="$U_OOM" \
  -p TasksMax=64 -p MemoryMax=268435456 -p MemorySwapMax=0 -p OOMPolicy=continue -- \
  "$LAUNCHER" run-watch -- "$LAUNCHER" mem-stress 400 16 0 \
  > "$EV/memorymax-oom.out" 2>&1
finish_block memorymax-oom "$EV/memorymax-oom.out" "$?"
check_log memorymax-oom "$EV/memorymax-oom.out" \
  "WATCH_MEMORY_MAX 268435456" \
  "WATCH_MEMORY_SWAP_MAX 0" \
  "WATCH_CHILD_EXIT code=None signal=Some(9)" \
  "oom=1;oom_kill=1" \
  "MEM_STRESS chunk touched_mib=240" \
  "WATCH_SELF_CGROUP 0::/user.slice/"
check_ge memorymax-oom-peak "$EV/memorymax-oom.out" WATCH_MEMORY_PEAK 268000000
check_ge memorymax-oom-current "$EV/memorymax-oom.out" WATCH_MAX_CURRENT 200000000
check_scope_absent memorymax-oom "$U_OOM"

# Supplementary: default OOMPolicy so systemd itself marks the transient scope
# failed with Result=oom-kill (rc=137). mem-stress is the scope command itself
# so no observer needs to survive the kill.
U_OOM_DIRECT=nko-cgprobe-oomdirect-$TAG
echo "CMD memorymax-oom-direct: timeout 60 systemd-run --user --scope --quiet --unit=$U_OOM_DIRECT -p TasksMax=64 -p MemoryMax=268435456 -p MemorySwapMax=0 -- $LAUNCHER mem-stress 400 16 0" >> "$MAN"
timeout 60 systemd-run --user --scope --quiet --unit="$U_OOM_DIRECT" \
  -p TasksMax=64 -p MemoryMax=268435456 -p MemorySwapMax=0 -- \
  "$LAUNCHER" mem-stress 400 16 0 \
  > "$EV/memorymax-oom-direct.out" 2>&1
direct_rc=$?
if [ "$direct_rc" -eq 137 ]; then
  echo "RC memorymax-oom-direct=$direct_rc (expected 137) log=$EV/memorymax-oom-direct.out" >> "$MAN"
  echo "EXPECTED_FAIL_CHECK memorymax-oom-direct rc=$direct_rc ok=1 patterns=[137|touched_mib=240|Result=oom-kill]"
else
  echo "RC memorymax-oom-direct=$direct_rc (expected 137) log=$EV/memorymax-oom-direct.out" >> "$MAN"
  echo "EXPECTED_FAIL_CHECK memorymax-oom-direct rc=$direct_rc ok=0"
  FAILS=$((FAILS + 1))
fi
check_log memorymax-oom-direct "$EV/memorymax-oom-direct.out" \
  "MEM_STRESS chunk touched_mib=240"
systemctl --user show "$U_OOM_DIRECT.scope" \
  -p ActiveState -p SubState -p Result -p ExecMainStatus \
  > "$EV/memorymax-oom-unit.txt" 2>&1 || true
systemctl --user status "$U_OOM_DIRECT.scope" --no-pager \
  > "$EV/memorymax-oom-unit-status.txt" 2>&1 || true
check_log memorymax-oom-unit "$EV/memorymax-oom-unit.txt" \
  "Result=oom-kill" "ActiveState=failed"
check_log memorymax-oom-unit-status "$EV/memorymax-oom-unit-status.txt" \
  "The kernel OOM killer killed some processes in this unit" \
  "Failed with result 'oom-kill'"
systemctl --user reset-failed "$U_OOM_DIRECT.scope" >/dev/null 2>&1 || true
check_scope_absent memorymax-oom-direct "$U_OOM_DIRECT"

# Real fixed worker lifecycle under MemoryMax=256MiB + MemorySwapMax=0.
for fmt in docx xlsx pptx; do
  U_W=nko-cgprobe-worker-$fmt-$TAG
  echo "CMD memorymax-worker-$fmt: timeout 180 systemd-run --user --scope --quiet --unit=$U_W -p TasksMax=64 -p MemoryMax=268435456 -p MemorySwapMax=0 -- $LAUNCHER run-watch -- $PROBE lifecycle $WORKER $INST $FIXROOT/$fmt $CASES hard4096 memorymax-$fmt $fmt hardened allow-clone" >> "$MAN"
  timeout 180 systemd-run --user --scope --quiet --unit="$U_W" \
    -p TasksMax=64 -p MemoryMax=268435456 -p MemorySwapMax=0 -- \
    "$LAUNCHER" run-watch -- "$PROBE" lifecycle \
    "$WORKER" "$INST" "$FIXROOT/$fmt" "$CASES" hard4096 "memorymax-$fmt" "$fmt" hardened allow-clone \
    > "$EV/memorymax-worker-$fmt.out" 2>&1
  finish_block "memorymax-worker-$fmt" "$EV/memorymax-worker-$fmt.out" "$?"
  check_log "memorymax-worker-$fmt" "$EV/memorymax-worker-$fmt.out" \
    "WATCH_MEMORY_MAX 268435456" \
    "WATCH_MEMORY_SWAP_MAX 0" \
    "FORMAT_OK case=memorymax-$fmt format=$fmt" \
    "WATCH_CHILD_EXIT code=Some(0) signal=None" \
    "oom=0;oom_kill=0" \
    "hardened=true" \
    "token_pids=[] socket_exists=false temp_exists=false" \
    "cgroup=0::/user.slice/user-1000.slice/user@1000.service/app.slice/$U_W.scope"
  check_le "memorymax-worker-$fmt-pids" "$EV/memorymax-worker-$fmt.out" WATCH_PIDS_PEAK 64
  check_scope_absent "memorymax-worker-$fmt" "$U_W"
done

# ---------------------------------------------------------------------------
# 4. Non-systemd delegated cgroup v2 path (caller-owned cgroupfs tree).
# ---------------------------------------------------------------------------
{
  echo "APP_SLICE $APP_SLICE"
  stat -c 'STAT %A %u:%g %n' "$APP_SLICE"
  echo "APP_SLICE_CONTROLLERS $(cat "$APP_SLICE/cgroup.controllers" 2>&1)"
  echo "APP_SLICE_SUBTREE_CONTROL $(cat "$APP_SLICE/cgroup.subtree_control" 2>&1)"
  echo "APP_SLICE_MEMORY_MAX $(cat "$APP_SLICE/memory.max" 2>&1)"
  echo "APP_SLICE_PIDS_MAX $(cat "$APP_SLICE/pids.max" 2>&1)"
  echo "OWN_SERVICE_DIR $OWN_SERVICE_DIR"
  echo "OWN_SERVICE_SUBTREE_CONTROL $(cat "$OWN_SERVICE_DIR/cgroup.subtree_control" 2>&1)"
  echo "TARGET_PARENT $DELEGATED_PARENT"
} > "$EV/delegated-layout.out" 2>&1

DELEGATED_READY=0
if mkdir "$DELEGATED_PARENT" 2> "$EV/delegated-layout.err"; then
  echo "DELEGATION_MKDIR ok=true path=$DELEGATED_PARENT" >> "$MAN"
  DELEGATED_READY=1
else
  mkdir_rc=$?
  echo "DELEGATION_MKDIR ok=false rc=$mkdir_rc err=$(cat "$EV/delegated-layout.err")" >> "$MAN"
  echo "DELEGATION_MKDIR ok=false rc=$mkdir_rc err=$(cat "$EV/delegated-layout.err")"
  FAILS=$((FAILS + 1))
fi

if [ "$DELEGATED_READY" -eq 1 ]; then
  if echo "+memory +pids" > "$DELEGATED_PARENT/cgroup.subtree_control" 2> "$EV/delegated-subtree.err"; then
    echo "DELEGATION_SUBTREE_CONTROL ok=true value=$(cat "$DELEGATED_PARENT/cgroup.subtree_control")" >> "$MAN"
  else
    sub_rc=$?
    echo "DELEGATION_SUBTREE_CONTROL ok=false rc=$sub_rc err=$(cat "$EV/delegated-subtree.err")" >> "$MAN"
    echo "DELEGATION_SUBTREE_CONTROL ok=false rc=$sub_rc"
    FAILS=$((FAILS + 1))
  fi
  {
    echo "PARENT $DELEGATED_PARENT"
    echo "PARENT_OWNER $(stat -c '%A %u:%g' "$DELEGATED_PARENT")"
    echo "PARENT_TYPE $(cat "$DELEGATED_PARENT/cgroup.type" 2>&1)"
    echo "PARENT_CONTROLLERS $(cat "$DELEGATED_PARENT/cgroup.controllers" 2>&1)"
    echo "PARENT_SUBTREE_CONTROL $(cat "$DELEGATED_PARENT/cgroup.subtree_control" 2>&1)"
    echo "PARENT_PROCS_COUNT $(wc -l < "$DELEGATED_PARENT/cgroup.procs" 2>/dev/null)"
  } > "$EV/delegated-setup.out" 2>&1
  check_log delegated-setup "$EV/delegated-setup.out" \
    "PARENT_CONTROLLERS cpu memory pids" \
    "PARENT_SUBTREE_CONTROL memory pids" \
    "PARENT_OWNER drwxr-xr-x 1000:1000" \
    "PARENT_TYPE domain"
fi

# 4a. pids.max=32: bounded EAGAIN refusal for children and threads.
if [ "$DELEGATED_READY" -eq 1 ]; then
  C=$DELEGATED_PARENT/pids32
  REL=${C#/sys/fs/cgroup}
  mkdir "$C"
  echo 32 > "$C/pids.max"
  echo "CMD delegated-pids32: $LAUNCHER enter-exec $C -- $CHECK spawn-test 64" >> "$MAN"
  (
    echo "CGROUP_DIR $C"
    echo "CGROUP_CONTROLLERS $(cat "$C/cgroup.controllers")"
    echo "PIDS_MAX $(cat "$C/pids.max")"
    "$LAUNCHER" enter-exec "$C" -- "$CHECK" spawn-test 64
    inner=$?
    echo "INNER_RC $inner"
    echo "PIDS_EVENTS_AFTER $(tr '\n' ';' < "$C/pids.events")"
    echo "PIDS_CURRENT_AFTER $(cat "$C/pids.current")"
    echo "PIDS_PEAK_AFTER $(cat "$C/pids.peak")"
    exit $inner
  ) > "$EV/delegated-pids32.out" 2>&1
  finish_block delegated-pids32 "$EV/delegated-pids32.out" "$?"
  check_log delegated-pids32 "$EV/delegated-pids32.out" \
    "CGROUP_CONTROLLERS memory pids" \
    "PIDS_MAX 32" \
    "LAUNCHER_ENTERED" \
    "LAUNCHER_CGROUP_MATCH ok=true" \
    "LAUNCHER_SELF_CGROUP 0::$REL" \
    "children_spawned=31 first_failure=Some((31, 11, \"wouldblock\"))" \
    "threads_spawned=31 first_failure=Some((31, 11, \"wouldblock\"))" \
    "SPAWN_DONE" \
    "INNER_RC 0"
  if rmdir "$C" 2>/dev/null; then
    echo "CGROUP_RMDIR delegated-pids32 ok=true" >> "$MAN"
  else
    echo "CGROUP_RMDIR delegated-pids32 ok=false" >> "$MAN"
    FAILS=$((FAILS + 1))
  fi
fi

# 4b. pids.max=max positive control: 64 children and 64 threads all succeed.
if [ "$DELEGATED_READY" -eq 1 ]; then
  C=$DELEGATED_PARENT/pidsmax
  REL=${C#/sys/fs/cgroup}
  mkdir "$C"
  echo max > "$C/pids.max"
  echo "CMD delegated-pids-unlimited: $LAUNCHER enter-exec $C -- $CHECK spawn-test 64" >> "$MAN"
  (
    echo "CGROUP_DIR $C"
    echo "CGROUP_CONTROLLERS $(cat "$C/cgroup.controllers")"
    echo "PIDS_MAX $(cat "$C/pids.max")"
    "$LAUNCHER" enter-exec "$C" -- "$CHECK" spawn-test 64
    inner=$?
    echo "INNER_RC $inner"
    echo "PIDS_EVENTS_AFTER $(tr '\n' ';' < "$C/pids.events")"
    echo "PIDS_CURRENT_AFTER $(cat "$C/pids.current")"
    echo "PIDS_PEAK_AFTER $(cat "$C/pids.peak")"
    exit $inner
  ) > "$EV/delegated-pids-unlimited.out" 2>&1
  finish_block delegated-pids-unlimited "$EV/delegated-pids-unlimited.out" "$?"
  check_log delegated-pids-unlimited "$EV/delegated-pids-unlimited.out" \
    "PIDS_MAX max" \
    "LAUNCHER_CGROUP_MATCH ok=true" \
    "LAUNCHER_SELF_CGROUP 0::$REL" \
    "children_spawned=64 first_failure=None" \
    "threads_spawned=64 first_failure=None" \
    "SPAWN_DONE" \
    "INNER_RC 0"
  if rmdir "$C" 2>/dev/null; then
    echo "CGROUP_RMDIR delegated-pids-unlimited ok=true" >> "$MAN"
  else
    echo "CGROUP_RMDIR delegated-pids-unlimited ok=false" >> "$MAN"
    FAILS=$((FAILS + 1))
  fi
fi

# 4c. memory.max=256MiB + memory.swap.max=0: OOM kill proof.
if [ "$DELEGATED_READY" -eq 1 ]; then
  C=$DELEGATED_PARENT/memoom
  REL=${C#/sys/fs/cgroup}
  mkdir "$C"
  echo 268435456 > "$C/memory.max"
  echo 0 > "$C/memory.swap.max"
  echo "CMD delegated-memory-oom: $LAUNCHER enter-exec $C -- $LAUNCHER run-watch -- $LAUNCHER mem-stress 400 16 0" >> "$MAN"
  (
    echo "CGROUP_DIR $C"
    echo "CGROUP_CONTROLLERS $(cat "$C/cgroup.controllers")"
    echo "MEMORY_MAX $(cat "$C/memory.max")"
    echo "MEMORY_SWAP_MAX $(cat "$C/memory.swap.max")"
    "$LAUNCHER" enter-exec "$C" -- "$LAUNCHER" run-watch -- "$LAUNCHER" mem-stress 400 16 0
    inner=$?
    echo "INNER_RC $inner"
    echo "PERSISTED_MEMORY_EVENTS $(tr '\n' ';' < "$C/memory.events")"
    echo "PERSISTED_MEMORY_PEAK $(cat "$C/memory.peak")"
    echo "PERSISTED_MEMORY_CURRENT $(cat "$C/memory.current")"
    echo "PERSISTED_PIDS_EVENTS $(tr '\n' ';' < "$C/pids.events")"
    exit $inner
  ) > "$EV/delegated-memory-oom.out" 2>&1
  finish_block delegated-memory-oom "$EV/delegated-memory-oom.out" "$?"
  check_log delegated-memory-oom "$EV/delegated-memory-oom.out" \
    "CGROUP_CONTROLLERS memory pids" \
    "MEMORY_MAX 268435456" \
    "MEMORY_SWAP_MAX 0" \
    "LAUNCHER_CGROUP_MATCH ok=true" \
    "LAUNCHER_SELF_CGROUP 0::$REL" \
    "WATCH_CHILD_EXIT code=None signal=Some(9)" \
    "oom_kill=1" \
    "MEM_STRESS chunk touched_mib=240" \
    "PERSISTED_MEMORY_EVENTS" \
    "INNER_RC 0"
  check_ge delegated-memory-oom-peak "$EV/delegated-memory-oom.out" WATCH_MEMORY_PEAK 268000000
  check_ge delegated-memory-oom-current "$EV/delegated-memory-oom.out" WATCH_MAX_CURRENT 200000000
  if rmdir "$C" 2>/dev/null; then
    echo "CGROUP_RMDIR delegated-memory-oom ok=true" >> "$MAN"
  else
    echo "CGROUP_RMDIR delegated-memory-oom ok=false" >> "$MAN"
    FAILS=$((FAILS + 1))
  fi
fi

# 4d. memory.max positive control: 64MiB touched stays alive, no OOM event.
if [ "$DELEGATED_READY" -eq 1 ]; then
  C=$DELEGATED_PARENT/memok
  REL=${C#/sys/fs/cgroup}
  mkdir "$C"
  echo 268435456 > "$C/memory.max"
  echo 0 > "$C/memory.swap.max"
  echo "CMD delegated-memory-ok: $LAUNCHER enter-exec $C -- $LAUNCHER run-watch -- $LAUNCHER mem-stress 64 16 200" >> "$MAN"
  (
    echo "CGROUP_DIR $C"
    echo "CGROUP_CONTROLLERS $(cat "$C/cgroup.controllers")"
    echo "MEMORY_MAX $(cat "$C/memory.max")"
    echo "MEMORY_SWAP_MAX $(cat "$C/memory.swap.max")"
    "$LAUNCHER" enter-exec "$C" -- "$LAUNCHER" run-watch -- "$LAUNCHER" mem-stress 64 16 200
    inner=$?
    echo "INNER_RC $inner"
    echo "PERSISTED_MEMORY_EVENTS $(tr '\n' ';' < "$C/memory.events")"
    echo "PERSISTED_MEMORY_PEAK $(cat "$C/memory.peak")"
    exit $inner
  ) > "$EV/delegated-memory-ok.out" 2>&1
  finish_block delegated-memory-ok "$EV/delegated-memory-ok.out" "$?"
  check_log delegated-memory-ok "$EV/delegated-memory-ok.out" \
    "MEMORY_MAX 268435456" \
    "MEMORY_SWAP_MAX 0" \
    "LAUNCHER_CGROUP_MATCH ok=true" \
    "LAUNCHER_SELF_CGROUP 0::$REL" \
    "MEM_STRESS_READY touched_mib=64" \
    "WATCH_CHILD_EXIT code=Some(0) signal=None" \
    "oom=0;oom_kill=0" \
    "INNER_RC 0"
  if rmdir "$C" 2>/dev/null; then
    echo "CGROUP_RMDIR delegated-memory-ok ok=true" >> "$MAN"
  else
    echo "CGROUP_RMDIR delegated-memory-ok ok=false" >> "$MAN"
    FAILS=$((FAILS + 1))
  fi
fi

# 4e. Optional: real hardened worker inside the caller-created cgroup.
if [ "$DELEGATED_READY" -eq 1 ]; then
  for fmt in docx xlsx; do
    C=$DELEGATED_PARENT/worker-$fmt
    REL=${C#/sys/fs/cgroup}
    mkdir "$C"
    echo 64 > "$C/pids.max"
    echo 268435456 > "$C/memory.max"
    echo 0 > "$C/memory.swap.max"
    echo "CMD delegated-worker-$fmt: $LAUNCHER enter-exec $C -- $LAUNCHER run-watch -- $PROBE lifecycle $WORKER $INST $FIXROOT/$fmt $CASES hard4096 delegated-$fmt $fmt hardened allow-clone" >> "$MAN"
    (
      echo "CGROUP_DIR $C"
      echo "CGROUP_CONTROLLERS $(cat "$C/cgroup.controllers")"
      echo "PIDS_MAX $(cat "$C/pids.max")"
      echo "MEMORY_MAX $(cat "$C/memory.max")"
      echo "MEMORY_SWAP_MAX $(cat "$C/memory.swap.max")"
      "$LAUNCHER" enter-exec "$C" -- "$LAUNCHER" run-watch -- "$PROBE" lifecycle \
        "$WORKER" "$INST" "$FIXROOT/$fmt" "$CASES" hard4096 "delegated-$fmt" "$fmt" hardened allow-clone
      inner=$?
      echo "INNER_RC $inner"
      echo "PIDS_EVENTS_AFTER $(tr '\n' ';' < "$C/pids.events")"
      echo "PIDS_PEAK_AFTER $(cat "$C/pids.peak")"
      echo "MEMORY_EVENTS_AFTER $(tr '\n' ';' < "$C/memory.events")"
      echo "MEMORY_PEAK_AFTER $(cat "$C/memory.peak")"
      exit $inner
    ) > "$EV/delegated-worker-$fmt.out" 2>&1
    finish_block "delegated-worker-$fmt" "$EV/delegated-worker-$fmt.out" "$?"
    check_log "delegated-worker-$fmt" "$EV/delegated-worker-$fmt.out" \
      "PIDS_MAX 64" \
      "MEMORY_MAX 268435456" \
      "MEMORY_SWAP_MAX 0" \
      "LAUNCHER_CGROUP_MATCH ok=true" \
      "LAUNCHER_SELF_CGROUP 0::$REL" \
      "FORMAT_OK case=delegated-$fmt format=$fmt" \
      "WATCH_CHILD_EXIT code=Some(0) signal=None" \
      "oom=0;oom_kill=0" \
      "hardened=true" \
      "token_pids=[] socket_exists=false temp_exists=false" \
      "cgroup=0::$REL" \
      "INNER_RC 0"
    check_le "delegated-worker-$fmt-pids" "$EV/delegated-worker-$fmt.out" WATCH_PIDS_PEAK 64
    if rmdir "$C" 2>/dev/null; then
      echo "CGROUP_RMDIR delegated-worker-$fmt ok=true" >> "$MAN"
    else
      echo "CGROUP_RMDIR delegated-worker-$fmt ok=false" >> "$MAN"
      FAILS=$((FAILS + 1))
    fi
  done
fi

if [ "$DELEGATED_READY" -eq 1 ]; then
  if rmdir "$DELEGATED_PARENT" 2>/dev/null; then
    echo "CGROUP_RMDIR delegated-parent ok=true" >> "$MAN"
  else
    echo "CGROUP_RMDIR delegated-parent ok=false" >> "$MAN"
    FAILS=$((FAILS + 1))
  fi
fi

# ---------------------------------------------------------------------------
# 5. Cleanup / residual checks.
# ---------------------------------------------------------------------------
{
  echo "PROBE_DIR_BYTES=$(du -sb "$W" | cut -f1)"
  echo "EVIDENCE_BYTES=$(du -sb "$EV" | cut -f1)"
  echo "CASES_BYTES=$(du -sb "$CASES" | cut -f1)"
  echo "WORK_BYTES=$(du -sb "$WORK" | cut -f1)"
} > "$EV/disk-delta.out"
rm -rf "$WORK"
{
  echo "LEFTOVER_WORKERS:"
  ps -eo pid,ppid,args | grep -E 'ely-lok-worker.*lok-sec-' | grep -v grep || true
  echo "LEFTOVER_PROBE:"
  ps -eo pid,ppid,args | grep -E 'qualification_probe|hardening_check.*spawn-test|cgroup_launcher' | grep -v grep || true
  echo "LEFTOVER_SCOPES_NKO_CGPROBE:"
  systemctl --user list-units --type=scope --all --no-legend 2>/dev/null | grep 'nko-cgprobe-' || true
  echo "LEFTOVER_SCOPES_RUN_P:"
  systemctl --user list-units --type=scope --all --no-legend 2>/dev/null | grep -E 'run-p[0-9]' || true
  echo "ALL_SCOPES_COUNT=$(systemctl --user list-units --type=scope --all --no-legend 2>/dev/null | wc -l)"
  echo "LEFTOVER_CGROUP_DIRS:"
  if ls -d "$APP_SLICE"/nko-lok-cgroup-probe-* >/dev/null 2>&1; then
    ls -d "$APP_SLICE"/nko-lok-cgroup-probe-*
    echo "CGROUP_RESIDUE_PRESENT"
  fi
  echo "LEFTOVER_TRANSIENT_UNITS:"
  ls /run/user/1000/systemd/transient/ 2>/dev/null | grep 'nko-cgprobe-' || true
  echo "CLEANUP_WORK_ABSENT=$(test ! -e "$WORK" && echo true || echo false)"
} > "$EV/cleanup-check.out" 2>&1
echo "CLEANUP_WORK_ABSENT=$(test ! -e "$WORK" && echo true || echo false)" >> "$MAN"
echo "CLEANUP_WORK_ABSENT=$(test ! -e "$WORK" && echo true || echo false)" >> "$EV/disk-delta.out"

if grep -q 'ely-lok-worker.*lok-sec-' "$EV/cleanup-check.out" \
  || grep -q 'qualification_probe' "$EV/cleanup-check.out" \
  || grep -q 'CGROUP_RESIDUE_PRESENT' "$EV/cleanup-check.out" \
  || systemctl --user list-units --type=scope --all --no-legend 2>/dev/null | grep -q 'nko-cgprobe-'; then
  echo "LEFTOVER_RESIDUAL_FOUND" >> "$MAN"
  FAILS=$((FAILS + 1))
fi

echo "RUN_FAILS=$FAILS" >> "$MAN"
echo "RUN_FAILS=$FAILS"
[ "$FAILS" -eq 0 ]
