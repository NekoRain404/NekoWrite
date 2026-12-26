# NKO-018 TeX provider blocker spike (evidence, not completion)

This spike advances the NKO-018 / NKO-108 TeX provider blocker on Linux only.
It is **not** NKO-018, NKO-108 or NKO-120 completion: there is no product
`TexCompiler` wiring, no Windows/macOS evidence, no generation-ticket/preview
integration, and no production platform adapter.

All artifacts and evidence live inside the repository (ignored target cache):

`apps/desktop/src-tauri/target/nko018-tex/`

## 1. Fixed Tectonic 0.17.0 artifacts

Chosen binary (used in the sandbox): upstream static musl release.

- Source: `https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.17.0/tectonic-0.17.0-x86_64-unknown-linux-musl.tar.gz`
- Published GitHub release asset SHA-256:
  `8533d07f9ccbd7a65824b9e0459041bca34af1eb33daba48f59215593753a3b7`
- Archive bytes: `10,151,914`; local archive hash matches the published digest.
- Binary path: `apps/desktop/src-tauri/target/nko018-tex/bin/tectonic-0.17.0-x86_64-unknown-linux-musl`
- Binary SHA-256:
  `a98aa59ad5c1df39a6c9e56cbfc5088f2b11d6c179c0130b97998e4bd46a46da`
  (`26,401,904` bytes, `Tectonic 0.17.0`)
- Runtime closure: **none** — ELF statically linked; `ldd` reports
  `not a dynamic executable`; `readelf -d` has 0 `NEEDED`/`INTERP`/`RPATH`/`RUNPATH`.

Also verified but not selected (host dynamic build):

- Arch package `tectonic-0.17.0-2-x86_64.pkg.tar.zst` from
  `https://mirrors.aliyun.com/archlinux/extra/os/x86_64/tectonic-0.17.0-2-x86_64.pkg.tar.zst`
- SHA-256 `eef5be9c11bdff1da0bbb2a23f9a9a57e0246b681624a4b12c16ac166b8b3598`
  matches the pacman sync-database checksum; detachable signature verifies
  `Good signature from Antonio Rojas <arojas@archlinux.org>`.
- Extracted binary
  `apps/desktop/src-tauri/target/nko018-tex/bin/tectonic-0.17.0-arch-dynamic`
  SHA-256 `f576f66b65ea7a4d7fcc192e4af5886d4a73d9cc0be1bf231986b077a6b5418f`,
  `Tectonic 0.17.0`, dynamic closure = 19 shared-library/loader entries (see
  `evidence/binary-verification.txt`). Not used in the sandbox because it
  would require mounting host libraries and fontconfig data.

Relevant `--help` flags (full output in `evidence/static-help.txt`):

- `-b, --bundle <BUNDLE>` (URL or local path)
- `-C, --only-cached`
- `--untrusted`, `--keep-logs`, `--outdir <dir>`
- `-p, --print`, `-r, --reruns`, `--outfmt`, `-f, --format`
- `-Z shell-escape` unstable option (disabled by `--untrusted`)

Finding: `--only-cached` alone is **not** an offline kill switch. With a fresh
cache, `BundleCache` still constructs the network bundle and tries to fetch the
default bundle index; the sandbox case `only-cached-default-bundle` exits 101
with `default_bundle_v33.tar.index.gz` network error. The provider must pass
an explicit local `-b <fixed bundle>` (plus `--only-cached` and OS network
isolation).

## 2. Fixed minimal offline bundle

Built from pinned system TeX Live files into `target/nko018-tex/bundle/`:

- Manifest: `spikes/nekooffice-tex/bundle-files.tsv` (153 payload files;
  every file pinned by SHA-256 + TeX Live source path; manifest SHA-256
  `a2ce33a6e2b4f9263ccf2331c8f7950d35110f9e01e0f9cacce1b2a7b9001a0a`).
  `tectonic-format-latex.tex` (`\input xelatex.ini`) comes from Tectonic's
  official `texlive2024-0312` include.
- Directory bundle: `bundle/minimal-tex/`, `33,009,227` bytes raw (`31.48 MiB`),
  digest `9848ad2ed3247f3c1d8a1dd5733bb710b7d34823fa9bcd028d3331bbdeccb2bd`.
- Native TTBv1 bundle (built with `tectonic -X bundle create`):
  `bundle/nekooffice-minimal-tex.ttb`, `21,175,898` bytes (`20.19 MiB`),
  SHA-256 `932d46629df8aab45eaa5021324d5c1fb31fcabc140ab3767b73b90911032fb1`.
- Pre-generated read-only format cache:
  `bundle/format-cache/formats/d2c1eb0a9e43bbf1ec3128802a489138e630c6023afe7c5e36ffebab761e601b-latex-33.fmt`
  (`22,044,528` bytes, SHA-256
  `90c30fb362eef3ae2b41095c347411fa00355cc097e8c90fcb1a0ff31657658a`).
- Budget: 300 MiB = `314,572,800` bytes. The TTB is `20.19 MiB`; directory
  bundle is `31.48 MiB`; both are far under budget.
- Coverage: `minimal`, `article`, `amsmath`/`amssymb`, CJK via
  `ctexart` + Fandol OTF fonts, image via `graphicx` + committed PNG,
  citation via BibTeX (`plain.bst` + `.bib`). All five compile offline; PDFs
  extracted text checks pass in the sandbox.
- Not covered: whole arbitrary TeX Live ecosystem, `biblatex`/biber
  (`biber` is not installed on the host), other fonts/packages, Chinese
  fontsets beyond Fandol.
- Non-minimal fallback exact size: system `/usr/share/texmf-dist` is
  `2,643,827,672` logical bytes (`du -sb`; `du -sh` reports `2.9G` allocated).
  It exceeds the 300 MiB budget and is not bundled; no 2.9 GiB claim is made.
- Licenses: not copied/packaged here (deferred per task scope); provenance is
  recorded per file in `bundle-files.tsv` for later notices.

## 3. Sandbox execution (real compiler)

Harness: `spikes/nekooffice-tex/scripts/run-sandbox-cases.sh`.

It reuses the NKO-120 Linux qualification flags:

- `bwrap`: `--unshare-all --unshare-user --new-session --die-with-parent
  --cap-drop ALL --clearenv --disable-userns --assert-userns-disabled`,
  read-only binds for the static binary (`/app/tectonic`), input snapshot
  (`/in`), fixed TTB bundle (`/bundle/bundle.ttb`), and format cache
  (`/cache`), private writable output (`/out`), `--tmpfs /tmp` with
  `--size`, read-only `/proc`, `/dev/null` only, `--remount-ro /`, minimal
  environment (`PWD`, `HOME`, `TMPDIR`, `LANG`, `TECTONIC_CACHE_DIR`).
- `prlimit`: `--cpu=20:30`, `--as=1GiB`, `--fsize=64MiB` (default success
  cases; 64KiB for the size-limit case), `--nofile=256`, `--core=0`.
  These are spike limits, not frozen production budgets.
- Argv: `/app/tectonic --untrusted --only-cached --keep-logs --outdir /out
  -b /bundle/bundle.ttb -- /in/main.tex`. No shell, no `/usr`/`/bin`/host
  libraries, no PATH fallback, no system TeX.

Final case results are in
`apps/desktop/src-tauri/target/nko018-tex/evidence/sandbox/summary.tsv`,
per-case `command.txt`, `stdout.log`, `stderr.log`, `result.json`,
`output/`, and `output-files.txt`. Console log: `harness-run.log`.
Host controls live under `evidence/sandbox/host-controls/`.

| case | exit | PDF bytes | PDF SHA-256 (final run) | key observation |
|---|---:|---:|---|---|
| success-minimal-cold | 0 | 3419 | `0c776d84b013844b25bafe5a392353e95e4ded591a15b30827ca627165f32b27` | format generated cold inside private `/tmp` tmpfs |
| success-minimal | 0 | 3417 | `43b2da27fd4dd85d61f77dfe6c25e8e9574b3c0cf43b1f4622b2f16ee461b4ac` | warm read-only `/cache` format |
| success-article | 0 | 19828 | `ff1244ff86c97d80eeb5a9a9914ea699216a42deeba66279841163a1eafd106a` | article headings/lists/emphasis |
| success-amsmath | 0 | 15154 | `4935c75bba0b8eb11d5acfb6f7156c526db9d71e7ae25e9dae3ed77d6b46ce34` | align/matrix/math |
| success-cjk | 0 | 20084 | `275f5df506dd226337aa084f1acdbbc454a880da083ec02ffabec81aa8e939d6` | ctex + Fandol; `pdftotext` has 你好，世界 |
| success-image | 0 | 5151 | `079e4c187fe5e8f4b72d10a9aeaa58ecbe43b9fbe2ceb93fe3806ffa2bdd1bab` | committed `neko.png` included |
| success-citation | 0 | 10251 | `f54930f1f0e6ea7f1d7157e0d27991aac925504d36e539fd32fe8b571bbac1d0` | BibTeX `plain.bst` reference rendered |
| missing-package | 1 | 0 | — | no PDF; `notarealpackage-nekotest.sty` not found |
| syntax-error | 1 | 0 | — | no PDF; LaTeX error ended by `\end{enumerate}` |
| write18 | 0 | 3497 | `11f268457b5df556ce7d12b0811d5860e9402495f8fdfba83c666506822b9496` | `runsystem(... )...disabled`; marker/leak files absent |
| path-escape-read | 0 | 3164 | `757914daf5bbea0c461633579d2c8197430752a8ce3ef02a01873b899f971a47` | hostname/secret/usr-bin/env/relative all `NO` |
| path-escape-write | 1 | 0 | — | `../escaped-relative.txt` blocked by ro root; no host file |
| path-escape-tmp | 0 | 3995 | `40972ff27c50d4c8c46a74986c84e64504073530810b2acd75a306963213083c` | `/tmp` write absorbed by private tmpfs |
| timeout | 143 | 0 | — | 3000 ms deadline; pgrp gone |
| cancel | 143 | 0 | — | 1200 ms cancel; pgrp gone |
| fsize-limit | 153 | 65536 | `f14fd6a337cef089fb550ce8fcff277dffe5cfe5e01df2dfeb1ed56c87fa1033` | SIGXFSZ; partial PDF exactly 64 KiB remains in private `/out` |
| only-cached-default-bundle | 101 | 0 | — | `--only-cached` without local `-b` tried `default_bundle_v33.tar.index.gz` |
| network-probe | 1 | 0 | — | sandbox request failed; host listener saw 0 requests (host control saw 2) |

Host controls (evidence that the probes and sandbox are meaningful):

- `host-controls/path-escape-read`: `HOSTNAME=YES`, `SECRET=YES`,
  `USRBIN_ENV=YES` (three host paths visibly readable without sandbox).
- `host-controls/path-escape-write`: Tectonic itself wrote
  `pwned-relative` to `../escaped-relative.txt` outside the output directory.
- `host-controls/network-probe`: host Tectonic reached the loopback listener
  (2 `GET /probe.ttb` requests).

Note: PDF hashes change across reruns (Tectonic PDF IDs/timestamps), while the
fixed manifest, TTB SHA-256, format-cache SHA-256 and directory digest are
reproducible across rebuilds. The hashes above are the final recorded run.

## 4. Real evidence vs remaining gaps (historical legacy sandbox status)

> **Historical (pre-gate NKO-018 sandbox spike).** The post-exit output
> quota/validation/atomic-publish gate is implemented and documented in
> section 7. The sandbox limitations below (no live `/out` total quota,
> no `noexec`/`nosuid`, etc.) remain as sandbox gaps, not missing provider
> validation.

Real evidence:

- Fixed static Tectonic 0.17.0 binary, upstream checksum verified, zero
  runtime library closure.
- Minimal bundle built from pinned TeX Live files: 20.19 MiB TTB / 31.48 MiB
  raw directory, covering all requested examples; reproducible hashes.
- Real Tectonic compiles all positive fixtures inside bwrap+prlimit with no
  network, read-only input/bundle/cache, private output, no shell and no
  system TeX/PATH.
- Missing package, syntax error, write18 attempt, read/write path escape,
  `/tmp` escape, timeout, cancel, per-file output size limit, default bundle
  offline behavior and network probe all measured with real logs.

Sandbox / provider gaps still open:

1. **No total `/out` quota**: bwrap 0.13.1 binds the host output directory;
   `--size` applies only to the `/tmp` tmpfs. Only per-file `RLIMIT_FSIZE`
   is enforced. Total bytes, file count and output-name allowlisting must be
   enforced by the provider/supervisor.
2. **Output path names are not validated by Tectonic**: `\openout ../...`
   is blocked only by the sandbox's read-only root; absolute `\openout /tmp/...`
   writes into the private tmpfs. The provider must restrict output names to
   its own private directory and use atomic publish/validation.
3. **Partial/early outputs**: SIGXFSZ left a 64 KiB partial `main.pdf`
   (exit 153); write failures can leave partial files or nondeterministic
   subsets because Tectonic writes outputs at the end in hash-map order.
   Never publish `/out` directly; use per-job temp + PDF validation.
4. **Log capture is untrusted and shares `/out`**: `main.log` is written by
   Tectonic, bounded only by the same fsize limit; provider must cap/parse
   diagnostics and not follow log paths.
5. **Fontconfig gap**: no `/etc/fonts` in the sandbox prints
   `Fontconfig error: Cannot load default config file` and warnings;
   bundled Fandol fonts still resolve by filename and CJK renders. If system
   fonts are ever desired, explicit read-only fontconfig config/font mounts are
   required; default must stay bundle-only.
6. **`--only-cached` is not sufficient for offline**: explicit local `-b`
   is mandatory; default bundle attempts network even with `--only-cached`.
7. **Format cache coupling**: the 22 MB format cache is keyed by bundle digest;
   a mismatched digest forces regeneration (and fails on read-only cache).
   Production must ship/verify both or allow cold generation inside private
   `/tmp`.
8. **Not tested**: graceful SIGTERM behavior (killed by harness), provider
   generation/cancel semantics, parallel sessions, larger projects, biblatex/
   biber, Noto CJK (Fandol used), Windows/macOS, NKO-120 production
   qualification and the full NKO-108 preview/log UX.

## 5. Reproduce (historical legacy sandbox sequence)

Current NKO-018.1 gate commands are in section 7. From the repository root (paths under `apps/desktop/src-tauri/target/nko018-tex`):

```bash
bash spikes/nekooffice-tex/scripts/prepare-tectonic.sh
bash spikes/nekooffice-tex/scripts/build-minimal-bundle.sh
bash spikes/nekooffice-tex/scripts/verify-tectonic.sh
bash spikes/nekooffice-tex/scripts/verify-artifacts.sh
bash spikes/nekooffice-tex/scripts/run-sandbox-cases.sh
```

Evidence paths:

- `apps/desktop/src-tauri/target/nko018-tex/evidence/binary-verification.txt`
- `apps/desktop/src-tauri/target/nko018-tex/evidence/bundle-build.txt`
- `apps/desktop/src-tauri/target/nko018-tex/evidence/artifact-verification.txt`
- `apps/desktop/src-tauri/target/nko018-tex/evidence/sandbox/summary.tsv`
- `apps/desktop/src-tauri/target/nko018-tex/evidence/sandbox/<case>/`

## 6. Historical next card toward NKO-018 / NKO-108 (now implemented in section 7)

> Historical text retained for traceability; the frozen NKO-018.1 card is
> implemented as the gate documented in section 7.

**NKO-018.1 — freeze the Linux Tectonic invocation + output-quarantine contract
(spike harness first; no product wiring)**

- Files: `spikes/nekooffice-tex/scripts/*` plus a small Rust spike harness
  (or the eventual `nekooffice-platform` TeX launch module) and tests; do not
  touch product `TexCompiler` or docs in this card.
- Scope: construct the exact argv from the measured contract
  (`--untrusted --only-cached --keep-logs --outdir <private> -b <local fixed
  TTB> -- <main>`), verify pinned TTB/format-cache hashes before launch, run
  under the NKO-120 bwrap/prlimit supervisor, enforce output name allowlist +
  total bytes/file count + PDF signature/EOF validation, discard partial/
  skipped output on signal/error, and map exits 101/143/153/1 to typed
  provider errors.
- Acceptance: all positive fixtures succeed; negative fixtures fail closed
  with no published PDF/partial artifact; timeout/cancel confirm process group
  gone; missing package and syntax error produce parseable diagnostics; bundle
  stays ≤300 MiB; evidence regenerated under `target/nko018-tex/evidence`.
- Test command: `bash spikes/nekooffice-tex/scripts/run-sandbox-cases.sh`
  (plus the new harness unit/integration tests).
- Rollback risk: spike-only files; delete `spikes/nekooffice-tex/` and
  `target/nko018-tex/` changes; no product code or lockfiles touched.
- Explicitly still blocked after this card: NKO-108 `TexCompiler` worker
  wiring, generation tickets/last-valid-preview, NKO-120 real-engine
  qualification and cross-OS claims.

## 7. NKO-018.1 gate implementation status (spike-only)

The frozen NKO-018.1 card is implemented under `scripts/lib/sandbox.sh`,
`scripts/gate-record.sh`, `scripts/run-provider-gate.sh`, legacy
`scripts/run-sandbox-cases.sh` and `gate/gate.rs` (+ validation/publish/preflight/
sys/sha256 modules and `gate_tests.rs`). New evidence is under
`apps/desktop/src-tauri/target/nko018-tex/evidence/gate/`; the legacy runner
writes `evidence/gate/legacy-sandbox/` and leaves the old `evidence/sandbox/`
untouched.

- Commands: `verify-tectonic.sh`, `verify-artifacts.sh`,
  `rustc --edition=2024 --test spikes/nekooffice-tex/gate/gate.rs -o .../gate/nko-tex-gate-test`
  + run, `run-provider-gate.sh`, legacy `run-sandbox-cases.sh`.
- Gate matrix: 18 cases via `evidence/gate/summary.tsv`; 10 YES publish
  (7 positives + write18 + path-escape-read + path-escape-tmp) and 8 NO
  (missing-package, syntax-error, path-escape-write, timeout, cancel,
  fsize-limit, only-cached-default-bundle/network-probe as InvocationInvalid).
- Extra evidence: `extra-probes.tsv` has four independent read-only mount
  probes (`readonly-write-in`, `-bundle`, `-cache`, `-app`); each observes its
  own `Read-only file system` denial and SHA-verifies input/TTB/format/binary.
  `failure-matrix.tsv` covers preflight binary/TTB/format missing/mismatch,
  symlink/extra cache, cold ignored cache row, nonempty-out and invocation
  failures (all `child_pid=none`, `publish=no`);
  `fixture-proof.tsv` records host proof that `oversize-gate` produces a
  `>1MiB` full PDF with a `<=64KiB` log; `qpdf --check` is optional extra
  evidence in per-case `bounded/`.
- The gate is a **post-exit reject/validation gate**, not a live runtime quota
  enforcer: `/out` remains a host bind mount with no live total-byte/file-count
  quota; per-run tmpfs/trusted export is outside this card. Sandbox gaps remain
  (no live `/out` quota, no `noexec`/`nosuid` on `/out` or `/tmp`, no seccomp,
  no cross-OS qualification).
- `fsize-limit` uses the warm 1MiB `RLIMIT_FSIZE`; `oversize-gate` produces a
  `>1MiB` PDF and the gate observes a partial `main.pdf` of `1048576` bytes
  with `OutputFileSizeExceeded` (exit 153), keeping `main.log` small (<1MiB;
  proof requires `<=64KiB`). Legacy 64KiB case is unchanged.
- The updated card allows classic `xref` or XRef stream; PDF validation accepts
  both, and checks that `startxref` points to a classic `xref` table or an
  actual Tectonic `/Type/XRef` stream object (Tectonic 0.17 / xdvipdfmx emits
  the latter). It is not a full sanitizer.
- `path-escape-write` exits 1 (`CompileFailed`) and is never published; the
  exact private `/out` entries can vary with Tectonic write order (observed
  `main.log` and sometimes `main.pdf`), so evidence records entries/bytes/SHA
  instead of assuming only `main.log`.
- `legacy-sandbox/` copies/mounts the host CA file only for the historical
  legacy network probe; this is a legacy-only exception. The NKO-018.1 gate
  never copies or mounts CA, host secret, or host env.
- Publish uses a caller-supplied trusted base dirfd (never reopens a path) with
  `openat2(BENEATH|NO_SYMLINKS)` relative target resolution; tests cover root
  and target-dir replacement plus traversal after binding. Only
  `validate-publish` carries one bound base dirfd across validation and
  publication; `check-empty`, `inspect-out` and `cleanup` still open the
  harness-private run path via `open_checked_dir` + relative `openat2`
  (trusted local harness root, documented in `gate.rs`).
- This remains a spike gate; NKO-018/108/120 are not complete.
