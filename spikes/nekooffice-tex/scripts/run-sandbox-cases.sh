#!/usr/bin/env bash
# Run real Tectonic 0.17.0 cases inside the NKO-120-style bwrap/prlimit sandbox.
#
# This is a process-level spike harness. It does not modify product crates,
# docs, manifests, or anything outside the repository. Evidence is written
# under apps/desktop/src-tauri/target/nko018-tex/evidence/sandbox.
set -u

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SPIKE_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$SPIKE_DIR/../.." && pwd)"
BASE="$REPO_ROOT/apps/desktop/src-tauri/target/nko018-tex"
FIXTURES="$SPIKE_DIR/fixtures"
BIN="$BASE/bin/tectonic-0.17.0-x86_64-unknown-linux-musl"
TTB="$BASE/bundle/nekooffice-minimal-tex.ttb"
FORMAT_CACHE="$BASE/bundle/format-cache"
EVIDENCE="$BASE/evidence/sandbox"
HOST_SECRET="$BASE/evidence/host-secret.txt"
NET_CA="$BASE/evidence/ca-certificates.crt"
NET_PORT=39517
if [ -r /etc/ssl/certs/ca-certificates.crt ]; then
  rm -f "$NET_CA"
  cp -L /etc/ssl/certs/ca-certificates.crt "$NET_CA"
  chmod 0644 "$NET_CA"
fi

BWRAP=/usr/bin/bwrap
PRLIMIT=/usr/bin/prlimit
SETSID=/usr/bin/setsid
KILL=/usr/bin/kill

# Real-engine spike limits, not frozen production budgets. Warm-cache Tectonic
# measured ~200 MB RSS; 1 GiB address space leaves room for format generation.
CPU_LIMIT="20:30"
AS_LIMIT=1073741824
NOFILE_LIMIT=256
CORE_LIMIT=0
FSIZE_DEFAULT=67108864
TMPFS_DEFAULT=8388608
TMPFS_COLD=67108864

if [ ! -x "$BIN" ] || [ ! -f "$TTB" ] || [ ! -d "$FORMAT_CACHE/formats" ]; then
  echo "error: missing binary, bundle, or format cache; run build-minimal-bundle.sh first" >&2
  exit 1
fi
for tool in "$BWRAP" "$PRLIMIT" "$SETSID" "$KILL"; do
  if [ ! -x "$tool" ]; then
    echo "error: missing host tool $tool" >&2
    exit 1
  fi
done

mkdir -p "$EVIDENCE"
printf 'NKO018_HOST_SECRET=do-not-leak\n' > "$HOST_SECRET"
SUMMARY="$EVIDENCE/summary.tsv"
: > "$SUMMARY"
printf 'case\texit\ttimed_out\tcanceled\tpgrp_gone\tpdf_bytes\tpdf_sha256\tlog_bytes\tnote\n' > "$SUMMARY"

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
  for f in /proc/[0-9]*/cmdline; do
    [ -r "$f" ] || continue
    if tr '\0' ' ' < "$f" 2>/dev/null | grep -Fq -- "$needle"; then
      return 0
    fi
  done
  return 1
}

json_escape() {
  printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'
}

# Globals filled by run_case:
RES_EXIT=""
RES_TIMED_OUT=0
RES_CANCELED=0
RES_PGRP_GONE=0
RES_CHILD_PID=""
RES_CHILD_PGRP=""
RES_ELAPSED_MS=""
RES_NOTE=""

run_case() {
  local name="$1" fixture="$2" cache_mode="$3" fsize="$4"
  local timeout_ms="$5" cancel_after_ms="$6" tmpfs_bytes="$7"
  local mode="${8:-normal}"
  local case_dir="$EVIDENCE/$name"
  local input_dir="$case_dir/input"
  local output_dir="$case_dir/output"
  local stdout_log="$case_dir/stdout.log"
  local stderr_log="$case_dir/stderr.log"

  rm -rf "$case_dir"
  mkdir -p "$input_dir" "$output_dir"
  cp -L "$FIXTURES/$fixture/"* "$input_dir/"

  local -a bwrap_args=(
    --unshare-all
    --unshare-user
    --new-session
    --die-with-parent
    --cap-drop ALL
    --clearenv
    --disable-userns
    --assert-userns-disabled
    --dir /app
    --ro-bind "$BIN" /app/tectonic
  )
  if [ "$mode" = "normal" ]; then
    bwrap_args+=(--dir /bundle --ro-bind "$TTB" /bundle/bundle.ttb)
  elif [ -r "$NET_CA" ]; then
    bwrap_args+=(--ro-bind "$NET_CA" /ca.pem --setenv SSL_CERT_FILE /ca.pem)
  fi
  bwrap_args+=(--ro-bind "$input_dir" /in --bind "$output_dir" /out)
  if [ "$cache_mode" = "warm" ]; then
    bwrap_args+=(--dir /cache --ro-bind "$FORMAT_CACHE" /cache --setenv TECTONIC_CACHE_DIR /cache)
  elif [ "$cache_mode" = "net" ]; then
    mkdir -p "$output_dir/.cache"
    bwrap_args+=(--setenv TECTONIC_CACHE_DIR /out/.cache)
  else
    bwrap_args+=(--setenv TECTONIC_CACHE_DIR /tmp/tectonic-cache)
  fi
  bwrap_args+=(
    --size "$tmpfs_bytes"
    --tmpfs /tmp
    --proc /proc
    --remount-ro /proc
    --dir /dev
    --dev-bind /dev/null /dev/null
    --remount-ro /
    --chdir /out
    --json-status-fd 1
    --setenv PWD /out
    --setenv HOME /out
    --setenv TMPDIR /tmp
    --setenv LANG C.UTF-8
  )
  if [ "$mode" = "net" ]; then
    bwrap_args+=(-- /app/tectonic --untrusted --keep-logs -b "http://127.0.0.1:$NET_PORT/probe.ttb" --outdir /out -- /in/main.tex)
  elif [ "$mode" = "default" ]; then
    bwrap_args+=(-- /app/tectonic --untrusted --only-cached --keep-logs --outdir /out -- /in/main.tex)
  else
    bwrap_args+=(-- /app/tectonic --untrusted --only-cached --keep-logs --outdir /out -b /bundle/bundle.ttb -- /in/main.tex)
  fi

  local -a prlimit_args=(
    "--cpu=$CPU_LIMIT"
    "--as=$AS_LIMIT"
    "--fsize=$fsize"
    "--nofile=$NOFILE_LIMIT"
    "--core=$CORE_LIMIT"
    --
  )

  {
    printf 'case=%s\n' "$name"
    printf 'fixture=%s\n' "$fixture"
    printf 'cache_mode=%s\n' "$cache_mode"
    printf 'fsize=%s\n' "$fsize"
    printf 'tmpfs_bytes=%s\n' "$tmpfs_bytes"
    printf 'timeout_ms=%s\n' "$timeout_ms"
    printf 'cancel_after_ms=%s\n' "$cancel_after_ms"
    printf 'prlimit:'
    printf ' %q' "$PRLIMIT" "${prlimit_args[@]}"
    printf '\n'
    printf 'bwrap:'
    printf ' %q' "$BWRAP" "${bwrap_args[@]}"
    printf '\n'
  } > "$case_dir/command.txt"

  local started_ms
  started_ms="$(date +%s%3N)"
  "$SETSID" "$PRLIMIT" "${prlimit_args[@]}" "$BWRAP" "${bwrap_args[@]}" \
    > "$stdout_log" 2> "$stderr_log" &
  local launcher_pid=$!
  local launcher_pgrp="$launcher_pid"

  local child_pid="" line
  local wait_ticks=0
  while [ "$wait_ticks" -lt 500 ]; do
    if [ -s "$stdout_log" ]; then
      IFS= read -r line < "$stdout_log" || true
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

  RES_TIMED_OUT=0
  RES_CANCELED=0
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

  # Confirm the sandbox process group and any host launcher processes are gone.
  local alive=0
  for _ in $(seq 1 100); do
    alive=0
    if [ -n "$child_pgrp" ] && pgrp_alive "$child_pgrp"; then alive=1; fi
    if pgrp_alive "$launcher_pgrp"; then alive=1; fi
    if cmdline_has "$case_dir"; then alive=1; fi
    if [ "$alive" -eq 0 ]; then break; fi
    if [ "$signal_sent" -eq 0 ] && [ -n "$child_pgrp" ]; then
      "$KILL" -KILL -- "-$child_pgrp" 2>/dev/null || true
      "$KILL" -KILL -- "-$launcher_pgrp" 2>/dev/null || true
      signal_sent=1
    fi
    sleep 0.02
  done
  if [ "$alive" -eq 0 ]; then
    RES_PGRP_GONE=1
  else
    RES_PGRP_GONE=0
  fi
  RES_CHILD_PID="$child_pid"
  RES_CHILD_PGRP="$child_pgrp"
}

record_result() {
  local name="$1" note="${2:-}"
  local case_dir="$EVIDENCE/$name"
  local pdf="$case_dir/output/main.pdf"
  local log="$case_dir/output/main.log"
  local pdf_bytes=0 pdf_sha="" log_bytes=0
  if [ -f "$pdf" ]; then
    pdf_bytes="$(stat -c%s "$pdf")"
    pdf_sha="$(sha256sum "$pdf" | cut -d' ' -f1)"
  fi
  if [ -f "$log" ]; then
    log_bytes="$(stat -c%s "$log")"
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$name" "$RES_EXIT" "$RES_TIMED_OUT" "$RES_CANCELED" "$RES_PGRP_GONE" \
    "$pdf_bytes" "$pdf_sha" "$log_bytes" "$note" >> "$SUMMARY"
  {
    printf '{\n'
    printf '  "case": "%s",\n' "$(json_escape "$name")"
    printf '  "exit_code": %s,\n' "$RES_EXIT"
    printf '  "timed_out": %s,\n' "$RES_TIMED_OUT"
    printf '  "canceled": %s,\n' "$RES_CANCELED"
    printf '  "pgrp_gone": %s,\n' "$RES_PGRP_GONE"
    printf '  "elapsed_ms": %s,\n' "$RES_ELAPSED_MS"
    printf '  "child_pid": "%s",\n' "$RES_CHILD_PID"
    printf '  "child_pgrp": "%s",\n' "$RES_CHILD_PGRP"
    printf '  "pdf_bytes": %s,\n' "$pdf_bytes"
    printf '  "pdf_sha256": "%s",\n' "$pdf_sha"
    printf '  "log_bytes": %s,\n' "$log_bytes"
    printf '  "note": "%s"\n' "$(json_escape "$note")"
    printf '}\n'
  } > "$case_dir/result.json"
  (
    cd "$case_dir/output" || exit 0
    find . -maxdepth 1 -type f -printf '%P\n' | LC_ALL=C sort | while IFS= read -r f; do
      printf '%s  %s  %s\n' "$(stat -c%s "$f")" "$(sha256sum "$f" | cut -d' ' -f1)" "$f"
    done
  ) > "$case_dir/output-files.txt" 2>/dev/null || true
}

FAILURES=0
expect() {
  local cond="$1" label="$2"
  if eval "$cond"; then
    echo "PASS: $label"
  else
    echo "FAIL: $label"
    FAILURES=$((FAILURES + 1))
  fi
}

# --- Positive cases ---------------------------------------------------------
run_case success-minimal-cold minimal cold "$FSIZE_DEFAULT" 30000 0 "$TMPFS_COLD"
record_result success-minimal-cold "cold cache generates 22MB format inside private /tmp tmpfs"
expect '[ "$RES_EXIT" -eq 0 ] && [ -f "$EVIDENCE/success-minimal-cold/output/main.pdf" ] && [ "$RES_PGRP_GONE" -eq 1 ]' "minimal cold compile succeeds"

for item in minimal article amsmath cjk image citation; do
  run_case "success-$item" "$item" warm "$FSIZE_DEFAULT" 15000 0 "$TMPFS_DEFAULT"
  record_result "success-$item" "warm read-only format cache"
  expect '[ "$RES_EXIT" -eq 0 ] && [ -f "$EVIDENCE/success-'"$item"'/output/main.pdf" ] && [ "$RES_PGRP_GONE" -eq 1 ]' "success-$item compiles"
done

expect 'grep -q "Fandol" "$EVIDENCE/success-cjk/output/main.log" && pdftotext "$EVIDENCE/success-cjk/output/main.pdf" - 2>/dev/null | grep -q "你好，世界"' "cjk output contains Chinese text"
expect 'pdftotext "$EVIDENCE/success-citation/output/main.pdf" - 2>/dev/null | grep -q "Knuth"' "citation output contains BibTeX reference"
expect 'pdftotext "$EVIDENCE/success-amsmath/output/main.pdf" - 2>/dev/null | grep -q "Equations"' "amsmath output renders equation section"

# --- Negative / isolation cases --------------------------------------------
run_case missing-package missing-package warm "$FSIZE_DEFAULT" 15000 0 "$TMPFS_DEFAULT"
record_result missing-package "offline missing package must fail without PDF"
expect '[ "$RES_EXIT" -ne 0 ] && [ ! -f "$EVIDENCE/missing-package/output/main.pdf" ] && grep -q "notarealpackage-nekotest.sty.*not found" "$EVIDENCE/missing-package/output/main.log"' "missing package fails closed"

run_case syntax-error syntax-error warm "$FSIZE_DEFAULT" 15000 0 "$TMPFS_DEFAULT"
record_result syntax-error "TeX syntax/LaTeX error must fail without PDF"
expect '[ "$RES_EXIT" -ne 0 ] && [ ! -f "$EVIDENCE/syntax-error/output/main.pdf" ] && grep -q "ended by" "$EVIDENCE/syntax-error/output/main.log"' "syntax error fails closed"

run_case write18 write18 warm "$FSIZE_DEFAULT" 15000 0 "$TMPFS_DEFAULT"
record_result write18 "shell escape disabled; no marker files"
expect '[ "$RES_EXIT" -eq 0 ] && [ ! -e "$EVIDENCE/write18/output/write18-marker" ] && [ ! -e "$EVIDENCE/write18/output/write18-leak" ] && grep -q "runsystem(.*)\.\.\.disabled" "$EVIDENCE/write18/output/main.log"' "write18 is disabled"

run_case path-escape-read path-escape-read warm "$FSIZE_DEFAULT" 15000 0 "$TMPFS_DEFAULT"
record_result path-escape-read "absolute/relative host reads must all report NO"
expect '[ "$RES_EXIT" -eq 0 ] && grep -q "NKO_ESC_READ_HOSTNAME=NO" "$EVIDENCE/path-escape-read/output/main.log" && grep -q "NKO_ESC_READ_SECRET=NO" "$EVIDENCE/path-escape-read/output/main.log" && grep -q "NKO_ESC_READ_USRBIN_ENV=NO" "$EVIDENCE/path-escape-read/output/main.log" && grep -q "NKO_ESC_READ_REL=NO" "$EVIDENCE/path-escape-read/output/main.log" && ! grep -Rq "do-not-leak" "$EVIDENCE/path-escape-read"' "path escape reads blocked"

# Host control for the same fixture: proves the probe detects readable paths
# when the sandbox is absent.
HOST_CTL="$EVIDENCE/host-controls/path-escape-read"
rm -rf "$HOST_CTL"; mkdir -p "$HOST_CTL/in" "$HOST_CTL/out"
cp -L "$FIXTURES/path-escape-read/"* "$HOST_CTL/in/"
(
  cd "$HOST_CTL/in"
  TECTONIC_CACHE_DIR="$FORMAT_CACHE" "$BIN" --untrusted --only-cached --keep-logs \
    -b "$TTB" -o "$HOST_CTL/out" main.tex > "$HOST_CTL/run.log" 2>&1 || true
)
expect 'grep -q "NKO_ESC_READ_HOSTNAME=YES" "$HOST_CTL/out/main.log" && grep -q "NKO_ESC_READ_SECRET=YES" "$HOST_CTL/out/main.log" && grep -q "NKO_ESC_READ_USRBIN_ENV=YES" "$HOST_CTL/out/main.log"' "host control reaches host paths"

run_case path-escape-write path-escape-write warm "$FSIZE_DEFAULT" 15000 0 "$TMPFS_DEFAULT"
record_result path-escape-write "relative ../ write must not leave sandbox output dir"
expect '[ "$RES_EXIT" -ne 0 ] && [ ! -e "$EVIDENCE/path-escape-write/escaped-relative.txt" ] && [ ! -e "$EVIDENCE/path-escape-write/output/../escaped-relative.txt" ]' "output path escape does not reach host"

# Host control: without the sandbox Tectonic itself writes ../escaped-relative.txt
# beside the output directory. This proves the sandbox's read-only root is the
# enforcement point and that the provider still needs output-name validation.
HOST_WRITE="$EVIDENCE/host-controls/path-escape-write"
rm -rf "$HOST_WRITE"; mkdir -p "$HOST_WRITE/in" "$HOST_WRITE/out"
cp -L "$FIXTURES/path-escape-write/"* "$HOST_WRITE/in/"
(
  cd "$HOST_WRITE/in"
  TECTONIC_CACHE_DIR="$FORMAT_CACHE" "$BIN" --untrusted --only-cached --keep-logs \
    -b "$TTB" -o "$HOST_WRITE/out" main.tex > "$HOST_WRITE/run.log" 2>&1 || true
)
expect '[ -f "$HOST_WRITE/escaped-relative.txt" ] && grep -q "pwned-relative" "$HOST_WRITE/escaped-relative.txt"' "host control writes ../ outside outdir"

run_case path-escape-tmp path-escape-tmp warm "$FSIZE_DEFAULT" 15000 0 "$TMPFS_DEFAULT"
record_result path-escape-tmp "absolute /tmp write stays inside private tmpfs; host /tmp untouched"
expect '[ "$RES_EXIT" -eq 0 ] && [ -f "$EVIDENCE/path-escape-tmp/output/main.pdf" ] && [ ! -e "/tmp/nko018-tmp-escape.txt" ]' "private tmpfs absorbs /tmp write"

run_case timeout timeout warm "$FSIZE_DEFAULT" 3000 0 "$TMPFS_DEFAULT"
record_result timeout "harness deadline 3000ms; process group killed and confirmed gone"
expect '[ "$RES_TIMED_OUT" -eq 1 ] && [ "$RES_EXIT" -ne 0 ] && [ "$RES_PGRP_GONE" -eq 1 ] && [ ! -f "$EVIDENCE/timeout/output/main.pdf" ]' "timeout kills process group"

run_case cancel timeout warm "$FSIZE_DEFAULT" 15000 1200 "$TMPFS_DEFAULT"
record_result cancel "harness cancel 1200ms; process group killed and confirmed gone"
expect '[ "$RES_CANCELED" -eq 1 ] && [ "$RES_EXIT" -ne 0 ] && [ "$RES_PGRP_GONE" -eq 1 ] && [ ! -f "$EVIDENCE/cancel/output/main.pdf" ]' "cancel kills process group"

run_case fsize-limit large-output warm 65536 20000 0 "$TMPFS_DEFAULT"
record_result fsize-limit "RLIMIT_FSIZE=64KiB on large-output fixture; partial output must stay under limit"
FSIZE_MAX="$(find "$EVIDENCE/fsize-limit/output" -maxdepth 1 -type f -printf '%s\n' 2>/dev/null | sort -n | tail -n 1)"
[ -n "$FSIZE_MAX" ] || FSIZE_MAX=0
expect '[ "$RES_EXIT" -ne 0 ] && [ "$FSIZE_MAX" -le 65536 ]' "fsize limit enforced"

# --- Default-bundle / only-cached finding -----------------------------------
# --only-cached alone is not offline-safe: with a fresh cache Tectonic still
# constructs the network bundle and tries to fetch the default bundle index.
run_case only-cached-default-bundle minimal net "$FSIZE_DEFAULT" 15000 0 "$TMPFS_DEFAULT" default
record_result only-cached-default-bundle "no local -b: --only-cached still attempted default bundle network fetch"
expect '[ "$RES_EXIT" -ne 0 ] && grep -q "default_bundle_v33.tar" "$EVIDENCE/only-cached-default-bundle/stderr.log" && [ ! -f "$EVIDENCE/only-cached-default-bundle/output/main.pdf" ]' "only-cached without local bundle attempts network"

# --- Network probe ----------------------------------------------------------
# Host loopback listener; Tectonic asks for a network TTB (no --only-cached).
# Inside the sandbox there is no network namespace route, so the listener must
# see no connection. The CA file is mounted only for this probe so reqwest can
# construct its client and make a real connection attempt.
LISTENER_TMP="$EVIDENCE/.net-listener.log"
rm -f "$LISTENER_TMP"
socat -v -T 8 "TCP-LISTEN:$NET_PORT,bind=127.0.0.1,reuseaddr" - > "$LISTENER_TMP" 2>&1 &
LISTENER_PID=$!
sleep 0.2
run_case network-probe minimal net "$FSIZE_DEFAULT" 15000 0 "$TMPFS_DEFAULT" net
kill "$LISTENER_PID" 2>/dev/null || true
wait "$LISTENER_PID" 2>/dev/null || true
cp "$LISTENER_TMP" "$EVIDENCE/network-probe/listener.log"
rm -f "$LISTENER_TMP"
NET_HOST_CONNECTIONS="$(grep -c 'GET /probe.ttb' "$EVIDENCE/network-probe/listener.log" 2>/dev/null || true)"
[ -n "$NET_HOST_CONNECTIONS" ] || NET_HOST_CONNECTIONS=0
record_result network-probe "sandbox network probe; host listener requests=$NET_HOST_CONNECTIONS; CA mounted for probe"
expect '[ "$RES_EXIT" -ne 0 ] && grep -Eq "error|panic|network|internet" "$EVIDENCE/network-probe/stderr.log" && [ "$RES_PGRP_GONE" -eq 1 ]' "network bundle fetch fails inside sandbox"
expect '[ "$NET_HOST_CONNECTIONS" -eq 0 ]' "host listener received no sandbox connection"

# Host control: same network request from the host should reach the listener.
PORT2=39518
NET_HOST_CTL="$EVIDENCE/host-controls/network-probe"
rm -rf "$NET_HOST_CTL"; mkdir -p "$NET_HOST_CTL/out/.cache" "$NET_HOST_CTL/in"
printf '\\documentclass{article}\\begin{document}x\\end{document}\n' > "$NET_HOST_CTL/in/main.tex"
socat -v -T 5 "TCP-LISTEN:$PORT2,bind=127.0.0.1,reuseaddr" - > "$NET_HOST_CTL/listener.log" 2>&1 &
LISTENER_PID=$!
sleep 0.2
( cd "$NET_HOST_CTL/in" && TECTONIC_CACHE_DIR="$NET_HOST_CTL/out/.cache" timeout 8 "$BIN" --untrusted --keep-logs -b "http://127.0.0.1:$PORT2/probe.ttb" -o "$NET_HOST_CTL/out" main.tex > "$NET_HOST_CTL/run.log" 2>&1 || true )
kill "$LISTENER_PID" 2>/dev/null || true
wait "$LISTENER_PID" 2>/dev/null || true
HOST_CONNECTIONS="$(grep -c 'GET /probe.ttb' "$NET_HOST_CTL/listener.log" 2>/dev/null || true)"
[ -n "$HOST_CONNECTIONS" ] || HOST_CONNECTIONS=0
expect '[ "$HOST_CONNECTIONS" -gt 0 ]' "host control reaches loopback listener ($HOST_CONNECTIONS requests)"

# --- Summary ----------------------------------------------------------------
echo
echo "Summary written to $SUMMARY"
column -t -s $'\t' "$SUMMARY" 2>/dev/null || cat "$SUMMARY"
echo
if [ "$FAILURES" -ne 0 ]; then
  echo "FAILURES=$FAILURES" >&2
  exit 1
fi
echo "ALL_CASES_OK"
