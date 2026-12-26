#!/usr/bin/env bash
# NKO-010 Deckcraft vs system LibreOffice 26.8.3.1 headless reference check.
#
# NOT fixed NKO-015 kernel evidence and NOT product evidence: system soffice is an independent
# reference app only. Profile/HOME state stays under ignored .spike-deckcraft/lo-ref; outputs
# stay in spikes/nekooffice-deckcraft/evidence/lo/.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SPIKE="$ROOT/spikes/nekooffice-deckcraft"
EVIDENCE="${DECKCRAFT_EVIDENCE_DIR:-$SPIKE/evidence}"
CACHE="$ROOT/references/nekooffice/.spike-deckcraft/lo-ref"
PROFILE="$CACHE/profile"
LO_HOME="$CACHE/home"
OUT="$EVIDENCE/lo"
LOG="$EVIDENCE/lo-run.log"
CONV_TSV="$EVIDENCE/lo-conversions.tsv"
SOFFICE="${SOFFICE:-soffice}"

mkdir -p "$PROFILE" "$LO_HOME/config" "$LO_HOME/cache" "$OUT/original-odp" "$OUT/exported-odp"
rm -rf "$OUT/original-odp" "$OUT/exported-odp"
mkdir -p "$OUT/original-odp" "$OUT/exported-odp"
: > "$LOG"
printf "label\tphase\tsource\tfilter\texit_code\telapsed_ms\tproduced\texpected\n" > "$CONV_TSV"

failures=0

lo_convert() {
  local label="$1" phase="$2" src="$3" filter="$4" outdir="$5" expect="$6"
  mkdir -p "$outdir"
  local start end ms rc=0
  start=$(date +%s%N)
  echo "### $label :: soffice --convert-to $filter $src" >> "$LOG"
  env \
    HOME="$LO_HOME" \
    XDG_CONFIG_HOME="$LO_HOME/config" \
    XDG_CACHE_HOME="$LO_HOME/cache" \
    SAL_USE_VCLPLUGIN=svp \
    timeout 60s "$SOFFICE" --headless --nologo --nofirststartwizard --norestore \
      -env:UserInstallation="file://$PROFILE" \
      --convert-to "$filter" --outdir "$outdir" "$src" >> "$LOG" 2>&1 || rc=$?
  end=$(date +%s%N)
  ms=$(( (end - start) / 1000000 ))
  local produced=no
  if [ -f "$outdir/$expect" ]; then produced=yes; fi
  printf "%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n" \
    "$label" "$phase" "$(basename "$src")" "$filter" "$rc" "$ms" "$produced" "$expect" >> "$CONV_TSV"
  if [ "$rc" -ne 0 ] || [ "$produced" != yes ]; then
    echo "LO CONVERSION FAIL: $label rc=$rc produced=$produced" >&2
    failures=$((failures + 1))
  fi
}

# 1. Original real PPTX fixtures: independent reference baseline.
for f in "$SPIKE"/samples/*.pptx; do
  [ -f "$f" ] || continue
  base=$(basename "$f")
  stem=${base%.*}
  lo_convert "original:$base" "original" "$f" "odp" "$OUT/original-odp" "$stem.odp"
done

# 2. Deckcraft-exported PPTX files (real fixtures + generated hidden/notes deck).
for f in "$EVIDENCE"/external/exports/*.pptx; do
  [ -f "$f" ] || continue
  base=$(basename "$f")
  stem=${base%.*}
  lo_convert "exported:$base" "exported" "$f" "odp" "$OUT/exported-odp" "$stem.odp"
done

compare_rc=0
python3 "$SPIKE/compare-lo.py" "$SPIKE" "$EVIDENCE" || compare_rc=$?

if [ "$failures" -ne 0 ] || [ "$compare_rc" -ne 0 ]; then
  echo "LO reference finished with conversion_failures=$failures comparison_exit=$compare_rc" >&2
  exit 1
fi
echo "LO reference conversions and comparison completed"
