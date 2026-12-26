#!/usr/bin/env bash
# Shared host-tool, path and process-group supervision helpers for the
# NKO-018 TeX spike. Sourced by both legacy and gate scripts.

SPIKE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
REPO_ROOT="$(cd "$SPIKE_DIR/../.." && pwd)"
BASE="$REPO_ROOT/apps/desktop/src-tauri/target/nko018-tex"
FIXTURES="$SPIKE_DIR/fixtures"
BIN="$BASE/bin/tectonic-0.17.0-x86_64-unknown-linux-musl"
TTB="$BASE/bundle/nekooffice-minimal-tex.ttb"
FORMAT_CACHE="$BASE/bundle/format-cache"
GATE_DIR="$BASE/gate"
OLD_EVIDENCE="$BASE/evidence"

BWRAP=/usr/bin/bwrap
PRLIMIT=/usr/bin/prlimit
SETSID=/usr/bin/setsid
KILL=/usr/bin/kill
SHA256SUM=/usr/bin/sha256sum
STAT=/usr/bin/stat
HEAD=/usr/bin/head

CPU_LIMIT="20:30"
AS_LIMIT=1073741824
NOFILE_LIMIT=256
CORE_LIMIT=0
TMPFS_DEFAULT=8388608
TMPFS_COLD=67108864

check_fixed_tools() {
  local tool
  for tool in "$BWRAP" "$PRLIMIT" "$SETSID" "$KILL" "$SHA256SUM" "$STAT" "$HEAD"; do
    if [ ! -x "$tool" ]; then
      echo "error: required fixed host tool missing or not executable: $tool" >&2
      exit 1
    fi
  done
}

read_pgrp() {
  local pid="$1" line rest
  { IFS= read -r line < "/proc/$pid/stat"; } 2>/dev/null || return 1
  rest="${line##*) }"
  set -- $rest
  printf '%s\n' "$3"
}

pgrp_alive() {
  local target="$1" f line rest
  for f in /proc/[0-9]*/stat; do
    [ -r "$f" ] || continue
    { IFS= read -r line < "$f"; } 2>/dev/null || continue
    case "$line" in *") "*) ;; *) continue ;; esac
    rest="${line##*) }"
    set -- $rest
    if [ "$3" = "$target" ]; then
      return 0
    fi
  done
  return 1
}

cmdline_has() {
  local needle="$1" f
  [ -n "$needle" ] || return 1
  for f in /proc/[0-9]*/cmdline; do
    [ -r "$f" ] || continue
    if tr '\0' ' ' < "$f" 2>/dev/null | grep -Fq -- "$needle"; then
      return 0
    fi
  done
  return 1
}

# supervise_launch JSON_FD STATUS_FILE STDOUT_LOG STDERR_LOG TIMEOUT_MS
#   CANCEL_AFTER_MS CASE_TOKEN -- COMMAND...
# Fills RES_EXIT (host wait code), RES_JSON_EXIT_CODE (bwrap JSON), RES_TIMED_OUT,
# RES_CANCELED, RES_PGRP_GONE, RES_CHILD_PID, RES_CHILD_PGRP, RES_ELAPSED_MS.
supervise_launch() {
  local json_fd="$1" status_file="$2" stdout_log="$3" stderr_log="$4"
  local timeout_ms="$5" cancel_after_ms="$6" token="$7"
  shift 7
  [ "${1:-}" = "--" ] && shift
  local -a cmd=("$@")

  RES_EXIT=""
  RES_JSON_EXIT_CODE=""
  RES_TIMED_OUT=0
  RES_CANCELED=0
  RES_PGRP_GONE=0
  RES_CHILD_PID=""
  RES_CHILD_PGRP=""
  RES_ELAPSED_MS=""

  local started_ms
  started_ms="$(date +%s%3N)"
  if [ "$json_fd" = "3" ]; then
    "${cmd[@]}" > "$stdout_log" 2> "$stderr_log" 3> "$status_file" &
  else
    "${cmd[@]}" > "$stdout_log" 2> "$stderr_log" &
  fi
  local launcher_pid=$!
  local launcher_pgrp="$launcher_pid"
  local child_pid="" line wait_ticks=0
  while [ "$wait_ticks" -lt 500 ]; do
    if [ -s "$status_file" ]; then
      IFS= read -r line < "$status_file" || true
      child_pid="$(printf '%s' "$line" | sed -n 's/.*"child-pid"[[:space:]]*:[[:space:]]*\([0-9][0-9]*\).*/\1/p')"
      [ -n "$child_pid" ] && break
    fi
    kill -0 "$launcher_pid" 2>/dev/null || break
    sleep 0.01
    wait_ticks=$((wait_ticks + 1))
  done

  local child_pgrp=""
  if [ -n "$child_pid" ]; then
    local pgrp
    for _ in $(seq 1 100); do
      pgrp="$(read_pgrp "$child_pid" 2>/dev/null || true)"
      if [ "$pgrp" = "$child_pid" ]; then
        child_pgrp="$pgrp"
        break
      fi
      kill -0 "$launcher_pid" 2>/dev/null || break
      sleep 0.01
    done
  fi

  local trigger=0 signal_sent=0 kill_deadline=0
  if [ "$cancel_after_ms" -gt 0 ]; then
    trigger="$cancel_after_ms"
  elif [ "$timeout_ms" -gt 0 ]; then
    trigger="$timeout_ms"
  fi
  while kill -0 "$launcher_pid" 2>/dev/null; do
    local now_ms elapsed_ms
    now_ms="$(date +%s%3N)"
    elapsed_ms=$((now_ms - started_ms))
    if [ "$trigger" -gt 0 ] && [ "$signal_sent" -eq 0 ] && [ "$elapsed_ms" -ge "$trigger" ]; then
      if [ "$cancel_after_ms" -gt 0 ]; then
        RES_CANCELED=1
      else
        RES_TIMED_OUT=1
      fi
      signal_sent=1
      kill_deadline=$((now_ms + 1000))
      if [ -n "$child_pgrp" ]; then
        "$KILL" -TERM -- "-$child_pgrp" 2>/dev/null || true
      fi
      "$KILL" -TERM -- "-$launcher_pgrp" 2>/dev/null || true
    fi
    if [ "$signal_sent" -eq 1 ] && [ "$kill_deadline" -gt 0 ] && [ "$now_ms" -ge "$kill_deadline" ]; then
      kill_deadline=0
      if [ -n "$child_pgrp" ]; then
        "$KILL" -KILL -- "-$child_pgrp" 2>/dev/null || true
      fi
      "$KILL" -KILL -- "-$launcher_pgrp" 2>/dev/null || true
    fi
    sleep 0.02
  done
  wait "$launcher_pid"
  RES_EXIT=$?
  RES_ELAPSED_MS="$(( $(date +%s%3N) - started_ms ))"

  local alive=0
  for _ in $(seq 1 100); do
    alive=0
    if [ -n "$child_pgrp" ] && pgrp_alive "$child_pgrp"; then alive=1; fi
    if pgrp_alive "$launcher_pgrp"; then alive=1; fi
    if cmdline_has "$token"; then alive=1; fi
    if [ "$alive" -eq 0 ]; then break; fi
    if [ "$signal_sent" -eq 0 ] && [ -n "$child_pgrp" ]; then
      "$KILL" -KILL -- "-$child_pgrp" 2>/dev/null || true
      "$KILL" -KILL -- "-$launcher_pgrp" 2>/dev/null || true
      signal_sent=1
    fi
    sleep 0.02
  done
  if [ "$alive" -eq 0 ]; then RES_PGRP_GONE=1; fi

  if [ -n "$child_pid" ]; then
    RES_CHILD_PID="$child_pid"
  fi
  if [ -n "$child_pgrp" ]; then
    RES_CHILD_PGRP="$child_pgrp"
  fi
  RES_JSON_EXIT_CODE="$(sed -n 's/.*"exit-code"[[:space:]]*:[[:space:]]*\(-\?[0-9][0-9]*\).*/\1/p' "$status_file" 2>/dev/null | tail -n 1)"
}

parse_typed() {
  local out="$1"
  printf '%s\n' "$out" | sed -n 's/^ERR //p' | head -n 1
}
set_note() {
  G_NOTE="${G_NOTE:+$G_NOTE; }$1"
}

finish_gate_case() {
  local name="$1" case_dir="$2" expected_error="$3" expected_publish="$4" sentinel_before="$5"
  local sentinel="$case_dir/published/sentinel"
  if [ -f "$sentinel" ] && [ "$("$SHA256SUM" "$sentinel" | cut -d' ' -f1)" = "$sentinel_before" ]; then
    G_TARGET_SENTINEL="unchanged"
  elif [ -f "$sentinel" ]; then G_TARGET_SENTINEL="changed"; else G_TARGET_SENTINEL="missing"; fi
  local ok=1
  [ "$G_PGRP_GONE" = "alive" ] && ok=0
  if [ -n "$expected_error" ]; then
    [ "$G_TYPED_ERROR" = "$expected_error" ] || ok=0
    [ "$G_PUBLISH" = "no" ] || ok=0
  else
    [ -z "$G_TYPED_ERROR" ] || ok=0
    [ "$G_PUBLISH" = "yes" ] || ok=0
    [ "$G_PDF_VALIDATION" = "ok" ] || ok=0
    [ "$G_PUBLISH_SHA256" = "$G_PDF_SHA256" ] || ok=0
  fi
  if [ "$expected_publish" = "yes" ]; then
    [ -f "$case_dir/published/main.pdf" ] || ok=0
  else
    [ ! -e "$case_dir/published/main.pdf" ] || ok=0
  fi
  [ "$G_TARGET_SENTINEL" = "unchanged" ] || ok=0
  [ "${EXTRA_OK:-1}" = "1" ] || ok=0
  if [ "$ok" = 1 ]; then
    local cl_out cl_rc
    cl_out="$("$GATE_BIN" cleanup --base "$case_dir" --rels "out,input" 2>&1)"; cl_rc=$?
    if [ "$cl_rc" -eq 0 ]; then
      G_CLEANUP="ok"
    else
      G_CLEANUP="leftover"
      [ -n "$G_TYPED_ERROR" ] || G_TYPED_ERROR="CleanupFailed"
      set_note "cleanup failed: $(parse_typed "$cl_out")"
      ok=0
    fi
  else
    if [ "$G_CLEANUP" = "not_run" ]; then G_CLEANUP="skipped_kept_runroot"; fi
    set_note "expectation_failed"
  fi
  snapshot_run_logs "$case_dir"
  gate_record_case "$OUT_SUMMARY" "$OUT_JSONL" "$case_dir"
  if [ "$ok" = 1 ]; then
    echo "PASS: $name"
  else
    echo "FAIL: $name (typed=$G_TYPED_ERROR publish=$G_PUBLISH note=$G_NOTE)"
    FAILURES=$((FAILURES + 1))
  fi
}

require_expected_entries() {
  local case_dir="$1" name="$2" req_ok=1
  grep -Fq 'ENTRY|main.pdf|file|' "$case_dir/inspect.txt" 2>/dev/null || req_ok=0
  grep -Fq 'ENTRY|main.log|file|' "$case_dir/inspect.txt" 2>/dev/null || req_ok=0
  if [ "$name" = "success-citation" ]; then
    grep -Fq 'ENTRY|main.blg|file|' "$case_dir/inspect.txt" 2>/dev/null || req_ok=0
  fi
  [ "$req_ok" -eq 1 ]
}
