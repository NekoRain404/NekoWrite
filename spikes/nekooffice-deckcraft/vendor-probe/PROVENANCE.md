# Provenance — Deckcraft HOLD vendor-probe

## Fixed inputs

- Deckcraft: https://github.com/storytold/deckcraft @
  `cf4aeb02a34afd3d2a900f551ec5d454497c9920` (Cargo.lock blob
  `7c198fa06b47b62e46f4fcfc665ec708d5941eff`)
- craft-libs: https://github.com/storytold/craft-libs @
  `c7f3ca30aba60683533097983e3a3a18eace6348`
- Patches (copied from `spikes/nekooffice-deckcraft/patched-slides-preview/patches/`,
  manifest commit `fc4659c`):
  - `craft-libs-preview-limits.diff` SHA-256 `de69d51505dfa4d061c49bf52a271197b8a55993266666bad9b334820f85413e`
  - `deckcraft-render-fallible.diff` SHA-256 `8d32fc2aeb9710715014649ebe67fb617cc44f4a685584e96160bc343e9cabd8`
  - `deckcraft-preview-limits.diff` SHA-256 `46f2096b034496db5200070809c119609802d58b15a3ef4338439223578d4538`
  - `deckcraft-isolated-fonts.diff` SHA-256 `1464bdee8cd8bf8a08469eb21102c683f405573af3ca39151201a91dc87422e4`
  - all four SHAs match `patches/manifest.tsv`; all 15 manifest.tsv rows matched
    `after_sha256` immediately after `patch -p1` (before manifest trimming)

## Extraction commands (read-only against reference clones)

```sh
git -C references/nekooffice/deckcraft archive cf4aeb02a34afd3d2a900f551ec5d454497c9920 \
  crates/anim crates/color crates/fonts crates/geom crates/model crates/pptx crates/render \
  crates/text LICENSE-APACHE LICENSE-MIT NOTICE ATTRIBUTION.md licenses \
  | tar -x -C spikes/nekooffice-deckcraft/vendor-probe/vendor/deckcraft

git -C references/nekooffice/craft-libs archive c7f3ca30aba60683533097983e3a3a18eace6348 \
  crates/craft crates/audio crates/behavior crates/cfb crates/drawingml crates/font-catalog \
  crates/host crates/i18n crates/keymap crates/media crates/metafile crates/opc crates/pptx \
  crates/text crates/theme crates/tracked crates/ui-macros crates/xml crates/zip \
  LICENSE-APACHE LICENSE-MIT NOTICE ATTRIBUTION.md licenses \
  | tar -x -C spikes/nekooffice-deckcraft/vendor-probe/vendor/craft-libs

patch -p1 -d vendor/craft-libs < patches/craft-libs-preview-limits.diff
patch -p1 -d vendor/deckcraft < patches/deckcraft-render-fallible.diff
patch -p1 -d vendor/deckcraft < patches/deckcraft-preview-limits.diff
patch -p1 -d vendor/deckcraft < patches/deckcraft-isolated-fonts.diff
python3 scripts/prepare_vendor.py
```

No reference worktree or git HEAD/metadata was modified.

## Crate tree hashes / files

- Authoritative table: `evidence/vendor-closure.tsv` — 27 crates (8 Deckcraft + 19 craft-libs),
  columns: repo, crate_dir, package, upstream git tree SHA, patched vendor tree SHA-256,
  files, bytes. Source closure totals: 1135 files / 16,650,591 bytes.
- All vendored files: `evidence/vendor-files.sha256` (1172 files / 16,910,806 bytes including
  licenses and root manifests).
- Whitelist/size table: `evidence/vendor-whitelist.tsv`.

## License files preserved (no license decision made)

- `vendor/deckcraft/{LICENSE-APACHE,LICENSE-MIT,NOTICE,ATTRIBUTION.md}`, `vendor/deckcraft/licenses/`
- `vendor/craft-libs/{LICENSE-APACHE,LICENSE-MIT,NOTICE,ATTRIBUTION.md}`, `vendor/craft-libs/licenses/`

## Manifest preparation

- Script: `scripts/prepare_vendor.py` SHA-256
  `a9d8ee0f804a0ff64fc4c199a04d2997b3f698b4859fa0043d3bb13265f4a74e`
  (no `.rs` edits; only Cargo.toml changes before build)
- Root manifests trimmed; Deckcraft craft-libs git deps rewritten to `../craft-libs/...` paths;
  unused workspace deps and `[patch.crates-io]` removed.
- 18 crate manifests changed: 3 Deckcraft + 15 craft-libs (dev-deps stripped; craft facade
  optional deps trimmed with unused feature names kept empty; craft-text out-of-closure optional
  deps removed; patch-added `panic-injection` and `preview-metrics` retained).
- 9 manifests unchanged (`manifest-diff/unchanged-crate-manifests.txt`).
- Diffs and upstream root copies: `manifest-diff/` (`upstream/`, root/crate diffs,
  `Cargo.lock.diff`, changed/unchanged lists, `SUMMARY.txt`).
- Vendor lock SHA-256:
  `8b6caf79f8197da2f042291b4b940ce702d20935eabac3bde0f94a96514cc219`

## Cache population

- Initial repo-local cache
  `references/nekooffice/.spike-deckcraft/cargo-home` missed 14 lock-only platform/optional
  crates (list `evidence/cargo-fetch-online.log`); fetched once from the configured rsproxy
  sparse mirror. All 208 registry packages in `Cargo.lock` are now cached and SHA-256 match
  lock checksums (`evidence/vendor-lock-registry.tsv`). No git dependencies remain.
- Root snapshot / root-lock delta: `evidence/root-snapshot.txt`,
  `evidence/root-lock-new-registry.tsv`; root Cargo.lock snapshot sha
  `6581c40229159c5f6a941d308d4e45207f8164199898c875582ba8c50a0f7355` (concurrently dirty;
  recheck before HOLD).

## Deckcraft-side note

`deckcraft/craft-i18n.rev` (`e388c15f...`) is not an input here: the vendored craft-libs
`craft-i18n` crate builds from its bundled data and no `CRAFT_I18N_DIR` was required.
