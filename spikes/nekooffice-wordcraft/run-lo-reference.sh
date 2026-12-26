#!/usr/bin/env bash
# NKO-008 Wordcraft vs system LibreOffice 26.8.3.1 headless reference check.
#
# NOT fixed NKO-015 kernel evidence and NOT product evidence: the system soffice is used only
# as an independent reference application to open/convert files and read back text/styles.
# All LibreOffice profile/HOME state stays under the ignored repo-local cache; outputs stay in
# spikes/nekooffice-wordcraft/evidence/lo/ (or NKO_WORDCRAFT_EVIDENCE_DIR/lo for a patched probe).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SPIKE="$ROOT/spikes/nekooffice-wordcraft"
EVIDENCE="${NKO_WORDCRAFT_EVIDENCE_DIR:-$SPIKE/evidence}"
PROBE_MANIFEST="${NKO_WORDCRAFT_PROBE_MANIFEST:-$SPIKE/Cargo.toml}"
CACHE="$ROOT/references/nekooffice/.spike-wordcraft/lo-ref"
PROFILE="$CACHE/profile"
LO_HOME="$CACHE/home"
OUT="$EVIDENCE/lo"
LOG="$EVIDENCE/lo-run.log"
CONV_TSV="$EVIDENCE/lo-conversions.tsv"
SOFFICE="${SOFFICE:-soffice}"
export NKO_WORDCRAFT_EVIDENCE_DIR="$EVIDENCE"

mkdir -p "$PROFILE" "$LO_HOME/config" "$LO_HOME/cache"
rm -rf "$OUT"
mkdir -p "$OUT"
: > "$LOG"
printf "label\tsource\tfilter\texit_code\telapsed_ms\tproduced\texpected\n" > "$CONV_TSV"

failures=0

lo_convert() {
  local label="$1" src="$2" filter="$3" outdir="$4" expect="$5"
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
  printf "%s\t%s\t%s\t%s\t%s\t%s\t%s\n" \
    "$label" "$(basename "$src")" "$filter" "$rc" "$ms" "$produced" "$expect" >> "$CONV_TSV"
  if [ "$rc" -ne 0 ] || [ "$produced" != yes ]; then
    echo "LO CONVERSION FAIL: $label rc=$rc produced=$produced" >&2
    failures=$((failures + 1))
  fi
}

# 1. Real external samples copied from the LibreOffice reference tree.
for f in "$SPIKE"/samples/*.docx "$SPIKE"/samples/*.odt "$SPIKE"/samples/*.doc; do
  [ -f "$f" ] || continue
  base=$(basename "$f")
  stem=${base%.*}
  lo_convert "sample-txt:$base" "$f" "txt:Text" "$OUT/txt/samples" "$stem.txt"
  lo_convert "sample-fodt:$base" "$f" "fodt" "$OUT/fodt/samples" "$stem.fodt"
done

# 2. Wordcraft-exported real samples (readable roundtrip outputs).
for f in "$EVIDENCE"/roundtrip/*.docx "$EVIDENCE"/roundtrip/*.odt; do
  [ -f "$f" ] || continue
  base=$(basename "$f")
  stem=${base%.*}
  lo_convert "roundtrip-txt:$base" "$f" "txt:Text" "$OUT/txt/roundtrip" "$stem.txt"
done

# 3. Generated styled Wordcraft DOCX/ODT: text, style (FODT), and cross-format conversion.
GEN="$EVIDENCE/generated"
lo_convert "generated-docx-txt" "$GEN/wordcraft-styled.docx" "txt:Text" "$OUT/txt/from-docx" "wordcraft-styled.txt"
lo_convert "generated-docx-fodt" "$GEN/wordcraft-styled.docx" "fodt" "$OUT/fodt/from-docx" "wordcraft-styled.fodt"
lo_convert "generated-docx-to-odt" "$GEN/wordcraft-styled.docx" "odt" "$OUT/cross/from-docx" "wordcraft-styled.odt"
lo_convert "generated-odt-txt" "$GEN/wordcraft-styled.odt" "txt:Text" "$OUT/txt/from-odt" "wordcraft-styled.txt"
lo_convert "generated-odt-fodt" "$GEN/wordcraft-styled.odt" "fodt" "$OUT/fodt/from-odt" "wordcraft-styled.fodt"
lo_convert "generated-odt-to-docx" "$GEN/wordcraft-styled.odt" "docx" "$OUT/cross/from-odt" "wordcraft-styled.docx"

# 4. Text comparison: Wordcraft plain_text vs LO txt export.
python3 - "$SPIKE" "$EVIDENCE" <<'PY'
import pathlib, sys

spike = pathlib.Path(sys.argv[1])
evidence = pathlib.Path(sys.argv[2])
wc_dir = evidence / "wordcraft-text"
out = evidence / "lo"

def norm(s: str) -> str:
    s = s.lstrip("\ufeff").replace("\r\n", "\n").replace("\r", "\n")
    return " ".join(s.split())

def read(p: pathlib.Path) -> str:
    return p.read_text(encoding="utf-8-sig")

rows = ["source\tgroup\tlo_file\twordcraft_chars\tlo_chars\tequal_normalized\twordcraft_preview\tlo_preview"]
mismatches = 0
for expected_path in sorted(wc_dir.glob("*.txt")):
    stem = expected_path.stem
    expected = read(expected_path)
    candidates = []
    if stem == "wordcraft-styled":
        candidates = [
            ("generated", out / "txt/from-docx" / f"{stem}.txt"),
            ("generated", out / "txt/from-odt" / f"{stem}.txt"),
        ]
    else:
        candidates = [
            ("sample", out / "txt/samples" / f"{stem}.txt"),
            ("roundtrip", out / "txt/roundtrip" / f"{stem}.txt"),
        ]
    for group, lo_path in candidates:
        if not lo_path.exists():
            rows.append(f"{stem}\t{group}\t{lo_path.name}\t{len(expected)}\t-\tmissing\t\t")
            continue
        lo = read(lo_path)
        eq = norm(expected) == norm(lo)
        if not eq:
            mismatches += 1
        rows.append(
            f"{stem}\t{group}\t{lo_path.name}\t{len(expected)}\t{len(lo)}\t{str(eq).lower()}\t"
            f"{norm(expected)[:120]!r}\t{norm(lo)[:120]!r}"
        )
(evidence / "lo/text-compare.tsv").write_text("\n".join(rows) + "\n", encoding="utf-8")
print(f"text-compare: rows={len(rows)-1} mismatches={mismatches}")
PY

# 5. Style readback from LO's FODT output for the generated styled DOCX and ODT.
if ! python3 - "$SPIKE" "$EVIDENCE" <<'PY'
import pathlib, sys
import xml.etree.ElementTree as ET

spike = pathlib.Path(sys.argv[1])
evidence = pathlib.Path(sys.argv[2])
NS = {
    "office": "urn:oasis:names:tc:opendocument:xmlns:office:1.0",
    "style": "urn:oasis:names:tc:opendocument:xmlns:style:1.0",
    "text": "urn:oasis:names:tc:opendocument:xmlns:text:1.0",
    "fo": "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0",
}
def q(ns, tag):
    return f"{{{NS[ns]}}}{tag}"
def local(tag):
    return tag.split("}")[-1]
def attrs(el):
    return {k.split("}")[-1]: v for k, v in el.attrib.items()}
def text_of(el):
    return "".join(el.itertext())

rows = ["fodt\tcheck\tpass\tdetail"]
all_ok = True

for name, rel in [
    ("from-docx", "lo/fodt/from-docx/wordcraft-styled.fodt"),
    ("from-odt", "lo/fodt/from-odt/wordcraft-styled.fodt"),
]:
    path = evidence / rel
    if not path.exists():
        rows.append(f"{name}\tfile_exists\tfalse\t{path}")
        all_ok = False
        continue
    root = ET.parse(path).getroot()
    styles = {}
    for st in root.iter(q("style", "style")):
        a = attrs(st)
        sname = a.get("name")
        if not sname:
            continue
        tp = st.find(q("style", "text-properties"))
        pp = st.find(q("style", "paragraph-properties"))
        styles[sname] = {
            "parent": a.get("parent-style-name"),
            "tp": attrs(tp) if tp is not None else {},
            "pp": attrs(pp) if pp is not None else {},
        }
    def resolved(sname):
        chain = []
        seen = set()
        cur = sname
        while cur and cur in styles and cur not in seen:
            seen.add(cur)
            chain.append(styles[cur])
            cur = styles[cur]["parent"]
        tp = {}
        pp = {}
        for s in reversed(chain):
            tp.update(s["tp"])
            pp.update(s["pp"])
        return tp, pp

    body = root.find(q("office", "body"))
    text_root = body.find(q("office", "text")) if body is not None else None
    paras = []
    if text_root is not None:
        for el in text_root.iter():
            if local(el.tag) in ("h", "p"):
                paras.append(el)
    texts = [text_of(p) for p in paras]
    expected_lines = [
        "Wordcraft Styled Heading",
        "Plain body text with bold run and italic run.",
        "Centered colored line",
    ]
    def check(check_name, ok, detail):
        global all_ok
        rows.append(f"{name}\t{check_name}\t{str(bool(ok)).lower()}\t{detail}")
        if not ok:
            all_ok = False

    check("text_lines", texts == expected_lines, f"{texts!r}")
    heading = next((p for p in paras if text_of(p) == "Wordcraft Styled Heading"), None)
    check("heading_outline_level", heading is not None and attrs(heading).get("outline-level") == "1",
          f"{attrs(heading) if heading is not None else None}")
    h_tp, _ = resolved(attrs(heading).get("style-name")) if heading is not None else ({}, {})
    check("heading_style_20pt", h_tp.get("font-size") == "20pt", f"font-size={h_tp.get('font-size')}")

    def span_props(pred_text):
        for p in paras:
            for sp in p.iter(q("text", "span")):
                if text_of(sp) == pred_text:
                    tp, _ = resolved(attrs(sp).get("style-name"))
                    return tp
        return {}
    bold_tp = span_props("bold run")
    check("bold_run_bold_14pt", bold_tp.get("font-weight") == "bold" and bold_tp.get("font-size") == "14pt",
          f"font-weight={bold_tp.get('font-weight')} font-size={bold_tp.get('font-size')}")
    italic_tp = span_props("italic run")
    check("italic_run_italic", italic_tp.get("font-style") == "italic", f"font-style={italic_tp.get('font-style')}")

    centered = next((p for p in paras if text_of(p) == "Centered colored line"), None)
    if centered is not None:
        c_tp, c_pp = resolved(attrs(centered).get("style-name"))
        # DOCX export may put the direct run formatting on a span style rather than on the
        # paragraph style; merge child span properties the way a reader applies them.
        for sp in centered.iter(q("text", "span")):
            stp, _ = resolved(attrs(sp).get("style-name"))
            c_tp.update(stp)
    else:
        c_tp, c_pp = {}, {}
    check("centered_align", c_pp.get("text-align") == "center", f"text-align={c_pp.get('text-align')}")
    check("centered_color_bold", c_tp.get("color") == "#c00000" and c_tp.get("font-weight") == "bold",
          f"color={c_tp.get('color')} font-weight={c_tp.get('font-weight')}")

(evidence / "lo/style-readback.tsv").write_text("\n".join(rows) + "\n", encoding="utf-8")
print(f"style-readback: rows={len(rows)-1} all_ok={all_ok}")
if not all_ok:
    sys.exit(1)
PY
then
  failures=$((failures + 1))
fi

# 6. Cross-format outputs (LO DOCX->ODT / ODT->DOCX) are read back by Wordcraft in the probe.
# The probe runs offline with the same repo-local cache/target.
export CARGO_HOME="$ROOT/references/nekooffice/.spike-wordcraft/cargo-home"
export CARGO_TARGET_DIR="$ROOT/apps/desktop/src-tauri/target/nekooffice-wordcraft-spike"
export CRAFT_I18N_DIR="$ROOT/references/nekooffice/.spike-wordcraft/craft-i18n"
export CARGO_INCREMENTAL=0
cargo run --locked --offline --manifest-path "$PROBE_MANIFEST" \
  2>&1 | tee "$EVIDENCE/lo-cross-probe-run.log" | grep -E "^lo-cross:|^external-samples|^all wordcraft" || failures=$((failures + 1))

# 7. Fail only on LO conversion failures, generated style check failures, or Wordcraft
# readback of the cross-format files (real sample text differences are reported in TSVs).
if ! python3 - "$SPIKE" "$EVIDENCE" <<'PY'
import pathlib, sys
spike = pathlib.Path(sys.argv[1])
evidence = pathlib.Path(sys.argv[2])
rows = (evidence / "lo-cross-readback.tsv").read_text(encoding="utf-8").splitlines()[1:]
bad = []
for line in rows:
    cols = line.split("\t")
    if len(cols) >= 6 and (cols[3] != "ok" or cols[5] != "true"):
        bad.append(line)
print(f"lo-cross-readback: rows={len(rows)} bad={len(bad)}")
if not rows or bad:
    for b in bad:
        print("BAD:", b)
    sys.exit(1)
PY
then
  failures=$((failures + 1))
fi

if [ "$failures" -ne 0 ]; then
  echo "LO reference checks failed: $failures" >&2
  exit 1
fi
echo "LO reference checks passed (system LibreOffice $(env HOME="$LO_HOME" XDG_CONFIG_HOME="$LO_HOME/config" XDG_CACHE_HOME="$LO_HOME/cache" "$SOFFICE" --version 2>/dev/null | head -1))"
