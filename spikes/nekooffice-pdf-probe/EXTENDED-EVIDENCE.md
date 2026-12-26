# Extended craft-pdf raster evidence (NKO-126 spike)

Date: 2026-12-26. Scope: isolated `spikes/nekooffice-pdf-probe/` spike only. No product
code, no docs/plans/DELIVERY, no `vendor/**`, no root Cargo files and no `references/**`
content were modified. **This does not complete NKO-126.**

Baseline vendored closure is unchanged: `sha256sum -c out/vendor-files.sha256` passes
3,798/3,798 entries (exit 0), `Cargo.toml` / `Cargo.lock` / `.cargo/config.toml` are
unchanged (`Cargo.lock` SHA-256 `6008e7bb1417790b7fca12f7c42956aa928aa53effc58c5e124a9fa9020acae3`),
and the original two samples still reproduce byte-identical rasters:
`main.pdf` → `d27ee39f...32565068` and `verticaltext.pdf` → `3382a8e2...c63de14`
(`out/extended/repro.sha256`, logs `out/extended/repro-*.log`).

## Probe change

`src/main.rs` keeps the original positional interface
(`nekooffice-pdf-probe <input.pdf> <output-dir> [dpi]`) and its output lines, exit codes
and RGBA/meta format unchanged. A new `--extended` mode adds only:

- `--password <pw>` to open password-protected PDFs (used for correctness controls);
- explicit `status=ok|open_error|page_error` lines and a `<stem>.summary` file;
- classified error kinds (`decryption:PasswordProtected`, `invalid`, `output_limit`, ...);
- exit codes `0` ok, `3` open error, `4` page/render error (default mode still exits 1 on
  failure, so the old reproduction path is untouched).

Extended mode renders page-by-page the same way as the default path. On multi-page input it
stops at the first page error (no sample in this corpus required continuing past a page
error).

## Commands and exit codes

Exact commands are in `out/extended/commands.txt`. Highlights:

| Step | Command (cwd repo root unless noted) | Exit |
|---|---|---:|
| Vendor baseline | `cd spikes/nekooffice-pdf-probe && sha256sum -c out/vendor-files.sha256` | 0 (3,798 OK) |
| Vendored offline build | `cd spikes/nekooffice-pdf-probe && CARGO_HOME=$PWD/.spike-cargo-home CARGO_TARGET_DIR=$PWD/../../apps/desktop/src-tauri/target/nko-pdf-probe-extended cargo build --release --locked --offline` | 0 (10.64 s) |
| Collect + synthesize samples | `cp` (9 repo files) + `python3 spikes/nekooffice-pdf-probe/samples/generate_synthetic.py` | 0 |
| Re-run original 2 samples | default binary, `out/extended/repro-{tex,verticaltext}` | 0 (SHA match) |
| Extended corpus | `bash spikes/nekooffice-pdf-probe/out/extended/run_extended.sh` | 0 |
| Sample manifest check | `sha256sum -c spikes/nekooffice-pdf-probe/out/extended/samples.sha256` | 0 (22 OK) |
| No panic text | `grep -R panicked out/extended/runs` | 1 (no matches) |

`run_extended.sh` runs each sample in its own process with
`ulimit -v 8388608` (8 GiB address-space cap) and `timeout -k 5 120`; each run directory
records `exit_code.txt`, `run.log`, `*.summary`, `*.meta`, `outputs.sha256` and
`pixel_stats.txt`. Raw `.rgba` files were hashed/statted and then deleted to keep the
evidence directory small (the original `out/*.rgba` were not touched; `KEEP_RGBA=1` retains
them).

## Corpus (22 samples, 936 KB total)

`samples.sha256` has all 22 SHA-256 values; `samples-provenance.tsv` has origin, source
path, source repo revision and notes; `samples/generate_synthetic.py` is the deterministic
synthetic generator (its SHA-256 is
`0ab2cf22237d72ff0c9b8bda86fb6f641ac368cc7a1826f16d303b80d0475a64`).

| Category | Samples |
|---|---|
| CJK text | `repo-cjk-chinese` (LibreOffice fixture, Chinese), `synth-cjk-multi` (pycairo + Noto Sans CJK SC/JP/KR: zh/ja/ko + Latin) |
| Multi-page (≥5) | `repo-multipage-5` (5 p A4), `repo-multipage-20` (20 p Letter) |
| Large page / DPI | `synth-large-a0` (2384×3370 pt = A0), run at 72/144/200/300 DPI |
| Transparency / blend / gradient | `synth-transparency-blend-gradient` (linear + radial shadings with alpha stops, `/CA` `/ca` alpha shapes, alpha group, `/BM /Multiply`, `/BM /Screen`), run at 72/144/288 DPI |
| Images | `repo-images-jpeg-flate` (2 p; DCTDecode JPEG + Indexed Flate), `synth-images-jpeg-png` (ASCII85+DCT JPEG + RGBA PNG with SMask) |
| Encrypted | `repo-encrypted-aes128` (AES-128, pw `user`), `repo-encrypted-pdf20-aes256` (PDF 2.0 AES-256, pw `a`), `synth-encrypted-userpw` (pdftk AES, pw `neko`), `synth-encrypted-owner-only` (owner pw only, empty user pw) |
| Truncated / corrupt | `synth-truncated-half` (50% bytes), `synth-no-xref` (objects without xref/trailer), `synth-bad-startxref` (offset 999999), `synth-garbage` (non-PDF), `synth-bad-jpeg` (flipped DCT bytes), `repo-malformed-too-many-pages` (corrupt page count 65665) |
| Empty / tiny page | `repo-empty-page` (Letter blank), `synth-blank-page` (200×300 pt blank), `repo-tiny-page-200pt` (200×200 pt), `synth-mini-page` (36×18 pt) |

Repo samples are copies from the gitignored `references/nekooffice/` checkouts (unmodified);
revisions recorded in `samples-provenance.tsv` (libreoffice-core `d3fedb24...`, docling
`078f9e9f...`, elyoffice `214afa98...`). No qpdf/mutool was present; encryption used
pdftk 3.3.3, cairo 1.29.2 (pycairo), reportlab 5.2.0, Pillow, Noto Sans CJK fonts.

## Results

33 runs total (22 samples at 144 DPI plus: transparency 72/288, A0 72/200/300,
multipage-20 72, 3 correct-password controls, 2 wrong-password controls). Full table:
`out/extended/results.tsv`; per-run artifacts: `out/extended/runs/<label>/`.

Exit-code distribution: **0 = 23 ok, 3 = 8 open_error, 4 = 2 page_error**. No other exit
code, no timeout (124/137), no signal, no `panicked` text. Longest run: 126.787 ms
(`repo-multipage-20-144`); highest VmHWM: 156,652 kB (`synth-large-a0-144`).

Times are single runs (not a benchmark; the host was shared with other builders, so
timings have visible noise — re-runs are expected to vary); `render_total_ms` is the render
loop plus RGBA writes (same meaning as the original `total_ms`), `open_ms` is
`open_slice`, `wall_ms` is the whole process.

### Successful rendering by category

| Run | Pages | Page pt → px | open ms | render ms | peak RSS kB | nonwhite px | Notes |
|---|---:|---|---:|---:|---:|---:|---|
| `repo-cjk-chinese-144` | 1 | 595.3×841.9 → 1190×1683 | 0.14 | 5.75 | 19,172 | 4,787 | Chinese text, no diagnostics |
| `synth-cjk-multi-144` | 1 | 420×240 → 840×480 | 0.16 | 3.18 | 11,388 | 58,280 | zh/ja/ko + Latin embedded subsets |
| `repo-multipage-5-144` | 5 | 595.2×841.9 → 1190×1683 | 0.14 | 36.01 | 20,388 | 674,609 | 5 distinct page hashes |
| `repo-multipage-20-144` | 20 | 612×792 → 1224×1584 | 0.24 | 126.38 | 33,376 | 6,334,080 | 20 distinct page hashes |
| `repo-multipage-20-72` | 20 | 612×792 → 612×792 | 0.22 | 102.56 | 23,244 | 1,742,450 | 20 distinct page hashes |
| `synth-transparency-blend-gradient-72` | 1 | 300×200 → 300×200 | 0.14 | 2.92 | 9,208 | 33,001 | gradients + alpha + blends |
| `synth-transparency-blend-gradient-144` | 1 | 300×200 → 600×400 | 0.14 | 10.32 | 11,452 | 131,742 | hash `ae28c80a...` |
| `synth-transparency-blend-gradient-288` | 1 | 300×200 → 1200×800 | 0.14 | 38.90 | 19,356 | 526,370 | |
| `synth-large-a0-72` | 1 | 2384×3370 → 2384×3370 | 0.15 | 13.24 | 46,904 | 8,034,080 | A0 |
| `synth-large-a0-144` | 1 | 2384×3370 → 4768×6740 | 0.16 | 56.63 | 156,652 | 32,136,320 | 128.5 MB RGBA |
| `repo-images-jpeg-flate-144` | 2 | 612×792 → 1224×1584 | 0.08 | 5.65 | 18,544 | 495,320 | JPEG + indexed Flate |
| `synth-images-jpeg-png-144` | 1 | 300×220 → 600×440 | 0.15 | 2.44 | 10,036 | 264,000 | DCT JPEG + RGBA PNG SMask; no diagnostics |
| `synth-bad-jpeg-144` | 1 | 300×220 → 600×440 | 0.06 | 1.17 | 9,804 | 264,000 | `image_decode_failed=true`, exit 0, no panic |
| `repo-tiny-page-200pt-144` | 1 | 200×200 → 400×400 | 0.06 | 0.44 | 8,692 | 102,400 | |
| `synth-mini-page-144` | 1 | 36×18 → 72×36 | 0.14 | 0.29 | 9,292 | 916 | 36×18 pt page |
| `repo-empty-page-144` | 1 | 612×792 → 1224×1584 | 0.10 | 2.61 | 16,736 | 0 | all-white output (hash `2d3dd660...`) |
| `synth-blank-page-144` | 1 | 200×300 → 400×600 | 0.06 | 0.47 | 9,512 | 0 | all-white output |

### Failure paths (all explicit; no panic)

| Run | Exit | Status / error_kind | Meaning |
|---|---:|---|---|
| `repo-encrypted-aes128-144` | 3 | `open_error` / `decryption:PasswordProtected` | no password → refused |
| `repo-encrypted-aes128-144-pw-wrong` | 3 | `open_error` / `decryption:PasswordProtected` | wrong password → refused |
| `repo-encrypted-aes128-144-pw-user` | 0 | `ok` | correct password opens/renders |
| `repo-encrypted-pdf20-aes256-144` | 3 | `open_error` / `decryption:PasswordProtected` | PDF 2.0 AES-256, no password → refused |
| `repo-encrypted-pdf20-aes256-144-pw-a` | 0 | `ok` | correct password opens/renders (open 5.54 ms) |
| `synth-encrypted-userpw-144` | 3 | `open_error` / `decryption:PasswordProtected` | no password → refused |
| `synth-encrypted-userpw-144-pw-wrong` | 3 | `open_error` / `decryption:PasswordProtected` | wrong password → refused |
| `synth-encrypted-userpw-144-pw-neko` | 0 | `ok` | render hash identical to unencrypted sample |
| `synth-encrypted-owner-only-144` | 0 | `ok` | encrypted, empty user password → opens; render hash identical to unencrypted sample |
| `synth-garbage-144` | 3 | `open_error` / `invalid` | non-PDF bytes rejected |
| `synth-truncated-half-144` | 3 | `open_error` / `invalid` | 50%-truncated PDF rejected |
| `repo-malformed-too-many-pages-144` | 3 | `open_error` / `invalid` | corrupt page tree rejected |
| `synth-no-xref-144` | 0 | `ok` | xref removed → repair path recovers; render hash **identical** to original (`ae28c80a...`) |
| `synth-bad-startxref-144` | 0 | `ok` | wrong startxref → repair path recovers; render hash **identical** to original (`ae28c80a...`) |
| `synth-large-a0-200` | 4 | `page_error` / `output_limit` | 2384×3370 pt at 200 DPI → height 9361 px > MAX_SIDE 8192; refused before allocation, no output |
| `synth-large-a0-300` | 4 | `page_error` / `output_limit` | same limit; explicit page error |

Cross-checks: decrypted `synth-encrypted-userpw` (pw `neko`) and `synth-encrypted-owner-only`
both produce the same first-page SHA-256 (`41f8ba53...`) as the unencrypted
`synth-images-jpeg-png`, so decryption is not just "opens" but pixel-consistent.
`synth-bad-jpeg` produces a different hash (`9e56f2d4...`) with the image skipped and the
diagnostic set; it does not fail the open or crash. `content_truncated` and `unsupported_font`
were never set in this corpus (only `image_decode_failed` on `synth-bad-jpeg`).

### Scaling observations (single-run, indicative)

- **Page count**: 5 pages (A4, 144 DPI) → 36.0 ms total, 20 pages (Letter, 144 DPI) →
  126.4 ms total; per-page render 1.9–9.4 ms (5 p, avg 6.4) and 2.9–12.8 ms (20 p, avg 5.8).
  So time is roughly linear in page count; the probe holds one page raster at a time.
  Peak RSS grows sub-linearly: 19,172 kB (1 p) → 20,388 kB (5 p) → 33,376 kB (20 p) at
  144 DPI (page content/cache/allocator retention), not 20 page buffers.
- **DPI / pixel area**: transparency page 300×200 pt: 72/144/288 DPI → 60k/240k/960k px →
  2.92/10.32/38.90 ms render, RSS 9,208/11,452/19,356 kB. A0: 72/144 DPI → 8.0M/32.1M px →
  13.24/56.63 ms render, RSS 46,904/156,652 kB. Time grows roughly with pixel area (≈4× for
  ≈4× area); RSS tracks the RGBA output size (32.1 MB → 128.5 MB) plus overhead.
- **Output limit boundary**: `craft_pdf::raster` constants are `MAX_SIDE = 8192` and
  `MAX_PIXELS = 64_000_000`. For A0 (3370 pt tall) the 8192-side cap is reached at
  ≈175 DPI; 144 DPI succeeds, 200 DPI is rejected with `output_limit` (exit 4) in ~0.001 ms
  without allocating a buffer. Tiling via `Options.size`/`offset` was not exercised.

### Fail-closed assessment

- Encrypted inputs without a password or with a wrong password fail at open with
  `OpenError::Load(LoadPdfError::Decryption(PasswordProtected))`; no rendering starts
  (`pages=0`, `pages_rendered=0`) and no output file is written.
- Structurally invalid inputs (garbage, half-truncated, corrupt page tree) fail at open with
  `OpenError::Load(LoadPdfError::Invalid)`.
- Over-limit raster requests fail with `raster::Error::OutputLimit` before allocation.
- Unrecoverable xref damage is not universally rejected: missing xref/trailer and a wrong
  `startxref` offset were repaired by hayro-syntax and rendered identically to the original.
  That is a best-effort recovery path (bounded by the same decode limits), not a bypass of
  the open error checks.
- A corrupt JPEG stream degrades to `image_decode_failed=true` and a successful render
  (exit 0), not a crash.
- No panic, abort, signal exit, or hang occurred across all 33 runs.

## Limitations and gaps

- Not a benchmark: one run per configuration, timings vary by ~1–20% between runs. The
  probe is also doing file IO inside `render_total_ms` for multi-page samples (sum of page
  render ms differs from `render_total_ms` by the RGBA writes).
- Raw RGBA outputs for the extended corpus were removed after hashing; only SHA-256 values
  (`runs/*/outputs.sha256`, `results.tsv`) and pixel stats remain.
- No true 0-page PDF sample. No very large real-world PDFs (multi-MB / 100s of pages), no
  JPX/JPEG2000, CCITT fax, JBIG2, form XObjects, annotations, OCG layers, or PDF/A.
- Large-page high-DPI rendering beyond `MAX_SIDE` needs product-side tiling or a clear
  "preview unavailable at this zoom" path; tile rendering (`Options.size`/`offset`) was not
  tested here.
- No worker isolation, cancellation, timeout/crash recovery, process-tree cleanup, print
  path, UI reachability, or premultiplied→straight-alpha/PNG mode conversion was validated
  (these remain NKO-126 work).
- The extended probe's `--password` is a CLI control only; no password UI/flow is claimed.
  The probe stops on the first page error; multi-page partial-failure behavior in the
  product still needs its own design.
- Synthetic samples are small and generated locally; CJK "looks rendered" is supported by
  non-white pixel counts/hash, not glyph-correctness OCR. Repo samples are from
  LibreOffice/docling/elyoffice test fixtures, not a broad real-world corpus.
- Linux only; no Windows/macOS validation; no product wiring. Vendor closure remains
  spike-local and uncommitted.

## Recommendations for NKO-126

1. Adopt the vendored craft-pdf raster closure for preview with the existing `--locked
   --offline` build gate and the original two sample hashes, plus a small regression set
   from this corpus (CJK, 5/20-page, encrypted no/wrong password, invalid/truncated,
   `output_limit`, repair case, corrupt JPEG diagnostic).
2. Surface the four failure classes explicitly: `PasswordProtected` → password prompt;
   `Invalid`/IO → corrupt-file error; `output_limit` → tile or explain zoom limit;
   `image_decode_failed`/`content_truncated` → fidelity indicator. None should panic.
3. Render page-by-page with per-page buffers (memory stayed ~1 page buffer + 17–33 MB
   overhead for 20 pages) and keep a hard pixel budget plus a worker timeout.
4. Still required before claiming preview production-ready: tile rendering for large pages,
   worker isolation/cancellation/process tree, very large real PDFs and JPX/JBIG2/CCITT
   images, annotations/forms, UI reachability, and straight-alpha/PNG mode conversion.
5. **Not done here**: NKO-126 remains open; this is extended evidence only.
