#!/usr/bin/env bash
# NKO-120 media-extension spike runner (spike-only; does NOT complete NKO-120/116).
# Runs fixed worker/fixtures under the hardened supervisor (user+mount ns,
# noexec/nosuid/nodev rw mounts, 16MiB /tmp, hard4096, allow-clone BPF,
# seccomp=2/filters=1, caps=0) for media-bearing PPTX + DOCX/XLSX contrast:
# LOAD -> DOC_SIZE -> edit -> EXPORT_PDF (best effort) -> SAVE_AS -> close ->
# shutdown, a fresh-worker reopen of the saved file, and in-sandbox strace
# (unfiltered + filtered via seccomp-exec) for syscall/exec/plugin audit.
set -u
W=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$W/../../../.." && pwd)
PB=$ROOT/references/nekooffice/elyoffice/engines/prebuilt
WORKER=$PB/worker-target/release/ely-lok-worker
INST=$PB/snapshot-ff46e5a6/engines/lo-src/instdir
FIXROOT=$PB/worker-sandbox-probe/fixtures
QUAL=$ROOT/spikes/nekooffice-lok/sandbox-probe/qualification-probe
EV=$W/evidence
WORK=$W/.work
BIN=$WORK/bin
CASES=$WORK/cases
PROBE=$BIN/media_probe
STRACE=/usr/bin/strace
AS_OUTER=8589934592
FILTER_EXPECT=0082c432edcd2f54ebd0309b42c7dbbbabb12249ac878fed646ebbe3bf7fa57e

rm -rf "$WORK"
mkdir -p "$BIN" "$CASES" "$EV/cases" "$EV/saved" "$WORK/traces"
rustc --edition=2024 -O -D warnings "$W/src/media_probe.rs" -o "$PROBE" || exit 1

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
  echo "CHECK $name ok=$ok"
  if [ "$ok" -ne 1 ]; then
    FAILS=$((FAILS + 1))
  fi
}

# Fixed artifact hashes must match qualification-probe's recorded hashes
# (same worker/libmergedlo/kernel-id/fixture inputs, same sha256sum ordering).
sha256sum "$WORKER" "$INST/program/libmergedlo.so" "$INST/program/ely-kernel-id" \
  "$FIXROOT/docx/input.docx" "$FIXROOT/xlsx/input.xlsx" "$FIXROOT/pptx/input.pptx" \
  > "$EV/fixed-hashes.out" 2>&1
if diff -u "$QUAL/evidence/fixed-hashes.out" "$EV/fixed-hashes.out" > "$EV/fixed-hashes.diff" 2>&1; then
  echo "CHECK fixed-hashes ok=1" >> "$MAN"
  echo "fixed-hashes ok=1"
else
  echo "CHECK fixed-hashes ok=0 diff=$EV/fixed-hashes.diff" >> "$MAN"
  echo "fixed-hashes ok=0"
  FAILS=$((FAILS + 1))
fi
prev_ifs=$IFS
IFS= read -r kernel_id_content < "$INST/program/ely-kernel-id"
IFS=$prev_ifs
printf '%s\n' "$kernel_id_content" > "$EV/kernel-id-content.out"
if [ "$kernel_id_content" = \
  "6057ad265a11ebe27d9f84f0cbbad871646e70007fc5fcc9b9993fe04c7d47c4" ]; then
  echo "CHECK kernel-id-content ok=1" >> "$MAN"
else
  echo "CHECK kernel-id-content ok=0" >> "$MAN"
  FAILS=$((FAILS + 1))
fi

sha256sum "$W"/samples/* > "$EV/samples-hashes.out"
sample_bytes=$(du -sb "$W/samples" | cut -f1)
echo "SAMPLES_BYTES=$sample_bytes" >> "$MAN"
if [ "$sample_bytes" -le 31457280 ]; then
  echo "CHECK samples-size ok=1 bytes=$sample_bytes" >> "$MAN"
else
  echo "CHECK samples-size ok=0 bytes=$sample_bytes" >> "$MAN"
  FAILS=$((FAILS + 1))
fi

: > "$WORK/filter-hashes.tmp"
: > "$WORK/filter-hashes-filtered.tmp"

SAMPLES=(
  "anim_audio|pptx|animation-sound-embedded.pptx"
  "video_mp4|pptx|video-loop-mute.pptx"
  "narration_m4a|pptx|narration.pptx"
  "bnc_av|pptx|bnc591147.pptx"
  "docx_image|docx|as_char_image.docx"
  "xlsx_image|xlsx|cell-borders.xlsx"
)

for entry in "${SAMPLES[@]}"; do
  IFS='|' read -r name fmt file <<< "$entry"
  stage=$WORK/stage/$name
  mkdir -p "$stage"
  cp "$W/samples/$file" "$stage/input.$fmt"

  # 1. Main lifecycle under hardened supervisor + allow-clone BPF.
  main_case="$name-main"
  run "$main_case" "$EV/cases/$name-main.out" \
    timeout 120s prlimit --as=$AS_OUTER:$AS_OUTER -- \
    "$PROBE" case "$WORKER" "$INST" "$stage" "$CASES" hard4096 "$main_case" \
    "$fmt" full hardened allow-clone off
  check_log "$main_case" "$EV/cases/$name-main.out" \
    "FORMAT_OK case=$main_case" \
    "CLEANUP $main_case token_pids=[] socket_exists=false temp_exists=false" \
    "EDIT_RESULT ok=" \
    "EXPORT_PDF_RESULT ok="
  if [ -f "$CASES/$main_case/worker.seccomp.bpf" ]; then
    sha256sum "$CASES/$main_case/worker.seccomp.bpf" >> "$WORK/filter-hashes.tmp"
  fi
  if [ -f "$CASES/$main_case/out/saved.$fmt" ]; then
    cp "$CASES/$main_case/out/saved.$fmt" "$EV/saved/$name-saved.$fmt"
    python3 "$W/inspect_media.py" "$stage/input.$fmt" "$CASES/$main_case/out/saved.$fmt" \
      > "$EV/media-diff-$name.txt" 2>&1
    irc=$?
    echo "RC inspect-media-$name=$irc" >> "$MAN"
    if [ "$irc" -ne 0 ]; then FAILS=$((FAILS + 1)); fi
  else
    echo "MISSING saved output for $main_case" >> "$MAN"
    FAILS=$((FAILS + 1))
  fi
  if [ -f "$CASES/$main_case/worker.log" ]; then
    cp "$CASES/$main_case/worker.log" "$EV/cases/$name-main.worker.log"
  fi
  if [ -f "$CASES/$main_case/out/export.pdf" ]; then
    cp "$CASES/$main_case/out/export.pdf" "$EV/saved/$name-export.pdf"
  fi

  # 2. Fresh worker reopens the saved output (new process, new bwrap instance).
  rstage=$WORK/stage-reopen/$name
  mkdir -p "$rstage"
  if [ -f "$CASES/$main_case/out/saved.$fmt" ]; then
    cp "$CASES/$main_case/out/saved.$fmt" "$rstage/input.$fmt"
    reopen_case="$name-reopen"
    run "$reopen_case" "$EV/cases/$name-reopen.out" \
      timeout 120s prlimit --as=$AS_OUTER:$AS_OUTER -- \
      "$PROBE" case "$WORKER" "$INST" "$rstage" "$CASES" hard4096 "$reopen_case" \
      "$fmt" reopen hardened allow-clone off
    check_log "$reopen_case" "$EV/cases/$name-reopen.out" \
      "REOPEN_OK case=$reopen_case" \
      "FORMAT_OK case=$reopen_case" \
      "CLEANUP $reopen_case token_pids=[] socket_exists=false temp_exists=false"
    if [ -f "$CASES/$reopen_case/out/resaved.$fmt" ]; then
      cp "$CASES/$reopen_case/out/resaved.$fmt" "$EV/saved/$name-resaved.$fmt"
      python3 "$W/inspect_media.py" "$rstage/input.$fmt" \
        "$CASES/$reopen_case/out/resaved.$fmt" \
        > "$EV/media-diff-$name-reopen.txt" 2>&1
      irc=$?
      echo "RC inspect-media-$name-reopen=$irc" >> "$MAN"
      if [ "$irc" -ne 0 ]; then FAILS=$((FAILS + 1)); fi
    fi
  fi

  # 3. In-sandbox strace with no seccomp: full syscall set for the same ops.
  tstage=$WORK/stage-trace/$name
  mkdir -p "$tstage"
  cp "$W/samples/$file" "$tstage/input.$fmt"
  trace_case="$name-trace"
  run "$trace_case" "$EV/cases/$name-trace.out" \
    timeout 120s prlimit --as=$AS_OUTER:$AS_OUTER -- \
    "$PROBE" case "$WORKER" "$INST" "$tstage" "$CASES" hard4096 "$trace_case" \
    "$fmt" full hardened none plain
  check_log "$trace_case" "$EV/cases/$name-trace.out" \
    "FORMAT_OK case=$trace_case" \
    "TRACE_FILES case=$trace_case" \
    "CLEANUP $trace_case token_pids=[] socket_exists=false temp_exists=false"
  mkdir -p "$WORK/traces/$name/plain"
  cp "$CASES/$trace_case"/out/trace* "$WORK/traces/$name/plain/" 2>/dev/null || true
  if [ -d "$CASES/$trace_case/out" ]; then
    python3 "$W/audit_trace.py" "$CASES/$trace_case/out" "$W/src/allowlist.rs" \
      plain "$trace_case" > "$EV/trace-audit-$name-plain.txt" 2>&1
    irc=$?
    echo "RC audit-$name-plain=$irc" >> "$MAN"
    if [ "$irc" -ne 0 ]; then FAILS=$((FAILS + 1)); fi
    check_log "audit-$name-plain" "$EV/trace-audit-$name-plain.txt" \
      "AUDIT_RESULT label=$trace_case mode=plain clean=True"
  fi

  # 4. In-sandbox strace with the allow-clone BPF installed by seccomp-exec
  #    in the traced child, so seccomp denials appear as ENOSYS in the trace.
  ftrace_case="$name-ftrace"
  run "$ftrace_case" "$EV/cases/$name-ftrace.out" \
    timeout 120s prlimit --as=$AS_OUTER:$AS_OUTER -- \
    "$PROBE" case "$WORKER" "$INST" "$tstage" "$CASES" hard4096 "$ftrace_case" \
    "$fmt" full hardened none filtered
  check_log "$ftrace_case" "$EV/cases/$name-ftrace.out" \
    "FORMAT_OK case=$ftrace_case" \
    "TRACE_FILES case=$ftrace_case" \
    "CLEANUP $ftrace_case token_pids=[] socket_exists=false temp_exists=false"
  mkdir -p "$WORK/traces/$name/filtered"
  cp "$CASES/$ftrace_case"/out/trace* "$WORK/traces/$name/filtered/" 2>/dev/null || true
  if [ -f "$CASES/$ftrace_case-filter.bpf" ]; then
    sha256sum "$CASES/$ftrace_case-filter.bpf" >> "$WORK/filter-hashes-filtered.tmp"
  fi
  if [ -d "$CASES/$ftrace_case/out" ]; then
    python3 "$W/audit_trace.py" "$CASES/$ftrace_case/out" "$W/src/allowlist.rs" \
      filtered "$ftrace_case" > "$EV/trace-audit-$name-filtered.txt" 2>&1
    irc=$?
    echo "RC audit-$name-filtered=$irc" >> "$MAN"
    if [ "$irc" -ne 0 ]; then FAILS=$((FAILS + 1)); fi
    check_log "audit-$name-filtered" "$EV/trace-audit-$name-filtered.txt" \
      "AUDIT_RESULT label=$ftrace_case mode=filtered clean=True" \
      "ENOSYS_TOTAL" "unexpected=0"
  fi
done

# Filter artifact hashes (all must be the fixed allow-clone BPF).
sort -k2 "$WORK/filter-hashes.tmp" > "$EV/filter-hash.out"
sort -k2 "$WORK/filter-hashes-filtered.tmp" > "$EV/filter-hash-filtered.out"
check_filter_hashes() {
  local label=$1 file=$2 want_n=$3
  local n=0 ok=1
  while read -r hash _rest; do
    n=$((n + 1))
    if [ "$hash" != "$FILTER_EXPECT" ]; then
      ok=0
      echo "FILTER_HASH_MISMATCH $label line=$hash" >> "$MAN"
    fi
  done < "$file"
  if [ "$n" -ne "$want_n" ]; then
    ok=0
    echo "FILTER_HASH_COUNT $label got=$n want=$want_n" >> "$MAN"
  fi
  echo "CHECK $label ok=$ok count=$n sha256=$FILTER_EXPECT" >> "$MAN"
  echo "$label ok=$ok count=$n"
  if [ "$ok" -ne 1 ]; then FAILS=$((FAILS + 1)); fi
}
check_filter_hashes filter-hash "$EV/filter-hash.out" 6
check_filter_hashes filter-hash-filtered "$EV/filter-hash-filtered.out" 6

# Union syscall-set summary across all sample traces.
if [ -d "$WORK/traces" ]; then
  python3 "$W/syscall_union.py" "$WORK/traces" "$W/src/allowlist.rs" > "$EV/trace-union.txt" 2>&1
  urc=$?
  echo "RC syscall-union=$urc" >> "$MAN"
  if [ "$urc" -ne 0 ]; then FAILS=$((FAILS + 1)); fi
  if grep -q 'UNION_RESULT clean=True' "$EV/trace-union.txt"; then
    echo "CHECK syscall-union ok=1" >> "$MAN"
  else
    echo "CHECK syscall-union ok=0" >> "$MAN"
    FAILS=$((FAILS + 1))
  fi
fi

# Archive raw traces (compressed) and remove them from the working tree.
if [ -d "$WORK/traces" ]; then
  tar -czf "$EV/traces.tar.gz" -C "$WORK" traces
  echo "TRACES_ARCHIVE_BYTES=$(stat -c %s "$EV/traces.tar.gz")" >> "$MAN"
fi

# Source/evidence hashes (no binary; .work is removed below).
sha256sum "$W"/src/*.rs "$W"/*.py "$W"/run-media-probe.sh "$W"/samples/* \
  "$EV"/fixed-hashes.out "$EV"/samples-hashes.out "$EV"/filter-hash.out \
  "$EV"/filter-hash-filtered.out "$EV"/trace-union.txt "$EV"/traces.tar.gz \
  > "$EV/hashes.out" 2>&1

{
  echo "PROBE_DIR_BYTES=$(du -sb "$W" | cut -f1)"
  echo "EVIDENCE_BYTES=$(du -sb "$EV" | cut -f1)"
  echo "CASES_BYTES=$(du -sb "$CASES" | cut -f1)"
  echo "WORK_BYTES=$(du -sb "$WORK" | cut -f1)"
  echo "TRACES_BYTES=$(du -sb "$WORK/traces" | cut -f1)"
  echo "SAMPLES_BYTES=$(du -sb "$W/samples" | cut -f1)"
} > "$EV/disk-delta.out"

# Remove transient build/case/trace directory after evidence capture.
rm -rf "$WORK"
if [ -e "$WORK" ]; then
  echo "CLEANUP_WORK_FAILED" >> "$MAN"
  FAILS=$((FAILS + 1))
fi
echo "CLEANUP_WORK_ABSENT=$(test ! -e "$WORK" && echo true || echo false)" >> "$MAN"
echo "CLEANUP_WORK_ABSENT=$(test ! -e "$WORK" && echo true || echo false)" >> "$EV/disk-delta.out"

# Residual process / socket / temp / work-dir checks after .work removal.
{
  echo "LEFTOVER_WORKERS:"
  ps -eo pid,ppid,args | grep -E 'ely-lok-worker.*lok-sec-' | grep -v grep || true
  echo "LEFTOVER_PROBES:"
  ps -eo pid,ppid,args | grep -E 'media_probe (case|seccomp-exec)' | grep -v grep || true
  echo "LEFTOVER_TRACES:"
  ps -eo pid,ppid,args | grep -E '/app/strace.*/out/trace' | grep -v grep || true
  echo "LEFTOVER_SOCKETS:"
  find "$W" -name '*.sock' -print 2>/dev/null || true
  echo "LEFTOVER_TMPDIRS:"
  find "$W" -path '*/profile/tmp/lok-sec-*' -print 2>/dev/null | head -20 || true
  echo "LEFTOVER_WORK_DIR:"
  test -e "$WORK" && echo "$WORK" || true
} > "$EV/cleanup-check.out" 2>&1
if grep -Eq 'ely-lok-worker.*lok-sec-' "$EV/cleanup-check.out" \
  || grep -Eq 'media_probe (case|seccomp-exec)' "$EV/cleanup-check.out" \
  || grep -Eq '/app/strace.*/out/trace' "$EV/cleanup-check.out" \
  || grep -Eq '^/.*\.sock$' "$EV/cleanup-check.out" \
  || grep -Eq 'profile/tmp/lok-sec-' "$EV/cleanup-check.out" \
  || grep -Eq '^/.*/\.work$' "$EV/cleanup-check.out"; then
  echo "LEFTOVER_RESIDUAL_FOUND" >> "$MAN"
  FAILS=$((FAILS + 1))
fi
echo "RUN_FAILS=$FAILS" >> "$MAN"
echo "RUN_FAILS=$FAILS"
[ "$FAILS" -eq 0 ]
