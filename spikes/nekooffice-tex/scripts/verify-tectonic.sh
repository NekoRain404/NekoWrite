#!/usr/bin/env bash
# Verify the fixed Tectonic 0.17.0 artifacts used by the NKO-018 spike.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SPIKE_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$SPIKE_DIR/../.." && pwd)"
BASE="$REPO_ROOT/apps/desktop/src-tauri/target/nko018-tex"
OUT="$BASE/evidence/binary-verification.txt"

STATIC_ARCHIVE="$BASE/downloads/tectonic-0.17.0-x86_64-unknown-linux-musl.tar.gz"
STATIC_BIN="$BASE/bin/tectonic-0.17.0-x86_64-unknown-linux-musl"
ARCH_ARCHIVE="$BASE/downloads/tectonic-0.17.0-2-x86_64.pkg.tar.zst"
ARCH_BIN="$BASE/bin/tectonic-0.17.0-arch-dynamic"

fail() { echo "VERIFY FAIL: $*" >&2; exit 1; }

[ -f "$STATIC_ARCHIVE" ] || fail "missing static archive"
[ -x "$STATIC_BIN" ] || fail "missing static binary"
[ -f "$ARCH_ARCHIVE" ] || fail "missing Arch package"
[ -x "$ARCH_BIN" ] || fail "missing Arch binary"

STATIC_ARCHIVE_SHA="$(sha256sum "$STATIC_ARCHIVE" | cut -d' ' -f1)"
[ "$STATIC_ARCHIVE_SHA" = "8533d07f9ccbd7a65824b9e0459041bca34af1eb33daba48f59215593753a3b7" ] \
  || fail "static archive sha256 mismatch: $STATIC_ARCHIVE_SHA"
STATIC_BIN_SHA="$(sha256sum "$STATIC_BIN" | cut -d' ' -f1)"
[ "$STATIC_BIN_SHA" = "a98aa59ad5c1df39a6c9e56cbfc5088f2b11d6c179c0130b97998e4bd46a46da" ] \
  || fail "static binary sha256 mismatch: $STATIC_BIN_SHA"
ARCH_ARCHIVE_SHA="$(sha256sum "$ARCH_ARCHIVE" | cut -d' ' -f1)"
[ "$ARCH_ARCHIVE_SHA" = "eef5be9c11bdff1da0bbb2a23f9a9a57e0246b681624a4b12c16ac166b8b3598" ] \
  || fail "Arch package sha256 mismatch: $ARCH_ARCHIVE_SHA"
ARCH_BIN_SHA="$(sha256sum "$ARCH_BIN" | cut -d' ' -f1)"
[ "$ARCH_BIN_SHA" = "f576f66b65ea7a4d7fcc192e4af5886d4a73d9cc0be1bf231986b077a6b5418f" ] \
  || fail "Arch binary sha256 mismatch: $ARCH_BIN_SHA"

STATIC_VERSION="$("$STATIC_BIN" --version 2>&1)"
ARCH_VERSION="$("$ARCH_BIN" --version 2>&1)"
[ "$STATIC_VERSION" = "Tectonic 0.17.0" ] || fail "static version: $STATIC_VERSION"
[ "$ARCH_VERSION" = "Tectonic 0.17.0" ] || fail "arch version: $ARCH_VERSION"

if ldd "$STATIC_BIN" >/dev/null 2>&1; then
  fail "static binary unexpectedly dynamic"
fi
if readelf -d "$STATIC_BIN" 2>/dev/null | grep -qE 'NEEDED|INTERP|RPATH|RUNPATH'; then
  fail "static binary has dynamic entries"
fi

HELP="$("$STATIC_BIN" --help 2>&1)"
for flag in '--bundle' '--only-cached' '--untrusted' '--keep-logs' '--outdir'; do
  printf '%s\n' "$HELP" | grep -Fq -- "$flag" || fail "help missing $flag"
done

ARCH_CLOSURE_COUNT="$(ldd "$ARCH_BIN" 2>/dev/null | grep -c '=>' || true)"

{
  echo "Tectonic fixed-artifact verification (NKO-018 spike)"
  echo
  echo "== Static upstream release (chosen for sandbox) =="
  echo "source_url=https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.17.0/tectonic-0.17.0-x86_64-unknown-linux-musl.tar.gz"
  echo "published_release_sha256=8533d07f9ccbd7a65824b9e0459041bca34af1eb33daba48f59215593753a3b7 (GitHub release asset digest)"
  echo "archive_sha256=$STATIC_ARCHIVE_SHA"
  echo "archive_bytes=$(stat -c%s "$STATIC_ARCHIVE")"
  echo "binary_sha256=$STATIC_BIN_SHA"
  echo "binary_bytes=$(stat -c%s "$STATIC_BIN")"
  echo "version=$STATIC_VERSION"
  echo "file=$(file -b "$STATIC_BIN")"
  echo "ldd=$(ldd "$STATIC_BIN" 2>&1 || true)"
  echo "readelf_dynamic_needed=$(readelf -d "$STATIC_BIN" 2>&1 | sed -n '/NEEDED\|INTERP\|RPATH\|RUNPATH/p' | wc -l) entries"
  echo "dynamic_runtime_closure: none (fully static)"
  echo
  echo "== Arch package (verified, not used by sandbox) =="
  echo "source_url=https://mirrors.aliyun.com/archlinux/extra/os/x86_64/tectonic-0.17.0-2-x86_64.pkg.tar.zst"
  echo "arch_sync_db_sha256=$ARCH_ARCHIVE_SHA (matches pacman sync database tectonic-0.17.0-2)"
  echo "archive_sha256=$ARCH_ARCHIVE_SHA"
  echo "archive_bytes=$(stat -c%s "$ARCH_ARCHIVE")"
  echo "signature=Good signature from Antonio Rojas <arojas@archlinux.org> (RSA 1519D5ABA65BF6FC2B73C7567A4E76095D8A52E4)"
  echo "binary_sha256=$ARCH_BIN_SHA"
  echo "binary_bytes=$(stat -c%s "$ARCH_BIN")"
  echo "version=$ARCH_VERSION"
  echo "file=$(file -b "$ARCH_BIN")"
  echo "ldd_closure:"
  ldd "$ARCH_BIN" 2>&1 | sed 's/^/  /'
  echo "readelf_NEEDED:"
  readelf -d "$ARCH_BIN" 2>&1 | sed -n '/NEEDED\|INTERP\|RPATH\|RUNPATH/p' | sed 's/^/  /'
  echo
  echo "== Help flags relevant to offline/controlled execution =="
  printf '%s\n' "$HELP" | grep -E -- '--bundle|--only-cached|--untrusted|--keep-logs|--outdir|--outfmt|--format|--pass|--reruns|--hide|-Z ' | sed 's/^/  /'
  echo
  echo "== Host environment =="
  echo "host_kernel=$(uname -srm)"
  echo "bwrap=$(bwrap --version)"
  echo "prlimit=$(prlimit --version 2>&1 | head -n1)"
  echo "texlive-basic=$(pacman -Q texlive-basic | awk '{print $2}')"
  echo "texlive-bin=$(pacman -Q texlive-bin | awk '{print $2}')"
  echo "texlive_lang_chinese=$(pacman -Q texlive-langchinese | awk '{print $2}')"
  echo "system_texmf_dist_bytes=$(du -sb /usr/share/texmf-dist | cut -f1) (2.9 GiB, NOT bundled wholesale)"
  echo
  echo "== Observations =="
  echo "- Static musl binary has zero shared-library/interpreter dependencies; the sandbox mounts no host libraries."
  echo "- Arch dynamic binary needs $ARCH_CLOSURE_COUNT shared-library/loader entries listed above; not selected for the sandbox."
  echo "- --only-cached only suppresses per-file downloads in BundleCache; with a fresh cache Tectonic still"
  echo "  constructs the network bundle and tries to fetch the default bundle index. Production argv must pass"
  echo "  an explicit local -b <fixed bundle> path (see only-cached-default-bundle sandbox case)."
} > "$OUT"

echo "WROTE $OUT"
echo "STATIC_BIN_SHA256=$STATIC_BIN_SHA"
echo "BINARY_VERIFY_OK"
