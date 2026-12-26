# Vendor provenance — craft-pdf raster closure

Recorded 2026-12-26 for `spikes/nekooffice-pdf-probe` (base commit `93204b8`, uncommitted vendor-probe work).
This file records source provenance and manifest edits; it does not make a license decision.

## Source revisions

- NekoWite probe base: `93204b8` (`test: verify craft-pdf rasterization on real PDF samples`).
  `Cargo.lock` is unchanged from that commit:
  `6008e7bb1417790b7fca12f7c42956aa928aa53effc58c5e124a9fa9020acae3`.
- craft-libs source repository: `references/nekooffice/craft-libs`
  HEAD `05318ebacf84b129d06c6c0eef35dc69b5578032`, working tree clean at read time.
- Registry mirror used for vendoring: `rsproxy-sparse` via the spike-local
  `CARGO_HOME` `spikes/nekooffice-pdf-probe/.spike-cargo-home` (no host `~/.cargo` writes).

## What is in `vendor/`

| Part | Packages | Files | Bytes | Origin |
|---|---|---|---|---|
| `vendor/registry/` | 78 | 3,342 | 49,007,014 | `cargo vendor --respect-source-config --locked` from the spike lock's registry packages |
| `vendor/local/` | 10 | 456 | 7,386,156 | 10 local/path packages copied from `references/nekooffice/craft-libs` |
| **Total** | **88 dependency packages + probe** | **3,798** | **56,393,170 (~53.8 MiB; du 63M)** | 0 symlinks |

`out/vendor-files.sha256` is the sorted per-file SHA-256 manifest for all 3,798
files (including licences and `.cargo-checksum.json`); its own SHA-256 is
`fbbd8736acb86046b4ebbf191103034dfbe0d6783074806e3708331b28555c20`.

## Local/path packages (`vendor/local/`)

All nine patched dependency crates were copied verbatim (`diff -qr` reports no
differences against their craft-libs source directories):

| Package | Version | Source in craft-libs | Destination |
|---|---|---|---|
| `hayro` | 0.7.1 | `vendor/hayro` | `vendor/local/hayro` |
| `hayro-interpret` | 0.7.0 | `vendor/hayro-interpret` | `vendor/local/hayro-interpret` |
| `hayro-syntax` | 0.7.2 | `vendor/hayro-syntax` | `vendor/local/hayro-syntax` |
| `hayro-jbig2` | 0.3.0 | `vendor/hayro-jbig2` | `vendor/local/hayro-jbig2` |
| `hayro-cmap` | 0.1.0 | `vendor/hayro-cmap` | `vendor/local/hayro-cmap` |
| `hayro-postscript` | 0.1.0 | `vendor/hayro-postscript` | `vendor/local/hayro-postscript` |
| `vello_cpu` | 0.0.8 | `vendor/vello_cpu` | `vendor/local/vello_cpu` |
| `vello_common` | 0.0.8 | `vendor/vello_common` | `vendor/local/vello_common` |
| `kurbo` | 0.13.1 | `vendor/kurbo` | `vendor/local/kurbo` |
| `craft-pdf` | 0.1.0 | `crates/pdf` | `vendor/local/craft-pdf` |

`hayro-syntax/Cargo.toml` has a relative `path = "../hayro-jbig2"` dependency;
the sibling layout in `vendor/local/` keeps that path inside the vendor tree.

### `craft-pdf` copy and manifest rewrite

`vendor/local/craft-pdf` contains `src/`, `examples/`, `tests/`, `README.md`
and copied source files verbatim. Excluded from the source directory:
`fuzz/` and `read-only-contract/` (7 files; nested dev-only workspaces not
needed to build the library). Added from the craft-libs root for provenance:
`LICENSE-APACHE`, `LICENSE-MIT`, `NOTICE`.

The original `crates/pdf/Cargo.toml`
(`8db9d79f4c69446105653ddfba61e696ecc23c66a652404a83e119dfb24ad94b`) was
replaced by a self-contained manifest
(`7b5eb84b7c32958e513c1fe986d114e01ea05fc6fc10339cb34783cc1709b3e6`) with
these deliberate edits:

- Expanded all `*.workspace = true` package fields to explicit values
  (`version = "0.1.0"`, `edition = "2024"`, `license = "MIT OR Apache-2.0"`,
  repository, `rust-version = "1.95"`).
- Expanded all `workspace = true` dependencies to explicit versions/features:
  `hayro-syntax = "=0.7.2"` (`std`), `hayro-interpret = "=0.7.0"`
  (`embed-fonts`, `embed-cmaps`), `hayro = "=0.7.1"`, `bytemuck = "1"`,
  `serde = "1"` (`derive`), `thiserror = "2"`, `kurbo = "0.13"`.
- Removed `[lints] workspace = true`, dev-dependencies, and the
  package metadata path notes. This is a library-only vendored copy; `cargo
  test` for `craft-pdf` is not supported here (dev-dependencies are not
  vendored).
- Kept `read`, `interpret`, `paths`, and `raster` features wired to the above
  dependencies. Remaining feature names (`write*`, `filters`, `cos`, `content`,
  `crypt`, `test-support`, `fonts`) are empty placeholders solely so
  `cfg(feature = ...)` remains a known cfg. Their dependencies (e.g. Krilla,
  craft-svg, craft-stream-codecs) are **not** vendored or verified.

The spike root `Cargo.toml` (`1373e1cd20b892d16be105b85ac0cc44c505e842f9aab10ecdc38525d1994e85`)
now points `craft-pdf` and all `[patch.crates-io]` entries to `vendor/local/*`
and has `[workspace] exclude = ["vendor"]` so the vendored packages are path
dependencies, not workspace members. `.cargo/config.toml`
(`ec626c6da1d9d6d517e8803634ad985e0885a44d8310dfd141f3febc39a443b9`) replaces
`crates.io` with directory source `vendor/registry` and sets `[net] offline =
true`. No package manifest under `vendor/` contains a path to
`references/nekooffice`.

## Registry crates (`vendor/registry/`)

Produced with:

```
CARGO_HOME=$PWD/spikes/nekooffice-pdf-probe/.spike-cargo-home \
CARGO_TARGET_DIR=$PWD/apps/desktop/src-tauri/target/nko-pdf-probe-vendor \
cargo vendor --respect-source-config --locked \
  --manifest-path spikes/nekooffice-pdf-probe/Cargo.toml \
  spikes/nekooffice-pdf-probe/vendor
```

Exit 0; 78 registry packages, matching the 78 registry entries in the spike
`Cargo.lock`; 3,342 files. Each crate retains Cargo's generated
`.cargo-checksum.json`; the cold `--locked --offline` build validates those
checksums against the unchanged `Cargo.lock`. The vendored tree includes both
`vello_common 0.0.8` (local path, used by `vello_cpu`) and registry
`vello_common 0.0.9` (used by `glifo 0.1.1`).

## Licences recorded (not judged)

- `out/vendor-licenses.txt`: 187 files named `LICENSE*`, `LICENCE*`, `COPYING*`,
  `NOTICE*`, `SOURCE.json`, or `ATTRIBUTION*` under `vendor/`, including the
  patched crates' `LICENSE-MIT`/`LICENSE-APACHE`/`SOURCE.json` and the
  `hayro-interpret/assets/` and `hayro-cmap/assets/` notices.
- `out/vendor-license-metadata.tsv`: package name, version, Cargo `license`
  field, and source (`registry` vs `path`) for all 89 lock/probe packages.
- `NOTICE` from the craft-libs root was copied into `vendor/local/craft-pdf/`
  alongside its `LICENSE-APACHE` and `LICENSE-MIT`.

No licence conclusion is drawn here.

## Local-only build evidence

All commands and exit codes are in `out/vendor-commands.txt`; logs are
`out/vendor-respect-source.log`, `out/vendor-cold-build.log`,
`out/vendor-run/*.log`, `out/vendor-self-contained-check.txt`, and
`out/vendor-dependency-{tree,features}.txt`. The cold build used a fresh empty
repo-local `CARGO_HOME` and a fresh target directory, with network disabled
(`--offline` plus `[net] offline = true`), no references path in `cargo
metadata`, and no prefilled registry cache.
