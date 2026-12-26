# Provenance — Deckcraft / craft-libs dependency landing (NKO-010/301)

Status: **vendored source landing only**. Prepared under the approved vendored layout
(`vendor/deckcraft/`, `vendor/deckcraft-craft-libs/`); no product code, no root
`Cargo.toml`/`Cargo.lock` edit, no docs edit, no reference worktree/HEAD edit, no commit.
Licence decisions remain deferred; upstream LICENSE/NOTICE/ATTRIBUTION/licences files are
preserved verbatim.

Approval basis: `docs/development/NEKOFFICE-DELIVERY.md`,
`### 2026-12-26 · NKO-010/301[Slides] 依赖落盘/patch 批准`, commit `a89bc27`
(NKO-010/301 frozen card v1, main-review approved directories and patch pins).

## Fixed inputs

| input | revision / SHA-256 |
|---|---|
| Deckcraft | `cf4aeb02a34afd3d2a900f551ec5d454497c9920` |
| craft-libs | `c7f3ca30aba60683533097983e3a3a18eace6348` |
| `craft-libs-preview-limits.diff` | `b483a5f73556a7feb32d8e4278ea1b02337a779344c4696bac5551f252376421` (1877 lines) |
| `deckcraft-render-fallible.diff` | `8d32fc2aeb9710715014649ebe67fb617cc44f4a685584e96160bc343e9cabd8` (121 lines) |
| `deckcraft-preview-limits.diff` | `531e977f9b153da276da03df5960f38ee1946c17c93ceafae56262253cfdcbf0` (160 lines) |
| `deckcraft-isolated-fonts.diff` | `1464bdee8cd8bf8a08469eb21102c683f405573af3ca39151201a91dc87422e4` (35 lines) |
| `manifest.tsv` | `c4867277723c9908a68a64b91b33431f73c2b77f9e911459bc084a86ac47ee1d` (24 lines) |

Patch source directory (unchanged, read-only):
`spikes/nekooffice-deckcraft/patched-slides-preview/patches/`.
All four patch files and `manifest.tsv` match the approved SHAs (`evidence/patch-pins.txt`).
The old vendor-probe patch SHAs (`de69d515…` / `46f2096b…`) were superseded by this approval
and were not used.

## Approved output paths (separate from Writer's vendor tree)

- `vendor/deckcraft/` — 8 crates: `anim`, `color`, `fonts`, `geom`, `model`, `pptx`, `render`, `text`
  + `Cargo.toml` (trimmed workspace root), `LICENSE-APACHE`, `LICENSE-MIT`, `NOTICE`,
  `ATTRIBUTION.md`, `licenses/`.
- `vendor/deckcraft-craft-libs/` — 19 crates: `craft`, `audio`, `behavior`, `cfb`, `drawingml`,
  `font-catalog`, `host`, `i18n`, `keymap`, `media`, `metafile`, `opc`, `pptx`, `text`, `theme`,
  `tracked`, `ui-macros`, `xml`, `zip` + root `Cargo.toml`, licence files, `licenses/`.
- `vendor/craft-libs/` (Writer's craft-libs `c09cc994`) and `vendor/wordcraft/` were not touched.
- No path points to `references/`; no git source remains; no `[patch.crates-io]`.

## Extraction and patch application

Commands and exit codes: `evidence/commands.txt`.
`git archive <fixed rev>` extracted only the selected crates and licence files into the two new
vendor roots (no reference worktree or HEAD modified). Extraction baseline: 1166 files, 0 symlinks.

Patches were applied in manifest order (`patch -p1 --batch --forward`, no backups):

1. `craft-libs-preview-limits.diff` -> `vendor/deckcraft-craft-libs`
2. `deckcraft-render-fallible.diff` -> `vendor/deckcraft`
3. `deckcraft-preview-limits.diff` -> `vendor/deckcraft`
4. `deckcraft-isolated-fonts.diff` -> `vendor/deckcraft`

Verification (`scripts/verify_patch_manifest.py`):

- pre-patch: all 23 manifest rows matched `before_lines`/`before_sha256` against the extracted tree
  (absent for the 5 new files) — `evidence/patch-before.txt`;
- after each patch group and after all four: all 23 rows matched
  `after_lines`/`after_sha256` — `evidence/patch-after-order{1,2,3,4}.txt`,
  `evidence/patch-after-all.txt`; zero mismatches (`evidence/patch-verification.txt`);
- no `.orig`/`.rej` leftovers; `evidence/patch-apply.log` records the applied files.

## Manifest preparation (Cargo.toml only)

`scripts/prepare_vendor.py` (adapted from
`spikes/nekooffice-deckcraft/vendor-probe/scripts/prepare_vendor.py`, which was not modified)
trims the two workspace roots:

- Deckcraft root: 8 members, 28 used `[workspace.dependencies]`; upstream craft-libs git deps
  rewritten to relative paths **`../deckcraft-craft-libs/<crate>`** (new directory name);
  unused workspace entries and `[patch.crates-io]` dropped.
- craft-libs root: 19 members, 26 used workspace deps; paths stay relative to its own `crates/`;
  patches removed.
- All 27 crate manifests: `[dev-dependencies]` (including target dev-dependencies) removed.
- `craft` facade: optional deps trimmed to `craft-font-catalog`/`craft-keymap`/`craft-text`;
  `font-catalog`/`keymap`/`text` features kept, other feature names kept as empty no-ops.
- `craft-text`: optional deps `craft-ui` and `craft-font-manager` removed and their feature
  tokens dropped.
- Patched features retained: `deckcraft-render` `panic-injection`; `craft-opc`, `craft-drawingml`
  and `craft-pptx` `preview-metrics`.

Result: 19 crate manifests changed vs upstream (3 deckcraft + 16 craft-libs; 8 unchanged),
diffs and changed/unchanged lists in `manifest-diff/` (`SUMMARY.txt`). Root manifest diffs and
upstream root copies are also there; `manifest-diff/Cargo.lock.diff` compares the pinned upstream
Deckcraft `Cargo.lock` with the scratch validation lock.

Validation: 29 manifests parse with Python `tomllib` (`evidence/toml-parse.txt`); no `references/`,
no `git` sources, no `[patch.crates-io]`, no dev-dependencies (`evidence/grep-checks.txt`);
all relative path deps resolve inside the vendor roots (`evidence/manifest-validation.txt`, PASS).

No `.rs` source was edited by manifest preparation. All 957 `.rs` files still match
`evidence/post-patch-rs.sha256` (`sha256sum -c` exit 0: `evidence/rs-integrity.txt`) and match
`spikes/nekooffice-deckcraft/patched-slides-preview/build` byte-for-byte (957 compared, 0
mismatches). Every `.rs` is therefore exactly fixed-archive bytes + the four recorded patches
(no rustfmt).

## Source inventory, hashes and comparison with vendor-probe

- 27 crates (8 Deckcraft + 19 craft-libs), **1173 files / 16,934,543 bytes** including root
  manifests and licence files; source closure (27 crate dirs only): **1136 files / 16,674,248 bytes**;
  non-crate (2 root manifests + licence files/dirs): 37 files / 260,295 bytes; **0 symlinks**.
  `evidence/vendor-whitelist.tsv`, `evidence/vendor-counts.txt`, `evidence/symlink-check.txt`.
- Full inventory: `evidence/vendor-files.sha256` (1173 lines, standard `sha256sum` format,
  paths relative to repo root; file SHA-256
  `d6883a7e5716f70b7f7aed33801ecdcb0761972a49b0d6373f4b897ce8d441f6`);
  `sha256sum -c` exit 0, 1173/1173 OK (`evidence/vendor-files-check.txt`).
- Per-crate table: `evidence/vendor-closure.tsv` — columns `repo, crate_dir, package`,
  `upstream_tree_sha` (git tree object SHA at the fixed rev), `vendor_tree_sha256`, `files`, `bytes`.
  `vendor_tree_sha256` = SHA-256 over the sorted per-crate `sha256sum` lines
  (`<sha256_hex>  <relpath>\n`, relative POSIX path); the method is recorded in
  `evidence/vendor-counts.txt`.
- Comparison to vendor-probe (`spikes/nekooffice-deckcraft/vendor-probe/`, commit `6c7eb96`,
  27 crates / 1172 files / 16,910,806 bytes; source closure 1135 / 16,650,591):
  `evidence/vendor-probe-comparison.tsv`. All 27 package names and upstream git tree SHAs match.
  Landing delta: **+1 file / +23,737 bytes** total (`+1 file / +23,657 bytes` in source closure,
  `+80 bytes` in the Deckcraft root `Cargo.toml` from the longer `../deckcraft-craft-libs/`
  paths). Per-crate deltas:
  - `deckcraft/pptx`: +165 bytes (current preview-limits patch edits)
  - `craft-libs/drawingml`: +1,138 bytes (current preview-limits patch: `preview-metrics`
    feature + chart-parse counter)
  - `craft-libs/pptx`: +1 file / +22,354 bytes (new `src/preview_diagrams.rs` plus the expanded
    preview-limits/diagram-budget code from the current preview-limits patch)
  Other 24 crates have identical file count and byte size to vendor-probe.
- `evidence/local-package-edges.tsv`: 61 resolved local package edges from the scratch metadata,
  identical to vendor-probe after the `vendor/craft-libs/` ->
  `vendor/deckcraft-craft-libs/` rename (`evidence/local-edges-vs-vendor-probe.txt`).

## Offline validation (scratch only; root Cargo files untouched)

Repo-local cache: `CARGO_HOME=$PWD/references/nekooffice/.spike-deckcraft/cargo-home`
(all 208 registry crates in the lock present; host `~/.cargo` not used).
Scratch workspace copied under ignored target:
`apps/desktop/src-tauri/target/nko-slides-vendor-landing/` (new vendor trees + vendor-probe's
`probe` crate with `craft-opc` path switched to `../vendor/deckcraft-craft-libs/crates/opc` and
its lock). Target dir: `apps/desktop/src-tauri/target/nko-slides-vendor-landing-target`.

- `cargo metadata --locked --offline` -> exit 0: 236 packages = 208 registry + 28 local
  (27 vendored + probe); lock SHA-256 before/after unchanged
  `8b6caf79f8197da2f042291b4b940ce702d20935eabac3bde0f94a96514cc219` (identical to
  vendor-probe lock).
- `cargo check --locked --offline --workspace` -> exit 0 (fresh-target first check 16.4s).
- `cargo run --locked --offline -p nekooffice-deckcraft-vendor-probe` -> exit 0; probe output:
  `preview: bytes=25747 slides=2 inflate_work=75575 limits=ok`,
  `render: slide=1 240x135 pixels=129600 non_blank=true recovered=true`,
  `inject_panic: slide_index=1 recovered=true`, `deckcraft vendor probe passed`.
- Details: `evidence/offline-validation.txt`, `offline-metadata.{json,log}`,
  `offline-check.log`, `offline-probe-run.log` (plus earlier time files).

The scratch trees remain under `apps/desktop/src-tauri/target/` (ignored, removable) and are
documented here; no residual processes.

## Evidence and script hashes

- Scripts (SHA-256): `evidence/script-sha256.txt`
  (`prepare_vendor.py`, `verify_patch_manifest.py`, `collect_evidence.py`).
- All verification outputs: `evidence/` (patch stage logs, manifest validation, TOML/grep
  checks, symlink check, counts, whitelist, closure, comparison, offline logs, local edges).
- Manifest diffs: `manifest-diff/` (`upstream/`, root and crate diffs, changed/unchanged lists,
  `Cargo.lock.diff`, `SUMMARY.txt`).
- Command record: `evidence/commands.txt`.

## Limitations / non-claims

- Landing only: `crates/nekooffice-slides` and app integration are not created; root
  `Cargo.toml`/`Cargo.lock` were not edited; no commit.
- Dev-dependencies were stripped (per vendor-probe trimming), so vendored crate test targets
  are not available without restoring them; `craft` facade and `craft-text` are reduced to the
  read-only preview feature set (`font-catalog`/`keymap`/`text`).
- Offline validation uses a scratch probe workspace, not the final product workspace/lock; the
  final `Cargo.lock` integration remains for the implementation step.
- No licence decision; upstream licence/NOTICE/ATTRIBUTION/licences files are preserved.
- NKO-010/301/120/116 are not completed by this landing; the font real-window gate still
  precedes implementation.
