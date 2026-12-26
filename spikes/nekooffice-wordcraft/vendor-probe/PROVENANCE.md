# Provenance — NKO-401-W0 vendor-probe

## Upstream sources and fixed revisions

- Wordcraft: https://github.com/storytold/wordcraft @
  `03aa92e062aef3b340476a6aca43a7f24d775e37`
- craft-libs: https://github.com/storytold/craft-libs @
  `c09cc994ba803972cbf7ae7f0c911035a6f43ce4`
- craft-i18n: https://github.com/storytold/craft-i18n @
  `02f5956811881daad9ea25c87501671b1e140a97` (verified not in this codec closure;
  no craft-i18n files were archived/vendored)
- Pinned Wordcraft Cargo.lock blob: `1cf2ba33b4e829c75bcde7f5f84dee9842f019d7`
  (SHA-256 of copied upstream lock: see `manifest-diff/Cargo.lock.diff` and
  `evidence/root-snapshot.txt`)

## Extraction commands (run read-only against reference clones)

```sh
git -C references/nekooffice/wordcraft archive 03aa92e062aef3b340476a6aca43a7f24d775e37 \
  crates/doc crates/docx crates/formats crates/geom \
  LICENSE-APACHE LICENSE-MIT NOTICE ATTRIBUTION.md | tar -x -C spikes/nekooffice-wordcraft/vendor-probe/vendor/wordcraft

git -C references/nekooffice/craft-libs archive c09cc994ba803972cbf7ae7f0c911035a6f43ce4 \
  crates/cfb crates/cms crates/codepage crates/color crates/color-transform crates/dds \
  crates/docx crates/drawingml crates/flow crates/html crates/image-codecs crates/jpeg \
  crates/latex crates/markdown crates/math crates/metadata crates/metafile crates/mime \
  crates/odf crates/ods crates/offcrypto crates/opc crates/rtf crates/sheet crates/tiff \
  crates/wordmodel crates/xls crates/xlsx crates/xml crates/zip vendor/bzip2-rs \
  LICENSE-APACHE LICENSE-MIT NOTICE ATTRIBUTION.md licenses \
  | tar -x -C spikes/nekooffice-wordcraft/vendor-probe/vendor/craft-libs
```

No reference worktree or git metadata was modified; archives were read directly from the
pinned commits.

## Crate/directory tree hashes and sizes

Full authoritative table: `evidence/vendor-closure.tsv` (columns: repo, crate_dir, package,
git_tree_sha, files, bytes). Summary: 4 Wordcraft crates, 30 craft-libs crates, and
`vendor/bzip2-rs` (35 entries total; `git_tree_sha` is `git rev-parse <rev>:<path>`).
Every vendored file has SHA-256 + size in `evidence/vendor-files.sha256` (1212 files).

## License files preserved (not license decisions)

- `vendor/wordcraft/LICENSE-APACHE`, `LICENSE-MIT`, `NOTICE`, `ATTRIBUTION.md`
- `vendor/craft-libs/LICENSE-APACHE`, `LICENSE-MIT`, `NOTICE`, `ATTRIBUTION.md`,
  `licenses/` (32 files)
- `vendor/craft-libs/crates/image-codecs/NOTICE`
- `vendor/craft-libs/vendor/bzip2-rs/LICENSE-APACHE`, `LICENSE-MIT`

## Manifest preparation

- Script: `scripts/prepare_vendor.py`
  SHA-256 `5ecfe50b80fb72e8cd0f16299c8965c1dc312b1b80d7e8361a597083df8f1dca`
- Root manifests converted to trimmed workspaces; Wordcraft craft-libs git deps rewritten to
  relative path deps; dev-dependencies stripped from 28 manifests; `craft-image-codecs` optional
  `craft-heif`/`craft-jxl`/`craft-video` deps removed and feature names emptied.
- No `.rs` source file changed.
- Diffs and upstream copies: `manifest-diff/` (`upstream/` holds the two pinned root manifests;
  `Cargo.lock.diff`, root and crate manifest diffs, changed/unchanged lists).
- Vendor workspace `Cargo.lock` SHA-256:
  `9d8cdd03efd814c5c3cecbc65128c4270bcbf7593128d5485e61c76864dd242a`
  (derived from the pinned Wordcraft lock; 0 git sources; no new registry packages).

## Fixtures (copied from existing Wordcraft spike samples)

- `fixtures/tdf108806.docx` 1315B SHA-256
  `c29e2d98a3529b1bfdc72d7395e876dba2ee1f1c1b0559641219538e97440a0b`
  (LO core d3fedb24... `sw/qa/extras/ooxmlimport/data/tdf108806.docx`)
- `fixtures/space.odt` 3839B SHA-256
  `389e4e6b8d768bdf1cac893d35727652262141a4458e2b72225da2d3ca858c56`
  (LO core d3fedb24... `sw/qa/extras/odfimport/data/space.odt`)

## Cache population

- Initial repo-local `references/nekooffice/.spike-wordcraft/cargo-home` missed 18 lock-only
  crates (list `evidence/cache-populated.txt`); they were fetched once from the configured
  rsproxy sparse mirror (`https://rsproxy.cn/index/`,
  `https://rsproxy.cn/api/v1/crates/{name}/{version}/download`).
- All 168 registry packages in `Cargo.lock` are cached, SHA-256 match lock checksums —
  `evidence/vendor-lock-registry.tsv`.
- No git access is needed by the vendored build (lock contains 0 git sources).

## Root snapshots used for integration delta

See `evidence/root-snapshot.txt`; root `Cargo.lock` was concurrently dirty/changing, so
`evidence/root-lock-new-registry.tsv` records the exact snapshot SHA used for its 92-package
delta.
