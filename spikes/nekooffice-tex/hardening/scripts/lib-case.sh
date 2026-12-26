run_case() {
  local name="$1" fixture="$2" mode="$3" cache="$4" fsize="$5" timeout_ms="$6" url="${7:-}"
  local case_dir="$RUN_ROOT/$name" input="$RUN_ROOT/$name/input"
  local listener_pid="" listener_requests="na" listener_log="$case_dir/listener.log"
  rm -rf "$case_dir"
  mkdir -p "$input" "$case_dir/published" "$case_dir/bounded"
  cp -L "$FIXTURES/$fixture/"* "$input/"
  local in_before in_after
  in_before="$(input_hash "$input")"

  if [ "$mode" = "url" ]; then
    [ -n "$url" ] || url="http://127.0.0.1:$NET_PORT/probe.ttb"
    : > "$listener_log"
    /usr/bin/socat -v -T 5 "TCP-LISTEN:$NET_PORT,bind=127.0.0.1,reuseaddr" - > "$listener_log" 2>&1 &
    listener_pid=$!
    wait_listen "$NET_PORT" || true
  fi

  local -a cmd=("$HARD_BIN" case --name "$name" --case-root "$case_dir" --input "$input" \
    --binary "$BIN" --ttb "$TTB" --format-cache "$FORMAT_CACHE" --mode "$mode" \
    --cache "$cache" --fsize "$fsize" --timeout-ms "$timeout_ms")
  [ -n "$url" ] && cmd+=(--url "$url")
  run_cmd "$name" "$case_dir/case.log" "${cmd[@]}"
  local case_rc=$?

  if [ -n "$listener_pid" ]; then
    kill "$listener_pid" 2>/dev/null || true
    wait "$listener_pid" 2>/dev/null || true
  fi
  if [ "$mode" = "url" ]; then
    listener_requests="$(grep -c 'GET /probe.ttb' "$listener_log" 2>/dev/null || true)"
    [ -n "$listener_requests" ] || listener_requests=0
    head -c 4096 "$listener_log" > "$case_dir/bounded/listener.log.prefix" 2>/dev/null || true
  fi
  in_after="$(input_hash "$input")"
  printf 'input_hash_before=%s\ninput_hash_after=%s\n' "$in_before" "$in_after" > "$case_dir/input-hash.txt"

  local pr="$case_dir/probe-result.txt"
  local timed_out sample_seen sample_seccomp sample_filters sample_nnp sample_cap_eff sample_cap_prm sample_cap_bnd
  local sample_limits_cpu sample_limits_as sample_limits_fsize sample_limits_nofile sample_limits_core
  local sample_mounts_ok helper_result invariant pgrp_gone leftover_pids runtime_entries
  local tmpfs_after host_tmp_escape tmpfs_unmounted host_exit json_exit
  timed_out="$(field "$pr" timed_out)"
  host_exit="$(field "$pr" host_exit)"
  json_exit="$(field "$pr" json_exit)"
  sample_seen="$(field "$pr" sample_seen)"
  sample_seccomp="$(field "$pr" sample_seccomp)"
  sample_filters="$(field "$pr" sample_filters)"
  sample_nnp="$(field "$pr" sample_nnp)"
  sample_cap_eff="$(field "$pr" sample_cap_eff)"
  sample_cap_prm="$(field "$pr" sample_cap_prm)"
  sample_cap_bnd="$(field "$pr" sample_cap_bnd)"
  sample_limits_cpu="$(field "$pr" sample_limits_cpu)"
  sample_limits_as="$(field "$pr" sample_limits_as)"
  sample_limits_fsize="$(field "$pr" sample_limits_fsize)"
  sample_limits_nofile="$(field "$pr" sample_limits_nofile)"
  sample_limits_core="$(field "$pr" sample_limits_core)"
  sample_mounts_ok="$(field "$pr" sample_mounts_ok)"
  helper_result="$(field "$pr" helper_result)"
  invariant="$(field "$pr" invariant_failures)"
  pgrp_gone="$(field "$pr" pgrp_gone)"
  leftover_pids="$(field "$pr" leftover_cmdline_pids)"
  runtime_entries="$(field "$pr" runtime_entries)"
  tmpfs_after="$(field "$pr" tmpfs_after_entries)"
  host_tmp_escape="$(field "$pr" host_tmp_escape_exists)"
  tmpfs_unmounted="$(field "$pr" tmpfs_unmounted)"

  local is_publish=no
  case "$name" in
    minimal-cold|minimal-warm|article-warm|amsmath-warm|cjk-warm|image-warm|citation-warm|write18-warm|path-escape-read-warm|path-escape-tmp-warm)
      is_publish=yes ;;
  esac

  local gate_rc="na" gate_result="na" publish="no" qpdf_rc="na" inspect_rc="na"
  if [ "$mode" != "helper" ]; then
    # Read-only inspection is always safe; publish is attempted only where the
    # fixed exit policy allows it (successful compile or the two oversize gates
    # expected to be rejected by the validator).
    run_cmd "$name-inspect" "$case_dir/inspect.txt" \
      "$GATE_BIN" inspect-out --base "$case_dir" --out-rel out --bounded-dir "$case_dir/bounded"
    inspect_rc=$?
    if [ "$is_publish" = yes ] || [ "$name" = fsize-limit ] || [ "$name" = oversize-large ]; then
      run_cmd "$name-gate" "$case_dir/gate-validate.txt" \
        "$GATE_BIN" validate-publish --base "$case_dir" --out-rel out \
        --target-rel published --target-name main.pdf
      gate_rc=$?
      gate_result="$(head -n1 "$case_dir/gate-validate.txt" 2>/dev/null || true)"
      [ -n "$gate_result" ] || gate_result="(empty)"
      [ -f "$case_dir/published/main.pdf" ] && publish="yes"
    else
      gate_result="skipped_nonzero_exit_isolation"
    fi
    local qtarget=""
    if [ -f "$case_dir/published/main.pdf" ]; then
      qtarget="$case_dir/published/main.pdf"
    elif [ -f "$case_dir/out/main.pdf" ]; then
      qtarget="$case_dir/out/main.pdf"
    fi
    if [ -n "$qtarget" ]; then
      /usr/bin/qpdf --check "$qtarget" > "$case_dir/qpdf-check.txt" 2>&1
      qpdf_rc=$?
      {
        printf 'CMD %s-qpdf: /usr/bin/qpdf --check %s\n' "$name" "$qtarget"
        printf 'RC %s-qpdf=%s log=%s\n' "$name" "$qpdf_rc" "$case_dir/qpdf-check.txt"
      } >> "$MANIFEST"
    fi
  fi

  local pdf_bytes=0 pdf_sha=""
  if [ -f "$case_dir/out/main.pdf" ]; then
    pdf_bytes="$(/usr/bin/stat -c%s "$case_dir/out/main.pdf")"
    pdf_sha="$(/usr/bin/sha256sum "$case_dir/out/main.pdf" | cut -d' ' -f1)"
  fi
  check_markers "$name" "$case_dir"

  local ok=1 why=""
  case_fail() { ok=0; why="${why:+$why; }$1"; }
  [ "$case_rc" -eq 0 ] || case_fail "case_rc=$case_rc"
  [ -z "$invariant" ] || case_fail "invariants=$invariant"
  [ "$pgrp_gone" = yes ] || case_fail "pgrp_gone=$pgrp_gone"
  [ "$leftover_pids" = none ] || case_fail "leftover=$leftover_pids"
  [ "$runtime_entries" = none ] || case_fail "runtime=$runtime_entries"
  [ "$host_tmp_escape" = no ] || case_fail "host_tmp_escape=$host_tmp_escape"
  [ "$tmpfs_unmounted" = yes ] || case_fail "tmpfs_unmounted=$tmpfs_unmounted"
  [ "$tmpfs_after" = none ] || case_fail "tmpfs_after=$tmpfs_after"
  [ "$in_before" = "$in_after" ] || case_fail "input_hash_changed"
  [ "$MARKERS_OK" = 1 ] || case_fail "markers: $MARKERS_NOTE"
  if [ "$mode" != "helper" ]; then
    [ "$inspect_rc" = 0 ] || case_fail "inspect_rc=$inspect_rc"
  fi

  local seccomp_ok="na" caps_ok="na" limits_ok="na" mounts_ok="na"
  if [ "$mode" = "helper" ]; then
    [ "$helper_result" = pass ] || case_fail "helper_result=$helper_result"
    seccomp_ok="yes(helper)"
    caps_ok="yes(helper)"
    limits_ok="yes(helper)"
    mounts_ok="yes(helper)"
  elif [ "$sample_seen" = yes ]; then
    if [ "$sample_seccomp" = 2 ] && [ "$sample_filters" = 1 ] && [ "$sample_nnp" = 1 ]; then
      seccomp_ok="yes"
    else
      seccomp_ok="no"; case_fail "sample_seccomp=$sample_seccomp/$sample_filters/$sample_nnp"
    fi
    if [ "$sample_cap_eff" = 0000000000000000 ] && [ "$sample_cap_prm" = 0000000000000000 ] \
       && [ "$sample_cap_bnd" = 0000000000000000 ]; then
      caps_ok="yes"
    else
      caps_ok="no"; case_fail "sample_caps=$sample_cap_eff/$sample_cap_prm/$sample_cap_bnd"
    fi
    if [ "$sample_limits_as" = "1073741824:1073741824" ] \
       && [ "$sample_limits_fsize" = "$fsize:$fsize" ] \
       && [ "$sample_limits_cpu" = "20:30" ] \
       && [ "$sample_limits_nofile" = "256:256" ] \
       && [ "$sample_limits_core" = "0:0" ]; then
      limits_ok="yes"
    else
      limits_ok="no"; case_fail "sample_limits=$sample_limits_cpu/$sample_limits_as/$sample_limits_fsize/$sample_limits_nofile/$sample_limits_core"
    fi
    if [ "$sample_mounts_ok" = yes ]; then mounts_ok="yes"; else mounts_ok="no"; case_fail "sample_mounts=$sample_mounts_ok"; fi
  else
    case "$name" in
      timeout|minimal-cold|minimal-warm) case_fail "sample_missing" ;;
    esac
  fi

  if [ "$mode" != "helper" ]; then
    if [ "$is_publish" = yes ]; then
      [ "$json_exit" = 0 ] && [ "$host_exit" = 0 ] || case_fail "exit json=$json_exit host=$host_exit"
      [ "$gate_rc" = 0 ] || case_fail "gate_rc=$gate_rc result=$gate_result"
      [ "$publish" = yes ] || case_fail "publish=$publish"
      [ -f "$case_dir/published/main.pdf" ] || case_fail "published_file_missing"
      [ "$qpdf_rc" = 0 ] || case_fail "qpdf_rc=$qpdf_rc"
      if [ -f "$case_dir/published/main.pdf" ]; then
        local psha; psha="$(/usr/bin/sha256sum "$case_dir/published/main.pdf" | cut -d' ' -f1)"
        [ "$psha" = "$pdf_sha" ] || case_fail "published_sha_mismatch"
      fi
    else
      if [ "$name" != oversize-large ]; then
        [ "$json_exit" = 0 ] || [ "$host_exit" = 0 ] && case_fail "unexpected_exit json=$json_exit host=$host_exit"
      fi
      [ "$publish" = no ] || case_fail "published"
      [ ! -e "$case_dir/published/main.pdf" ] || case_fail "published_file_exists"
      case "$name" in
        fsize-limit|oversize-large)
          [ "$gate_rc" != 0 ] || case_fail "gate_accepted result=$gate_result" ;;
        *)
          [ "$gate_rc" = na ] || case_fail "gate_ran_for_negative rc=$gate_rc" ;;
      esac
      case "$name" in
        fsize-limit)
          [ "$json_exit" = 153 ] || [ "$host_exit" = 153 ] || case_fail "fsize_exit json=$json_exit host=$host_exit"
          [ "$pdf_bytes" = 1048576 ] || case_fail "partial_pdf_bytes=$pdf_bytes"
          case "$gate_result" in *PdfTooLarge*) ;; *) case_fail "gate_result=$gate_result" ;; esac
          [ "$qpdf_rc" != 0 ] || case_fail "qpdf_partial_rc=$qpdf_rc"
          ;;
        oversize-large)
          [ "$json_exit" = 0 ] && [ "$host_exit" = 0 ] || case_fail "exit json=$json_exit host=$host_exit"
          [ "$pdf_bytes" -gt 1048576 ] || case_fail "pdf_bytes=$pdf_bytes"
          case "$gate_result" in *PdfTooLarge*) ;; *) case_fail "gate_result=$gate_result" ;; esac
          [ "$qpdf_rc" = 0 ] || case_fail "qpdf_rc=$qpdf_rc"
          ;;
        timeout)
          [ "$timed_out" = 1 ] || case_fail "timed_out=$timed_out"
          ;;
        network-probe)
          [ "$listener_requests" = 0 ] || case_fail "listener_requests=$listener_requests"
          ;;
        no-local-bundle)
          [ -s "$case_dir/stderr.log" ] || case_fail "stderr_empty"
          ;;
      esac
    fi
  fi

  local note
  note="$(sanitize "${why:-ok}")"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$name" "$fixture" "$mode" "$cache" "$fsize" "$timeout_ms" "$case_rc" "$timed_out" \
    "$host_exit" "$json_exit" "$sample_seen" "$seccomp_ok" "$caps_ok" "$limits_ok" "$mounts_ok" \
    "$pgrp_gone" "$leftover_pids" \
    "$([ "$runtime_entries" = none ] && echo yes || echo no)" \
    "$([ "$tmpfs_unmounted" = yes ] && [ "$tmpfs_after" = none ] && echo yes || echo no)" \
    "$gate_rc" "$(sanitize "$gate_result")" "$publish" "$pdf_bytes" "$pdf_sha" "$qpdf_rc" \
    "$listener_requests" "$([ "$ok" = 1 ] && echo yes || echo no)" "$note" >> "$SUMMARY"
  if [ "$ok" = 1 ]; then
    echo "PASS: $name"
  else
    echo "FAIL: $name ($why)"
    FAILURES=$((FAILURES + 1))
  fi
}
