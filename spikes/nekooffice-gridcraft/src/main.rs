//! NKO-009 Gridcraft fixed-revision probe.
//!
//! Covers the NKO-009 acceptance items through the public UI-independent APIs:
//! - formula recalculation: dependencies, shared formulas from XLSX, cross-sheet, volatile,
//!   errors/circular references and 1900/1904 date systems
//! - XLSX round-trip: Chinese text/sheet name, styles, merges, formulas; unmodelled parts
//! - ODS import and loss findings (data-only, formula caches become constants, no ODS write)
//! - range and selection operations through core RangeRef / CellStore / engine Selection

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use gridcraft_calc::Calc;
use gridcraft_core::{CellError, CellRef, DateSystem, RangeRef, Value};
use gridcraft_engine::Selection;
use gridcraft_model::{
    Alignment, Color, Fill, Font, Formula, HAlign, NumFmt, PatternType, Sheet, StyleId, Workbook,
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
    println!("all gridcraft probes passed");
}
