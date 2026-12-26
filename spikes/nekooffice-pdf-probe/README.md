# NekoOffice craft-pdf probe — vendored raster closure

Date: 2026-12-26. Base probe commit: `93204b8` (uncommitted vendor-probe work; no commit made,
no product source/docs/plans/DELIVERY/root Cargo files/references working tree changed).

## Result

- The complete `craft-pdf` raster dependency closure is vendored under `vendor/`:
  **56,393,170 bytes (~53.8 MiB; `du -sh` 63M), 3,798 files, 0 symlinks** — below the
  100 MB escalation threshold.
  - `vendor/registry/`: 78 registry crates, 3,342 files, 49,007,014 bytes.
  - `vendor/local/`: 10 local/path packages (`craft-pdf` + patched hayro*/vello*/kurbo),
    456 files, 7,386,156 bytes.
- Whole-vendor file manifest: `out/vendor-files.sha256` (3,798 entries); its SHA-256 is
  `fbbd8736acb86046b4ebbf191103034dfbe0d6783074806e3708331b28555c20`.
- A cold `--locked --offline` release build with a fresh empty repo-local `CARGO_HOME`
  and fresh target directory passes: exit 0, **10.41s** (`out/vendor-cold-build.log`).
- Both real PDF samples render through the vendored workspace and their output SHA-256
  hashes match the non-vendor probe exactly:
  - TeX gate `main.pdf`: `d27ee39fefccc56f0a90ef26d338d6136d184e6294814e896876c12332565068`
  - LibreOffice `verticaltext.pdf`: `3382a8e2088ec33529715580f59e470a348137861df2568a68f47b0c8c63de14`

## Layout

- `Cargo.toml` — spike workspace; path deps and `[patch.crates-io]` now point to `vendor/local/*`;
  `[workspace] exclude = ["vendor"]`.
- `Cargo.lock` — unchanged from `93204b8` (SHA-256 `6008e7bb...`); `--locked` builds keep it unchanged.
- `.cargo/config.toml` — `crates.io` replaced by directory source `vendor/registry`; `[net] offline = true`.
- `vendor/registry/<crate>/` — 78 crates from `cargo vendor --respect-source-config --locked`
  (rsproxy mirror via repo-local `.spike-cargo-home`; each has `.cargo-checksum.json`).
- `vendor/local/<package>/` — self-contained path packages copied from craft-libs
  (`craft-pdf` and patched `hayro`, `hayro-interpret`, `hayro-syntax`, `hayro-jbig2`,
  `hayro-cmap`, `hayro-postscript`, `vello_cpu`, `vello_common`, `kurbo`).
- `PROVENANCE.md` — source revisions, copy inventory, manifest rewrites, licence file inventory.
- `out/` — logs, dependency trees, per-file hashes, licence inventory, lock-addition report.
- `EXTENDED-EVIDENCE.md`, `samples/`, `out/extended/` — extended corpus evidence (22
  small repo/synthetic samples, 33 runs): CJK, multi-page, A0/DPI, transparency/blend/
  gradient, JPEG/PNG images, encrypted, truncated/corrupt, empty/tiny pages; includes
  fail-closed/diagnostic/no-panic results and limitations. Does not complete NKO-126.
- `.spike-cargo-home/`, `.spike-vendor-empty-cargo-home/`, `out/**/*.rgba` are ignored.

### Manifest rewrite

`vendor/local/craft-pdf/Cargo.toml` was rewritten (explicit workspace fields/deps;
dev-dependencies and workspace lints removed; only `read`/`interpret`/`paths`/`raster`
are wired to real dependencies; other feature names are empty placeholders because
Krilla/craft-svg/etc. are outside this raster-only closure). The nine patched local
crates are byte-identical copies of their craft-libs source directories. `craft-pdf`'s
`fuzz/` and `read-only-contract/` nested dev-only workspaces (7 files) were excluded;
`LICENSE-APACHE`, `LICENSE-MIT`, and `NOTICE` from the craft-libs root were added.
Full details and rationale are in `PROVENANCE.md`.

## Commands run (all exit 0 unless noted)

Exact commands, paths, and log names are in `out/vendor-commands.txt`.

| Step | Command summary | Result |
|---|---|---|
| Vendor registry | `CARGO_HOME=$REPO/spikes/nekooffice-pdf-probe/.spike-cargo-home cargo vendor --respect-source-config --locked --manifest-path spikes/nekooffice-pdf-probe/Cargo.toml spikes/nekooffice-pdf-probe/vendor` | exit 0; 78 crates (`out/vendor-respect-source.log`) |
| Self-contained check | `rg` for `references/nekooffice`/`/home/nekorain` in manifests + `cargo metadata --locked --offline` | `rg_exit=1` (no matches); all 11 path packages under spike (`out/vendor-self-contained-check.txt`) |
| Cold build | `cd spikes/nekooffice-pdf-probe`; empty repo-local `CARGO_HOME` + fresh `CARGO_TARGET_DIR=.../target/nko-pdf-probe-vendor-cold`; `cargo build --release --locked --offline` | exit 0; 10.41s (`out/vendor-cold-build.log`) |
| Dependency trees | `cargo tree --locked --offline -e normal` / `-e features` | exit 0 (`out/vendor-dependency-{tree,features}.txt`) |
| Run TeX gate sample | vendored release binary, 144 DPI | exit 0 (`out/vendor-run/tex.log`) |
| Run verticaltext sample | vendored release binary, 144 DPI | exit 0 (`out/vendor-run/verticaltext.log`) |

The previous failures (`out/vendor-attempt.txt`: online timeout without
`--respect-source-config`, offline `brotli 8.0.4` miss) are superseded: `--respect-source-config`
made `cargo vendor` use the repo-local rsproxy cache.

## Sample results (144 DPI, premultiplied RGBA8, white background)

| Sample | Pages | Page pt | Output px | Bytes | Output SHA-256 | open ms | render ms | total ms | peak RSS kB |
|---|---:|---|---|---:|---|---:|---:|---:|---:|
| TeX gate `main.pdf` | 1 | 612 × 792 | 1224 × 1584 | 7,755,264 | `d27ee39f...32565068` | 0.166 | 2.753 | 3.314 | 17,108 |
| LibreOffice `verticaltext.pdf` | 1 | 595 × 842 | 1190 × 1684 | 8,015,840 | `3382a8e2...c63de14` | 0.076 | 1.616 | 2.182 | 17,604 |

All three diagnostics (`image_decode_failed`, `unsupported_font`, `content_truncated`)
were `false`. Timings are a single release run and not a benchmark; the earlier
non-vendor probe recorded render 4.832 / 4.329 ms for the same outputs.

## Dependency and root Cargo.lock impact

- `out/vendor-dependency-tree.txt` / `out/vendor-dependency-features.txt` show the
  vendored closure (no Krilla; no C/OpenSSL/system PDF library).
- `out/root-cargo-lock-additions.md` compares the spike lock (89 packages) with the
  current root `Cargo.lock` (470 packages, read-only): 47 packages are already present
  at the same name+version, 31 registry packages and 10 local path packages would be new
  (41 new entries; probe excluded). 19 additions are parallel versions of names already
  in root, notably `kurbo`: root `0.13.2` registry vs this closure's patched path
  `0.13.1`. Root `Cargo.lock` was not modified.

## Licences recorded (not judged)

- `out/vendor-licenses.txt`: 187 licence/notice/SOURCE files under `vendor/`.
- `out/vendor-license-metadata.tsv`: Cargo `license` field and source for all 89
  lock/probe packages.

## Blockers, limitations, risks

- No vendor-probe blocker; vendor size is under 100 MB. Vendor is currently untracked
  (`vendor/` not committed per instruction).
- The vendored `craft-pdf` manifest supports only the raster-preview closure. Write,
  PDF generation, COS, crypt, filters, and writer features are not vendored/buildable;
  adopting export/write would require re-vendoring Krilla and related crates.
- Manifest trimming removed `craft-pdf` dev-dependencies: `cargo test` for the vendored
  copy is not runnable as-is. Tests were not run in this task.
- Extended corpus evidence (`EXTENDED-EVIDENCE.md`): 22 samples / 33 runs via `--extended`
  mode. The original default path and both sample output hashes are unchanged. Covered:
  CJK, 5/20-page, A0 72/144/200/300 DPI, transparency/blend/gradient, JPEG/PNG, encrypted
  (no/wrong/correct password, owner-only), truncated/corrupt/repair, empty/tiny pages.
  Fail-closed: `PasswordProtected` (exit 3), `Invalid` (exit 3), `OutputLimit` (exit 4);
  corrupt JPEG yields `image_decode_failed` diagnostic; no panic/timeout/signal. Limits:
  tiling for large-page high DPI, worker isolation/timeout/cancellation, very large real
  PDFs, JPX/JBIG2/CCITT, annotations/forms, print paths and UI reachability remain
  unvalidated for NKO-126.
- `.cargo/config.toml` is discovered when running Cargo from the spike directory; a
  command run from elsewhere with `--manifest-path` will not load it unless configured
  or run with `--config`.
- No licence conclusion is drawn.

## Recommendation for NKO-126

Worth adopting for the **PDF preview/raster** slice, with conditions: re-vendor the
raster-only closure into a product-owned vendor location (currently
`vendor/local` + `vendor/registry` are spike-local), keep the craft-libs revision
`05318eb...` and the manifest rewrite documented, and add `--locked --offline`
build plus the two sample output hashes as CI gates. Defer write/export (Krilla) and
text-search/selection/annotation capabilities to separate slices, and expand the PDF
corpus before treating preview as production-ready.
