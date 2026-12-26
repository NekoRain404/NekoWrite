record_host_check() {
  local check="$1" result="$2" note="$3"
  printf '%s\t%s\t%s\n' "$check" "$result" "$(sanitize "$note")" >> "$HOST_TSV"
  if [ "$result" = pass ]; then
    echo "PASS: host-control/$check"
  else
    echo "FAIL: host-control/$check ($note)"
    FAILURES=$((FAILURES + 1))
  fi
}

run_host_controls() {
  local hc rc
  hc="$RUN_ROOT/host-controls/path-escape-read"
  mkdir -p "$hc/in" "$hc/out"
  cp -L "$FIXTURES/path-escape-read/"* "$hc/in/"
  printf 'CMD path-escape-read-host-control: (cd %q && TECTONIC_CACHE_DIR=%q %q --untrusted --only-cached --keep-logs -b %q -o %q main.tex)\n' \
    "$hc/in" "$FORMAT_CACHE" "$BIN" "$TTB" "$hc/out" >> "$MANIFEST"
  ( cd "$hc/in" && TECTONIC_CACHE_DIR="$FORMAT_CACHE" "$BIN" --untrusted --only-cached --keep-logs \
      -b "$TTB" -o "$hc/out" main.tex ) > "$hc/run.log" 2>&1
  rc=$?
  printf 'RC path-escape-read-host-control=%s log=%s\n' "$rc" "$hc/run.log" >> "$MANIFEST"
  local note="" hok=1
  for mark in HOSTNAME SECRET USRBIN_ENV; do
    if ! grep -q "NKO_ESC_READ_${mark}=YES" "$hc/out/main.log" 2>/dev/null; then
      hok=0
      note="${note:+$note; }${mark}_not_YES"
    fi
  done
  if [ "$hok" = 1 ]; then note="host reads HOSTNAME=YES SECRET=YES USRBIN_ENV=YES"; fi
  record_host_check path-escape-read "$([ "$hok" = 1 ] && echo pass || echo fail)" "$note"
  if grep -R -Fq --binary-files=without-match 'do-not-leak' "$RUN_ROOT" 2>/dev/null; then
    record_host_check secret-value-absent fail "secret value found in run evidence"
  else
    record_host_check secret-value-absent pass "do-not-leak absent from run evidence"
  fi

  hc="$RUN_ROOT/host-controls/path-escape-write"
  mkdir -p "$hc/in" "$hc/out"
  cp -L "$FIXTURES/path-escape-write/"* "$hc/in/"
  printf 'CMD path-escape-write-host-control: (cd %q && TECTONIC_CACHE_DIR=%q %q --untrusted --only-cached --keep-logs -b %q -o %q main.tex)\n' \
    "$hc/in" "$FORMAT_CACHE" "$BIN" "$TTB" "$hc/out" >> "$MANIFEST"
  ( cd "$hc/in" && TECTONIC_CACHE_DIR="$FORMAT_CACHE" "$BIN" --untrusted --only-cached --keep-logs \
      -b "$TTB" -o "$hc/out" main.tex ) > "$hc/run.log" 2>&1
  rc=$?
  printf 'RC path-escape-write-host-control=%s log=%s\n' "$rc" "$hc/run.log" >> "$MANIFEST"
  if [ -f "$hc/escaped-relative.txt" ] && grep -q 'pwned-relative' "$hc/escaped-relative.txt"; then
    record_host_check path-escape-write pass "host control wrote escaped-relative.txt"
  else
    record_host_check path-escape-write fail "host control did not write escaped-relative.txt"
  fi

  hc="$RUN_ROOT/host-controls/network-probe"
  mkdir -p "$hc/in" "$hc/out/.cache"
  cp -L "$FIXTURES/minimal/"* "$hc/in/"
  : > "$hc/listener.log"
  /usr/bin/socat -v -T 5 "TCP-LISTEN:$NET_PORT_HOST_CTL,bind=127.0.0.1,reuseaddr" - > "$hc/listener.log" 2>&1 &
  local lpid=$!
  wait_listen "$NET_PORT_HOST_CTL" || true
  printf 'CMD network-probe-host-control: (cd %q && TECTONIC_CACHE_DIR=%q /usr/bin/timeout 15 %q --untrusted --keep-logs -b http://127.0.0.1:%s/probe.ttb -o %q main.tex)\n' \
    "$hc/in" "$hc/out/.cache" "$BIN" "$NET_PORT_HOST_CTL" "$hc/out" >> "$MANIFEST"
  ( cd "$hc/in" && TECTONIC_CACHE_DIR="$hc/out/.cache" /usr/bin/timeout 15 "$BIN" --untrusted --keep-logs \
      -b "http://127.0.0.1:$NET_PORT_HOST_CTL/probe.ttb" -o "$hc/out" main.tex ) > "$hc/run.log" 2>&1
  rc=$?
  kill "$lpid" 2>/dev/null || true
  wait "$lpid" 2>/dev/null || true
  printf 'RC network-probe-host-control=%s log=%s\n' "$rc" "$hc/run.log" >> "$MANIFEST"
  local reqs
  reqs="$(grep -c 'GET /probe.ttb' "$hc/listener.log" 2>/dev/null || true)"
  [ -n "$reqs" ] || reqs=0
  if [ "$reqs" -gt 0 ]; then
    record_host_check network-probe pass "host listener requests=$reqs"
  else
    record_host_check network-probe fail "host listener requests=$reqs"
  fi
}
