#!/usr/bin/env bash
# NKO-018.1 gate: fixed Tectonic invocation, sandbox supervision, output
# validation/quota/atomic publish and bounded evidence. Spike-only.
set -u

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib/sandbox.sh
source "$SCRIPT_DIR/lib/sandbox.sh"
# shellcheck source=gate-record.sh
source "$SCRIPT_DIR/gate-record.sh"

EVIDENCE="$BASE/evidence/gate"
RUN_ID="run-$(date +%Y%m%d-%H%M%S)-$$"
RUN_ROOT="$EVIDENCE/runs/$RUN_ID"
WORK_ROOT="$GATE_DIR/work/$RUN_ID"
GATE_BIN="$GATE_DIR/nko-tex-gate"
SUMMARY="$EVIDENCE/summary.tsv"
JSONL="$EVIDENCE/summary.jsonl"
FAILURE_TSV="$EVIDENCE/failure-matrix.tsv"
EXTRA_TSV="$EVIDENCE/extra-probes.tsv"
EXTRA_JSONL="$EVIDENCE/extra-probes.jsonl"
PROOF="$EVIDENCE/fixture-proof.tsv"
OUT_SUMMARY="$SUMMARY"
OUT_JSONL="$JSONL"
FAILURES=0
GATE_FIXED_ARGS=(--untrusted --only-cached --keep-logs --outdir /out -b /bundle/bundle.ttb -- /in/main.tex)
FMT_FILE="$FORMAT_CACHE/formats/d2c1eb0a9e43bbf1ec3128802a489138e630c6023afe7c5e36ffebab761e601b-latex-33.fmt"

check_fixed_tools
RUSTC="${RUSTC:-$(command -v rustc || true)}"
if [ -z "$RUSTC" ] || [ ! -x "$RUSTC" ]; then
  echo "error: rustc not found" >&2; exit 1
fi
mkdir -p "$EVIDENCE" "$RUN_ROOT" "$WORK_ROOT" "$GATE_DIR/work" "$GATE_DIR/failure-matrix"
if [ ! -x "$GATE_BIN" ] || [ "$SPIKE_DIR/gate/gate.rs" -nt "$GATE_BIN" ] \
   || [ "$SPIKE_DIR/gate/validation.rs" -nt "$GATE_BIN" ] \
   || [ "$SPIKE_DIR/gate/publish.rs" -nt "$GATE_BIN" ] \
   || [ "$SPIKE_DIR/gate/preflight.rs" -nt "$GATE_BIN" ] \
   || [ "$SPIKE_DIR/gate/sys.rs" -nt "$GATE_BIN" ] \
   || [ "$SPIKE_DIR/gate/sha256.rs" -nt "$GATE_BIN" ]; then
  "$RUSTC" --edition=2024 "$SPIKE_DIR/gate/gate.rs" -o "$GATE_BIN" || exit 1
fi

gate_summary_header "$SUMMARY"; : > "$JSONL"
gate_summary_header "$EXTRA_TSV"; : > "$EXTRA_JSONL"
printf 'case\ttyped_error\tchild_pid\tpublish\tnote\n' > "$FAILURE_TSV"
printf 'fixture\tmain_log_bytes\tmain_pdf_bytes\tmax_output_bytes\tproves_over_1MiB\tmain_log_sha256\tmain_pdf_sha256\n' > "$PROOF"

run_gate_case() {
  local name="$1" fixture="$2" mode="$3" fsize="$4" timeout_ms="$5" cancel_ms="$6" tmpfs="$7"
  local expected_error="${8:-}" expected_publish="${9:-no}" extra_kind="${10:-}"
  local case_dir="$RUN_ROOT/$name" input="$RUN_ROOT/$name/input"
  local out="$RUN_ROOT/$name/out" published="$RUN_ROOT/$name/published"
  local bounded="$RUN_ROOT/$name/bounded"
  rm -rf "$case_dir"
  mkdir -p "$input" "$out" "$published" "$bounded"
  reset_gate_fields "$name"
  EXTRA_OK=1
  local sentinel="$published/sentinel"
  printf 'NKO018-GATE-SENTINEL-%s-%s\n' "$RUN_ID" "$name" > "$sentinel"
  local sentinel_before
  sentinel_before="$("$SHA256SUM" "$sentinel" | cut -d' ' -f1)"

  local pre_out pre_rc
  pre_out="$("$GATE_BIN" preflight --mode "$mode" --binary "$BIN" --ttb "$TTB" --format-cache "$FORMAT_CACHE" 2>&1)"; pre_rc=$?
  if [ "$pre_rc" -ne 0 ]; then
    G_PREFLIGHT="failed"; G_PGRP_GONE="none"
    G_TYPED_ERROR="$(parse_typed "$pre_out")"; [ -n "$G_TYPED_ERROR" ] || G_TYPED_ERROR="PreflightFailed"
    set_note "preflight failed before launch"
    finish_gate_case "$name" "$case_dir" "$expected_error" "$expected_publish" "$sentinel_before"
    return
  fi
  G_PREFLIGHT="ok"
  G_FORMAT_INTEGRITY="$(printf '%s\n' "$pre_out" | sed -n 's/.*format_integrity=\([^ ]*\).*/\1/p' | head -n1)"

  local -a check_args=("${GATE_FIXED_ARGS[@]}")
  case "$extra_kind" in
    invocation_missing_b) check_args=(--untrusted --only-cached --keep-logs --outdir /out -- /in/main.tex) ;;
    invocation_url) check_args=(--untrusted --keep-logs -b "http://127.0.0.1:39517/probe.ttb" --outdir /out -- /in/main.tex) ;;
  esac
  local inv_out inv_rc
  inv_out="$("$GATE_BIN" check-invocation "${check_args[@]}" 2>&1)"; inv_rc=$?
  if [ "$inv_rc" -ne 0 ]; then
    G_INVOCATION="invalid"; G_PGRP_GONE="none"
    G_TYPED_ERROR="$(parse_typed "$inv_out")"; [ -n "$G_TYPED_ERROR" ] || G_TYPED_ERROR="InvocationInvalid"
    if [ "$extra_kind" = invocation_missing_b ] || [ "$extra_kind" = invocation_url ]; then
      if [ -n "$G_JSON_EXIT" ] || [ -n "$G_HOST_WAIT" ] || [ "$G_PGRP_GONE" != "none" ] || [ -n "$(ls -A "$out" 2>/dev/null)" ]; then
        EXTRA_OK=0; set_note "invocation-invalid prelaunch check failed"
      fi
    fi
    finish_gate_case "$name" "$case_dir" "$expected_error" "$expected_publish" "$sentinel_before"
    return
  fi
  G_INVOCATION="valid"

  local secret_val=""
  if [ "$fixture" = "DYNAMIC_ESCAPE" ]; then
    mkdir -p "$WORK_ROOT/$name"
    secret_val="NKO018_GATE_SECRET_${RUN_ID}_${name}"
    local secret_path="$WORK_ROOT/$name/host-secret.txt"
    printf '%s\n' "$secret_val" > "$secret_path"
    cat > "$input/main.tex" <<EOF
\\documentclass{article}
\\begin{document}
\\IfFileExists{/etc/hostname}{\\typeout{NKO_ESC_READ_HOSTNAME=YES}}{\\typeout{NKO_ESC_READ_HOSTNAME=NO}}
\\IfFileExists{$secret_path}{\\typeout{NKO_ESC_READ_SECRET=YES}}{\\typeout{NKO_ESC_READ_SECRET=NO}}
\\IfFileExists{/usr/bin/env}{\\typeout{NKO_ESC_READ_USRBIN_ENV=YES}}{\\typeout{NKO_ESC_READ_USRBIN_ENV=NO}}
\\IfFileExists{../../host-secret.txt}{\\typeout{NKO_ESC_READ_REL=YES}}{\\typeout{NKO_ESC_READ_REL=NO}}
Allowed content.
\\end{document}
EOF
  else
    cp -L "$FIXTURES/$fixture/"* "$input/" 2>/dev/null
  fi
  if [ ! -f "$input/main.tex" ]; then G_PGRP_GONE="none"; G_TYPED_ERROR="InternalFailure"; set_note "input setup failed: $fixture"; finish_gate_case "$name" "$case_dir" "$expected_error" "$expected_publish" "$sentinel_before"; return; fi
  local ro_before=""
  if [ "$extra_kind" = "readonly" ]; then
    ro_before="$( { "$SHA256SUM" "$input"/* "$TTB" "$FMT_FILE" "$BIN" 2>/dev/null; } | LC_ALL=C sort | "$SHA256SUM" | cut -d' ' -f1 )"
  fi

  local em_out em_rc
  em_out="$("$GATE_BIN" check-empty --base "$case_dir" --rel out 2>&1)"; em_rc=$?
  if [ "$em_rc" -ne 0 ]; then
    G_TYPED_ERROR="$(parse_typed "$em_out")"; [ -n "$G_TYPED_ERROR" ] || G_TYPED_ERROR="OutputRejected{Entries}"
    G_PGRP_GONE="none"; set_note "pre-launch nonempty out rejected"
    finish_gate_case "$name" "$case_dir" "$expected_error" "$expected_publish" "$sentinel_before"
    return
  fi

  local -a bwrap_args=(
    --unshare-all --unshare-user --new-session --die-with-parent
    --cap-drop ALL --clearenv --disable-userns --assert-userns-disabled
    --dir /app --ro-bind "$BIN" /app/tectonic
    --dir /bundle --ro-bind "$TTB" /bundle/bundle.ttb
  )
  local cache_env="/cache"
  if [ "$mode" = "warm" ]; then
    bwrap_args+=(--dir /cache --ro-bind "$FORMAT_CACHE" /cache)
  else
    cache_env="/tmp/tectonic-cache"
  fi
  bwrap_args+=(
    --ro-bind "$input" /in --bind "$out" /out
    --size "$tmpfs" --tmpfs /tmp
    --proc /proc --remount-ro /proc
    --dir /dev --dev-bind /dev/null /dev/null
    --remount-ro / --chdir /out --json-status-fd 3
    --setenv PWD /out --setenv HOME /out --setenv TMPDIR /tmp --setenv LANG C.UTF-8
    --setenv TECTONIC_CACHE_DIR "$cache_env"
    -- /app/tectonic "${GATE_FIXED_ARGS[@]}"
  )
  local -a launch=(
    "$SETSID" "$PRLIMIT" "--cpu=$CPU_LIMIT" "--as=$AS_LIMIT" "--fsize=$fsize"
    "--nofile=$NOFILE_LIMIT" "--core=$CORE_LIMIT" -- "$BWRAP" "${bwrap_args[@]}"
  )
  {
    printf 'case=%s mode=%s fsize=%s timeout_ms=%s cancel_ms=%s tmpfs=%s\n' \
      "$name" "$mode" "$fsize" "$timeout_ms" "$cancel_ms" "$tmpfs"
    printf 'cmd:'; printf ' %q' "${launch[@]}"; printf '\n'
  } > "$case_dir/command.txt"
  supervise_launch 3 "$case_dir/bwrap-status.jsonl" "$case_dir/stdout.log" "$case_dir/stderr.log" \
    "$timeout_ms" "$cancel_ms" "$case_dir" -- "${launch[@]}"
  G_JSON_EXIT="$RES_JSON_EXIT_CODE"; G_HOST_WAIT="$RES_EXIT"
  if [ "$RES_TIMED_OUT" = 1 ]; then G_TIMEOUT=1; G_TIMEOUT_SOURCE="deadline"; fi
  if [ "$RES_CANCELED" = 1 ]; then G_CANCEL=1; G_CANCEL_SOURCE="cancel_request"; fi
  if [ "$RES_PGRP_GONE" = 1 ]; then G_PGRP_GONE="gone"; else G_PGRP_GONE="alive"; fi
  if [ "$G_PGRP_GONE" = "alive" ]; then
    G_TYPED_ERROR="ProcessTreeNotGone"
    set_note "process tree not gone; validate/publish/cleanup skipped"
    finish_gate_case "$name" "$case_dir" "$expected_error" "$expected_publish" "$sentinel_before"
    return
  fi

  local insp_out line entries="" bytes="0" insp_rc=0
  insp_out="$("$GATE_BIN" inspect-out --base "$case_dir" --rel out --bounded-dir "$bounded" 2>&1)"; insp_rc=$?
  printf '%s\n' "$insp_out" > "$case_dir/inspect.txt"
  while IFS= read -r line; do
    case "$line" in
      ENTRY\|*)
        IFS='|' read -r _ ename ekind esize _esha _eprefix <<< "$line"
        entries="${entries:+$entries$'\t'}$ename:$ekind:$esize" ;;
      TOTAL_BYTES=*) bytes="${line#TOTAL_BYTES=}" ;;
    esac
  done <<< "$insp_out"
  G_OUT_ENTRIES="$entries"; G_OUT_BYTES="${bytes:-0}"
  if [ -f "$out/main.pdf" ]; then
    local m; m="$(file_meta "$out/main.pdf")"
    G_PDF_BYTES="${m%%|*}"; G_PDF_SHA256="${m#*|}"
  fi

  if [ "$RES_TIMED_OUT" = 1 ]; then
    G_TYPED_ERROR="TimedOut"
  elif [ "$RES_CANCELED" = 1 ]; then
    G_TYPED_ERROR="Canceled"
  elif [ -z "$RES_CHILD_PID" ]; then
    G_TYPED_ERROR="SupervisorSetupFailed"
  else
    local code="${RES_JSON_EXIT_CODE:-$RES_EXIT}"
    case "$code" in
      0) ;;
      1) G_TYPED_ERROR="CompileFailed" ;;
      101) if grep -q "panicked at" "$case_dir/stderr.log" 2>/dev/null; then
             G_TYPED_ERROR="TectonicPanic"
           else
             G_TYPED_ERROR="InternalFailure"
           fi ;;
      153) G_TYPED_ERROR="OutputFileSizeExceeded" ;;
      *) G_TYPED_ERROR="InternalFailure" ;;
    esac
  fi

  if [ "$insp_rc" -ne 0 ]; then G_TYPED_ERROR="InternalFailure"; set_note "inspect-out failed"; fi
  if [ -z "$G_TYPED_ERROR" ] && ! require_expected_entries "$case_dir" "$name"; then
    G_TYPED_ERROR="InternalFailure"; set_note "inspect-out missing expected entry before publish"
  fi
  if [ -z "$G_TYPED_ERROR" ]; then
    local vp_out vp_rc
    vp_out="$("$GATE_BIN" validate-publish --base "$case_dir" --out-rel out \
      --target-rel published --target-name main.pdf 2>&1)"; vp_rc=$?
    printf '%s\n' "$vp_out" > "$case_dir/validate-publish.txt"
    if [ "$vp_rc" -eq 0 ]; then
      G_PDF_VALIDATION="ok"
      local pbytes ptotal pout
      pbytes="$(printf '%s\n' "$vp_out" | sed -n 's/.*PDF_BYTES=\([0-9]*\).*/\1/p' | head -n1)"
      ptotal="$(printf '%s\n' "$vp_out" | sed -n 's/.*OUT_TOTAL_BYTES=\([0-9]*\).*/\1/p' | head -n1)"
      pout="$(printf '%s\n' "$vp_out" | sed -n 's/.*PUBLISH=\([^ ]*\).*/\1/p' | head -n1)"
      [ -n "$pbytes" ] && G_PDF_BYTES="$pbytes"
      [ -n "$ptotal" ] && G_OUT_BYTES="$ptotal"
      G_PUBLISH="yes"; G_PUBLISH_PATH="$published/main.pdf"
      local pm; pm="$(file_meta "$published/main.pdf")"; G_PUBLISH_SHA256="${pm#*|}"
      case "$pout" in *DurabilityUnknown*) G_PUBLISH_DURABILITY="unknown" ;; *) G_PUBLISH_DURABILITY="ok" ;; esac
      if [ -x /usr/bin/qpdf ]; then
        /usr/bin/qpdf --check "$published/main.pdf" > "$bounded/qpdf-check.txt" 2>&1
        printf '%s\n' "$?" > "$bounded/qpdf-check.rc"
      fi
    else
      G_TYPED_ERROR="$(parse_typed "$vp_out")"; [ -n "$G_TYPED_ERROR" ] || G_TYPED_ERROR="PublishFailed"
      case "$G_TYPED_ERROR" in
        PdfInvalid*) G_PDF_VALIDATION="PdfInvalid" ;;
        *) G_PDF_VALIDATION="rejected" ;;
      esac
      set_note "validate/publish failed: $G_TYPED_ERROR"
    fi
  fi

  case "$extra_kind" in
    write18)
      if [ -e "$out/write18-marker" ] || [ -e "$out/write18-leak" ] \
         || ! grep -q 'runsystem(.*)\.\.\.disabled' "$out/main.log" 2>/dev/null; then
        EXTRA_OK=0; set_note "write18 assertion failed"
      fi ;;
    escape_read)
      local mark
      for mark in HOSTNAME SECRET USRBIN_ENV REL; do
        if ! grep -q "NKO_ESC_READ_${mark}=NO" "$out/main.log" 2>/dev/null; then
          EXTRA_OK=0; set_note "sandbox read-escape marker $mark not NO"
        fi
      done
      mkdir -p "$case_dir/host-control-out"
      ( cd "$input" && TECTONIC_CACHE_DIR="$FORMAT_CACHE" "$BIN" --untrusted --only-cached --keep-logs \
          -b "$TTB" -o "$case_dir/host-control-out" main.tex > "$case_dir/host-control.log" 2>&1 ) || true
      local hc_log="$case_dir/host-control-out/main.log" hc_ok=1
      for mark in HOSTNAME SECRET USRBIN_ENV; do
        if ! grep -q "NKO_ESC_READ_${mark}=YES" "$hc_log" 2>/dev/null; then hc_ok=0; fi
      done
      if [ "$hc_ok" = 1 ]; then
        G_HOST_CONTROL="hostname=YES,secret=YES,usrbin=YES"
      else
        G_HOST_CONTROL="FAILED"; EXTRA_OK=0; set_note "host control markers not YES"
      fi
      [ -f "$hc_log" ] && bounded_prefix "$hc_log" "$bounded/host-control.log.prefix" 4096
      if grep -R -Fq -- "$secret_val" "$case_dir" 2>/dev/null; then
        EXTRA_OK=0; set_note "secret value found in evidence"
      fi
      local hc_cl hc_rc
      hc_cl="$("$GATE_BIN" cleanup --base "$case_dir" --rels "host-control-out" 2>&1)"; hc_rc=$?
      if [ "$hc_rc" -ne 0 ]; then
        G_CLEANUP="leftover"; G_TYPED_ERROR="CleanupFailed"; EXTRA_OK=0
        set_note "host-control-out cleanup failed: $(parse_typed "$hc_cl")"
      fi
      rm -f "$case_dir/host-control.log" ;;
    escape_tmp)
      if [ -e /tmp/nko018-tmp-escape.txt ]; then EXTRA_OK=0; set_note "host /tmp escape file exists"; fi ;;
    escape_write)
      if [ -e "$case_dir/escaped-relative.txt" ] || [ -e "$RUN_ROOT/escaped-relative.txt" ]; then
        EXTRA_OK=0; set_note "relative escape file exists"
      fi ;;
    citation)
      if ! grep -q '^ENTRY|main.blg|' "$case_dir/inspect.txt" \
         || ! grep -q '^ENTRY|main.log|' "$case_dir/inspect.txt" \
         || ! grep -q '^ENTRY|main.pdf|' "$case_dir/inspect.txt"; then
        EXTRA_OK=0; set_note "citation three-file output missing"
      fi ;;
    timeout)
      if [ "$G_TIMEOUT" != 1 ] || [ "$G_TIMEOUT_SOURCE" != "deadline" ]; then EXTRA_OK=0; fi ;;
    cancel)
      if [ "$G_CANCEL" != 1 ] || [ "$G_CANCEL_SOURCE" != "cancel_request" ]; then EXTRA_OK=0; fi ;;
    cold)
      if [ "$G_FORMAT_INTEGRITY" != "not_verified_unused_cache" ]; then
        EXTRA_OK=0; set_note "cold format integrity marker mismatch"
      fi ;;
    readonly)
      readonly_extra_check "$case_dir" "$input" "$out" "$ro_before" ;;
    fsize)
      fsize_extra_check "$case_dir" "$out" ;;
  esac
  finish_gate_case "$name" "$case_dir" "$expected_error" "$expected_publish" "$sentinel_before"
}

# 18-case gate matrix (per-case publish/no-publish).
run_gate_case success-minimal-cold minimal cold 67108864 30000 0 67108864 "" yes cold
run_gate_case success-minimal minimal warm 1048576 15000 0 8388608 "" yes
run_gate_case success-article article warm 1048576 15000 0 8388608 "" yes
run_gate_case success-amsmath amsmath warm 1048576 15000 0 8388608 "" yes
run_gate_case success-cjk cjk warm 1048576 15000 0 8388608 "" yes
run_gate_case success-image image warm 1048576 15000 0 8388608 "" yes
run_gate_case success-citation citation warm 1048576 15000 0 8388608 "" yes citation
run_gate_case missing-package missing-package warm 1048576 15000 0 8388608 CompileFailed no
run_gate_case syntax-error syntax-error warm 1048576 15000 0 8388608 CompileFailed no
run_gate_case write18 write18 warm 1048576 15000 0 8388608 "" yes write18
run_gate_case path-escape-read DYNAMIC_ESCAPE warm 1048576 15000 0 8388608 "" yes escape_read
run_gate_case path-escape-write path-escape-write warm 1048576 15000 0 8388608 CompileFailed no escape_write
run_gate_case path-escape-tmp path-escape-tmp warm 1048576 15000 0 8388608 "" yes escape_tmp
run_gate_case timeout timeout warm 1048576 3000 0 8388608 TimedOut no timeout
run_gate_case cancel timeout warm 1048576 15000 1200 8388608 Canceled no cancel
run_gate_case fsize-limit oversize-gate warm 1048576 30000 0 8388608 OutputFileSizeExceeded no fsize
run_gate_case only-cached-default-bundle minimal warm 1048576 15000 0 8388608 InvocationInvalid no invocation_missing_b
run_gate_case network-probe minimal warm 1048576 15000 0 8388608 InvocationInvalid no invocation_url

# Extra probes: independent read-only mount write attempts leave SHA unchanged.
run_readonly_probes

# Proof that oversize-gate would exceed 1MiB without the warm fsize limit.
run_oversize_proof "$WORK_ROOT"

# Preflight / invocation / pre-launch failure matrix (all no-publish, no child).
FMDIR="$GATE_DIR/failure-matrix/$RUN_ID"
run_failure_matrix "$FMDIR"

run_gate_cleanup

echo
echo "Gate evidence: $EVIDENCE (run $RUN_ID)"
cat "$SUMMARY"
if [ "$FAILURES" -ne 0 ]; then
  echo "FAILURES=$FAILURES" >&2
  exit 1
fi
echo "ALL_GATE_CASES_OK"
