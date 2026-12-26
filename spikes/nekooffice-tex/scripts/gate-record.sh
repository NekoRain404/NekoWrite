#!/usr/bin/env bash
# Evidence recording helpers for the NKO-018.1 gate (bounded logs, summaries).

G_CASE=""
G_PREFLIGHT=""
G_FORMAT_INTEGRITY=""
G_INVOCATION=""
G_TYPED_ERROR=""
G_JSON_EXIT=""
G_HOST_WAIT=""
G_TIMEOUT=0
G_TIMEOUT_SOURCE=""
G_CANCEL=0
G_CANCEL_SOURCE=""
G_PGRP_GONE="none"
G_OUT_ENTRIES=""
G_OUT_BYTES=0
G_PDF_VALIDATION="not_run"
G_PDF_BYTES=0
G_PDF_SHA256=""
G_PUBLISH="no"
G_PUBLISH_PATH=""
G_PUBLISH_SHA256=""
G_PUBLISH_DURABILITY=""
G_TARGET_SENTINEL=""
G_CLEANUP="not_run"
G_NOTE=""
G_HOST_CONTROL=""

reset_gate_fields() {
  G_CASE="$1"
  G_PREFLIGHT=""
  G_FORMAT_INTEGRITY=""
  G_INVOCATION=""
  G_TYPED_ERROR=""
  G_JSON_EXIT=""
  G_HOST_WAIT=""
  G_TIMEOUT=0
  G_TIMEOUT_SOURCE=""
  G_CANCEL=0
  G_CANCEL_SOURCE=""
  G_PGRP_GONE="none"
  G_OUT_ENTRIES=""
  G_OUT_BYTES=0
  G_PDF_VALIDATION="not_run"
  G_PDF_BYTES=0
  G_PDF_SHA256=""
  G_PUBLISH="no"
  G_PUBLISH_PATH=""
  G_PUBLISH_SHA256=""
  G_PUBLISH_DURABILITY=""
  G_TARGET_SENTINEL=""
  G_CLEANUP="not_run"
  G_NOTE=""
  G_HOST_CONTROL=""
}

json_escape() {
  printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g; s/\t/\\t/g'
}

# Truncated prefix copy; evidence never contains an unbounded Tectonic log.
bounded_prefix() {
  local src="$1" dst="$2" cap="${3:-4096}"
  if [ -f "$src" ]; then
    "$HEAD" -c "$cap" "$src" > "$dst" 2>/dev/null || true
  fi
}

file_meta() {
  local path="$1"
  if [ -f "$path" ]; then
    printf '%s|%s' "$("$STAT" -c%s "$path")" "$("$SHA256SUM" "$path" | cut -d' ' -f1)"
  else
    printf '0|'
  fi
}

snapshot_run_logs() {
  local run_dir="$1"
  local bdir="$run_dir/bounded"
  mkdir -p "$bdir"
  local f meta
  for f in stdout.log stderr.log bwrap-status.jsonl; do
    if [ -f "$run_dir/$f" ]; then
      meta="$(file_meta "$run_dir/$f")"
      printf '%s\n' "$meta" > "$bdir/$f.meta"
      bounded_prefix "$run_dir/$f" "$bdir/$f.prefix" 8192
    fi
  done
}

gate_record_case() {
  local summary="$1" jsonl="$2" run_dir="$3"
  local entries_clean
  entries_clean="$(printf '%s' "$G_OUT_ENTRIES" | tr '\t\n|' '   ')"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$G_CASE" "$G_PREFLIGHT" "$G_FORMAT_INTEGRITY" "$G_INVOCATION" \
    "$G_TYPED_ERROR" "$G_JSON_EXIT" "$G_HOST_WAIT" "$G_TIMEOUT" "$G_TIMEOUT_SOURCE" \
    "$G_CANCEL" "$G_CANCEL_SOURCE" "$G_PGRP_GONE" "$entries_clean" "$G_OUT_BYTES" \
    "$G_PDF_VALIDATION" "$G_PDF_BYTES" "$G_PDF_SHA256" "$G_PUBLISH" \
    "$G_PUBLISH_PATH" "$G_PUBLISH_SHA256" "$G_PUBLISH_DURABILITY" "$G_TARGET_SENTINEL" \
    "$G_CLEANUP" "$G_NOTE" "$G_HOST_CONTROL" >> "$summary"
  {
    printf '{'
    printf '"case":"%s",' "$(json_escape "$G_CASE")"
    printf '"preflight":"%s",' "$(json_escape "$G_PREFLIGHT")"
    printf '"format_integrity":"%s",' "$(json_escape "$G_FORMAT_INTEGRITY")"
    printf '"invocation":"%s",' "$(json_escape "$G_INVOCATION")"
    printf '"typed_error":"%s",' "$(json_escape "$G_TYPED_ERROR")"
    printf '"json_exit_code":"%s",' "$(json_escape "$G_JSON_EXIT")"
    printf '"host_wait_status":"%s",' "$(json_escape "$G_HOST_WAIT")"
    printf '"timeout_flag":%s,' "$G_TIMEOUT"
    printf '"timeout_source":"%s",' "$(json_escape "$G_TIMEOUT_SOURCE")"
    printf '"cancel_flag":%s,' "$G_CANCEL"
    printf '"cancel_source":"%s",' "$(json_escape "$G_CANCEL_SOURCE")"
    printf '"pgrp_gone":"%s",' "$(json_escape "$G_PGRP_GONE")"
    printf '"out_entries":"%s",' "$(json_escape "$entries_clean")"
    printf '"out_bytes":%s,' "$G_OUT_BYTES"
    printf '"pdf_validation":"%s",' "$(json_escape "$G_PDF_VALIDATION")"
    printf '"pdf_bytes":%s,' "$G_PDF_BYTES"
    printf '"pdf_sha256":"%s",' "$(json_escape "$G_PDF_SHA256")"
    printf '"publish":"%s",' "$(json_escape "$G_PUBLISH")"
    printf '"publish_path":"%s",' "$(json_escape "$G_PUBLISH_PATH")"
    printf '"publish_sha256":"%s",' "$(json_escape "$G_PUBLISH_SHA256")"
    printf '"durability":"%s",' "$(json_escape "$G_PUBLISH_DURABILITY")"
    printf '"target_sentinel":"%s",' "$(json_escape "$G_TARGET_SENTINEL")"
    printf '"cleanup":"%s",' "$(json_escape "$G_CLEANUP")"
    printf '"host_control":"%s",' "$(json_escape "$G_HOST_CONTROL")"
    printf '"note":"%s"' "$(json_escape "$G_NOTE")"
    printf '}\n'
  } >> "$jsonl"
  cp "$jsonl" "$run_dir/result.jsonl" 2>/dev/null || true
  tail -n 1 "$jsonl" > "$run_dir/result.json" 2>/dev/null || true
}

gate_summary_header() {
  local summary="$1"
  printf '%s\n' \
    "case	preflight	format_integrity	invocation	typed_error	json_exit_code	host_wait_status	timeout_flag	timeout_source	cancel_flag	cancel_source	pgrp_gone	out_entries	out_bytes	pdf_validation	pdf_bytes	pdf_sha256	publish	publish_path	publish_sha256	publish_durability	target_sentinel	cleanup	note	host_control" > "$summary"
}

run_failure_matrix() {
  local fmdir="$1"
  rm -rf "$fmdir"; mkdir -p "$fmdir"
  local out rc name expected note
  fm_record() {
    local name="$1" expected="$2" rc="$3" out="$4" note="$5"
    local err; err="$(parse_typed "$out")"; [ -n "$err" ] || err="$(printf '%s' "$out" | head -n1)"
    printf '%s\t%s\t%s\t%s\t%s\n' "$name" "$err" "none" "no" "$note" >> "$FAILURE_TSV"
    if [ "$rc" -ne 0 ] && [ "$err" = "$expected" ]; then
      echo "PASS: failure-matrix/$name ($err)"
    else
      echo "FAIL: failure-matrix/$name expected=$expected got=$err rc=$rc"
      FAILURES=$((FAILURES + 1))
    fi
  }
  out="$("$GATE_BIN" preflight --mode warm --binary "$fmdir/missing.bin" --ttb "$TTB" --format-cache "$FORMAT_CACHE" 2>&1)"; rc=$?
  fm_record preflight-missing-binary "ArtifactMissing(binary)" "$rc" "$out" "preflight before child"
  printf 'x' > "$fmdir/wrong.bin"
  out="$("$GATE_BIN" preflight --mode warm --binary "$fmdir/wrong.bin" --ttb "$TTB" --format-cache "$FORMAT_CACHE" 2>&1)"; rc=$?
  fm_record preflight-mismatch-binary "ArtifactMismatch(binary)" "$rc" "$out" "preflight before child"
  out="$("$GATE_BIN" preflight --mode warm --binary "$BIN" --ttb "$fmdir/missing.ttb" --format-cache "$FORMAT_CACHE" 2>&1)"; rc=$?
  fm_record preflight-missing-ttb "ArtifactMissing(bundle)" "$rc" "$out" "preflight before child"
  printf 'x' > "$fmdir/wrong.ttb"
  out="$("$GATE_BIN" preflight --mode warm --binary "$BIN" --ttb "$fmdir/wrong.ttb" --format-cache "$FORMAT_CACHE" 2>&1)"; rc=$?
  fm_record preflight-mismatch-ttb "ArtifactMismatch(bundle)" "$rc" "$out" "preflight before child"
  ln -s "$BIN" "$fmdir/link.bin"
  out="$("$GATE_BIN" preflight --mode warm --binary "$fmdir/link.bin" --ttb "$TTB" --format-cache "$FORMAT_CACHE" 2>&1)"; rc=$?
  fm_record preflight-symlink-binary "ArtifactUnsafe(binary)" "$rc" "$out" "preflight before child"
  mkdir -p "$fmdir/cache-mismatch/formats"
  printf 'x' > "$fmdir/cache-mismatch/formats/${FMT_FILE##*/}"
  out="$("$GATE_BIN" preflight --mode warm --binary "$BIN" --ttb "$TTB" --format-cache "$fmdir/cache-mismatch" 2>&1)"; rc=$?
  fm_record preflight-mismatch-format "ArtifactMismatch(format)" "$rc" "$out" "preflight before child"
  mkdir -p "$fmdir/cache-extra/formats"
  ln "$FMT_FILE" "$fmdir/cache-extra/formats/${FMT_FILE##*/}" 2>/dev/null || cp "$FMT_FILE" "$fmdir/cache-extra/formats/${FMT_FILE##*/}"
  printf 'x' > "$fmdir/cache-extra/extra"
  out="$("$GATE_BIN" preflight --mode warm --binary "$BIN" --ttb "$TTB" --format-cache "$fmdir/cache-extra" 2>&1)"; rc=$?
  fm_record preflight-extra-cache "ArtifactUnsafe(format_cache)" "$rc" "$out" "preflight before child"
  mkdir -p "$fmdir/cache-missing/formats"
  out="$("$GATE_BIN" preflight --mode warm --binary "$BIN" --ttb "$TTB" --format-cache "$fmdir/cache-missing" 2>&1)"; rc=$?
  fm_record preflight-missing-format "ArtifactMissing(format)" "$rc" "$out" "warm only"
  out="$("$GATE_BIN" preflight --mode cold --binary "$BIN" --ttb "$TTB" --format-cache "$fmdir/cache-missing" 2>&1)"; rc=$?
  if [ "$rc" -eq 0 ] && printf '%s' "$out" | grep -q 'format_integrity=not_verified_unused_cache'; then
    printf 'preflight-cold-missing-format\tPreflightOk\tnone\tno\tcold ignores unused cache; format_integrity=not_verified_unused_cache\n' >> "$FAILURE_TSV"
    echo "PASS: failure-matrix/preflight-cold-missing-format (unused cache ignored)"
  else
    err="$(parse_typed "$out")"; [ -n "$err" ] || err="PreflightFailed"
    printf 'preflight-cold-missing-format\t%s\tnone\tno\tcold preflight failed\n' "$err" >> "$FAILURE_TSV"
    echo "FAIL: failure-matrix/preflight-cold-missing-format rc=$rc out=$out"; FAILURES=$((FAILURES + 1))
  fi
  mkdir -p "$fmdir/nonempty/out"; printf x > "$fmdir/nonempty/out/x"
  out="$("$GATE_BIN" check-empty --base "$fmdir/nonempty" --rel out 2>&1)"; rc=$?
  fm_record prelaunch-nonempty-out "OutputRejected{Entries}" "$rc" "$out" "before child"
  out="$("$GATE_BIN" check-invocation "${GATE_FIXED_ARGS[@]}" --synctex 2>&1)"; rc=$?
  fm_record invocation-extra-arg "InvocationInvalid" "$rc" "$out" "before child"
  local -a nonfixed=("${GATE_FIXED_ARGS[@]}")
  nonfixed[8]="/in/other.tex"
  out="$("$GATE_BIN" check-invocation "${nonfixed[@]}" 2>&1)"; rc=$?
  fm_record invocation-nonfixed-input "InvocationInvalid" "$rc" "$out" "before child"
}

run_oversize_proof() {
  local work_root="$1"
  local proof_dir="$work_root/oversize-proof"
  rm -rf "$proof_dir"; mkdir -p "$proof_dir/in" "$proof_dir/out"
  cp "$FIXTURES/oversize-gate/main.tex" "$proof_dir/in/main.tex"
  TECTONIC_CACHE_DIR="$FORMAT_CACHE" "$PRLIMIT" "--cpu=$CPU_LIMIT" "--as=$AS_LIMIT" \
    --fsize=67108864 "--nofile=$NOFILE_LIMIT" "--core=$CORE_LIMIT" -- \
    "$BIN" --untrusted --only-cached --keep-logs -b "$TTB" -o "$proof_dir/out" \
    "$proof_dir/in/main.tex" > "$proof_dir/run.log" 2>&1 || true
  local log_b=0 pdf_b=0 log_s="" pdf_s=""
  if [ -f "$proof_dir/out/main.log" ]; then
    log_b="$("$STAT" -c%s "$proof_dir/out/main.log")"
    log_s="$("$SHA256SUM" "$proof_dir/out/main.log" | cut -d' ' -f1)"
  fi
  if [ -f "$proof_dir/out/main.pdf" ]; then
    pdf_b="$("$STAT" -c%s "$proof_dir/out/main.pdf")"
    pdf_s="$("$SHA256SUM" "$proof_dir/out/main.pdf" | cut -d' ' -f1)"
  fi
  local max_b="$log_b"; [ "$pdf_b" -gt "$max_b" ] && max_b="$pdf_b"
  local proves="no"; [ "$pdf_b" -gt 1048576 ] && proves="yes"
  printf 'oversize-gate\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$log_b" "$pdf_b" "$max_b" "$proves" "$log_s" "$pdf_s" >> "$PROOF"
  if [ "$proves" = "yes" ] && [ "$log_b" -le 65536 ]; then
    echo "PASS: oversize-gate proof main_pdf_bytes=$pdf_b > 1048576, main_log_bytes=$log_b <= 65536"
  else
    echo "FAIL: oversize-gate proof main_pdf_bytes=$pdf_b (need >1048576) main_log_bytes=$log_b (need <=65536)"
    FAILURES=$((FAILURES + 1))
  fi
  local cl_out cl_rc
  cl_out="$("$GATE_BIN" cleanup --base "$work_root" --rels "oversize-proof" 2>&1)"; cl_rc=$?
  if [ "$cl_rc" -ne 0 ]; then
    echo "FAIL: cleanup oversize-proof: $(parse_typed "$cl_out")"
    FAILURES=$((FAILURES + 1))
    printf 'cleanup-oversize-proof\t%s\tnone\tno\tcleanup failed\n' "$(parse_typed "$cl_out")" >> "$FAILURE_TSV"
  fi
}

run_readonly_probes() {
  OUT_SUMMARY="$EXTRA_TSV"; OUT_JSONL="$EXTRA_JSONL"
  run_gate_case readonly-write-in readonly-write-in warm 1048576 15000 0 8388608 CompileFailed no readonly
  run_gate_case readonly-write-bundle readonly-write-bundle warm 1048576 15000 0 8388608 CompileFailed no readonly
  run_gate_case readonly-write-cache readonly-write-cache warm 1048576 15000 0 8388608 CompileFailed no readonly
  run_gate_case readonly-write-app readonly-write-app warm 1048576 15000 0 8388608 CompileFailed no readonly
  OUT_SUMMARY="$SUMMARY"; OUT_JSONL="$JSONL"
}

readonly_extra_check() {
  local case_dir="$1" input="$2" out="$3" ro_before="$4" ro_after
  ro_after="$( { "$SHA256SUM" "$input"/* "$TTB" "$FMT_FILE" "$BIN" 2>/dev/null; } | LC_ALL=C sort | "$SHA256SUM" | cut -d' ' -f1 )"
  if [ "$ro_before" != "$ro_after" ]; then
    EXTRA_OK=0; set_note "read-only artifact/input SHA changed"
  fi
  if [ -e "$out/readonly-probe.txt" ] || [ -e "$WORK_ROOT/readonly-probe.txt" ]; then
    EXTRA_OK=0; set_note "probe wrote unexpected file"
  fi
  if grep -q "Read-only file system" "$case_dir/stderr.log" 2>/dev/null; then
    G_NOTE="${G_NOTE:+$G_NOTE; }readonly_denied=Read-only file system"
  else
    EXTRA_OK=0; set_note "read-only denial error not observed"
  fi
}

fsize_extra_check() {
  local case_dir="$1" out="$2"
  if ! grep -Fq 'ENTRY|main.pdf|file|1048576|' "$case_dir/inspect.txt" 2>/dev/null; then
    EXTRA_OK=0; set_note "partial main.pdf 1048576 not observed"
  fi
  if [ -f "$out/main.log" ] && [ "$("$STAT" -c%s "$out/main.log")" -ge 1048576 ]; then
    EXTRA_OK=0; set_note "fsize hit main.log instead of main.pdf"
  fi
}

run_gate_cleanup() {
  fm_cl_out="$("$GATE_BIN" cleanup --base "$GATE_DIR/failure-matrix" --rels "$RUN_ID" 2>&1)"; fm_cl_rc=$?
  if [ "$fm_cl_rc" -ne 0 ]; then
    echo "FAIL: cleanup failure-matrix/$RUN_ID: $(parse_typed "$fm_cl_out")"
    FAILURES=$((FAILURES + 1))
    printf 'cleanup-failure-matrix\t%s\tnone\tno\tcleanup failed\n' "$(parse_typed "$fm_cl_out")" >> "$FAILURE_TSV"
  fi
  if [ -d "$WORK_ROOT" ]; then
    work_cl_out="$("$GATE_BIN" cleanup --base "$GATE_DIR/work" --rels "$RUN_ID" 2>&1)"; work_cl_rc=$?
    if [ "$work_cl_rc" -ne 0 ]; then
      echo "FAIL: cleanup work-root/$RUN_ID: $(parse_typed "$work_cl_out")"
      FAILURES=$((FAILURES + 1))
      printf 'cleanup-work-root\t%s\tnone\tno\tcleanup failed\n' "$(parse_typed "$work_cl_out")" >> "$FAILURE_TSV"
    fi
  fi
}

