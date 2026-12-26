#!/usr/bin/env bash
# NKO-009 Gridcraft vs system LibreOffice 26.8.3.1 headless reference check.
#
# NOT fixed NKO-015 kernel evidence and NOT product evidence: system soffice is only an
# independent reference application. Profile/HOME stay under ignored .spike-gridcraft.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SPIKE="$ROOT/spikes/nekooffice-gridcraft"
CACHE="$ROOT/references/nekooffice/.spike-gridcraft/lo-ref"
PROFILE="$CACHE/profile"
LO_HOME="$CACHE/home"
OUT="$SPIKE/evidence/lo"
LOG="$SPIKE/evidence/lo-run.log"
CONV_TSV="$SPIKE/evidence/lo-conversions.tsv"
SOFFICE="${SOFFICE:-soffice}"

mkdir -p "$PROFILE" "$LO_HOME/config" "$LO_HOME/cache"
rm -rf "$OUT"
mkdir -p "$OUT"
: > "$LOG"
printf "label\tsource_group\tsource\tfilter\texit_code\telapsed_ms\tproduced\texpected\tnote\n" > "$CONV_TSV"

failures=0

lo_convert() {
  local label="$1" group="$2" src="$3" filter="$4" outdir="$5" expect="$6"
  mkdir -p "$outdir"
  local start end ms rc=0 note="-" expected_reject=no
  local base
  base=$(basename "$src")
  case "$base" in
    password*.ods) expected_reject=yes ;;
  esac
  start=$(date +%s%N)
  echo "### $label :: soffice --convert-to $filter $src" >> "$LOG"
  env \
    HOME="$LO_HOME" \
    XDG_CONFIG_HOME="$LO_HOME/config" \
    XDG_CACHE_HOME="$LO_HOME/cache" \
    SAL_USE_VCLPLUGIN=svp \
    timeout 45s "$SOFFICE" --headless --nologo --nofirststartwizard --norestore \
      -env:UserInstallation="file://$PROFILE" \
      --convert-to "$filter" --outdir "$outdir" "$src" >> "$LOG" 2>&1 || rc=$?
  end=$(date +%s%N)
  ms=$(( (end - start) / 1000000 ))
  local produced=no
  if [ -f "$outdir/$expect" ]; then produced=yes; fi
  if [ "$rc" -ne 0 ] || [ "$produced" != yes ]; then
    if [ "$expected_reject" = yes ]; then
      note="expected-encrypted-rejection"
    else
      note="unexpected-failure"
      failures=$((failures + 1))
      echo "LO CONVERSION FAIL: $label rc=$rc produced=$produced" >&2
    fi
  fi
  printf "%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n" \
    "$label" "$group" "$base" "$filter" "$rc" "$ms" "$produced" "$expect" "$note" >> "$CONV_TSV"
}

# 1. Original real samples -> FODS.
for f in "$SPIKE"/samples/*.xlsx; do
  [ -f "$f" ] || continue
  b=$(basename "$f")
  lo_convert "sample-xlsx-fods:$b" sample-xlsx "$f" "fods" "$OUT/fods/samples/xlsx" "${b%.*}.fods"
done
for f in "$SPIKE"/samples/*.ods; do
  [ -f "$f" ] || continue
  b=$(basename "$f")
  lo_convert "sample-ods-fods:$b" sample-ods "$f" "fods" "$OUT/fods/samples/ods" "${b%.*}.fods"
done

# 2. Gridcraft-exported roundtrip XLSX -> FODS and LO-saved XLSX (for Gridcraft readback).
for f in "$SPIKE"/evidence/roundtrip/*.xlsx; do
  [ -f "$f" ] || continue
  b=$(basename "$f")
  lo_convert "roundtrip-fods:$b" roundtrip "$f" "fods" "$OUT/fods/roundtrip" "${b%.*}.fods"
  lo_convert "roundtrip-xlsx:$b" roundtrip "$f" "xlsx" "$OUT/from-lo/roundtrip" "$b"
done

# 3. Generated styled/date1904 XLSX -> FODS and LO-saved XLSX.
for f in "$SPIKE"/evidence/generated/*.xlsx; do
  [ -f "$f" ] || continue
  b=$(basename "$f")
  lo_convert "generated-fods:$b" generated "$f" "fods" "$OUT/fods/generated" "${b%.*}.fods"
  lo_convert "generated-xlsx:$b" generated "$f" "xlsx" "$OUT/from-lo/generated" "$b"
done

# 4. Compare LO FODS readback values with Gridcraft model values; read back generated styles/date.
if ! python3 - "$SPIKE" <<'PY'
import pathlib, re, sys
import xml.etree.ElementTree as ET
from datetime import date, datetime, timedelta

spike = pathlib.Path(sys.argv[1])
OFFICE = "urn:oasis:names:tc:opendocument:xmlns:office:1.0"
TABLE = "urn:oasis:names:tc:opendocument:xmlns:table:1.0"
TEXT = "urn:oasis:names:tc:opendocument:xmlns:text:1.0"
STYLE = "urn:oasis:names:tc:opendocument:xmlns:style:1.0"
FO = "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"
CONFIG = "urn:oasis:names:tc:opendocument:xmlns:config:1.0"
NUMBER = "urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0"
CALCEXT = "urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0"

def q(ns, tag):
    return f"{{{ns}}}{tag}"

def local(tag):
    return tag.split("}")[-1]

def col_letters(idx):
    s = ""
    n = idx + 1
    while n:
        n, r = divmod(n - 1, 26)
        s = chr(65 + r) + s
    return s

def unescape(s):
    out = []
    i = 0
    while i < len(s):
        if s[i] == "\\" and i + 1 < len(s):
            n = s[i + 1]
            out.append({"n": "\n", "t": "\t", "r": "\r", "\\": "\\"}.get(n, n))
            i += 2
        else:
            out.append(s[i])
            i += 1
    return "".join(out)

def parse_expected(path):
    date_system = "D1900"
    cells = {}
    if not path.exists():
        return date_system, cells
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.startswith("#meta"):
            cols = line.split("\t")
            if len(cols) >= 3:
                date_system = cols[2]
            continue
        if not line:
            continue
        cols = line.split("\t")
        if len(cols) < 5:
            continue
        sheet, a1, kind, value, formula = cols[0], cols[1], cols[2], cols[3], cols[4]
        cells[(unescape(sheet), a1)] = (kind, unescape(value), bool(formula))
    return date_system, cells

def parse_duration(s):
    m = re.match(r"^(-)?P(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:([\d.]+)S)?)?$", s)
    if not m:
        return None
    sign = -1.0 if m.group(1) else 1.0
    days = float(m.group(2) or 0)
    hours = float(m.group(3) or 0)
    mins = float(m.group(4) or 0)
    secs = float(m.group(5) or 0)
    return sign * (days + hours / 24.0 + mins / 1440.0 + secs / 86400.0)

def iso_to_serial(s, system):
    s = s.strip()
    try:
        if "T" in s:
            core = s.replace("Z", "")
            # Keep only the first 6 fractional digits for datetime.fromisoformat compatibility.
            core = re.sub(r"(\.\d{6})\d+", r"\1", core)
            dt = datetime.fromisoformat(core)
        else:
            d = datetime.strptime(s[:10], "%Y-%m-%d")
            dt = d
    except Exception:
        return None
    base = date(1899, 12, 30) if system == "D1900" else date(1904, 1, 1)
    days = (dt.date() - base).days
    if system == "D1900" and dt.date() < date(1900, 3, 1):
        days -= 1
    frac = (dt.hour * 3600 + dt.minute * 60 + dt.second + dt.microsecond / 1e6) / 86400.0
    return days + frac

def cell_text(cell):
    ps = cell.findall(q(TEXT, "p"))
    if ps:
        return "\n".join("".join(p.itertext()) for p in ps)
    return cell.get(q(OFFICE, "string-value"), "")

def parse_fods(path, date_system):
    root = ET.parse(path).getroot()
    ss = root.find(f"{q(OFFICE, 'body')}/{q(OFFICE, 'spreadsheet')}")
    cells = {}
    formula_cells = 0
    if ss is None:
        return cells, 0
    def iter_rows(el):
        for ch in el:
            tag = local(ch.tag)
            if tag == "table-row":
                yield ch
            elif tag in ("table-header-rows", "table-rows", "table-row-group"):
                yield from iter_rows(ch)
    for table in ss.findall(q(TABLE, "table")):
        sheet = table.get(q(TABLE, "name"), "")
        row_idx = 0
        for row in iter_rows(table):
            rrep = int(row.get(q(TABLE, "number-rows-repeated"), "1"))
            row_cells = []
            col_idx = 0
            for cell in row:
                tag = local(cell.tag)
                if tag not in ("table-cell", "covered-table-cell"):
                    continue
                crep = int(cell.get(q(TABLE, "number-columns-repeated"), "1"))
                if tag == "covered-table-cell":
                    col_idx += crep
                    continue
                vt = cell.get(q(OFFICE, "value-type")) or cell.get(q(CALCEXT, "value-type"))
                txt = cell_text(cell)
                formula = cell.get(q(TABLE, "formula"))
                val = None
                if vt in ("float", "percentage", "currency"):
                    raw = cell.get(q(OFFICE, "value"))
                    if raw is not None:
                        try:
                            val = ("number", float(raw))
                        except ValueError:
                            val = ("text", raw)
                elif vt == "date":
                    raw = cell.get(q(OFFICE, "date-value"))
                    ser = iso_to_serial(raw, date_system) if raw else None
                    val = ("number", ser) if ser is not None else ("text", raw or txt)
                elif vt == "time":
                    raw = cell.get(q(OFFICE, "time-value"))
                    ser = parse_duration(raw) if raw else None
                    val = ("number", ser) if ser is not None else ("text", raw or txt)
                elif vt == "boolean":
                    raw = cell.get(q(OFFICE, "boolean-value"), "false").lower()
                    val = ("bool", "true" if raw == "true" else "false")
                elif vt == "string" or txt:
                    if txt != "" or formula:
                        val = ("text", txt)
                elif txt and txt.startswith("#") and txt.endswith("!"):
                    val = ("error", txt)
                if val is not None:
                    for dc in range(min(crep, 1000)):
                        row_cells.append((col_idx + dc, val, bool(formula)))
                col_idx += crep
            if rrep > 10000:
                rrep = 10000
            for dr in range(rrep):
                for c, val, has_formula in row_cells:
                    cells[(sheet, f"{col_letters(c)}{row_idx + dr + 1}")] = val
                    if has_formula and dr == 0:
                        formula_cells += 1
            row_idx += int(row.get(q(TABLE, "number-rows-repeated"), "1"))
    return cells, formula_cells

def same(kind, a, b):
    if kind == "number":
        return a is not None and b is not None and abs(a - b) <= 1e-9 * max(abs(a), abs(b), 1.0)
    return a == b

def compare_group(group, fods_dir, expected_dir, expected_suffix):
    rows = []
    bad_generated = 0
    if not fods_dir.exists():
        return rows, bad_generated
    for fods in sorted(fods_dir.glob("*.fods")):
        stem = fods.stem
        exp_path = expected_dir / f"{stem}{expected_suffix}"
        if not exp_path.exists():
            continue
        date_system, expected = parse_expected(exp_path)
        lo_cells, lo_formulas = parse_fods(fods, date_system)
        keys = set(expected) | set(lo_cells)
        missing = []
        extra = []
        mismatch = []
        for key in sorted(keys):
            if key not in lo_cells:
                missing.append((key, expected[key]))
            elif key not in expected:
                extra.append((key, lo_cells[key]))
            else:
                ek, ev, _ = expected[key]
                lk, lv = lo_cells[key]
                ok = ek == lk and same(ek, ev if ek != "number" else (float(ev) if ev else None), lv)
                if not ok:
                    mismatch.append((key, expected[key][:2], lo_cells[key]))
        preview = " ; ".join(
            [f"missing {k} {v[:2]}" for k, v in missing[:2]]
            + [f"extra {k} {v}" for k, v in extra[:2]]
            + [f"diff {k} gc={e} lo={l}" for k, e, l in mismatch[:2]]
        )
        rows.append(
            f"{group}\t{fods.name}\t{date_system}\t{len(expected)}\t{len(lo_cells)}\t"
            f"{len(missing)}\t{len(mismatch)}\t{len(extra)}\t{lo_formulas}\t{preview}"
        )
        if group == "generated" and (missing or mismatch or extra):
            bad_generated += 1
    return rows, bad_generated

rows = ["group\tfods\tdate_system\texpected_cells\tlo_cells\tmissing\tmismatches\textra\tlo_formulas\tpreview"]
bad = 0
for group, fdir, edir, suffix in [
    ("sample-xlsx", spike / "evidence/lo/fods/samples/xlsx", spike / "evidence/gridcraft-values", ".xlsx.tsv"),
    ("sample-ods", spike / "evidence/lo/fods/samples/ods", spike / "evidence/gridcraft-values", ".ods.tsv"),
    ("roundtrip", spike / "evidence/lo/fods/roundtrip", spike / "evidence/gridcraft-values/roundtrip", ".xlsx.tsv"),
    ("generated", spike / "evidence/lo/fods/generated", spike / "evidence/gridcraft-values/generated", ".xlsx.tsv"),
]:
    r, b = compare_group(group, fdir, edir, suffix)
    rows.extend(r)
    bad += b
(spike / "evidence/lo/compare-fods.tsv").write_text("\n".join(rows) + "\n", encoding="utf-8")
print(f"lo-fods-compare: rows={len(rows)-1} generated_bad={bad}")

# Style/date readback checks on the generated workbooks.
style_rows = ["file\tcheck\tpass\tdetail"]
check_bad = 0

def style_map(root):
    styles = {}
    for st in root.iter(q(STYLE, "style")):
        name = st.get(q(STYLE, "name"))
        if not name:
            continue
        props = {}
        for child in st:
            lt = local(child.tag)
            if lt in ("text-properties", "table-cell-properties", "paragraph-properties"):
                for k, v in child.attrib.items():
                    props[local(k)] = v
        styles[name] = {
            "family": st.get(q(STYLE, "family")),
            "parent": st.get(q(STYLE, "parent-style-name")),
            "data_style": st.get(q(STYLE, "data-style-name")),
            "props": props,
        }
    return styles

def resolve(styles, name):
    chain = []
    seen = set()
    cur = name
    while cur and cur in styles and cur not in seen:
        seen.add(cur)
        chain.append(styles[cur])
        cur = styles[cur]["parent"]
    props = {}
    data_style = None
    parent = None
    for s in reversed(chain):
        props.update(s["props"])
        if s["data_style"]:
            data_style = s["data_style"]
        if s["parent"]:
            parent = s["parent"]
    return props, data_style, parent

styled = spike / "evidence/lo/fods/generated/gridcraft-styled.fods"
if styled.exists():
    root = ET.parse(styled).getroot()
    styles = style_map(root)
    ss = root.find(f"{q(OFFICE, 'body')}/{q(OFFICE, 'spreadsheet')}")
    def check(name, ok, detail):
        global check_bad
        style_rows.append(f"gridcraft-styled\t{name}\t{str(bool(ok)).lower()}\t{detail}")
        if not ok:
            check_bad += 1
    tables = ss.findall(q(TABLE, "table"))
    data = next((t for t in tables if t.get(q(TABLE, "name")) == "数据 表"), None)
    other = next((t for t in tables if t.get(q(TABLE, "name")) == "Other"), None)
    check("sheets", data is not None and other is not None, f"{[t.get(q(TABLE,'name')) for t in tables]}")
    cells = {}
    col_default = {}
    if data is not None:
        col = 0
        # Column defaults are direct children before the rows in LO FODS.
        for tc in data.findall(q(TABLE, "table-column")):
            rep = int(tc.get(q(TABLE, "number-columns-repeated"), "1"))
            default = tc.get(q(TABLE, "default-cell-style-name"))
            for _ in range(min(rep, 64)):
                if default:
                    col_default[col] = default
                col += 1
        row_idx = 0
        for row in data.findall(q(TABLE, "table-row")):
            rrep = int(row.get(q(TABLE, "number-rows-repeated"), "1"))
            col_idx = 0
            for cell in row:
                lt = local(cell.tag)
                if lt not in ("table-cell", "covered-table-cell"):
                    continue
                crep = int(cell.get(q(TABLE, "number-columns-repeated"), "1"))
                if lt == "table-cell":
                    txt = cell_text(cell)
                    vt = cell.get(q(OFFICE, "value-type"))
                    for dr in range(min(rrep, 4)):
                        for dc in range(min(crep, 8)):
                            cells[(row_idx + dr, col_idx + dc)] = (cell, txt, vt)
                col_idx += crep
            row_idx += rrep
    def cell_at(r, c):
        return cells.get((r - 1, c - 1))
    def effective_style(cell, c):
        sname = cell.get(q(TABLE, "style-name")) or col_default.get(c - 1) or "Default"
        return sname, resolve(styles, sname)
    a1 = cell_at(1, 1)
    check("chinese_sheet_and_cell", a1 is not None and a1[1] == "中文文本，测试", f"{a1[1] if a1 else None}")
    if a1:
        sname, (props, data_style, _) = effective_style(a1[0], 1)
        check("a1_style_name", sname == "ce1", f"style={sname}")
        check("a1_bold_italic_color", props.get("font-weight") == "bold" and props.get("font-style") == "italic" and props.get("color") == "#112233",
              f"w={props.get('font-weight')} i={props.get('font-style')} color={props.get('color')}")
        check("a1_fill", props.get("background-color") == "#ffee00", f"bg={props.get('background-color')}")
        check("a1_align_wrap", props.get("text-align") == "center" and props.get("wrap-option") == "wrap",
              f"align={props.get('text-align')} wrap={props.get('wrap-option')}")
        num_style = data_style
        ns = next((el for el in root.iter() if local(el.tag) in ("number-style", "number-style-style") or el.tag == q(NUMBER, "number-style") or el.tag == q(NUMBER, "number-style")), None)
        # Find the referenced number style by name anywhere in the document.
        num_ok = False
        if num_style:
            for el in root.iter():
                if el.get(q(STYLE, "name")) == num_style:
                    nm = el.find(f".//{q(NUMBER, 'number')}")
                    if nm is not None:
                        num_ok = nm.get(q(NUMBER, "decimal-places")) == "2" and nm.get(q(NUMBER, "grouping")) == "true"
                    break
        check("a1_number_format_2dp_grouping", num_ok, f"data-style={num_style}")
    a4 = cell_at(4, 1)
    check("a4_styled_number", a4 is not None and a4[1] == "1,234.50", f"{a4[1] if a4 else None}")
    if a4:
        _, (props4, ds4, _) = effective_style(a4[0], 1)
        check("a4_style_carried", ds4 is not None and props4.get("font-weight") == "bold", f"data-style={ds4} bold={props4.get('font-weight')}")
    c1 = cell_at(1, 3)
    check("merge_c1_d2", c1 is not None and c1[0].get(q(TABLE, "number-columns-spanned")) == "2" and c1[0].get(q(TABLE, "number-rows-spanned")) == "2",
          f"{c1[0].attrib if c1 else None}")
    b1 = cell_at(1, 2)
    b2 = cell_at(2, 2)
    check("formula_values", b1 is not None and b1[1] == "2469" and b2 is not None and b2[1] == "11",
          f"B1={b1[1] if b1 else None} B2={b2[1] if b2 else None}")

date1904 = spike / "evidence/lo/fods/generated/gridcraft-date1904.fods"
if date1904.exists():
    root = ET.parse(date1904).getroot()
    def check1904(name, ok, detail):
        global check_bad
        style_rows.append(f"gridcraft-date1904\t{name}\t{str(bool(ok)).lower()}\t{detail}")
        if not ok:
            check_bad += 1
    nulls = [el.get(q(TABLE, "date-value")) for el in root.iter(q(TABLE, "null-date"))]
    check1904("null_date_1904", "1904-01-01" in nulls, f"{nulls}")
    cells = {(i + 1): (c.get(q(OFFICE, "date-value")), "".join(c.itertext()).strip(), c.get(q(OFFICE, "value-type")))
             for i, c in enumerate([x for x in root.iter(q(TABLE, "table-cell")) if x.get(q(OFFICE, "value-type"))])}
    a1 = next((v for v in cells.values() if v[0]), None)
    check1904("date_serial_60_is_1904_03_01", a1 is not None and a1[0] == "1904-03-01" and a1[1] == "1904-03-01" and a1[2] == "date",
              f"{a1}")

(spike / "evidence/lo/style-date-readback.tsv").write_text("\n".join(style_rows) + "\n", encoding="utf-8")
print(f"lo-style-date-readback: rows={len(style_rows)-1} check_bad={check_bad}")
if bad or check_bad:
    sys.exit(1)
PY
then
  failures=$((failures + 1))
fi

# 5. Re-run the probe to read back LO-saved XLSX files into Gridcraft and compare values.
export CARGO_HOME="$ROOT/references/nekooffice/.spike-gridcraft/cargo-home"
export CARGO_TARGET_DIR="$ROOT/apps/desktop/src-tauri/target/nekooffice-gridcraft-spike"
export CARGO_INCREMENTAL=0
if ! cargo run --locked --offline --manifest-path "$SPIKE/Cargo.toml" \
  2>&1 | tee "$SPIKE/evidence/lo-cross-probe-run.log" | grep -E "^lo-readback:|^external-samples|^all gridcraft"; then
  failures=$((failures + 1))
fi

if ! python3 - "$SPIKE" <<'PY'
import pathlib, sys
spike = pathlib.Path(sys.argv[1])
p = spike / "evidence/lo-cross-readback.tsv"
if not p.exists():
    print("lo-readback: missing TSV")
    sys.exit(1)
rows = p.read_text(encoding="utf-8").splitlines()[1:]
bad = [r for r in rows if len(r.split("\t")) < 7 or r.split("\t")[3] != "ok" or int(r.split("\t")[4]) > 0 or int(r.split("\t")[5]) > 0]
print(f"lo-readback: rows={len(rows)} bad={len(bad)}")
for b in bad:
    print("BAD:", b)
sys.exit(1 if not rows or bad else 0)
PY
then
  failures=$((failures + 1))
fi

if [ "$failures" -ne 0 ]; then
  echo "LO reference checks failed: $failures"
  exit 1
fi
echo "LO reference checks passed (system LibreOffice $(env HOME="$LO_HOME" XDG_CONFIG_HOME="$LO_HOME/config" XDG_CACHE_HOME="$LO_HOME/cache" "$SOFFICE" --version 2>/dev/null | head -1))"
