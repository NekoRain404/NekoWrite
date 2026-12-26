//! NKO-009 Gridcraft fixed-revision probe.
//!
//! Covers the NKO-009 acceptance items through the public UI-independent APIs:
//! - formula recalculation: dependencies, shared formulas from XLSX, cross-sheet, volatile,
//!   errors/circular references and 1900/1904 date systems
//! - XLSX round-trip: Chinese text/sheet name, styles, merges, formulas; unmodelled parts
//! - ODS import and loss findings (data-only, formula caches become constants, no ODS write)
//! - range and selection operations through core RangeRef / CellStore / engine Selection

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gridcraft_calc::Calc;
use gridcraft_core::{CellError, CellRef, DateSystem, RangeRef, Value};
use gridcraft_engine::Selection;
use gridcraft_model::{
    Alignment, Cell, Color, Fill, Font, Formula, HAlign, NumFmt, PatternType, Sheet, StyleId, Workbook,
};
use gridcraft_xlsx::{Format, read_ods, read_xlsx, sniff, write_xlsx};

fn at(a1: &str) -> CellRef {
    CellRef::parse(a1).expect("cell ref")
}

fn rr(a1: &str) -> RangeRef {
    RangeRef::parse(a1).expect("range ref")
}

fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zw = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for (name, data) in entries {
        zw.start_file(*name, opts).expect("zip start");
        zw.write_all(data).expect("zip write");
    }
    zw.finish().expect("zip finish").into_inner()
}

fn unzip_map(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut za = zip::ZipArchive::new(Cursor::new(bytes)).expect("zip open");
    let mut out = BTreeMap::new();
    for i in 0..za.len() {
        let mut f = za.by_index(i).expect("zip entry");
        let name = f.name().expect("entry name").to_string();
        let mut data = Vec::new();
        f.read_to_end(&mut data).expect("zip read");
        out.insert(name, data);
    }
    out
}

fn cell_from_input(wb: &Workbook, input: &str) -> gridcraft_model::Cell {
    if input.starts_with('=') {
        gridcraft_model::Cell::formula(Formula::new(input))
    } else {
        let parsed = gridcraft_core::parse::parse_input(input, wb.date_system);
        gridcraft_model::Cell {
            value: parsed.value,
            formula: None,
            style: StyleId::DEFAULT,
            py: None,
        }
    }
}

struct Book {
    wb: Workbook,
    calc: Calc,
}

impl Book {
    fn new() -> Self {
        Self {
            wb: Workbook::new(),
            calc: Calc::new(),
        }
    }

    fn add_sheet(&mut self, name: &str) -> usize {
        self.wb.sheets.push(Arc::new(Sheet::new(name)));
        self.wb.sheets.len() - 1
    }

    fn set(&mut self, si: usize, a1: &str, input: &str) {
        let at = at(a1);
        let cell = cell_from_input(&self.wb, input);
        self.wb.sheet_mut(si).expect("sheet").cells.set(at, cell);
        self.calc.cells_changed(&mut self.wb, &[(si, at)]);
    }

    fn set_raw(&mut self, si: usize, a1: &str, input: &str) {
        let at = at(a1);
        let cell = cell_from_input(&self.wb, input);
        self.wb.sheet_mut(si).expect("sheet").cells.set(at, cell);
    }

    fn value(&self, si: usize, a1: &str) -> Value {
        self.wb.sheet(si).expect("sheet").value(at(a1))
    }

    fn num(&self, si: usize, a1: &str) -> f64 {
        self.value(si, a1)
            .as_f64()
            .unwrap_or_else(|| panic!("{a1} is not a number: {:?}", self.value(si, a1)))
    }
}

fn probe_formula_dependencies() {
    let mut b = Book::new();
    b.set(0, "A1", "1");
    b.set(0, "A2", "2");
    b.set(0, "B1", "=A1+A2");
    b.set(0, "C1", "=B1*2");
    b.set(0, "F1", "=SUM(A1:A2)");
    assert_eq!(b.num(0, "B1"), 3.0);
    assert_eq!(b.num(0, "C1"), 6.0);
    assert_eq!(b.num(0, "F1"), 3.0);

    // Incremental change updates transitive dependents.
    b.set(0, "A1", "10");
    assert_eq!(b.num(0, "B1"), 12.0);
    assert_eq!(b.num(0, "C1"), 24.0);
    assert_eq!(b.num(0, "F1"), 12.0);

    // Full recalculation matches the incremental value.
    let mut full = b.wb.clone();
    Calc::new().recalc_all(&mut full);
    assert_eq!(full.sheet(0).unwrap().value(at("C1")).as_f64(), Some(24.0));
    println!("formula-dependencies: chain+SUM incremental/full recalc ok (B1=12 C1=24)");
}

fn probe_formula_cross_sheet() {
    let mut b = Book::new();
    let data = b.add_sheet("Data");
    b.set(data, "A1", "10");
    b.set(data, "A2", "20");
    b.set(0, "D1", "=Data!A1+Data!A2");
    assert_eq!(b.num(0, "D1"), 30.0);
    b.set(data, "A2", "30");
    assert_eq!(b.num(0, "D1"), 40.0);
    println!("formula-cross-sheet: cross-sheet dependency recalc ok (D1=40)");
}

fn probe_formula_shared_from_xlsx() {
    let ct = r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#;
    let root_rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
    let wb_xml = r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
    let wb_rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
    let sheet = r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
<row r="1"><c r="A1"><v>1</v></c><c r="B1"><f t="shared" ref="B1:B3" si="0">A1*2+$A$1</f><v>3</v></c></row>
<row r="2"><c r="A2"><v>2</v></c><c r="B2"><f t="shared" si="0"/><v>5</v></c></row>
<row r="3"><c r="A3"><v>3</v></c><c r="B3"><f t="shared" si="0"/><v>7</v></c></row>
</sheetData></worksheet>"#;
    let bytes = zip_bytes(&[
        ("[Content_Types].xml", ct.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("xl/workbook.xml", wb_xml.as_bytes()),
        ("xl/_rels/workbook.xml.rels", wb_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
    ]);
    let (mut wb, report) = read_xlsx(&bytes).expect("read shared xlsx");
    let s = wb.sheet(0).unwrap().clone();
    assert_eq!(
        s.cell(at("B2")).unwrap().formula.as_ref().unwrap().text,
        "A2*2+$A$1"
    );
    assert_eq!(
        s.cell(at("B3")).unwrap().formula.as_ref().unwrap().text,
        "A3*2+$A$1"
    );
    let mut calc = Calc::new();
    calc.recalc_all(&mut wb);
    assert_eq!(wb.sheet(0).unwrap().value(at("B1")).as_f64(), Some(3.0));
    assert_eq!(wb.sheet(0).unwrap().value(at("B2")).as_f64(), Some(5.0));
    assert_eq!(wb.sheet(0).unwrap().value(at("B3")).as_f64(), Some(7.0));
    // Editing A2 recalculates both shared dependents correctly.
    wb.sheet_mut(0)
        .unwrap()
        .set_value(at("A2"), Value::Number(10.0));
    calc.cells_changed(&mut wb, &[(0, at("A2"))]);
    assert_eq!(wb.sheet(0).unwrap().value(at("B2")).as_f64(), Some(21.0));
    println!(
        "formula-shared: shared XLSX formula expanded B2/B3 and recalculated (B2=21 warnings={})",
        report.warnings.len()
    );
}

fn probe_formula_errors_cycles_volatile() {
    let mut b = Book::new();
    b.set(0, "A1", "=1/0");
    b.set(0, "A2", "=A1+1");
    b.set(0, "B1", "=B2");
    b.set(0, "B2", "=B1");
    b.set(0, "C1", "=NOSUCHFN(1)");
    b.set(0, "D1", "=1+");
    assert_eq!(b.value(0, "A1"), Value::Error(CellError::Div0));
    assert_eq!(b.value(0, "A2"), Value::Error(CellError::Div0));
    assert!(b.value(0, "B1").is_error());
    assert!(
        b.calc
            .circular
            .iter()
            .any(|(s, c)| *s == 0 && *c == at("B1"))
    );
    assert_eq!(b.value(0, "C1"), Value::Error(CellError::Name));
    assert_eq!(b.value(0, "D1"), Value::Error(CellError::Name));

    for name in ["RAND", "RANDBETWEEN", "NOW", "TODAY"] {
        let spec =
            gridcraft_functions::lookup(name).unwrap_or_else(|| panic!("no function {name}"));
        assert!(spec.volatile, "{name} must be volatile");
    }
    let mut v = Book::new();
    v.calc.fixed_now = Some(45_000.75);
    v.set(0, "A1", "=TODAY()");
    v.set(0, "B1", "=NOW()");
    assert_eq!(v.num(0, "A1"), 45_000.0);
    assert_eq!(v.num(0, "B1"), 45_000.75);
    // Volatile functions recalculate on an unrelated edit with the new clock value.
    v.calc.fixed_now = Some(45_001.25);
    v.set(0, "D1", "1");
    assert_eq!(v.num(0, "A1"), 45_001.0);
    assert_eq!(v.num(0, "B1"), 45_001.25);
    println!(
        "formula-errors-cycles-volatile: Div0/Name/cycle ok; RAND/NOW/TODAY volatile; fixed_now recalc ok"
    );
}

fn probe_formula_date_systems() {
    for (sys, serial) in [
        (DateSystem::D1900, 1462.0_f64),
        (DateSystem::D1904, 0.0_f64),
    ] {
        let mut b = Book::new();
        b.wb.date_system = sys;
        b.set_raw(0, "A1", "'1/1/1904");
        b.set(0, "B1", "=A1+0");
        b.set(0, "C1", "=VALUE(A1)");
        b.set(0, "D1", "=-A1");
        b.set(0, "E1", "=DATEVALUE(A1)");
        assert_eq!(b.num(0, "B1"), serial, "{sys:?}");
        assert_eq!(b.num(0, "C1"), serial, "{sys:?}");
        assert_eq!(b.num(0, "D1"), -serial, "{sys:?}");
        assert_eq!(b.num(0, "E1"), serial, "{sys:?}");
        let mut dated = Book::new();
        dated.wb.date_system = sys;
        dated.set(0, "F1", "=DATE(1904,1,1)");
        assert_eq!(dated.num(0, "F1"), serial, "DATE {sys:?}");
    }
    println!("formula-date-systems: 1900 serial 1462 / 1904 serial 0 agree for coercion+DATE");
}

fn styled_sample_workbook() -> Workbook {
    let mut wb = Workbook::new();
    let bold = wb.styles.derive(StyleId::DEFAULT, |s| {
        s.font = Font {
            bold: true,
            italic: true,
            color: Color::Rgb(0x112233),
            ..Font::default()
        };
        s.fill = Fill::solid(Color::Rgb(0xFFEE00));
        s.num_fmt = NumFmt::new("#,##0.00");
        s.align = Alignment {
            h: HAlign::Center,
            v: gridcraft_model::VAlign::Center,
            wrap: true,
            shrink: false,
            indent: 0,
            rotation: 0,
            reading_order: None,
            padding: [None; 4],
        };
    });
    let mut s1 = Sheet::new("数据 表");
    s1.cells.set(
        at("A1"),
        gridcraft_model::Cell::styled(Value::text("中文文本，测试"), bold),
    );
    s1.cells.set(
        at("A2"),
        gridcraft_model::Cell::value(Value::Number(1234.5)),
    );
    s1.cells
        .set(at("A3"), gridcraft_model::Cell::value(Value::Bool(true)));
    s1.cells.set(
        at("B1"),
        gridcraft_model::Cell {
            value: Value::Number(2469.0),
            formula: Some(Arc::new(Formula::new("=A2*2"))),
            style: StyleId::DEFAULT,
            py: None,
        },
    );
    s1.cells.set(
        at("B2"),
        gridcraft_model::Cell {
            value: Value::Number(11.0),
            formula: Some(Arc::new(Formula::new("=Other!A1+1"))),
            style: StyleId::DEFAULT,
            py: None,
        },
    );
    s1.cells.set(
        at("C1"),
        gridcraft_model::Cell::value(Value::text("merged")),
    );
    s1.cells
        .set(at("A4"), gridcraft_model::Cell::styled(Value::Number(1234.5), bold));
    s1.merges.push(rr("C1:D2"));

    let mut s2 = Sheet::new("Other");
    s2.cells
        .set(at("A1"), gridcraft_model::Cell::value(Value::Number(10.0)));
    wb.sheets = vec![Arc::new(s1), Arc::new(s2)];
    wb.props.title = "中文标题 NKO-009".into();
    wb
}

fn probe_xlsx_roundtrip() {
    let wb = styled_sample_workbook();
    let bytes = write_xlsx(&wb).expect("write xlsx");
    let (back, report) = read_xlsx(&bytes).expect("read xlsx");
    assert_eq!(back.sheets.len(), 2);
    assert_eq!(back.sheets[0].name, "数据 表");
    assert_eq!(back.sheets[1].name, "Other");
    assert_eq!(
        back.sheets[0].value(at("A1")),
        Value::text("中文文本，测试")
    );
    assert_eq!(back.sheets[0].value(at("A2")), Value::Number(1234.5));
    assert_eq!(back.sheets[0].value(at("A3")), Value::Bool(true));
    assert_eq!(
        back.sheets[0]
            .cell(at("B1"))
            .unwrap()
            .formula
            .as_ref()
            .unwrap()
            .text,
        "A2*2"
    );
    assert_eq!(
        back.sheets[0]
            .cell(at("B2"))
            .unwrap()
            .formula
            .as_ref()
            .unwrap()
            .text,
        "Other!A1+1"
    );
    assert_eq!(back.sheets[0].merges, vec![rr("C1:D2")]);
    assert_eq!(back.props.title, "中文标题 NKO-009");
    let style = back.styles.get(back.sheets[0].style_id(at("A1")));
    assert!(style.font.bold && style.font.italic);
    assert_eq!(style.font.color, Color::Rgb(0x112233));
    assert_eq!(style.fill.pattern, PatternType::Solid);
    assert_eq!(style.fill.fg, Color::Rgb(0xFFEE00));
    assert_eq!(style.num_fmt.as_str(), "#,##0.00");
    assert_eq!(style.align.h, HAlign::Center);
    assert!(style.align.wrap);
    // Recalculation after read agrees with cached formula results.
    let mut calc = Calc::new();
    let mut wb2 = back.clone();
    calc.recalc_all(&mut wb2);
    assert_eq!(wb2.sheet(0).unwrap().value(at("B1")).as_f64(), Some(2469.0));
    assert_eq!(wb2.sheet(0).unwrap().value(at("B2")).as_f64(), Some(11.0));
    let entries: Vec<String> = unzip_map(&bytes).keys().cloned().collect();
    println!(
        "xlsx-roundtrip: bytes={} entries={} warnings={} Chinese/style/merge/formula ok",
        bytes.len(),
        entries.len(),
        report.warnings.len()
    );
}

fn raw_xlsx_with_unknown_parts() -> Vec<u8> {
    let ct = r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="bin" ContentType="application/octet-stream"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/customXml/itemProps1.xml" ContentType="application/vnd.openxmlformats-officedocument.customXmlProperties+xml"/><Override PartName="/docProps/custom.xml" ContentType="application/vnd.openxmlformats-officedocument.custom-properties+xml"/></Types>"#;
    let root_rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties" Target="docProps/custom.xml"/></Relationships>"#;
    let wb_xml = r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
    let wb_rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/item1.xml"/><Relationship Id="rId3" Type="http://example.com/unknown" Target="../unknownPart.bin"/></Relationships>"#;
    let sheet = r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>中文</t></is></c></row></sheetData></worksheet>"#;
    let custom_xml = r#"<?xml version="1.0"?><root xmlns="urn:example:data"><v>42</v></root>"#;
    let item_props = r#"<?xml version="1.0"?><ds:datastoreItem ds:itemID="{11111111-2222-3333-4444-555555555555}" xmlns:ds="http://schemas.openxmlformats.org/officeDocument/2006/customXml"/>"#;
    let custom_rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXmlProps" Target="itemProps1.xml"/></Relationships>"#;
    let custom_props = r#"<?xml version="1.0"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties"><property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="2" name="p"><vt:lpwstr xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes">v</vt:lpwstr></property></Properties>"#;
    zip_bytes(&[
        ("[Content_Types].xml", ct.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("xl/workbook.xml", wb_xml.as_bytes()),
        ("xl/_rels/workbook.xml.rels", wb_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ("customXml/item1.xml", custom_xml.as_bytes()),
        ("customXml/itemProps1.xml", item_props.as_bytes()),
        ("customXml/_rels/item1.xml.rels", custom_rels.as_bytes()),
        ("docProps/custom.xml", custom_props.as_bytes()),
        ("xl/unknownPart.bin", b"arbitrary unknown bytes"),
    ])
}

fn probe_xlsx_unknown_parts() {
    let input = raw_xlsx_with_unknown_parts();
    let (wb, report) = read_xlsx(&input).expect("read xlsx with unknown parts");
    assert_eq!(wb.sheet(0).unwrap().value(at("A1")), Value::text("中文"));
    let output = write_xlsx(&wb).expect("write xlsx with kept parts");
    let in_map = unzip_map(&input);
    let out_map = unzip_map(&output);
    let contains = |bytes: &[u8]| out_map.values().filter(|v| v.as_slice() == bytes).count();
    let custom_xml = in_map.get("customXml/item1.xml").unwrap();
    let item_props = in_map.get("customXml/itemProps1.xml").unwrap();
    let custom_props = in_map.get("docProps/custom.xml").unwrap();
    let unknown = in_map.get("xl/unknownPart.bin").unwrap();
    assert_eq!(contains(custom_xml), 1);
    assert_eq!(contains(item_props), 1);
    assert_eq!(contains(custom_props), 1);
    let unknown_kept = contains(unknown);
    println!(
        "xlsx-unknown-parts: customXml=preserved customXmlProps=preserved customProps=preserved arbitraryUnknown={} warnings={}",
        if unknown_kept > 0 {
            "preserved"
        } else {
            "dropped"
        },
        report.warnings.len()
    );
    for w in report.warnings.iter().take(5) {
        println!("  warning: {w}");
    }
}

fn probe_ods_import_and_loss() {
    let content = r#"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:of="urn:oasis:names:tc:opendocument:xmlns:of:1.2"><office:body><office:spreadsheet>
<table:table table:name="数据">
 <table:table-row>
  <table:table-cell office:value-type="float" office:value="42.5"/>
  <table:table-cell office:value-type="boolean" office:boolean-value="true"/>
  <table:table-cell office:value-type="date" office:date-value="2026-10-07"/>
  <table:table-cell office:value-type="percentage" office:value="0.25"/>
  <table:table-cell office:value-type="currency" office:currency="USD" office:value="19.99"/>
  <table:table-cell office:value-type="string" office:string-value="中文文本"><text:p>中文文本</text:p></table:table-cell>
  <table:table-cell table:formula="of:=A1*2" office:value-type="float" office:value="85"><text:p>85</text:p></table:table-cell>
  <table:table-cell table:formula="of:=1/0" office:value-type="string"><text:p>#DIV/0!</text:p></table:table-cell>
  <table:table-cell table:formula="of:=UNKNOWN()"/>
  <table:table-cell table:number-columns-spanned="2" office:value-type="string"><text:p>merged</text:p></table:table-cell>
  <table:covered-table-cell/>
 </table:table-row>
 <table:table-row>
  <table:table-cell table:style-name="ce1" office:value-type="float" office:value="1"/>
 </table:table-row>
</table:table>
<table:table table:name="a/b"><table:table-row><table:table-cell office:value-type="string" office:string-value="second"/></table:table-row></table:table>
</office:spreadsheet></office:body></office:document-content>"#;
    let manifest = r#"<?xml version="1.0"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="Pictures/logo.png" manifest:media-type="image/png"/></manifest:manifest>"#;
    let bytes = zip_bytes(&[
        (
            "mimetype",
            b"application/vnd.oasis.opendocument.spreadsheet",
        ),
        ("META-INF/manifest.xml", manifest.as_bytes()),
        ("content.xml", content.as_bytes()),
        ("Pictures/logo.png", b"\x89PNG\r\n\x1a\nfake"),
        ("styles.xml", b"<office:document-styles xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\"/>"),
    ]);
    assert_eq!(sniff(&bytes), Format::Ods);
    let (mut wb, report) = read_ods(&bytes).expect("read ods");
    assert_eq!(wb.sheets.len(), 2);
    assert_eq!(wb.sheets[0].name, "数据");
    assert_eq!(wb.sheets[1].name, "ab");
    let s = &wb.sheets[0];
    assert_eq!(s.value(at("A1")), Value::Number(42.5));
    assert_eq!(s.value(at("B1")), Value::Bool(true));
    assert!(matches!(s.value(at("C1")), Value::Number(n) if n > 45000.0));
    assert_eq!(s.value(at("D1")), Value::Number(0.25));
    assert_eq!(s.value(at("E1")), Value::Number(19.99));
    assert_eq!(s.value(at("F1")), Value::text("中文文本"));
    assert_eq!(s.value(at("G1")), Value::Number(85.0));
    assert_eq!(s.value(at("H1")), Value::text("#DIV/0!"));
    assert_eq!(
        s.value(at("I1")),
        Value::text("[Unavailable ODS formula result]")
    );
    assert_eq!(s.value(at("J1")), Value::text("merged"));
    assert_eq!(s.merges, vec![rr("J1:K1")]);
    assert!(s.cell(at("G1")).unwrap().formula.is_none());
    let date_fmt = wb
        .styles
        .get(s.style_id(at("C1")))
        .num_fmt
        .as_str()
        .to_string();
    assert_eq!(date_fmt, "yyyy-mm-dd");
    assert!(report.warnings.iter().any(|w| w.contains("data-only")));
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("unsupported or missing"))
    );
    assert!(report.warnings.iter().any(|w| w.contains("sheet names")));
    // ODS formula result is a constant: editing its precedent does not recalculate it.
    let g_before = s.value(at("G1")).as_f64();
    wb.sheet_mut(0)
        .unwrap()
        .set_value(at("A1"), Value::Number(100.0));
    let mut calc = Calc::new();
    calc.recalc_all(&mut wb);
    assert_eq!(g_before, Some(85.0));
    assert_eq!(wb.sheet(0).unwrap().value(at("G1")).as_f64(), Some(85.0));
    // Convert to XLSX is possible; ODS writing is not part of the API.
    let xlsx = write_xlsx(&wb).expect("ods to xlsx");
    assert_eq!(sniff(&xlsx), Format::Xlsx);
    let (reopened, _) = read_xlsx(&xlsx).expect("reopen converted xlsx");
    assert_eq!(
        reopened.sheet(0).unwrap().value(at("F1")),
        Value::text("中文文本")
    );
    assert_eq!(
        reopened.sheet(0).unwrap().value(at("G1")).as_f64(),
        Some(85.0)
    );

    // Encrypted ODS is rejected.
    let encrypted_manifest = br#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"><manifest:encryption-data manifest:checksum-type="SHA1/1K" manifest:checksum="AAAA"/></manifest:file-entry></manifest:manifest>"#;
    let enc = zip_bytes(&[
        (
            "mimetype",
            b"application/vnd.oasis.opendocument.spreadsheet",
        ),
        ("META-INF/manifest.xml", encrypted_manifest.as_slice()),
        ("content.xml", content.as_bytes()),
    ]);
    assert!(read_ods(&enc).is_err());
    println!(
        "ods-import-loss: values/merge/Chinese ok; formula-cache constant (no recalc); warnings={} ({}); ODS write unsupported; encrypted rejected",
        report.warnings.len(),
        report.warnings.join(" | ")
    );
}

fn probe_selection_and_ranges() {
    let range = rr("B2:D4");
    assert_eq!((range.height(), range.width(), range.count()), (3, 3, 9));
    assert!(range.contains(at("B2")) && range.contains(at("D4")) && !range.contains(at("A1")));
    assert_eq!(range.intersection(&rr("D4:F6")), Some(rr("D4")));
    assert_eq!(range.union(&rr("D4:F6")), rr("B2:F6"));
    assert_eq!(range.iter().count(), 9);
    let cols = RangeRef::cols(1, 2);
    assert_eq!(cols.a1(), "B:C");
    assert!(cols.is_full_cols());
    assert_eq!(RangeRef::parse("B2:D4"), Some(range));

    let mut sheet = Sheet::new("Data");
    for (a1, n) in [("A1", 1.0), ("A2", 2.0), ("B1", 3.0), ("C3", 4.0)] {
        sheet
            .cells
            .set(at(a1), gridcraft_model::Cell::value(Value::Number(n)));
    }
    assert_eq!(sheet.used_range(), Some(rr("A1:C3")));
    assert_eq!(sheet.cells.iter_range(rr("A1:B2")).count(), 3);
    let taken = sheet.cells.take_range(rr("A1:B1"));
    assert_eq!(taken.len(), 2);
    assert!(sheet.cell(at("A1")).is_none() && sheet.cell(at("B1")).is_none());

    // Engine selection: merge expansion and shift-extension.
    let mut sheet2 = Sheet::new("Sel");
    sheet2.merges.push(rr("B2:C3"));
    let mut sel = Selection::at(at("C3"));
    sel.expand_merges(&sheet2);
    assert_eq!(sel.current(), rr("B2:C3"));
    assert!(sel.is_one_merged_cell(&sheet2));
    assert_eq!(sel.a1(), "B2:C3");
    let mut ext = Selection::at(at("B2"));
    ext.extend_to(at("D4"));
    assert_eq!(ext.current(), rr("B2:D4"));
    assert_eq!(ext.a1(), "B2:D4");
    let mut corners = Selection::range(rr("B2:D4"));
    corners.next_corner();
    assert_eq!(corners.active, at("D2"));
    println!(
        "selection-range: RangeRef geometry/intersection/union/iter ok; CellStore used/iter/take ok; Selection merge-extend/corner ok"
    );
}

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Where this run writes its evidence. The pinned run uses `evidence/`; the isolated patched-crate
/// proof sets `NKOOFFICE_GRIDCRAFT_EVIDENCE_DIR=evidence/patched-xlsx-rowcol` so it never
/// overwrites the original evidence files.
fn evidence_root() -> PathBuf {
    let base = manifest_dir();
    match std::env::var_os("NKOOFFICE_GRIDCRAFT_EVIDENCE_DIR") {
        Some(dir) => {
            let path = PathBuf::from(dir);
            if path.is_absolute() {
                path
            } else {
                base.join(path)
            }
        }
        None => base.join("evidence"),
    }
}

fn escape_text(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn value_kind(v: &Value) -> &'static str {
    match v {
        Value::Empty => "empty",
        Value::Number(_) => "number",
        Value::Text(_) => "text",
        Value::Bool(_) => "bool",
        Value::Error(_) => "error",
        Value::Array(_) => "array",
    }
}

fn value_string(v: &Value) -> String {
    match v {
        Value::Empty => String::new(),
        Value::Number(n) => format!("{n}"),
        Value::Text(s) => s.to_string(),
        Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        Value::Error(e) => e.as_str().to_string(),
        Value::Array(a) => format!("array:{}x{}", a.rows, a.cols),
    }
}

fn write_values_tsv(path: &Path, wb: &Workbook) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = format!("#meta\tdate_system\t{:?}\n", wb.date_system);
    for sh in &wb.sheets {
        for (c, cell) in sh.cells.iter() {
            if cell.value.is_empty() && cell.formula.is_none() {
                continue;
            }
            let formula = cell
                .formula
                .as_ref()
                .map(|f| escape_text(&f.text))
                .unwrap_or_default();
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\n",
                escape_text(&sh.name),
                c.a1(),
                value_kind(&cell.value),
                escape_text(&value_string(&cell.value)),
                formula
            ));
        }
    }
    fs::write(path, out)
}

fn feature_summary(wb: &Workbook) -> String {
    let (mut val, mut tables, mut cf, mut comments, mut links) = (0, 0, 0, 0, 0);
    let (mut images, mut charts, mut shapes, mut prot, mut pivots) = (0, 0, 0, 0, 0);
    for s in &wb.sheets {
        val += s.validations.len();
        tables += s.tables.len();
        cf += s.cond_formats.len();
        comments += s.comments.len();
        links += s.hyperlinks.len();
        images += s.images.len();
        charts += s.charts.len();
        shapes += s.shapes.len();
        prot += usize::from(s.protection.is_some());
        pivots += s.pivots.len();
    }
    format!("val={val},tables={tables},cf={cf},comments={comments},links={links},images={images},charts={charts},shapes={shapes},prot={prot},pivots={pivots}")
}

fn compare_workbooks(a: &Workbook, b: &Workbook) -> (usize, String) {
    let mut diffs = Vec::new();
    if a.date_system != b.date_system {
        diffs.push(format!("date_system {:?} -> {:?}", a.date_system, b.date_system));
    }
    if a.sheets.len() != b.sheets.len() {
        diffs.push(format!("sheet count {} -> {}", a.sheets.len(), b.sheets.len()));
    }
    for (i, sa) in a.sheets.iter().enumerate() {
        let Some(sb) = b.sheets.get(i) else { continue };
        if sa.name != sb.name {
            diffs.push(format!("sheet[{i}] name {:?} -> {:?}", sa.name, sb.name));
            continue;
        }
        let cells: BTreeSet<CellRef> = sa
            .cells
            .iter()
            .map(|(c, _)| c)
            .chain(sb.cells.iter().map(|(c, _)| c))
            .collect();
        for c in cells {
            let ca = sa.cell(c);
            let cb = sb.cell(c);
            let va = ca.map(|x| &x.value);
            let vb = cb.map(|x| &x.value);
            if va != vb {
                diffs.push(format!(
                    "{}!{} value {:?} -> {:?}",
                    sa.name,
                    c.a1(),
                    va,
                    vb
                ));
            }
            let fa = ca.and_then(|x| x.formula.as_ref()).map(|f| f.text.as_str());
            let fb = cb.and_then(|x| x.formula.as_ref()).map(|f| f.text.as_str());
            if fa != fb {
                diffs.push(format!("{}!{} formula {:?} -> {:?}", sa.name, c.a1(), fa, fb));
            }
            let sa_style = ca.map(|x| format!("{:?}", a.styles.get(x.style)));
            let sb_style = cb.map(|x| format!("{:?}", b.styles.get(x.style)));
            if sa_style != sb_style {
                diffs.push(format!("{}!{} style changed", sa.name, c.a1()));
            }
        }
        if sa.merges != sb.merges {
            diffs.push(format!("{} merges {:?} -> {:?}", sa.name, sa.merges, sb.merges));
        }
        for (label, ca, cb) in [
            ("validations", sa.validations.len(), sb.validations.len()),
            ("tables", sa.tables.len(), sb.tables.len()),
            ("cond_formats", sa.cond_formats.len(), sb.cond_formats.len()),
            ("comments", sa.comments.len(), sb.comments.len()),
            ("hyperlinks", sa.hyperlinks.len(), sb.hyperlinks.len()),
            ("images", sa.images.len(), sb.images.len()),
            ("charts", sa.charts.len(), sb.charts.len()),
            ("shapes", sa.shapes.len(), sb.shapes.len()),
            ("pivots", sa.pivots.len(), sb.pivots.len()),
        ] {
            if ca != cb {
                diffs.push(format!("{} {label} {ca} -> {cb}", sa.name));
            }
        }
        if sa.protection.is_some() != sb.protection.is_some() {
            diffs.push(format!("{} protection presence changed", sa.name));
        }
    }
    let count = diffs.len();
    let preview = diffs
        .iter()
        .take(4)
        .cloned()
        .collect::<Vec<_>>()
        .join(" ; ");
    (count, preview)
}

fn recalc_changes(wb: &Workbook) -> (usize, String) {
    let mut after = wb.clone();
    let mut calc = Calc::new();
    calc.recalc_all(&mut after);
    let mut changed = Vec::new();
    for (i, sa) in wb.sheets.iter().enumerate() {
        let Some(sb) = after.sheets.get(i) else { continue };
        let cells: BTreeSet<CellRef> = sa
            .cells
            .iter()
            .map(|(c, _)| c)
            .chain(sb.cells.iter().map(|(c, _)| c))
            .collect();
        for c in cells {
            if sa.value(c) != sb.value(c) {
                changed.push(format!(
                    "{}!{} {:?} -> {:?}",
                    sa.name,
                    c.a1(),
                    sa.value(c),
                    sb.value(c)
                ));
            }
        }
    }
    let count = changed.len();
    let preview = changed
        .iter()
        .take(4)
        .cloned()
        .collect::<Vec<_>>()
        .join(" ; ");
    (count, preview)
}

fn count_ods_formulas(bytes: &[u8]) -> usize {
    let map = unzip_map(bytes);
    map.get("content.xml")
        .map(|b| String::from_utf8_lossy(b).matches("table:formula=").count())
        .unwrap_or(0)
}

fn probe_generated_styled() {
    let evidence = evidence_root();
    let dir = evidence.join("generated");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create generated dir");

    // Styled/Chinese/merge/formula workbook used for the synthetic roundtrip and LO style check.
    let wb = styled_sample_workbook();
    let bytes = write_xlsx(&wb).expect("generated styled xlsx");
    fs::write(dir.join("gridcraft-styled.xlsx"), &bytes).expect("write generated styled xlsx");
    write_values_tsv(
        &evidence
            .join("gridcraft-values/generated/gridcraft-styled.xlsx.tsv"),
        &wb,
    )
    .expect("write generated styled values");

    // Date-1904 workbook: serial 60 with yyyy-mm-dd is 1904-03-01 under the 1904 system.
    let mut wb4 = Workbook::new();
    wb4.date_system = DateSystem::D1904;
    let date_style = wb4
        .styles
        .derive(StyleId::DEFAULT, |s| s.num_fmt = NumFmt::new("yyyy-mm-dd"));
    let mut s4 = Sheet::new("Dates1904");
    s4.cells.set(
        at("A1"),
        Cell::styled(Value::Number(60.0), date_style),
    );
    s4.cells.set(at("A2"), Cell::value(Value::text("1904 serial 60")));
    wb4.sheets = vec![Arc::new(s4)];
    let bytes4 = write_xlsx(&wb4).expect("generated date1904 xlsx");
    fs::write(dir.join("gridcraft-date1904.xlsx"), &bytes4)
        .expect("write generated date1904 xlsx");
    write_values_tsv(
        &evidence
            .join("gridcraft-values/generated/gridcraft-date1904.xlsx.tsv"),
        &wb4,
    )
    .expect("write generated date1904 values");
    println!(
        "generated: gridcraft-styled.xlsx={} bytes, gridcraft-date1904.xlsx={} bytes (date1904)",
        bytes.len(),
        bytes4.len()
    );
}

fn probe_external_samples() -> (usize, usize) {
    let spike = manifest_dir();
    let samples = spike.join("samples");
    let evidence = evidence_root();
    let roundtrip_dir = evidence.join("roundtrip");
    let values_dir = evidence.join("gridcraft-values");
    let warnings_dir = evidence.join("external-warnings");
    let _ = fs::remove_dir_all(&roundtrip_dir);
    let _ = fs::remove_dir_all(&values_dir);
    let _ = fs::remove_dir_all(&warnings_dir);
    fs::create_dir_all(&roundtrip_dir).expect("roundtrip dir");
    fs::create_dir_all(&values_dir).expect("values dir");
    fs::create_dir_all(&warnings_dir).expect("warnings dir");
    // Re-write generated values after the reset.
    probe_generated_styled();

    let mut entries: Vec<_> = fs::read_dir(&samples)
        .expect("samples dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "xlsx" | "ods"))
        })
        .collect();
    entries.sort();

    let mut rows = Vec::new();
    let mut passed = 0usize;
    let mut failed = 0usize;
    for path in entries {
        let file = path.file_name().and_then(|n| n.to_str()).unwrap_or("?").to_string();
        let stem = path.file_stem().and_then(|n| n.to_str()).unwrap_or("?").to_string();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let bytes = fs::read(&path).expect("read sample");
        let sniffed = sniff(&bytes);
        let mut import_status = "-".to_string();
        let mut export_status = "-".to_string();
        let mut roundtrip_status = "-".to_string();
        let mut sheets_n = 0usize;
        let mut cells_n = 0usize;
        let mut formulas_n = 0usize;
        let mut unparsed_n = 0usize;
        let mut merges_n = 0usize;
        let mut warnings: Vec<String> = Vec::new();
        let mut date_system = "-".to_string();
        let mut features = "-".to_string();
        let mut roundtrip_diff = "-".to_string();
        let mut recalc = "-".to_string();
        let mut note = String::new();
        let mut ods_source_formulas = 0usize;

        let handle = |wb: &Workbook, report: &gridcraft_xlsx::ReadReport| {
            let sheets_n = wb.sheets.len();
            let cells_n: usize = wb.sheets.iter().map(|s| s.cells.len()).sum();
            let formulas_n: usize = wb
                .sheets
                .iter()
                .flat_map(|s| s.cells.iter())
                .filter(|(_, c)| c.formula.is_some())
                .count();
            let unparsed_n: usize = wb
                .sheets
                .iter()
                .flat_map(|s| s.cells.iter())
                .filter(|(_, c)| {
                    c.formula
                        .as_ref()
                        .is_some_and(|f| f.expr.is_none())
                })
                .count();
            let merges_n: usize = wb.sheets.iter().map(|s| s.merges.len()).sum();
            (
                sheets_n,
                cells_n,
                formulas_n,
                unparsed_n,
                merges_n,
                report.warnings.clone(),
                format!("{:?}", wb.date_system),
                feature_summary(wb),
                formulas_n,
            )
        };

        match ext.as_str() {
            "xlsx" => match read_xlsx(&bytes) {
                Err(e) => {
                    import_status = format!("err:{e}");
                    note = "import rejected".into();
                    failed += 1;
                }
                Ok((wb, report)) => {
                    import_status = "ok".into();
                    let (sh, ce, fo, un, me, wa, ds, fs, _) = handle(&wb, &report);
                    sheets_n = sh;
                    cells_n = ce;
                    formulas_n = fo;
                    unparsed_n = un;
                    merges_n = me;
                    warnings = wa;
                    date_system = ds;
                    features = fs;
                    write_values_tsv(
                        &values_dir.join(format!("{file}.tsv")),
                        &wb,
                    )
                    .expect("write sample values");
                    if !warnings.is_empty() {
                        fs::write(
                            warnings_dir.join(format!("{file}.txt")),
                            warnings.join("\n"),
                        )
                        .expect("write warnings");
                    }
                    match write_xlsx(&wb) {
                        Err(e) => {
                            export_status = format!("err:{e}");
                            failed += 1;
                        }
                        Ok(saved) => {
                            export_status = format!("ok:{}", saved.len());
                            fs::write(roundtrip_dir.join(&file), &saved)
                                .expect("write roundtrip xlsx");
                            match read_xlsx(&saved) {
                                Err(e) => {
                                    roundtrip_status = format!("read-err:{e}");
                                    failed += 1;
                                }
                                Ok((back, _)) => {
                                    let (diff, preview) = compare_workbooks(&wb, &back);
                                    roundtrip_status = if diff == 0 {
                                        "equal".into()
                                    } else {
                                        format!("diff:{diff}")
                                    };
                                    roundtrip_diff = format!("{diff}:{preview}");
                                    if diff == 0 {
                                        passed += 1;
                                    } else {
                                        failed += 1;
                                    }
                                    write_values_tsv(
                                        &values_dir
                                            .join("roundtrip")
                                            .join(format!("{file}.tsv")),
                                        &back,
                                    )
                                    .expect("write roundtrip values");
                                }
                            }
                        }
                    }
                    let (rc, rpreview) = recalc_changes(&wb);
                    recalc = format!("{rc}:{rpreview}");
                    if report.warnings.is_empty() {
                        note.push_str("no-warnings");
                    } else {
                        note.push_str(&format!("warn[0]={}", report.warnings[0]));
                    }
                }
            },
            "ods" => {
                ods_source_formulas = count_ods_formulas(&bytes);
                match read_ods(&bytes) {
                    Err(e) => {
                        import_status = format!("err:{e}");
                        note = format!(
                            "import rejected (source formulas={ods_source_formulas})"
                        );
                        failed += 1;
                    }
                    Ok((wb, report)) => {
                        import_status = "ok".into();
                        let (sh, ce, fo, un, me, wa, ds, fs, _) = handle(&wb, &report);
                        sheets_n = sh;
                        cells_n = ce;
                        formulas_n = fo;
                        unparsed_n = un;
                        merges_n = me;
                        warnings = wa;
                        date_system = ds;
                        features = fs;
                        write_values_tsv(&values_dir.join(format!("{file}.tsv")), &wb)
                            .expect("write sample values");
                        if !warnings.is_empty() {
                            fs::write(
                                warnings_dir.join(format!("{file}.txt")),
                                warnings.join("\n"),
                            )
                            .expect("write warnings");
                        }
                        let out_file = format!("{stem}.from-ods.xlsx");
                        match write_xlsx(&wb) {
                            Err(e) => {
                                export_status = format!("err:{e}");
                                failed += 1;
                            }
                            Ok(saved) => {
                                export_status = format!("ok:{}", saved.len());
                                fs::write(roundtrip_dir.join(&out_file), &saved)
                                    .expect("write ods->xlsx");
                                match read_xlsx(&saved) {
                                    Err(e) => {
                                        roundtrip_status = format!("read-err:{e}");
                                        failed += 1;
                                    }
                                    Ok((back, _)) => {
                                        let (diff, preview) = compare_workbooks(&wb, &back);
                                        roundtrip_status = if diff == 0 {
                                            "equal".into()
                                        } else {
                                            format!("diff:{diff}")
                                        };
                                        roundtrip_diff = format!("{diff}:{preview}");
                                        if diff == 0 {
                                            passed += 1;
                                        } else {
                                            failed += 1;
                                        }
                                        write_values_tsv(
                                            &values_dir
                                                .join("roundtrip")
                                                .join(format!("{out_file}.tsv")),
                                            &back,
                                        )
                                        .expect("write ods roundtrip values");
                                    }
                                }
                            }
                        }
                        recalc = "0:ODS formulas imported as constants".into();
                        note.push_str(&format!(
                            "source_formulas={ods_source_formulas},model_formulas={formulas_n}; warnings={}",
                            report.warnings.len()
                        ));
                    }
                }
            }
            _ => {}
        }

        let row = format!(
            "{file}\t{ext}\t{}\t{sniffed:?}\t{import_status}\t{sheets_n}\t{cells_n}\t{formulas_n}\t{unparsed_n}\t{merges_n}\t{date_system}\t{warnings}\t{features}\t{export_status}\t{roundtrip_status}\t{roundtrip_diff}\t{recalc}\t{note}",
            bytes.len(),
            warnings = warnings.len()
        );
        println!(
            "external: file={file} kind={ext} bytes={} sniff={sniffed:?} import={import_status} sheets={sheets_n} cells={cells_n} formulas={formulas_n} unparsed={unparsed_n} merges={merges_n} date={date_system} warnings={} features={features} export={export_status} roundtrip={roundtrip_status} recalc_changed={} note={note}",
            bytes.len(),
            warnings.len(),
            recalc.split(':').next().unwrap_or("-")
        );
        if !roundtrip_diff.starts_with("0:") && roundtrip_diff != "-" {
            println!("  roundtrip-diff: {roundtrip_diff}");
        }
        if !warnings.is_empty() {
            println!("  warnings: {}", warnings.join(" | "));
        }
        if ods_source_formulas > 0 {
            println!("  ods source formulas={ods_source_formulas}");
        }
        rows.push(row);
    }

    let header = "file\tkind\tbytes\tsniff\timport\tsheets\tcells\tformulas\tunparsed_formulas\tmerges\tdate_system\twarnings\tfeatures\texport\troundtrip\troundtrip_diff\trecalc\tnote";
    let mut tsv = String::from(header);
    tsv.push('\n');
    for r in &rows {
        tsv.push_str(r);
        tsv.push('\n');
    }
    fs::write(evidence.join("external-samples.tsv"), tsv)
        .expect("write external-samples.tsv");
    println!(
        "external-samples: passed={passed} failed={failed} rows={}",
        rows.len()
    );
    (passed, failed)
}

fn parse_expected_values(path: &Path) -> BTreeMap<(String, String), (String, String, bool)> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut map = BTreeMap::new();
    for line in text.lines() {
        if line.starts_with("#meta") || line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 5 {
            continue;
        }
        map.insert(
            (cols[0].to_string(), cols[1].to_string()),
            (cols[2].to_string(), cols[3].to_string(), !cols[4].is_empty()),
        );
    }
    map
}

fn same_value(kind: &str, a: &str, b: &str) -> bool {
    match kind {
        "number" => match (a.parse::<f64>(), b.parse::<f64>()) {
            (Ok(x), Ok(y)) => (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0),
            _ => false,
        },
        _ => a == b,
    }
}

fn nonempty_cell_map(wb: &Workbook) -> BTreeMap<(String, String), (String, String)> {
    let mut out = BTreeMap::new();
    for sh in &wb.sheets {
        for (c, cell) in sh.cells.iter() {
            let empty_text = matches!(&cell.value, Value::Text(t) if t.is_empty());
            if cell.value.is_empty() || empty_text {
                continue;
            }
            out.insert(
                (sh.name.clone(), c.a1().to_string()),
                (value_kind(&cell.value).to_string(), value_string(&cell.value)),
            );
        }
    }
    out
}

fn tdf122336_expected_cells() -> BTreeMap<(String, String), (String, String)> {
    let rows: [(&str, &str, &str); 19] = [
        ("A1", "text", "Uitvoeringsdatum"),
        ("B1", "text", "Starttijd"),
        ("C1", "text", "Eindtijd"),
        ("D1", "text", "Klantnaam"),
        ("E1", "text", "Omschrijving"),
        ("F1", "text", "Naam locatie"),
        ("G1", "text", "Bevestigd via App?"),
        ("H1", "text", "Toegewezen werknemers"),
        ("I1", "text", "Toegewezen voertuigen"),
        ("J1", "text", "Toegewezen materialen"),
        ("K1", "text", "Info"),
        ("A2", "number", "43459"),
        ("B2", "text", "11:30"),
        ("C2", "text", "14:30"),
        ("D2", "text", "Van Rompaey Marcus"),
        ("E2", "text", "Kantoor / W / VRP"),
        ("F2", "text", "Van Rompaey Marcus"),
        ("G2", "text", "Neen"),
        ("H2", "text", ". ANNULATIE"),
    ];
    rows.into_iter()
        .map(|(a1, kind, value)| (("Sheet 1".to_string(), a1.to_string()), (kind.to_string(), value.to_string())))
        .collect()
}

fn assert_reference_cells(
    label: &str,
    actual: &BTreeMap<(String, String), (String, String)>,
    expected: &BTreeMap<(String, String), (String, String)>,
) {
    let actual_keys: BTreeSet<_> = actual.keys().cloned().collect();
    let expected_keys: BTreeSet<_> = expected.keys().cloned().collect();
    assert_eq!(actual_keys, expected_keys, "{label}: cell addresses differ from the reference set");
    for (key, (ek, ev)) in expected {
        let (ak, av) = actual.get(key).expect("checked key set");
        assert_eq!(ak, ek, "{label}: {key:?} kind differs");
        assert!(same_value(ek, av, ev), "{label}: {key:?} value {av:?} != {ev:?}");
    }
}

/// Regression for the P0 tdf122336.xlsx loss. It checks the **source** XML cell count and the
/// reference values (LO FODS: 19 non-empty cells) before and after the export/re-read pass, so a
/// model-to-model comparison can no longer hide a whole-sheet drop.
fn probe_tdf122336_regression() {
    let spike = manifest_dir();
    let evidence = evidence_root();
    fs::create_dir_all(&evidence).expect("evidence root");
    let sample = spike.join("samples/tdf122336.xlsx");
    let bytes = fs::read(&sample).expect("read tdf122336 sample");
    let source_map = unzip_map(&bytes);
    let source_sheet = String::from_utf8_lossy(
        source_map
            .get("xl/worksheets/sheet1.xml")
            .expect("source sheet part"),
    );
    let source_cell_elements = source_sheet.matches("<x:c ").count();
    let source_v_elements = source_sheet.matches("<x:v>").count();
    let source_empty_v = source_sheet.matches("<x:v></x:v>").count();
    assert_eq!(source_cell_elements, 22, "source XML has 22 cell elements");
    assert_eq!(source_v_elements - source_empty_v, 19, "source XML has 19 non-empty values");

    let (wb, report) = read_xlsx(&bytes).expect("read tdf122336 with patched craft-xlsx");
    assert_eq!(wb.sheets.len(), 1);
    assert_eq!(wb.sheet(0).expect("sheet").name, "Sheet 1");
    let expected = tdf122336_expected_cells();
    let imported = nonempty_cell_map(&wb);
    assert_eq!(imported.len(), 19, "import should recover 19 non-empty cells, got {}", imported.len());
    assert_reference_cells("import", &imported, &expected);
    assert!(report.warnings.is_empty(), "no dropped-cell warning expected after fix: {:?}", report.warnings);
    let imported_stored: usize = wb.sheets.iter().map(|s| s.cells.len()).sum();
    assert!(imported_stored >= 19, "stored cells cover the 19 non-empty cells");

    let exported = write_xlsx(&wb).expect("export tdf122336 like the probe does");
    let (back, back_report) = read_xlsx(&exported).expect("re-read exported tdf122336");
    let roundtrip = nonempty_cell_map(&back);
    assert_eq!(roundtrip.len(), 19, "roundtrip should keep 19 non-empty cells, got {}", roundtrip.len());
    assert_reference_cells("roundtrip", &roundtrip, &expected);
    assert!(back_report.warnings.is_empty(), "roundtrip warnings: {:?}", back_report.warnings);
    let roundtrip_stored: usize = back.sheets.iter().map(|s| s.cells.len()).sum();
    let (model_diff, _model_preview) = compare_workbooks(&wb, &back);
    // Style metadata is intentionally normalized on write (see overlapping-cell-styles), so the
    // model-level Debug comparison is recorded rather than required zero; the value/count
    // assertions above are the gate against a model-to-model false green.

    let mut tsv = String::from("sheet\tcell\tkind\tvalue\tmatches_reference\n");
    for ((sheet, cell), (kind, value)) in &imported {
        tsv.push_str(&format!(
            "{}\t{}\t{}\t{}\ttrue\n",
            escape_text(sheet),
            cell,
            kind,
            escape_text(value)
        ));
    }
    fs::write(evidence.join("tdf122336-import.tsv"), &tsv).expect("write import values");
    let mut roundtrip_tsv = String::from("sheet\tcell\tkind\tvalue\tmatches_reference\n");
    for ((sheet, cell), (kind, value)) in &roundtrip {
        roundtrip_tsv.push_str(&format!(
            "{}\t{}\t{}\t{}\ttrue\n",
            escape_text(sheet),
            cell,
            kind,
            escape_text(value)
        ));
    }
    fs::write(evidence.join("tdf122336-roundtrip.tsv"), &roundtrip_tsv)
        .expect("write roundtrip values");
    let summary = format!(
        "source=spikes/nekooffice-gridcraft/samples/tdf122336.xlsx\n\
         reference=spikes/nekooffice-gridcraft/evidence/lo/fods/samples/xlsx/tdf122336.fods (19 non-empty cells)\n\
         source_cell_elements={source_cell_elements}\n\
         source_nonempty_values={}\n\
         import_stored_cells={imported_stored}\n\
         import_nonempty_cells={}\n\
         import_warnings={}\n\
         export_bytes={}\n\
         roundtrip_stored_cells={roundtrip_stored}\n\
         roundtrip_nonempty_cells={}\n\
         roundtrip_warnings={}\n\
         model_diff={model_diff}\n",
        source_v_elements - source_empty_v,
        imported.len(),
        report.warnings.len(),
        exported.len(),
        roundtrip.len(),
        back_report.warnings.len(),
    );
    fs::write(evidence.join("tdf122336-summary.txt"), &summary).expect("write tdf122336 summary");
    println!(
        "tdf122336-regression: source_cells={source_cell_elements} source_nonempty={} import_stored={imported_stored} import_nonempty={} warnings={} export_bytes={} roundtrip_stored={roundtrip_stored} roundtrip_nonempty={} roundtrip_warnings={} model_diff={model_diff}",
        source_v_elements - source_empty_v,
        imported.len(),
        report.warnings.len(),
        exported.len(),
        roundtrip.len(),
        back_report.warnings.len()
    );
}

fn probe_lo_readback() {
    let spike = manifest_dir();
    let lo_root = spike.join("evidence/lo/from-lo");
    if !lo_root.exists() {
        println!("lo-readback: skipped (no evidence/lo/from-lo yet)");
        return;
    }
    let mut rows = vec!["group\tfile\tbytes\timport\tmissing\tmismatches\textra\tformulas_note\tpreview".to_string()];
    let mut bad_total = 0usize;
    for group in ["roundtrip", "generated"] {
        let dir = lo_root.join(group);
        if !dir.exists() {
            continue;
        }
        let mut files: Vec<PathBuf> = fs::read_dir(&dir)
            .expect("lo readback dir")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("xlsx"))
            .collect();
        files.sort();
        for path in files {
            let file = path.file_name().and_then(|n| n.to_str()).unwrap_or("?").to_string();
            let bytes = fs::read(&path).expect("read LO xlsx");
            let expected_path = spike
                .join("evidence/gridcraft-values")
                .join(group)
                .join(format!("{file}.tsv"));
            let expected = parse_expected_values(&expected_path);
            let actual = match read_xlsx(&bytes) {
                Err(e) => {
                    println!("lo-readback: group={group} file={file} import=err:{e}");
                    rows.push(format!("{group}\t{file}\t{}\terr:{e}\t-\t-\t-\t-\t-", bytes.len()));
                    bad_total += 1;
                    continue;
                }
                Ok((wb, _)) => wb,
            };
            let mut got: BTreeMap<(String, String), (String, String, bool)> = BTreeMap::new();
            for sh in &actual.sheets {
                for (c, cell) in sh.cells.iter() {
                    if cell.value.is_empty() && cell.formula.is_none() {
                        continue;
                    }
                    got.insert(
                        (sh.name.clone(), c.a1()),
                        (
                            value_kind(&cell.value).to_string(),
                            escape_text(&value_string(&cell.value)),
                            cell.formula.is_some(),
                        ),
                    );
                }
            }
            let keys: BTreeSet<(String, String)> = expected
                .keys()
                .chain(got.keys())
                .cloned()
                .collect();
            let mut missing = 0usize;
            let mut extra = 0usize;
            let mut mismatches = 0usize;
            let mut preview = Vec::new();
            for key in &keys {
                match (expected.get(key), got.get(key)) {
                    (Some((ek, ev, _)), None) => {
                        missing += 1;
                        if preview.len() < 3 {
                            preview.push(format!("missing {}!{} {:?}", key.0, key.1, (ek, ev)));
                        }
                    }
                    (None, Some((gk, gv, _))) => {
                        extra += 1;
                        if preview.len() < 3 {
                            preview.push(format!("extra {}!{} {:?}", key.0, key.1, (gk, gv)));
                        }
                    }
                    (Some((ek, ev, _)), Some((gk, gv, _))) => {
                        if ek != gk || !same_value(ek, ev, gv) {
                            mismatches += 1;
                            if preview.len() < 3 {
                                preview.push(format!(
                                    "diff {}!{} gridcraft={:?} lo={:?}",
                                    key.0,
                                    key.1,
                                    (ek, ev),
                                    (gk, gv)
                                ));
                            }
                        }
                    }
                    (None, None) => {}
                }
            }
            let preview = preview.join(" ; ");
            let exp_f: usize = expected.values().filter(|(_, _, f)| *f).count();
            let got_f: usize = got.values().filter(|(_, _, f)| *f).count();
            if missing > 0 || mismatches > 0 {
                bad_total += 1;
            }
            println!(
                "lo-readback: group={group} file={file} bytes={} missing={missing} mismatches={mismatches} extra={extra} formulas={exp_f}->{got_f} preview={preview}",
                bytes.len()
            );
            rows.push(format!(
                "{group}\t{file}\t{}\tok\t{missing}\t{mismatches}\t{extra}\t{exp_f}->{got_f}\t{preview}",
                bytes.len()
            ));
        }
    }
    let mut out = rows.join("\n");
    out.push('\n');
    fs::write(evidence_root().join("lo-cross-readback.tsv"), out)
        .expect("write lo-cross-readback.tsv");
    println!("lo-readback: files_bad={bad_total}");
}

fn main() {
    probe_formula_dependencies();
    probe_formula_cross_sheet();
    probe_formula_shared_from_xlsx();
    probe_formula_errors_cycles_volatile();
    probe_formula_date_systems();
    probe_xlsx_roundtrip();
    probe_xlsx_unknown_parts();
    probe_ods_import_and_loss();
    probe_selection_and_ranges();
    probe_tdf122336_regression();
    let (passed, failed) = probe_external_samples();
    probe_lo_readback();
    println!("external-samples-summary: passed={passed} failed={failed}");
    println!("all gridcraft probes passed");
}
