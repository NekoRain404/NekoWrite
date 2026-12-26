//! Minimal read-only XLSX preview probe for the vendored Gridcraft workspace.
//!
//! It uses the same `FunctionInfo`/`known_function` entry as the fixed Gridcraft engine,
//! recalculates for display only, filters hidden sheets/rows/columns, and prints a bounded
//! preview model. No UI, no write path, no engine crate dependency.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use gridcraft_calc::Calc;
use gridcraft_core::{CellRef, Value};
use gridcraft_model::Visibility;
use gridcraft_numfmt::{NumberFormat, format_value_full};
use gridcraft_xlsx::FunctionInfo;

const MAX_SHEETS: usize = 8;
const MAX_ROWS: usize = 100;
const MAX_COLS: usize = 20;
const MAX_CELLS_PER_SHEET: usize = 2_000;
const MAX_TEXT_CHARS: usize = 256;
const MAX_FORMULA_CHARS: usize = 1_024;

const XLSX_FUNCTIONS: FunctionInfo = FunctionInfo {
    is_builtin: |name| gridcraft_functions::lookup(name).is_some(),
    is_scalar_arg: |name, i| gridcraft_functions::lookup(name).is_none_or(|s| s.is_scalar_arg(i)),
};

#[derive(Debug)]
struct PreviewCell {
    row: u32,
    column: u32,
    display_text: String,
    formula: Option<String>,
    kind: &'static str,
}

#[derive(Debug)]
struct PreviewSheet {
    name: String,
    rows: Vec<u32>,
    columns: Vec<u32>,
    cells: Vec<PreviewCell>,
    truncated: bool,
}

#[derive(Debug)]
struct Preview {
    sheets: Vec<PreviewSheet>,
    warnings: usize,
    cached_formula_count: usize,
    recalculated: bool,
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Empty => "empty",
        Value::Number(_) => "number",
        Value::Text(_) => "text",
        Value::Bool(_) => "bool",
        Value::Error(_) => "error",
        Value::Array(_) => "array",
    }
}

fn truncate_chars(text: &str, limit: usize) -> String {
    match text.char_indices().nth(limit) {
        Some((at, _)) => {
            let mut out = text[..at].to_owned();
            out.push('…');
            out
        }
        None => text.to_owned(),
    }
}

fn preview(bytes: &[u8]) -> Result<Preview, String> {
    let (mut wb, report) = gridcraft_xlsx::read_xlsx_with(
        bytes,
        (XLSX_FUNCTIONS, &gridcraft_calc::is_known_function as &dyn Fn(&str) -> bool),
    )
    .map_err(|e| format!("read_xlsx_with: {e}"))?;

    let warnings = report.warnings.len();
    let mut calc = Calc::new();
    let retained = calc.recalc_all_with_saved_unavailable(&mut wb);
    let cached_formula_count = retained.len();

    let mut sheets = Vec::new();
    for sheet in wb.sheets.iter().filter(|s| s.visibility == Visibility::Visible).take(MAX_SHEETS) {
        let mut row_set = BTreeSet::new();
        let mut col_set = BTreeSet::new();
        for (cell, _) in sheet.cells.iter() {
            if !sheet.is_row_hidden(cell.row) {
                row_set.insert(cell.row);
            }
            if !sheet.is_col_hidden(cell.col) {
                col_set.insert(cell.col);
            }
        }
        for cell in sheet.spill.keys() {
            if !sheet.is_row_hidden(cell.row) {
                row_set.insert(cell.row);
            }
            if !sheet.is_col_hidden(cell.col) {
                col_set.insert(cell.col);
            }
        }
        let rows: Vec<u32> = row_set.into_iter().take(MAX_ROWS).collect();
        let columns: Vec<u32> = col_set.into_iter().take(MAX_COLS).collect();
        let mut cells = Vec::new();
        let mut truncated = false;
        'rows: for &row in &rows {
            for &column in &columns {
                if cells.len() >= MAX_CELLS_PER_SHEET {
                    truncated = true;
                    break 'rows;
                }
                let at = CellRef::new(row, column);
                let value = sheet.value(at);
                let formula = sheet.cell(at).and_then(|cell| cell.formula.as_ref());
                if value == Value::Empty && formula.is_none() {
                    continue;
                }
                let style = wb.styles.get(sheet.style_id(at));
                let fmt = NumberFormat::parse(style.num_fmt.as_str());
                let display = format_value_full(&value, &fmt, wb.date_system).text;
                let formula = formula.map(|f| truncate_chars(&f.text, MAX_FORMULA_CHARS));
                cells.push(PreviewCell {
                    row,
                    column,
                    display_text: truncate_chars(&display, MAX_TEXT_CHARS),
                    formula,
                    kind: kind(&value),
                });
            }
        }
        sheets.push(PreviewSheet { name: sheet.name.clone(), rows, columns, cells, truncated });
    }
    Ok(Preview { sheets, warnings, cached_formula_count, recalculated: true })
}

fn print_preview(path: &Path, bytes: &[u8], preview: &Preview) {
    println!("file={}", path.display());
    println!(
        "bytes={} sheets={} warnings={} cached_formula_count={} recalculated={}",
        bytes.len(),
        preview.sheets.len(),
        preview.warnings,
        preview.cached_formula_count,
        preview.recalculated
    );
    for (si, sheet) in preview.sheets.iter().enumerate() {
        println!(
            "sheet={} name={:?} rows={} cols={} cells={} truncated={}",
            si,
            sheet.name,
            sheet.rows.len(),
            sheet.columns.len(),
            sheet.cells.len(),
            sheet.truncated
        );
        for cell in sheet.cells.iter().take(64) {
            println!(
                "  cell={} r={} c={} kind={} display={:?} formula={:?}",
                CellRef::new(cell.row, cell.column).a1(),
                cell.row,
                cell.column,
                cell.kind,
                cell.display_text,
                cell.formula
            );
        }
    }
}

fn main() -> ExitCode {
    let paths: Vec<_> = env::args_os().skip(1).collect();
    if paths.is_empty() {
        eprintln!("usage: vendor-probe <file.xlsx> [...]");
        return ExitCode::from(2);
    }
    let mut failed = false;
    for path in paths {
        let path = Path::new(&path);
        match fs::read(path) {
            Ok(bytes) => match preview(&bytes) {
                Ok(preview) => print_preview(path, &bytes, &preview),
                Err(error) => {
                    eprintln!("file={} error={error}", path.display());
                    failed = true;
                }
            },
            Err(error) => {
                eprintln!("file={} read_error={error}", path.display());
                failed = true;
            }
        }
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
