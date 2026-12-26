# Deckcraft patched craft-libs vendor-probe (Slides HOLD approval material)

Status: **spike only / HOLD approval material**. No product code, docs, plan, DELIVERY, root
`Cargo.toml`/`Cargo.lock` or reference worktree was modified; no commit; no license decisions.

## Fixed inputs

| input | revision / SHA |
|---|---|
| Deckcraft | `cf4aeb02a34afd3d2a900f551ec5d454497c9920` |
| craft-libs | `c7f3ca30aba60683533097983e3a3a18eace6348` |
| patches (copied under `patches/`) | `craft-libs-preview-limits.diff` `de69d515…`, `deckcraft-render-fallible.diff` `8d32fc2a…`, `deckcraft-preview-limits.diff` `46f2096b…`, `deckcraft-isolated-fonts.diff` `1464bdee…` (manifest.tsv commit `fc4659c`) |
| patch verification | all 4 patch SHAs match `manifest.tsv`; all 15 target rows matched `after_sha256` immediately after `patch -p1` (before manifest trimming) — `evidence/patch-verification.txt` |

## Vendored closure

- **Deckcraft crates (8)**: `anim`, `color`, `fonts`, `geom`, `model`, `pptx`, `render`, `text`
- **craft-libs crates (19)**: `craft` (facade), `audio`, `behavior`, `cfb`, `drawingml`,
  `font-catalog`, `host`, `i18n`, `keymap`, `media`, `metafile`, `opc`, `pptx`, `text`,
  `theme`, `tracked`, `ui-macros`, `xml`, `zip`
- Source closure: **27 crates, 1135 files, 16,650,591 bytes (~15.9 MiB)** before license files
- `vendor/` with preserved LICENSE/ATTRIBUTION/NOTICE and `licenses/`: **1172 files,
  16,910,806 bytes (~16.1 MiB)** (du 19M)
- Per-crate upstream tree SHA + patched tree SHA: `evidence/vendor-closure.tsv`
- All vendored file SHA-256: `evidence/vendor-files.sha256`
- Whitelist/size table: `evidence/vendor-whitelist.tsv`
- License files preserved: both repos' `LICENSE-APACHE`, `LICENSE-MIT`, `NOTICE`,
  `ATTRIBUTION.md`, and both `licenses/` directories (no license decision made)
- External craft-i18n checkout is not a build input for this closure; craft-libs' vendored
  `craft-i18n` crate uses its own bundled data; `CRAFT_I18N_DIR` is not set/required

## Build / probe results

Run from `spikes/nekooffice-deckcraft/vendor-probe` with
`CARGO_HOME=$REPO/references/nekooffice/.spike-deckcraft/cargo-home`,
`CARGO_TARGET_DIR=$REPO/apps/desktop/src-tauri/target/nekooffice-deckcraft-vendor-probe`,
`CARGO_INCREMENTAL=0`:

| command | exit | result |
|---|---:|---|
| `cargo fetch --locked --manifest-path Cargo.toml` (rsproxy; 14 missing pinned platform crates) | 0 | `evidence/cargo-fetch-online.log` |
| `cargo fetch --locked --offline --manifest-path Cargo.toml` | 0 | `evidence/cargo-fetch-offline.log` |
| `cargo metadata --locked --offline --manifest-path Cargo.toml` | 0 | `evidence/cargo-metadata-offline.log` |
| `cargo build --locked --offline --manifest-path Cargo.toml -p nekooffice-deckcraft-vendor-probe` (fresh target) | 0 | **20,844 ms** (`Finished dev profile in 20.82s`), **0 warnings** — `evidence/build.log`, `evidence/build-time.txt` |
| `cargo run --locked --offline --manifest-path probe/Cargo.toml` | 0 | **693 ms** — `evidence/probe-run.log`, `evidence/probe-time.txt` |

Probe output:
```
preview: bytes=25747 slides=2 inflate_work=75575 limits=ok
render: slide=1 240x135 pixels=129600 non_blank=true recovered=true
inject_panic: slide_index=1 recovered=true
deckcraft vendor probe passed
```
It compiles and runs the patched APIs: `deckcraft_pptx::import_preview_report` + `PreviewLimits`
(incl. strict input/slide limits rejection), `craft-opc` `preview-metrics` feature
(`reset_preview_inflate_work` / `preview_inflate_work`), `deckcraft_render::try_render_slide`
with `panic-injection` (`inject_panic_for_test` -> `RenderPanic { slide_index }` -> recovery).
Probe deck is generated in memory (no external fixture needed). Read-only preview scope only;
no hidden-text/table-style/editor/UI integration.

## Lock / cache

- `vendor-probe/Cargo.lock` SHA-256: `8b6caf79f8197da2f042291b4b940ce702d20935eabac3bde0f94a96514cc219`
  (derived from pinned Deckcraft lock blob `7c198fa06b47b62e46f4fcfc665ec708d5941eff`;
  diff `manifest-diff/Cargo.lock.diff`)
- **208 registry packages** in the vendor lock, all cached in repo-local
  `references/nekooffice/.spike-deckcraft/cargo-home`, all SHA-256 match lock checksums
  (`evidence/vendor-lock-registry.tsv`, 33,512,001 cached `.crate` bytes); **28 path packages**
  (27 vendored + probe); **0 git sources**
- Compared with pinned Deckcraft lock: 785 → 208 registry packages (577 unrelated pruned); no
  registry version differences. Three crates (`ecolor`, `emath`, `epaint_default_fonts` 0.37.0)
  move from the upstream egui git patch to cached registry 0.37.0 because the unused
  `[patch.crates-io]` git overrides were removed.
- Initial repo-local cache lacked 14 lock-only platform/optional crates; fetched once from the
  configured rsproxy mirror (`evidence/cargo-fetch-online.log`); all cached now.
- `cargo metadata --offline` initially failed on missing `android_system_properties` before
  cache population (`evidence/metadata-initial.log`); now passes.
- Fresh build target size 1.8G under ignored
  `apps/desktop/src-tauri/target/nekooffice-deckcraft-vendor-probe`.

## Manifest / patch rewrites (all in `manifest-diff/`, `patches/`)

- Patches applied to fixed source before trimming: all four patches (craft-libs `opc`+`pptx`;
  Deckcraft `render`+`pptx`+`fonts`).
- Root manifests converted to trimmed workspaces:
  - Deckcraft root: 8 members, 28 used workspace deps; craft-libs git deps → relative
    `../craft-libs/<crate>` paths; unused workspace entries/patches/metadata removed
  - craft-libs root: 19 members, 26 used workspace deps; patches removed
  - diffs: `manifest-diff/deckcraft-Cargo.toml.diff`, `craft-libs-Cargo.toml.diff`
- Crate manifests: **3 Deckcraft + 15 craft-libs changed**, 9 unchanged
  (`unchanged-crate-manifests.txt`):
  - all changed manifests had `[dev-dependencies]` stripped
  - `craft` facade manifest trimmed from 39,760 → 10,582 bytes: only
    `craft-font-catalog`/`craft-keymap`/`craft-text` optional deps kept; required features
    `font-catalog`, `keymap`, `text` preserved; other feature names kept as empty no-ops
  - `craft-text` manifest trimmed: out-of-closure optional deps `craft-ui` and
    `craft-font-manager` removed and their feature tokens dropped
  - `deckcraft-render` keeps patch-added `panic-injection` feature; `craft-opc` keeps
    patch-added `preview-metrics` feature
  - no `.rs` source changed beyond the four recorded patches

## W0/HOLD integration checklist

1. **Vendor whitelist**: `vendor/deckcraft/{crates/<8>,LICENSE-*,NOTICE,ATTRIBUTION.md,licenses}`,
   `vendor/craft-libs/{crates/<19>,LICENSE-*,NOTICE,ATTRIBUTION.md,licenses}` (and root
   `Cargo.toml`s). 1172 files / 16.9 MB. Root `Cargo.toml` currently excludes `spikes`; choose
   final product path or explicitly wire it.
2. **Local edges**: 61 resolved local package edges in `evidence/local-package-edges.tsv`
   (27 vendored packages + probe edges). Direct product edges required:
   `deckcraft-pptx`, `deckcraft-model`, `deckcraft-render`.
3. **Root Cargo.lock**: add 27 local path packages + **118 registry packages**
   (`evidence/root-lock-new-registry.tsv`, snapshot root lock sha
   `6581c40229159c5f6a941d308d4e45207f8164199898c875582ba8c50a0f7355`); all 118 cached.
   Root lock is concurrently dirty/changing — recheck snapshot before HOLD write.
4. **Offline cache**: 208 registry crates all cached in repo-local `.spike-deckcraft/cargo-home`;
   no git dependencies. Do not use host `~/.cargo`.
5. **Open blockers / review items**:
   - Dev-dependencies stripped: vendored crate tests cannot run without restoring/vendoring them.
   - `craft` facade and `craft-text` were reduced to the read-only preview feature set
     (`font-catalog`/`text`/`keymap`); enabling other craft features needs extra crates/cache.
   - Upstream Deckcraft `[patch.crates-io]` git overrides removed; closure uses registry
     `ecolor`/`emath`/`epaint_default_fonts` 0.37.0.
   - Probe covers read-only preview import limits + fallible render only; no real-pptx corpus,
     no editor/UI/native gate, no product integration.
   - No license decision.

No NekoWite_win/node_modules/target/release/test-results/.worktrees scans; no residual processes;
no product/docs/root edits; no commit.
