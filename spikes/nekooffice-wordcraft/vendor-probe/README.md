# NKO-401-W0 vendored dependency feasibility probe

Status: **spike only** — W0-T0 approval material. No product code, docs, root `Cargo.toml`/`Cargo.lock`
changes; no commit; no license decisions. W0-T0 still needs primary-reviewer approval.

## Fixed upstream revisions

| source | revision |
|---|---|
| Wordcraft (`github.com/storytold/wordcraft`) | `03aa92e062aef3b340476a6aca43a7f24d775e37` |
| craft-libs (`github.com/storytold/craft-libs`) | `c09cc994ba803972cbf7ae7f0c911035a6f43ce4` |
| craft-i18n | `02f5956811881daad9ea25c87501671b1e140a97` (checked; **0 packages in this codec closure**) |

The archive was extracted with `git archive` from those exact commits; full tree hashes and
file SHA-256 inventory are in `evidence/vendor-closure.tsv` and `evidence/vendor-files.sha256`.
No git metadata or reference worktree was modified.

## Layout

- `vendor/wordcraft/crates/{doc,docx,formats,geom}` — 4 selected Wordcraft crates + license files
- `vendor/craft-libs/crates/<30 crates>` — transitive craft-libs closure + `vendor/bzip2-rs`
  (path-only optional dependency required to parse `craft-zip`'s manifest; not in lock / not built)
  + license/attribution files and `licenses/`
- `probe/` — minimal read-only codec probe crate
- `fixtures/` — `tdf108806.docx` (1315B) and `space.odt` (3839B), copied from the existing
  Wordcraft spike samples with LO-core provenance recorded in `PROVENANCE.md`
- `scripts/prepare_vendor.py` — deterministic manifest preparation (SHA-256 recorded in PROVENANCE)
- `manifest-diff/` — upstream vs vendored root/crate manifest diffs, lock diff, change lists
- `evidence/` — logs, timings, checksum/cache/edge inventories, root-lock snapshot

## Closure size / composition

- Build-source closure: **35 dirs** (4 wordcraft + 30 craft-libs + optional bzip2-rs),
  **1170 files, 24,055,366 bytes (~23.0 MiB)**
- `vendor/` including preserved LICENSE/ATTRIBUTION/NOTICE and `licenses/`:
  **1212 files, 24,448,679 bytes (~23.3 MiB)** (du 27M)
- `Cargo.lock` in this workspace: **168 registry packages** (all cached, 16,113,806 `.crate`
  bytes; every SHA-256 matches the lock), **35 path packages** (34 vendored + probe),
  **0 git sources**
- Compared with the pinned Wordcraft `Cargo.lock`: no new registry package versions; 570
  unrelated registry packages pruned (full diff `manifest-diff/Cargo.lock.diff`)
- Fresh dev build target: 1.9G under ignored
  `apps/desktop/src-tauri/target/nekooffice-wordcraft-vendor-probe`
- Build time (fresh target, locked offline): **14,516 ms** (`Finished dev profile in 14.50s`;
  an earlier fresh-target run with cold OS page cache took 39.1s)
- Probe run time (after build): 1,357 ms including 0.04s cargo check

## Commands / exit codes

Run from `spikes/nekooffice-wordcraft/vendor-probe` with
`CARGO_HOME=$REPO/references/nekooffice/.spike-wordcraft/cargo-home`,
`CARGO_TARGET_DIR=$REPO/apps/desktop/src-tauri/target/nekooffice-wordcraft-vendor-probe`,
`CARGO_INCREMENTAL=0`:

| command | exit | evidence |
|---|---:|---|
| `git -C references/nekooffice/wordcraft archive 03aa92e... crates/doc crates/docx crates/formats crates/geom LICENSE-* NOTICE ATTRIBUTION.md \| tar -x -C vendor/wordcraft` | 0 | extraction |
| `git -C references/nekooffice/craft-libs archive c09cc994... <30 crates> vendor/bzip2-rs LICENSE-* NOTICE ATTRIBUTION.md licenses \| tar -x -C vendor/craft-libs` | 0 | extraction |
| `python3 scripts/prepare_vendor.py` | 0 | manifest rewrite |
| `cargo fetch --locked --manifest-path Cargo.toml` (rsproxy mirror) | 0 | `evidence/cache-populated.txt` |
| `cargo fetch --locked --offline --manifest-path Cargo.toml` | 0 | `evidence/cargo-fetch-offline.log` |
| `cargo metadata --locked --offline --manifest-path Cargo.toml` | 0 | `evidence/cargo-metadata-offline.log` |
| `cargo build --locked --offline --manifest-path Cargo.toml -p nekooffice-wordcraft-vendor-probe` | 0 | `evidence/build.log`, `evidence/build-time.txt` |
| `cargo run --locked --offline --manifest-path probe/Cargo.toml` | 0 | `evidence/probe-run.log`, `evidence/probe-time.txt` |
| `cargo build --locked --offline --manifest-path Cargo.toml -p nekooffice-wordcraft-vendor-probe` (warm) | 0 | `evidence/build-locked-after-fetch.log` |

Initial `cargo metadata --offline` before cache population exited 101 on a missing lock-only crate
(`crunchy 0.2.4`); see `evidence/cargo-metadata-offline-initial-missing.log`. 18 such lock-only
platform/optional crates were then fetched once from the rsproxy mirror (list in
`evidence/cache-populated.txt`); all 168 registry lock entries are now cached and verified.

### Probe output (`evidence/probe-run.log`)

```
docx: bytes=1315 is_encrypted=false text_chars=78 preview="First part of a line (before CRLF). Second part of the same "
encrypted-docx: bytes=6656 is_encrypted=true decrypt_ok=true wrong_password_error=true
odt: bytes=3839 is_encrypted_by_docx_probe=false text_chars=1539 preview="According the ODF 1.2 specification, consecutive whitespace "
malformed: rejected without panic
vendor codec probe passed
```

The probe exercises only the read-only codec interface requested: DOCX/ODT import → plain text,
DOCX `is_encrypted`, encrypted DOCX decrypt, wrong-password error, malformed rejection. Hidden
text/table-style formatting/editor-facing interfaces are intentionally not implemented.

## Manifest rewrites (all recorded in `manifest-diff/`)

- **Wordcraft root** (`vendor/wordcraft/Cargo.toml`): trimmed to the 4 selected members and the
  33 workspace dependency entries they use; craft-libs `git` deps rewritten to relative `<path>`
  dependencies (`../craft-libs/crates/<crate>`); unused workspace entries and `[patch.crates-io]`
  removed. Diff: `manifest-diff/wordcraft-Cargo.toml.diff`.
- **craft-libs root** (`vendor/craft-libs/Cargo.toml`): trimmed to the 30 selected members and
  the 32 workspace dependency entries they use; `[patch.crates-io]` removed (no selected crate
  uses its patched crates). Diff: `manifest-diff/craft-libs-Cargo.toml.diff`.
- **Crate manifests**:
  - 3 Wordcraft + 25 craft-libs manifests had `[dev-dependencies]` stripped (6 manifests
    unchanged; list `manifest-diff/unchanged-crate-manifests.txt`);
  - `craft-image-codecs` additionally had unused optional workspace deps `craft-heif`,
    `craft-jxl`, `craft-video` removed and feature names `heif`/`jxl`/`avif-decode` set to `[]`
    (they stay off; avoids pulling uncached/optional codec closures);
  - **no `.rs` source files modified**.
  - Diffs: `manifest-diff/wordcraft-crates.manifests.diff`,
    `manifest-diff/craft-libs-crates.manifests.diff`, per-repo changed lists.
- `manifest-diff/Cargo.lock.diff`: vendored lock vs pinned Wordcraft lock.

## Offline cache requirements

- Existing repo-local cache: `references/nekooffice/.spike-wordcraft/cargo-home` (rsproxy sparse
  mirror configured in its `config.toml`).
- Vendor lock has **no git dependencies**, so no git fetch/checkout is required for this closure.
- All 168 registry crates in the lock are cached; SHA-256 all match lock entries
  (`evidence/vendor-lock-registry.tsv`). No new registry packages vs pinned Wordcraft lock.
- `craft-i18n` at `02f5956` is **not in this closure** (no `craft-i18n` package, no
  `CRAFT_I18N_DIR` use in the selected crates); its rev remains fixed for later proofing work.

## W0-T0 integration checklist (needs primary review before writing root manifests)

1. **Vendor whitelist**: copy `vendor/wordcraft/{crates/doc,crates/docx,crates/formats,crates/geom,LICENSE-APACHE,LICENSE-MIT,NOTICE,ATTRIBUTION.md}`
   and `vendor/craft-libs/{crates/<30>,vendor/bzip2-rs,LICENSE-APACHE,LICENSE-MIT,NOTICE,ATTRIBUTION.md,licenses/}`.
   Size estimate: 24.4 MB / 1212 files (source closure 24.1 MB / 1170 files).
   License files are preserved; no license decision is made here.
2. **Root `Cargo.toml` local edges**:
   - Root workspace currently has `exclude = ["spikes", "references"]`; vendor must not live
     under an excluded path, or the root must explicitly reference it. This spike uses a small
     `exclude = ["vendor"]` + path-dependency pattern.
   - Direct product edges needed for this codec scope: `wordcraft-doc`, `wordcraft-docx`,
     `wordcraft-formats` (86 internal vendor edges + 3 probe direct edges are listed in
     `evidence/local-package-edges.tsv`).
   - 34 local vendor packages (+ optional bzip2-rs if `craft-zip/lenient-bzip2` is enabled).
   - Whitelist/size table: `evidence/vendor-whitelist.tsv` (1212 files / 24,448,679 bytes).
3. **Root `Cargo.lock`**:
   - Add 34 local path package entries plus the registry closure; against current root
     `Cargo.lock` snapshot `sha256=9bdee0afcc5472ccf79049c7c37d7a88405d7dc5e28a3c3f476f75caa9e4c8ee`
     **92 registry packages** are absent (`evidence/root-lock-new-registry.tsv`); all 92 are
     already cached. Root `Cargo.lock` is currently dirty/changing due other work — recheck
     snapshot before W0-T0.
   - No new registry package beyond the pinned Wordcraft lock; no git source entries.
4. **Offline build/cache gate**: run with repo-local `CARGO_HOME` and `--locked --offline`;
   vendor lock resolves fully from cache (verified). `cargo fetch --offline` succeeds after the
   18 lock-only crates listed in `evidence/cache-populated.txt` are in cache.
5. **Open blockers / review items**:
   - Dev-dependencies were stripped from vendored manifests; vendored crate tests cannot run
     without restoring/vendoring them (out of scope for read-only codec probe). Reviewer must
     accept this manifest diff or request a test-capable vendor set.
   - Optional `craft-image-codecs` heif/jxl/video deps were removed and their features emptied;
     if a product path later enables image decode features, this closure must be extended and
     cached.
   - Root workspace merge/lock conflicts and product Cargo.toml edges are not applied here.
   - Probe covers only DOCX/ODT plain text + encryption detection; no hidden text/table style
     interface, no editor/format gate, no application readback.
   - `craft-i18n`/proofing crates are not in this closure.

No NekoWite_win/node_modules/target/release/test-results/.worktrees scans were performed; no
residual processes; no root/product/doc files changed; no commit.
