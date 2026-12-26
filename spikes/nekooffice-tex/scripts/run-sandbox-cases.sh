#!/usr/bin/env bash
# Legacy 18-case sandbox runner (kept for historical compatibility).
# Evidence goes to evidence/gate/legacy-sandbox; never overwrites the old
# evidence/sandbox or its host-controls.
set -u

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib/sandbox.sh
source "$SCRIPT_DIR/lib/sandbox.sh"

EVIDENCE="$BASE/evidence/gate/legacy-sandbox"
# Legacy-only exception: the historical network probe copies/mounts host CA.
# The NKO-018.1 gate never copies or mounts CA materials.
NET_CA="$EVIDENCE/ca-certificates.crt"
NET_PORT=39517
FSIZE_DEFAULT=67108864

check_fixed_tools
if [ ! -x "$BIN" ] || [ ! -f "$TTB" ] || [ ! -d "$FORMAT_CACHE/formats" ]; then
  echo "error: missing binary, bundle, or format cache; run build-minimal-bundle.sh first" >&2
  exit 1
fi
mkdir -p "$EVIDENCE"
if [ -r /etc/ssl/certs/ca-certificates.crt ]; then
  rm -f "$NET_CA"
  cp -L /etc/ssl/certs/ca-certificates.crt "$NET_CA"
  chmod 0644 "$NET_CA"
fi
SUMMARY="$EVIDENCE/summary.tsv"
: > "$SUMMARY"
printf 'case\texit\ttimed_out\tcanceled\tpgrp_gone\tpdf_bytes\tpdf_sha256\tlog_bytes\tnote\n' > "$SUMMARY"

wait_listen() {
  local port="$1" i=0
  while [ "$i" -lt 100 ]; do
    if /usr/bin/ss -ltn "sport = :$port" 2>/dev/null | grep -q LISTEN; then return 0; fi
    sleep 0.02; i=$((i + 1))
  done
  return 1
}

json_escape() {
  printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'
}

run_case() {
  local name="$1" fixture="$2" cache_mode="$3" fsize="$4"
  local timeout_ms="$5" cancel_after_ms="$6" tmpfs_bytes="$7"
  local mode="${8:-normal}"
  local case_dir="$EVIDENCE/$name"
  local input_dir="$case_dir/input" output_dir="$case_dir/output"
  local stdout_log="$case_dir/stdout.log" stderr_log="$case_dir/stderr.log"
  rm -rf "$case_dir"
  mkdir -p "$input_dir" "$output_dir"
  cp -L "$FIXTURES/$fixture/"* "$input_dir/"

  local -a bwrap_args=(
    --unshare-all --unshare-user --new-session --die-with-parent
    --cap-drop ALL --clearenv --disable-userns --assert-userns-disabled
    --dir /app --ro-bind "$BIN" /app/tectonic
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
    --size "$tmpfs_bytes" --tmpfs /tmp
    --proc /proc --remount-ro /proc
    --dir /dev --dev-bind /dev/null /dev/null
    --remount-ro / --chdir /out --json-status-fd 1
    --setenv PWD /out --setenv HOME /out --setenv TMPDIR /tmp --setenv LANG C.UTF-8
  )
  if [ "$mode" = "net" ]; then
    bwrap_args+=(-- /app/tectonic --untrusted --keep-logs -b "http://127.0.0.1:$NET_PORT/probe.ttb" --outdir /out -- /in/main.tex)
  elif [ "$mode" = "default" ]; then
    bwrap_args+=(-- /app/tectonic --untrusted --only-cached --keep-logs --outdir /out -- /in/main.tex)
  else
    bwrap_args+=(-- /app/tectonic --untrusted --only-cached --keep-logs --outdir /out -b /bundle/bundle.ttb -- /in/main.tex)
  fi
  {
    printf 'case=%s\nfixture=%s\ncache_mode=%s\nfsize=%s\ntmpfs_bytes=%s\ntimeout_ms=%s\ncancel_after_ms=%s\n' \
      "$name" "$fixture" "$cache_mode" "$fsize" "$tmpfs_bytes" "$timeout_ms" "$cancel_after_ms"
    printf 'prlimit: %s' "$PRLIMIT"
    printf ' %s' "--cpu=$CPU_LIMIT" "--as=$AS_LIMIT" "--fsize=$fsize" "--nofile=$NOFILE_LIMIT" "--core=$CORE_LIMIT" --
    printf '\n'
    printf 'bwrap: %s' "$BWRAP"
    printf ' %q' "${bwrap_args[@]}"
    printf '\n'
  } > "$case_dir/command.txt"
  local -a launch=(
    "$SETSID" "$PRLIMIT" "--cpu=$CPU_LIMIT" "--as=$AS_LIMIT" "--fsize=$fsize"
    "--nofile=$NOFILE_LIMIT" "--core=$CORE_LIMIT" -- "$BWRAP" "${bwrap_args[@]}"
  )
  supervise_launch 1 "$stdout_log" "$stdout_log" "$stderr_log" \
    "$timeout_ms" "$cancel_after_ms" "$case_dir" -- "${launch[@]}"
}

record_result() {
  local name="$1" note="${2:-}"
  local case_dir="$EVIDENCE/$name"
  local pdf="$case_dir/output/main.pdf" log="$case_dir/output/main.log"
  local pdf_bytes=0 pdf_sha="" log_bytes=0
  if [ -f "$pdf" ]; then
    pdf_bytes="$("$STAT" -c%s "$pdf")"
    pdf_sha="$("$SHA256SUM" "$pdf" | cut -d' ' -f1)"
  fi
  if [ -f "$log" ]; then log_bytes="$("$STAT" -c%s "$log")"; fi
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
      printf '%s  %s  %s\n' "$("$STAT" -c%s "$f")" "$("$SHA256SUM" "$f" | cut -d' ' -f1)" "$f"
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
record_result path-escape-read "absolute/relative host reads must all report NO (legacy hardcoded path)"
expect '[ "$RES_EXIT" -eq 0 ] && grep -q "NKO_ESC_READ_HOSTNAME=NO" "$EVIDENCE/path-escape-read/output/main.log" && grep -q "NKO_ESC_READ_SECRET=NO" "$EVIDENCE/path-escape-read/output/main.log" && grep -q "NKO_ESC_READ_USRBIN_ENV=NO" "$EVIDENCE/path-escape-read/output/main.log" && grep -q "NKO_ESC_READ_REL=NO" "$EVIDENCE/path-escape-read/output/main.log" && ! grep -Rq "do-not-leak" "$EVIDENCE/path-escape-read"' "path escape reads blocked"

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

run_case only-cached-default-bundle minimal net "$FSIZE_DEFAULT" 15000 0 "$TMPFS_DEFAULT" default
record_result only-cached-default-bundle "no local -b: --only-cached still attempted default bundle network fetch"
expect '[ "$RES_EXIT" -ne 0 ] && grep -q "default_bundle_v33.tar" "$EVIDENCE/only-cached-default-bundle/stderr.log" && [ ! -f "$EVIDENCE/only-cached-default-bundle/output/main.pdf" ]' "only-cached without local bundle attempts network"

LISTENER_TMP="$EVIDENCE/.net-listener.log"
rm -f "$LISTENER_TMP"
socat -v -T 30 "TCP-LISTEN:$NET_PORT,bind=127.0.0.1,reuseaddr" - > "$LISTENER_TMP" 2>&1 &
LISTENER_PID=$!
wait_listen "$NET_PORT"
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

PORT2=39518
NET_HOST_CTL="$EVIDENCE/host-controls/network-probe"
rm -rf "$NET_HOST_CTL"; mkdir -p "$NET_HOST_CTL/out/.cache" "$NET_HOST_CTL/in"
printf '\\documentclass{article}\\begin{document}x\\end{document}\n' > "$NET_HOST_CTL/in/main.tex"
socat -v -T 30 "TCP-LISTEN:$PORT2,bind=127.0.0.1,reuseaddr" - > "$NET_HOST_CTL/listener.log" 2>&1 &
LISTENER_PID=$!
wait_listen "$PORT2"
( cd "$NET_HOST_CTL/in" && TECTONIC_CACHE_DIR="$NET_HOST_CTL/out/.cache" timeout 15 "$BIN" --untrusted --keep-logs -b "http://127.0.0.1:$PORT2/probe.ttb" -o "$NET_HOST_CTL/out" main.tex > "$NET_HOST_CTL/run.log" 2>&1 || true )
kill "$LISTENER_PID" 2>/dev/null || true
wait "$LISTENER_PID" 2>/dev/null || true
HOST_CONNECTIONS="$(grep -c 'GET /probe.ttb' "$NET_HOST_CTL/listener.log" 2>/dev/null || true)"
[ -n "$HOST_CONNECTIONS" ] || HOST_CONNECTIONS=0
expect '[ "$HOST_CONNECTIONS" -gt 0 ]' "host control reaches loopback listener ($HOST_CONNECTIONS requests)"

echo
echo "Legacy summary written to $SUMMARY"
column -t -s $'\t' "$SUMMARY" 2>/dev/null || cat "$SUMMARY"
echo
if [ "$FAILURES" -ne 0 ]; then
  echo "FAILURES=$FAILURES" >&2
  exit 1
fi
echo "ALL_CASES_OK"
