# NKO-009 P0 isolated proof: craft-xlsx underscore cell references (tdf122336.xlsx)

This directory holds a read-only *isolated copy* proof for the Gridcraft P0 finding
`tdf122336.xlsx` dropping its whole sheet (22 cell elements, 19 non-empty values) because
`craft-xlsx` rejected `r="1_1"`-style cell references.

## What is here

- `patched/craft-libs/crates/xlsx/` — a copy of
  `references/nekooffice/craft-libs/crates/xlsx` at pin `d525cf04` with **no `.git`** and no
  reference-tree edit. Its `Cargo.toml` is a standalone manifest pointing at the same pinned
  craft-libs revision (`d525cf04`); the upstream `tests/` are copied but not built by the spike.
- `patches/xlsx-rowcol-ref.diff` — the unified diff of the one source change
  (`crates/xlsx/src/sheet.rs`) against the pinned craft-libs file, including a unit test. Apply
  this patch to craft-libs upstream; the copied manifest is only the isolated-build scaffold.
- `Cargo.toml` of this spike adds
  `[patch."https://github.com/storytold/craft-libs"] craft-xlsx = { path = "patched/craft-libs/crates/xlsx" }`
  and excludes `patched` from the spike workspace. `Cargo.lock` changes only the `craft-xlsx`
  entry (its `git+…d525cf04` source line is removed because it is now a path package); no other
  dependency/version/lock entry moves.
- `run-patched-xlsx-rowcol.sh` — runs patched craft-xlsx sheet unit tests, then the full spike
  probe with `--locked --offline`, writing all new evidence into
  `evidence/patched-xlsx-rowcol/` (the original evidence files are not overwritten).
- `src/main.rs` adds `probe_tdf122336_regression` (source XML count/value assertion, import
  assertion, export/re-read assertion) and `NKOOFFICE_GRIDCRAFT_EVIDENCE_DIR` support for
  redirecting evidence writes.

## Fix semantics (and the difference from "col_row" as first guessed)

The source `tdf122336.xlsx` cell references look like `1_1`, `4_2`. A literal `column_row`
decode would put row-2 values at A2/D2/E2/G2/K2/M2/V2/AC2 — but the sheet's own headers and
column widths are only A1..K1, and LibreOffice's `SheetDataContext::importCell`
(`libreoffice-core/sc/source/filter/oox/sheetdatacontext.cxx:354-383`) rejects the invalid
reference and falls back to the **next column** in the row. Its exported FODS places the 8
row-2 values at A2..H2 under the matching headers. The patch mirrors that reference behaviour:
an underscore `n_n` reference is recognised as malformed-address syntax and the cell is kept at
the next column unless its parsed coordinate already matches the row's wire order (which is true
for row 1 `1_1`..`11_1` → A1..K1). Other invalid references stay dropped as before.

## Result (fresh run, 2026-12-26)

- Source XML: 22 `<x:c>` elements, 19 non-empty `<x:v>` values, 3 empty-string cells.
- Import: 22 stored cells, **19 non-empty cells**, 0 warnings (before: 0 cells, 1 warning
  “22 cells or rows outside the 1,048,576 × 16,384 grid were dropped”).
- Export + re-read: 22 stored cells, **19 non-empty cells**, values equal to the reference set
  (LO FODS `evidence/lo/fods/samples/xlsx/tdf122336.fods`; see
  `evidence/patched-xlsx-rowcol/tdf122336-{import,roundtrip}.tsv` and
  `tdf122336-summary.txt`).
- The model-level `compare_workbooks` still reports 11 style changes: that is the known G3
  default-font/fill normalization (same as `overlapping-cell-styles`), not a value/count
  regression. External probe aggregate therefore changes from `passed=14 failed=4` to
  `passed=13 failed=5`; the other 17 sample lines are byte-identical to the old
  `evidence/external-samples.tsv` (only `tdf122336` changes: cells 0→22, warnings 1→0,
  roundtrip equal→style diff 11). The dedicated fixture regression passes.
- `run-offline.sh`, old evidence, `references/nekooffice/` and all product/docs files were not
  modified.

## Reproduce

```bash
./spikes/nekooffice-gridcraft/run-patched-xlsx-rowcol.sh
# expected: 5 sheet unit tests passed; probe exits 0 and prints
# tdf122336-regression: source_cells=22 source_nonempty=19 import_stored=22 import_nonempty=19 warnings=0 export_bytes=4402 roundtrip_stored=22 roundtrip_nonempty=19 roundtrip_warnings=0 model_diff=11
```

New evidence files: `evidence/patched-xlsx-rowcol/{run.log,external-samples.tsv,tdf122336-import.tsv,tdf122336-roundtrip.tsv,tdf122336-summary.txt,roundtrip/,gridcraft-values/,external-warnings/,generated/}`.
