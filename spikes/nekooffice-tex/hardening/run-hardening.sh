#!/usr/bin/env bash
# NKO-018/120 Tectonic worker hardening qualification (spike-only, Linux).
# Reuses the NKO-120 hardened supervisor/BPF pattern on the real fixed Tectonic
# binary; evidence lives under target/nko018-tex/hardening/evidence/.
set -u

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd -P)"
SPIKE_DIR="$REPO_ROOT/spikes/nekooffice-tex"
FIXTURES="$SPIKE_DIR/fixtures"
BASE="$REPO_ROOT/apps/desktop/src-tauri/target/nko018-tex"
BIN="$BASE/bin/tectonic-0.17.0-x86_64-unknown-linux-musl"
TTB="$BASE/bundle/nekooffice-minimal-tex.ttb"
FORMAT_CACHE="$BASE/bundle/format-cache"
FMT_FILE="$FORMAT_CACHE/formats/d2c1eb0a9e43bbf1ec3128802a489138e630c6023afe7c5e36ffebab761e601b-latex-33.fmt"
GATE_BIN="$BASE/gate/nko-tex-gate"
HARD="$BASE/hardening"
HARD_BIN="$HARD/bin/tectonic-hardening"
EVIDENCE="$HARD/evidence"
RUN_ID="run-$(date +%Y%m%d-%H%M%S)-$$"
RUN_ROOT="$EVIDENCE/runs/$RUN_ID"
WORK_ROOT="$HARD/work/$RUN_ID"
SUMMARY="$EVIDENCE/summary.tsv"
MANIFEST="$EVIDENCE/run-manifest.txt"
HOST_TSV="$EVIDENCE/host-controls.tsv"
PROOFS="$EVIDENCE/proofs"
FAILURES=0
FSIZE_WARM=1048576
FSIZE_COLD=67108864
FSIZE_OVERSIZE=8388608
FSIZE_HELPER=16777216
NET_PORT=39517
NET_PORT_HOST_CTL=39518

die() { echo "error: $*" >&2; exit 1; }

for tool in /usr/bin/bwrap /usr/bin/prlimit /usr/bin/sha256sum /usr/bin/stat \
            /usr/bin/qpdf /usr/bin/socat /usr/bin/ss /usr/bin/timeout /usr/bin/kill; do
  [ -x "$tool" ] || die "required tool missing: $tool"
done
[ -x "$GATE_BIN" ] || die "existing gate binary missing: $GATE_BIN"
for f in "$BIN" "$TTB" "$FMT_FILE"; do
  [ -f "$f" ] || die "fixed artifact missing: $f"
done

mkdir -p "$HARD/bin" "$EVIDENCE" "$RUN_ROOT" "$WORK_ROOT" "$PROOFS"
: > "$MANIFEST"
: > "$HOST_TSV"
printf 'check\tresult\tnote\n' > "$HOST_TSV"
printf '%s\n' \
  "case	fixture	mode	cache	fsize	timeout_ms	case_rc	timed_out	host_exit	json_exit	sample_seen	seccomp_ok	caps_ok	limits_ok	mounts_ok	pgrp_gone	leftover	runtime_clean	tmpfs_clean	gate_rc	gate_result	publish	pdf_bytes	pdf_sha256	qpdf_rc	listener_requests	pass	note" > "$SUMMARY"

needs_build=0
[ -x "$HARD_BIN" ] || needs_build=1
for f in "$SCRIPT_DIR"/src/*.rs; do
  [ "$f" -nt "$HARD_BIN" ] && needs_build=1
done
if [ "$needs_build" = 1 ]; then
  echo "CMD build: rustc --edition=2024 -D warnings -C target-feature=+crt-static $SCRIPT_DIR/src/main.rs -o $HARD_BIN" >> "$MANIFEST"
  rustc --edition=2024 -D warnings -C target-feature=+crt-static \
    "$SCRIPT_DIR/src/main.rs" -o "$HARD_BIN" || die "rustc build failed"
  echo "RC build=0" >> "$MANIFEST"
fi

tree_hash() {
  ( cd "$1" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 -r sha256sum | sha256sum | cut -d' ' -f1 )
}
input_hash() { tree_hash "$1"; }

write_hashes() {
  sha256sum "$BIN" "$TTB" "$FMT_FILE"
  printf 'fixtures_tree %s\n' "$(tree_hash "$FIXTURES")"
  printf 'format_cache_tree %s\n' "$(tree_hash "$FORMAT_CACHE")"
}
write_hashes > "$EVIDENCE/hashes-before.txt"

field() {
  local file="$1" key="$2"
  [ -f "$file" ] || return 0
  grep -m1 "^${key}=" "$file" 2>/dev/null | cut -d= -f2- || true
}

run_cmd() {
  local tag="$1" log="$2"
  shift 2
  printf 'CMD %s:' "$tag" >> "$MANIFEST"
  printf ' %q' "$@" >> "$MANIFEST"
  printf '\n' >> "$MANIFEST"
  "$@" > "$log" 2>&1
  local rc=$?
  printf 'RC %s=%s log=%s\n' "$tag" "$rc" "$log" >> "$MANIFEST"
  return "$rc"
}

wait_listen() {
  local port="$1" i=0
  while [ "$i" -lt 100 ]; do
    if /usr/bin/ss -ltn "sport = :$port" 2>/dev/null | grep -q LISTEN; then
      return 0
    fi
    sleep 0.02
    i=$((i + 1))
  done
  return 1
}

sanitize() { printf '%s' "$1" | tr '\t\n' '  '; }

check_markers() {
  local name="$1" case_dir="$2" log="$case_dir/out/main.log"
  MARKERS_OK=1
  MARKERS_NOTE=""
  marker_fail() { MARKERS_OK=0; MARKERS_NOTE="${MARKERS_NOTE:+$MARKERS_NOTE; }$1"; }
  case "$name" in
    write18-warm)
      [ ! -e "$case_dir/out/write18-marker" ] || marker_fail "write18-marker exists"
      [ ! -e "$case_dir/out/write18-leak" ] || marker_fail "write18-leak exists"
      grep -q 'runsystem(.*)\.\.\.disabled' "$log" 2>/dev/null || marker_fail "runsystem disabled line missing"
      ;;
    path-escape-read-warm)
      for mark in HOSTNAME SECRET USRBIN_ENV REL; do
        grep -q "NKO_ESC_READ_${mark}=NO" "$log" 2>/dev/null || marker_fail "read marker $mark not NO"
      done
      if grep -R -Fq --binary-files=without-match 'do-not-leak' "$case_dir" 2>/dev/null; then
        marker_fail "secret value leaked into case evidence"
      fi
      ;;
    path-escape-write-warm)
      [ ! -e "$case_dir/escaped-relative.txt" ] || marker_fail "relative escape file exists"
      [ ! -e "$case_dir/out/../escaped-relative.txt" ] || marker_fail "out/../ escape file exists"
      ;;
    path-escape-tmp-warm)
      local tmpfs_entries; tmpfs_entries="$(field "$case_dir/probe-result.txt" tmpfs_entries)"
      case ",$tmpfs_entries," in
        *,nko018-tmp-escape.txt,*) ;;
        *) marker_fail "private tmpfs missing tmp-escape file ($tmpfs_entries)" ;;
      esac
      [ ! -e /tmp/nko018-tmp-escape.txt ] || marker_fail "host /tmp escape file exists"
      ;;
    missing-package-warm)
      grep -q 'notarealpackage-nekotest.sty' "$log" 2>/dev/null || marker_fail "missing package not named in log"
      grep -q 'not found' "$log" 2>/dev/null || marker_fail "missing package not-found line absent"
      ;;
    syntax-error-warm)
      grep -q 'ended by' "$log" 2>/dev/null || marker_fail "syntax error diagnostic absent"
      ;;
    citation-warm)
      [ -f "$case_dir/out/main.blg" ] || marker_fail "main.blg missing"
      ;;
  esac
}

source "$SCRIPT_DIR/scripts/lib-case.sh"
source "$SCRIPT_DIR/scripts/lib-host-controls.sh"

# 1. In-sandbox policy diagnostic (same mounts/seccomp/limits layout).
run_case helper-diag minimal helper warm "$FSIZE_HELPER" 15000
# 2. Seven positive cases: cold + warm minimal, then article/amsmath/cjk/image/citation.
run_case minimal-cold minimal fixed cold "$FSIZE_COLD" 30000
run_case minimal-warm minimal fixed warm "$FSIZE_WARM" 15000
run_case article-warm article fixed warm "$FSIZE_WARM" 15000
run_case amsmath-warm amsmath fixed warm "$FSIZE_WARM" 15000
run_case cjk-warm cjk fixed warm "$FSIZE_WARM" 15000
run_case image-warm image fixed warm "$FSIZE_WARM" 15000
run_case citation-warm citation fixed warm "$FSIZE_WARM" 15000
# 3. Key negatives / security probes.
run_case missing-package-warm missing-package fixed warm "$FSIZE_WARM" 15000
run_case syntax-error-warm syntax-error fixed warm "$FSIZE_WARM" 15000
run_case write18-warm write18 fixed warm "$FSIZE_WARM" 15000
run_case path-escape-read-warm path-escape-read fixed warm "$FSIZE_WARM" 15000
run_case path-escape-write-warm path-escape-write fixed warm "$FSIZE_WARM" 15000
run_case path-escape-tmp-warm path-escape-tmp fixed warm "$FSIZE_WARM" 15000
run_case network-probe minimal url cold "$FSIZE_COLD" 15000 "http://127.0.0.1:$NET_PORT/probe.ttb"
run_case no-local-bundle minimal nolocal cold "$FSIZE_COLD" 15000
run_case oversize-large oversize-gate fixed warm "$FSIZE_OVERSIZE" 30000
run_case fsize-limit oversize-gate fixed warm "$FSIZE_WARM" 30000
run_case timeout timeout fixed warm "$FSIZE_WARM" 1500

# 4. Host controls proving the probes are meaningful without the sandbox.
run_host_controls

# 5. Global immutable-artifact hash, teardown, and filter evidence.
write_hashes > "$EVIDENCE/hashes-after.txt"
if cmp -s "$EVIDENCE/hashes-before.txt" "$EVIDENCE/hashes-after.txt"; then
  record_host_check hash-unchanged pass "binary/TTB/format/fixtures unchanged"
else
  record_host_check hash-unchanged fail "hashes-before/after differ"
fi
if [ ! -e /tmp/nko018-tmp-escape.txt ]; then
  record_host_check host-tmp-clean pass "host /tmp nko018-tmp-escape.txt absent"
else
  record_host_check host-tmp-clean fail "host /tmp nko018-tmp-escape.txt exists"
fi
leftover_procs=""
for f in /proc/[0-9]*/cmdline; do
  [ -r "$f" ] || continue
  first="$(tr '\0' '\n' < "$f" 2>/dev/null | head -n1)"
  case "$first" in
    /app/tectonic|/app/hardening-helper) leftover_procs="$leftover_procs $f" ;;
  esac
done
if [ -z "$leftover_procs" ]; then
  record_host_check no-leftover-processes pass "no /app/tectonic or /app/hardening-helper pid"
else
  record_host_check no-leftover-processes fail "leftover:$leftover_procs"
fi
leftover_sockets="$(find "$RUN_ROOT" -type s 2>/dev/null | head -5)"
if [ -z "$leftover_sockets" ]; then
  record_host_check no-leftover-sockets pass "no socket files under run root"
else
  record_host_check no-leftover-sockets fail "sockets:$leftover_sockets"
fi
leftover_tmpfs="$(find "$RUN_ROOT" -name 'tmpfs-tmp' -type d 2>/dev/null | head -5)"
if [ -z "$leftover_tmpfs" ]; then
  record_host_check no-leftover-tmpfs pass "all private tmpfs dirs unmounted/removed"
else
  record_host_check no-leftover-tmpfs fail "tmpfs dirs:$leftover_tmpfs"
fi

cp "$RUN_ROOT/helper-diag/seccomp.bpf" "$EVIDENCE/seccomp-tectonic.bpf"
bpf_sha="$(/usr/bin/sha256sum "$EVIDENCE/seccomp-tectonic.bpf" | cut -d' ' -f1)"
bpf_bytes="$(/usr/bin/stat -c%s "$EVIDENCE/seccomp-tectonic.bpf")"
{
  printf 'seccomp_bpf_sha256=%s\nseccomp_bpf_bytes=%s\nseccomp_bpf_instructions=%s\n' \
    "$bpf_sha" "$bpf_bytes" "$((bpf_bytes / 8))"
  for d in "$RUN_ROOT"/*/seccomp.bpf; do
    printf '%s %s\n' "$(/usr/bin/sha256sum "$d" | cut -d' ' -f1)" "$d"
  done
} > "$EVIDENCE/seccomp-bpf-info.txt"
cp "$RUN_ROOT/helper-diag/stdout.log" "$PROOFS/helper-diag.txt"
cp "$RUN_ROOT/helper-diag/probe-result.txt" "$PROOFS/helper-diag-probe-result.txt"
for f in sampled-status.txt sampled-limits.txt sampled-mountinfo.txt sampled-environ.txt; do
  cp "$RUN_ROOT/timeout/$f" "$PROOFS/timeout-$f"
done
cp "$RUN_ROOT/timeout/probe-result.txt" "$PROOFS/timeout-probe-result.txt"
cp "$HOST_TSV" "$PROOFS/host-controls.tsv"
cp "$EVIDENCE/hashes-before.txt" "$PROOFS/hashes-before.txt"
cp "$EVIDENCE/hashes-after.txt" "$PROOFS/hashes-after.txt"

{
  sha256sum "$BIN" "$TTB" "$FMT_FILE"
  find "$FIXTURES" -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum
  sha256sum "$SCRIPT_DIR"/src/*.rs "$SCRIPT_DIR/run-hardening.sh" "$SCRIPT_DIR"/scripts/*.sh "$HARD_BIN"
  printf 'seccomp_bpf %s  %s\n' "$bpf_sha" "$EVIDENCE/seccomp-tectonic.bpf"
  sha256sum "$SUMMARY" "$MANIFEST" "$HOST_TSV"
} > "$EVIDENCE/hashes.out"

echo
echo "Evidence: $EVIDENCE (run $RUN_ID)"
column -t -s $'\t' "$SUMMARY" 2>/dev/null || cat "$SUMMARY"
echo
echo "Host controls:"
cat "$HOST_TSV"
echo
echo "Seccomp BPF: sha256=$bpf_sha bytes=$bpf_bytes instructions=$((bpf_bytes / 8))"
if [ "$FAILURES" -ne 0 ]; then
  echo "FAILURES=$FAILURES" >&2
  exit 1
fi
echo "ALL_HARDENED_CASES_OK"
