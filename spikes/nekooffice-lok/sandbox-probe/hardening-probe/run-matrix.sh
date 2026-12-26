#!/usr/bin/env bash
set -u
W=$PWD
PB=$(dirname "$W")
WORKER=$PB/worker-target/release/ely-lok-worker
INST=$PB/snapshot-ff46e5a6/engines/lo-src/instdir
FIX=$PB/worker-sandbox-probe/fixtures
MAN=$W/results/run-manifest.txt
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
}

run helper-baseline "$W/results/mounts/baseline.out" \
  "$W/bin/hardening_probe" helper "$WORKER" "$INST" "$FIX/docx" "$W/bin/hardening_check" "$W/results/mounts" hard4096 baseline-baseline baseline
run helper-seccomp "$W/results/seccomp/helper-seccomp.out" \
  "$W/bin/hardening_probe" helper "$WORKER" "$INST" "$FIX/docx" "$W/bin/hardening_check" "$W/results/seccomp" hard4096 seccomp-baseline seccomp
run helper-supervisor "$W/results/supervisor/helper-supervisor.out" \
  "$W/bin/hardening_probe" helper "$WORKER" "$INST" "$FIX/docx" "$W/bin/hardening_check" "$W/results/supervisor" hard4096 supervisor-baseline supervisor
run helper-hardened "$W/results/supervisor/helper-hardened.out" \
  "$W/bin/hardening_probe" helper "$WORKER" "$INST" "$FIX/docx" "$W/bin/hardening_check" "$W/results/supervisor" hard4096 hardened-helper hardened
run docx-baseline "$W/results/limits/docx-hard4096-baseline.out" \
  "$W/bin/hardening_probe" format "$WORKER" "$INST" "$FIX/docx" "$W/results/limits" hard4096 docx-hard4096-baseline docx baseline
run xlsx-baseline "$W/results/limits/xlsx-hard4096-baseline.out" \
  "$W/bin/hardening_probe" format "$WORKER" "$INST" "$FIX/xlsx" "$W/results/limits" hard4096 xlsx-hard4096-baseline xlsx baseline
run pptx-baseline "$W/results/limits/pptx-hard4096-baseline.out" \
  "$W/bin/hardening_probe" format "$WORKER" "$INST" "$FIX/pptx" "$W/results/limits" hard4096 pptx-hard4096-baseline pptx baseline
run docx-hardened "$W/results/limits/docx-hardened.out" \
  "$W/bin/hardening_probe" format "$WORKER" "$INST" "$FIX/docx" "$W/results/limits" hard4096 docx-hardened docx hardened
run xlsx-hardened "$W/results/limits/xlsx-hardened.out" \
  "$W/bin/hardening_probe" format "$WORKER" "$INST" "$FIX/xlsx" "$W/results/limits" hard4096 xlsx-hardened xlsx hardened
run pptx-hardened "$W/results/limits/pptx-hardened.out" \
  "$W/bin/hardening_probe" format "$WORKER" "$INST" "$FIX/pptx" "$W/results/limits" hard4096 pptx-hardened pptx hardened
run docx-seccomp "$W/results/limits/docx-seccomp.out" \
  "$W/bin/hardening_probe" format "$WORKER" "$INST" "$FIX/docx" "$W/results/limits" hard4096 docx-seccomp docx seccomp
run docx-supervisor "$W/results/limits/docx-supervisor.out" \
  "$W/bin/hardening_probe" format "$WORKER" "$INST" "$FIX/docx" "$W/results/limits" hard4096 docx-supervisor docx supervisor
run teardown-hardened "$W/results/teardown/teardown-hardened.out" \
  "$W/bin/hardening_probe" teardown "$WORKER" "$INST" "$FIX/docx" "$W/results/teardown" hardened
run nproc-host "$W/results/limits/nproc-host.out" \
  "$W/bin/hardening_check" nproc-test 16
run nproc-sandbox-baseline "$W/results/limits/nproc-sandbox-baseline.out" \
  "$W/bin/hardening_probe" nproc "$WORKER" "$INST" "$FIX/docx" "$W/bin/hardening_check" "$W/results/limits" hard4096 baseline 16
run nproc-sandbox-hardened "$W/results/limits/nproc-sandbox-hardened.out" \
  "$W/bin/hardening_probe" nproc "$WORKER" "$INST" "$FIX/docx" "$W/bin/hardening_check" "$W/results/limits" hard4096 hardened 16
run helper-nproc64 "$W/results/limits/helper-nproc64.out" \
  "$W/bin/hardening_probe" helper "$WORKER" "$INST" "$FIX/docx" "$W/bin/hardening_check" "$W/results/limits" hard4096nproc64 helper-nproc64 baseline
run helper-nproc8192 "$W/results/limits/helper-nproc8192.out" \
  "$W/bin/hardening_probe" helper "$WORKER" "$INST" "$FIX/docx" "$W/bin/hardening_check" "$W/results/limits" hard4096nproc8192 helper-nproc8192 baseline
run cgroup-tasksmax16 "$W/results/limits/cgroup-tasksmax16.out" \
  systemd-run --user --scope --property=TasksMax=16 -- "$W/bin/hardening_check" spawn-test 32
run cgroup-worker-tasksmax32 "$W/results/limits/cgroup-worker-tasksmax32.out" \
  systemd-run --user --scope --property=TasksMax=32 -- "$W/bin/hardening_probe" format "$WORKER" "$INST" "$FIX/docx" "$W/results/limits" hard4096 docx-hardened-cgroup32 docx hardened
