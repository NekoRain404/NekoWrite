# Manifest normalization diffs

Originals: `manifest-diff/originals/` (from `git archive` of Gridcraft `04a1d839` and craft-libs `d525cf04`).
Normalized copies: `vendor/.../Cargo.toml`.
Per-file unified diffs: `manifest-diff/diffs/*.diff`.
Summary: `manifest-diff/summary.txt`.

Normalization applied:

- Explicit package fields (single probe workspace cannot inherit both 0.20.0 and 0.1.0).
- Removed `[dev-dependencies]` (probe builds libraries/probe only).
- `craft-odf`: removed unused optional `text` dependencies/feature body; kept empty `text = []` feature for cfg compatibility.
- `craft-zip`: removed unused optional lenient dependencies; kept empty feature names (`lenient*`, `serde`) plus `test-support = []`.
- `craft-xlsx`: upstream workspace-inherited manifest used; craft dependencies are workspace path edges; `sheet.rs` patched by `patches/xlsx-rowcol-ref.diff`.

No source files were changed except the recorded `craft-xlsx/src/sheet.rs` patch. Root `Cargo.toml` maps 21 vendored crates and exact external versions; `Cargo.lock` records 151 packages (129 registry, 22 local, 0 git).
