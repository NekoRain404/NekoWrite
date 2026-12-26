# NKO-104/105 agent-client-protocol 2.1.0 vendor-probe

Status: **spike only / dependency-approval material** — does **not** implement or complete NKO-104/105.
No product code, `docs/`, `AGENTS.md`, root `Cargo.toml`/`Cargo.lock`, `apps/`, `crates/`, old
`apps/desktop`, or other spikes were modified; no commit; no licence decision.

## Fixed inputs

| input | value |
|---|---|
| SDK version | `agent-client-protocol = "=2.1.0"` (old runtime pin; checksum `6395d81d91fd2ee93f48ea31cfc511356e75b9061ca0389cefd0308507cc11ba`) |
| old runtime manifest | `apps/desktop/src-tauri/Cargo.toml`: `agent-client-protocol = { version = "=2.1.0", features = ["unstable"] }`, `serde` derive, `serde_json`, `tokio` full |
| probe deps | `agent-client-protocol = { version = "=2.1.0", features = ["unstable"] }`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `tokio = { version = "1", features = ["full"] }` |
| schema crate | `agent-client-protocol-schema = 1.7.0` (exact `=1.7.0` from SDK manifest) |
| derive crate | fresh resolve picked `agent-client-protocol-derive 2.2.0` (caret `2.1.0`); old app lock had `2.1.0` |
| root lock snapshot | sha256 `6581c40229159c5f6a941d308d4e45207f8164199898c875582ba8c50a0f7355`, 470 packages, mtime 2026-12-26 15:08:28 +0800; copied read-only at 2026-12-26T07:55:13Z |
| old app lock | `apps/desktop/src-tauri/Cargo.lock` sha256 `6cef800158cc20cf3f55750a3259568aff3596d616f10c749d5b6b90c9bfcbff`, 639 packages |

Root `Cargo.lock`/`Cargo.toml` were concurrently changing during this task; all deltas below use the
recorded snapshot (`evidence/root-Cargo.lock.snapshot`). Root was re-read after the probe and matched
that snapshot.

## Result

- `agent-client-protocol = "=2.1.0"` and its dependency closure **vendor and cold-build offline**
  with exit 0.
- Probe lock: **151 packages** = **150 registry** + **1 path** (probe) + **0 git**.
- Vendor tree (`vendor/registry/`, 150 crate dirs from `cargo vendor --respect-source-config --locked`):
  **7,840 files, 116,291,264 bytes (~110.9 MiB; `du -sh` 132M), 0 symlinks**, 277 licence/notice files.
- Repo-local cache (`references/nekooffice/.spike-agent-acp/cargo-home`): 150 `.crate` files,
  19,656,137 bytes; every SHA-256 matches the lock (`evidence/probe-lock-registry.tsv`).
- Cold build with a fresh empty repo-local `CARGO_HOME` + fresh target
  (`apps/desktop/src-tauri/target/nko-agent-acp-vendor-cold`) and `.cargo/config.toml` pointing at
  `vendor/registry` + `[net] offline = true`: `cargo build --locked --offline` **exit 0, 11.81s**
  (debug). The cold `CARGO_HOME` stayed a 60K Cargo skeleton (no crate downloads).
- `cargo metadata --locked --offline` exit 0: 151 packages, 1 path package, manifest inside the
  spike; `rg` for `references/nekooffice|/home/nekorain` over `Cargo.toml Cargo.lock .cargo src vendor`
  exits 1 (0 matches).
- Probe (`evidence/vendor-cold-probe-run.log`): links ACP 2.1.0 and runs an in-memory
  `Channel::duplex()` client/agent session — `initialize` → `session/new` (select + boolean
  configOptions) → typed `session/set_config_option` (`ValueId` and `boolean`) → `session/prompt`
  (two `session/update` notifications) → reverse `session/request_permission` answered once →
  `session/cancel`. No child process, network, or filesystem writes.

```
types: init/new-session/config/permission/prompt/notification/cancel roundtrip ok
typed-config: select={"sessionId":"sess-1","configId":"mode","value":"fast"} boolean={"sessionId":"sess-1","configId":"yolo","type":"boolean","value":true}
roundtrip: initialize=1 session=sess-1 config_options=2 select_set=ok toggle_set=ok prompt=end_turn
roundtrip: notifications=2 permission=selected(allow-once) cancel_notifications=1
agent-client-protocol 2.1.0 vendor probe passed
```

`unstable` reproduces the old runtime manifest's feature flag; in the SDK manifest it only toggles
schema `cfg` fields and adds no packages. The probe source itself uses only stable ACP v1 API.

## Layout

- `Cargo.toml` — minimal probe package with the four direct deps above; standalone `[workspace]`.
- `Cargo.lock` — resolved via rsproxy sparse mirror; sha256 `51661d424fe223e1f009069407c04f0a941d6fd7d2f51992f6fc52a930f8842c`.
- `.cargo/config.toml` — `crates.io` replaced by directory source `vendor/registry`; `[net] offline = true`.
- `vendor/registry/<crate>/` — 150 crates from `cargo vendor --respect-source-config --locked`,
  each with Cargo's `.cargo-checksum.json`; unmodified upstream crate files.
- `src/main.rs` — type round-trips + in-memory ACP session probe.
- `scripts/analyze_probe.py` — deterministic evidence generator (lock/cache/root/old-lock/licence TSVs).
- `evidence/` — logs, timings, hashes, licence lists, dependency trees, root-lock snapshot, TSVs.

## Commands / exit codes

Run from `spikes/nekooffice-agent-acp/vendor-probe` unless noted, with
`CARGO_HOME=$REPO/references/nekooffice/.spike-agent-acp/cargo-home` (rsproxy sparse mirror),
`CARGO_TARGET_DIR=$REPO/apps/desktop/src-tauri/target/nko-agent-acp-vendor-probe`, `CARGO_INCREMENTAL=0`.
Full record: `evidence/vendor-commands.txt`.

| step | command | exit | result |
|---|---|---:|---|
| lock | `cargo generate-lockfile` (rsproxy online) | 0 | 150 registry + probe path; `evidence/generate-lockfile.log` |
| fetch | `cargo fetch --locked` (rsproxy online) | 0 | 150 crates cached in repo-local Cargo home |
| vendor | `cargo vendor --respect-source-config --locked --manifest-path Cargo.toml vendor/registry` | 0 | 150 crate dirs; `evidence/vendor-respect-source.log` |
| metadata | `cargo metadata --locked --offline --format-version 1` (empty cold `CARGO_HOME`) | 0 | 151 packages; 1 path package inside spike |
| warm build | `cargo build --locked --offline` | 0 | 1.09s / 1.10s; `evidence/build.log`, `build-locked-after-vendor.log` |
| cold build | empty cold `CARGO_HOME` + `CARGO_TARGET_DIR=.../nko-agent-acp-vendor-cold`; `cargo build --locked --offline` | 0 | 11.81s; `evidence/vendor-cold-build.log` |
| cold run | cold-target probe binary | 0 | 4ms; `evidence/vendor-cold-probe-run.log` |
| trees | `cargo tree --locked --offline -e normal` / `-e features` | 0 | `evidence/dependency-tree.txt`, `dependency-features.txt` |
| analysis | `python3 scripts/analyze_probe.py` | 0 | TSVs/summaries in `evidence/` |
| hashes | `find vendor -type f ... sha256sum > evidence/vendor-files.sha256` | 0 | 7,840 entries; manifest sha256 `94a801b48ce7f13e5072b7ca7caa474dddabff70f9d0635ff367a5cb29a37ad2` |
| self-contained | `rg -n "references/nekooffice\|/home/nekorain" Cargo.toml Cargo.lock .cargo src vendor` | 1 | 0 matches (rg exit 1 = no matches) |

## Closure / lock findings

- Duplicate crate names inside the probe lock (11): `hashbrown 0.12.3/0.17.2`, `indexmap 1.9.3/2.15.0`,
  `jiff 0.2.46/1.1.1`, `jiff-core`, `jiff-static`, `jiff-tzdb`, `jiff-tzdb-platform`,
  `schemars 0.9.0/1.2.3`, `syn 2.0.119/3.0.10`, `windows-link 0.101.0/0.2.1`,
  `windows-sys 0.101.0/0.61.2`. Cargo vendor keeps both (`schemars` + `schemars-0.9.0`, etc.).
- Compared with current root `Cargo.lock` snapshot (470 packages):
  - **71** registry packages already exist at the same name+version;
  - **79** new name+version pairs: **64 new names** + **15 same-name different-version**
    (`cc 1.16.0` vs root 1.15.0, `getrandom 0.4.4` vs 0.2.17/0.3.4/0.4.3, `hashbrown 0.12.3` vs
    0.17.2, `indexmap 1.9.3` vs 2.15.0, `jiff`/`jiff-core`/`jiff-static 0.2.46 vs 1.1.1`,
    `js-sys`/`wasm-bindgen* 0.3.108/0.2.131`, `proc-macro2 1.0.109`, `r-efi 7.2.0`, `rustix 1.1.7` vs 1.1.6).
  - Full table: `evidence/root-lock-additions.tsv`; all 150 probe registry rows with status:
    `evidence/root-lock-overlap.tsv`; summary: `evidence/root-lock-additions-summary.txt`.
  - Root lock was not modified; a standalone-lock merge would add up to 79 registry entries plus the
    future path crate. A root merge that keeps existing compatible root versions may add fewer
    parallel versions, but 64 names are absent from root.
- Compared with the old app lock's ACP closure (145 registry packages from the 639-package lock):
  **67 same name+version**, **76 same-name different-version**, **7 new** (`bytes`, `foldhash`, `mio`,
  `socket2`, `tokio`, `tokio-macros`, `wasi` — the `tokio full` runtime deps), **78 old-only**.
  Fresh resolution moved `agent-client-protocol-derive` 2.1.0 → 2.2.0 and upgraded most transitive
  versions (e.g. serde 1.0.229 → 1.0.230; the old 1.0.229 is yanked). Tables: `evidence/old-app-lock-overlap.tsv`,
  `old-app-lock-only.tsv`, `old-app-lock-comparison-summary.txt`.

## Licences recorded (not judged)

- `evidence/vendor-licenses.txt`: 277 files matching `LICENSE*`, `LICENCE*`, `COPYING*`, `NOTICE*`,
  `SOURCE.json`, `ATTRIBUTION*` under `vendor/`.
- `evidence/vendor-license-metadata.tsv`: Cargo `license` field for all 150 vendored crates
  (majority MIT/Apache-2.0 variants; one records `MIT OR Apache-2.0 OR LGPL-2.1-or-later`).
- No licence conclusion is drawn; per project decision, licence handling is deferred.

## Limits / risks / recommendations

- **Size**: vendor is 116.3 MB / 132M `du` (7,840 files), larger than the earlier pdf/wordcraft
  probes; if a budget threshold applies, this needs reviewer attention.
- **Version drift**: the fresh lock is not the old app lock — `agent-client-protocol-derive` is 2.2.0
  and 76 packages differ in version. If the approval wants the old runtime's exact closure, seed from
  the old lock or pin `agent-client-protocol-derive = "=2.1.0"` (and consider pinning `tokio 1.55.0`,
  `serde 1.0.230`, etc. to root's existing versions to avoid parallel versions).
- **Root lock concurrency**: root `Cargo.toml`/`Cargo.lock` were dirty/changing (Writer work);
  re-check the snapshot sha before integration. Root was not touched here.
- **Scope**: the probe is an in-memory channel session only. It does not validate stdio process
  framing, timeouts, bounded readers, cancellation, process supervision, the test-fixture harness, or
  any NKO-120 isolation/qualification; those remain NKO-104/105 implementation work.
- **Probe manifest**: `tokio = "full"` mirrors the old runtime manifest; a narrower feature set for
  `nekooffice-agent` could reduce the closure. The old app manifest also declares
  `tokio-util = { version = "0.7", default-features = false, features = ["rt"] }`; it is not in the
  frozen card's proposed list or this probe closure (root snapshot has no `tokio-util`). If the new
  crate adopts `CancellationToken`, add `tokio-util` to the approval. Dev-dependencies of vendored
  crates are present in the vendor tree but not built; only the probe binary was built (debug, not
  release).
- `.cargo/config.toml` is discovered when running from the spike directory; a `--manifest-path`
  invocation from the repo root needs `--config` or `cd`.
- `scripts/analyze_probe.py` reads the repo-local cache and evidence snapshot for reporting only; it
  is not a build input.
- Vendor files are spike-local/untracked; adoption needs a product-owned vendor path and a root lock
  merge by the integration owner after dependency approval.
