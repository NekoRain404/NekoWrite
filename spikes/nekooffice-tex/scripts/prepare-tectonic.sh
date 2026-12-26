#!/usr/bin/env bash
# Download and verify the fixed Tectonic 0.17.0 artifacts into the repo-local
# target cache. No files outside the repository are modified.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SPIKE_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$SPIKE_DIR/../.." && pwd)"
BASE="$REPO_ROOT/apps/desktop/src-tauri/target/nko018-tex"
DOWNLOADS="$BASE/downloads"
STATIC_URL="https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.17.0/tectonic-0.17.0-x86_64-unknown-linux-musl.tar.gz"
STATIC_SHA="8533d07f9ccbd7a65824b9e0459041bca34af1eb33daba48f59215593753a3b7"
ARCH_URL="https://mirrors.aliyun.com/archlinux/extra/os/x86_64/tectonic-0.17.0-2-x86_64.pkg.tar.zst"
ARCH_SHA="eef5be9c11bdff1da0bbb2a23f9a9a57e0246b681624a4b12c16ac166b8b3598"
ARCH_SIG_URL="https://mirrors.aliyun.com/archlinux/extra/os/x86_64/tectonic-0.17.0-2-x86_64.pkg.tar.zst.sig"

mkdir -p "$DOWNLOADS" "$BASE/bin" "$BASE/static-extract" "$BASE/arch-extract"

fetch_verified() {
  local url="$1" path="$2" expected="$3"
  if [ ! -f "$path" ]; then
    curl -fsSL -A 'nekowite-nko018-spike/1.0' -o "$path.part" "$url"
    mv "$path.part" "$path"
  fi
  local actual
  actual="$(sha256sum "$path" | cut -d' ' -f1)"
  if [ "$actual" != "$expected" ]; then
    echo "checksum mismatch for $path: expected $expected got $actual" >&2
    exit 1
  fi
}

STATIC_TGZ="$DOWNLOADS/tectonic-0.17.0-x86_64-unknown-linux-musl.tar.gz"
ARCH_PKG="$DOWNLOADS/tectonic-0.17.0-2-x86_64.pkg.tar.zst"
fetch_verified "$STATIC_URL" "$STATIC_TGZ" "$STATIC_SHA"
fetch_verified "$ARCH_URL" "$ARCH_PKG" "$ARCH_SHA"
if [ ! -f "$DOWNLOADS/tectonic-0.17.0-2-x86_64.pkg.tar.zst.sig" ]; then
  curl -fsSL -A 'nekowite-nko018-spike/1.0' -o "$DOWNLOADS/tectonic-0.17.0-2-x86_64.pkg.tar.zst.sig" "$ARCH_SIG_URL" || true
fi

rm -rf "$BASE/static-extract" "$BASE/arch-extract"
mkdir -p "$BASE/static-extract" "$BASE/arch-extract"
tar xzf "$STATIC_TGZ" -C "$BASE/static-extract"
tar --zstd -xf "$ARCH_PKG" -C "$BASE/arch-extract"

cp "$BASE/static-extract/tectonic" "$BASE/bin/tectonic-0.17.0-x86_64-unknown-linux-musl"
cp "$BASE/arch-extract/usr/bin/tectonic" "$BASE/bin/tectonic-0.17.0-arch-dynamic"
chmod 755 "$BASE/bin/tectonic-0.17.0-x86_64-unknown-linux-musl" "$BASE/bin/tectonic-0.17.0-arch-dynamic"

echo "PREPARE_TECTONIC_OK"
echo "static_bin=$BASE/bin/tectonic-0.17.0-x86_64-unknown-linux-musl"
echo "arch_bin=$BASE/bin/tectonic-0.17.0-arch-dynamic"
