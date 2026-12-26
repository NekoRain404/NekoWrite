#!/usr/bin/env bash
# Re-run the extended craft-pdf probe corpus. Each run has its own directory under
# out/extended/runs/<label>/ with run.log, exit_code.txt, *.meta, *.summary,
# outputs.sha256 and pixel_stats.txt. Raw .rgba files are hashed/statted and then
# removed unless KEEP_RGBA=1, to keep the evidence directory small.
set -u

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SPIKE_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
REPO_ROOT="$(cd "$SPIKE_DIR/../.." && pwd)"
BIN="$REPO_ROOT/apps/desktop/src-tauri/target/nko-pdf-probe-extended/release/nekooffice-pdf-probe"
SAMPLES="$SPIKE_DIR/samples"
RUNS="$SCRIPT_DIR/runs"
ULIMIT_KB="${ULIMIT_KB:-8388608}"
TIMEOUT_SECONDS="${TIMEOUT_SECONDS:-120}"

mkdir -p "$RUNS"
cd "$REPO_ROOT" || exit 1

collect_run() {
    local dir="$1"
    python3 - "$dir" <<'PY'
import glob
import hashlib
import os
import sys

from PIL import Image, ImageChops

run_dir = sys.argv[1]
stats_lines = []
sha_lines = []
for meta_path in sorted(glob.glob(os.path.join(run_dir, "*.meta"))):
    meta = {}
    with open(meta_path, encoding="utf-8") as handle:
        for line in handle:
            line = line.rstrip("\n")
            if "=" in line:
                key, value = line.split("=", 1)
                meta[key] = value
    rgba_path = meta_path[:-5] + ".rgba"
    if not os.path.exists(rgba_path):
        continue
    width = int(meta["width_px"])
    height = int(meta["height_px"])
    with open(rgba_path, "rb") as handle:
        data = handle.read()
    sha = hashlib.sha256(data).hexdigest()
    sha_lines.append(f"{sha}  {os.path.basename(rgba_path)}")
    img = Image.frombuffer("RGBA", (width, height), data, "raw", "RGBA", 0, 1)
    rgb = img.convert("RGB")
    diff = ImageChops.difference(rgb, Image.new("RGB", (width, height), (255, 255, 255)))
    red, green, blue = diff.split()
    max_diff = ImageChops.lighter(ImageChops.lighter(red, green), blue)
    hist = max_diff.histogram()
    nonwhite = sum(hist[1:])
    max_channel_diff = max((i for i, count in enumerate(hist) if count), default=0)
    alpha_min, alpha_max = img.getchannel("A").getextrema()
    stats_lines.append(
        f"page={meta.get('page')} width_px={width} height_px={height} rgba_bytes={len(data)} "
        f"sha256={sha} nonwhite_pixels={nonwhite} max_channel_diff={max_channel_diff} "
        f"alpha_min={alpha_min} alpha_max={alpha_max}"
    )
    if os.environ.get("KEEP_RGBA") != "1":
        os.remove(rgba_path)
with open(os.path.join(run_dir, "outputs.sha256"), "w", encoding="utf-8") as handle:
    handle.write("\n".join(sha_lines) + ("\n" if sha_lines else ""))
with open(os.path.join(run_dir, "pixel_stats.txt"), "w", encoding="utf-8") as handle:
    handle.write("\n".join(stats_lines) + ("\n" if stats_lines else ""))
PY
}

run_one() {
    local label="$1"
    local input="$2"
    local dpi="$3"
    shift 3
    local dir="$RUNS/$label"
    rm -rf "$dir"
    mkdir -p "$dir"
    local start_ns end_ns
    start_ns=$(date +%s%N)
    ( ulimit -v "$ULIMIT_KB"; exec timeout -k 5 "$TIMEOUT_SECONDS" \
        "$BIN" --extended "$input" "$dir" "$dpi" "$@" ) > "$dir/run.log" 2>&1
    local code=$?
    end_ns=$(date +%s%N)
    printf '%s\n' "$code" > "$dir/exit_code.txt"
    printf 'duration_ms=%s\n' "$(( (end_ns - start_ns) / 1000000 ))" > "$dir/duration.txt"
    collect_run "$dir"
    printf '%-46s exit=%s %s\n' "$label" "$code" "$(grep -h '^status=' "$dir"/*.summary 2>/dev/null | head -1)"
}

for pdf in "$SAMPLES"/*.pdf; do
    name="$(basename "$pdf" .pdf)"
    run_one "${name}-144" "spikes/nekooffice-pdf-probe/samples/${name}.pdf" 144
done

# DPI scaling sweep on the transparency/gradient page.
run_one "synth-transparency-blend-gradient-72" \
    "spikes/nekooffice-pdf-probe/samples/synth-transparency-blend-gradient.pdf" 72
run_one "synth-transparency-blend-gradient-288" \
    "spikes/nekooffice-pdf-probe/samples/synth-transparency-blend-gradient.pdf" 288

# Large A0 page at low/medium/high DPI; 300 DPI must exceed the raster output limit.
run_one "synth-large-a0-72" \
    "spikes/nekooffice-pdf-probe/samples/synth-large-a0.pdf" 72
run_one "synth-large-a0-200" \
    "spikes/nekooffice-pdf-probe/samples/synth-large-a0.pdf" 200
run_one "synth-large-a0-300" \
    "spikes/nekooffice-pdf-probe/samples/synth-large-a0.pdf" 300

# Multi-page at low DPI for page-count/DPI comparison.
run_one "repo-multipage-20-72" \
    "spikes/nekooffice-pdf-probe/samples/repo-multipage-20.pdf" 72

# Correct-password controls: prove the encryption failures are password-gated.
run_one "synth-encrypted-userpw-144-pw-neko" \
    "spikes/nekooffice-pdf-probe/samples/synth-encrypted-userpw.pdf" 144 --password neko
run_one "repo-encrypted-aes128-144-pw-user" \
    "spikes/nekooffice-pdf-probe/samples/repo-encrypted-aes128.pdf" 144 --password user
run_one "repo-encrypted-pdf20-aes256-144-pw-a" \
    "spikes/nekooffice-pdf-probe/samples/repo-encrypted-pdf20-aes256.pdf" 144 --password a

# Wrong-password controls: still fail closed with the same open error.
run_one "synth-encrypted-userpw-144-pw-wrong" \
    "spikes/nekooffice-pdf-probe/samples/synth-encrypted-userpw.pdf" 144 --password wrong
run_one "repo-encrypted-aes128-144-pw-wrong" \
    "spikes/nekooffice-pdf-probe/samples/repo-encrypted-aes128.pdf" 144 --password wrong
