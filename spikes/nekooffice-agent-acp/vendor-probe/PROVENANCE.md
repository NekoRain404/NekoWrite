# Provenance — NKO-104/105 agent-client-protocol vendor-probe

Recorded 2026-12-26 for `spikes/nekooffice-agent-acp/vendor-probe`. This file records source
provenance, checksums and manifest inventory; it does not make a licence decision.

## Base / working tree

- Repository base commit: `8346067eedb4962f9437cb077057ee64236c6aa4` (`main`).
- The working tree already had unrelated concurrent changes (`Cargo.toml`/`Cargo.lock` and
  Writer work). This spike only created files under `spikes/nekooffice-agent-acp/`,
  `references/nekooffice/.spike-agent-acp/` (ignored reference cache) and the two ignored target
  directories under `apps/desktop/src-tauri/target/`. Nothing was committed.
- Other spikes, `references/nekooffice/*` reference checkouts and the old app were read only.

## Dependency sources

All crates come from crates.io through the repo-local rsproxy sparse mirror
(`references/nekooffice/.spike-agent-acp/cargo-home`, config at its `config.toml`:
`replace-with = "rsproxy-sparse"`, `registry = "sparse+https://rsproxy.cn/index/"`). The host
`~/.cargo` was not written.

| crate | version | checksum |
|---|---|---|
| `agent-client-protocol` | `2.1.0` | `6395d81d91fd2ee93f48ea31cfc511356e75b9061ca0389cefd0308507cc11ba` |
| `agent-client-protocol-schema` | `1.7.0` | `ca98360c7bb8cc97d7acd49e2a8a851c3f7bee6b2f0535036d8ab86b5fcd223d` |
| `agent-client-protocol-derive` | `2.2.0` (fresh caret resolve; old app lock had 2.1.0) | `f4893bfb11e0e193aa5a64611a126ee87567acb1879556519c902722899229de` |

- `agent-client-protocol = "=2.1.0"` is exact-pinned; its manifest pins
  `agent-client-protocol-schema = "=1.7.0"`, but `agent-client-protocol-derive = "2.1.0"` is a
  caret requirement and resolved to 2.2.0. `cargo generate-lockfile` output noted
  `agent-client-protocol v2.1.0 (available: v2.2.0)` and `agent-client-protocol-schema v1.7.0
  (available: v1.26.1)`; both were held by the pinned requirement.
- Old runtime evidence (read only): `apps/desktop/src-tauri/Cargo.toml` lines 15–18 and 42 declare
  `serde` derive, `serde_json`, `tokio` full, `agent-client-protocol = { version = "=2.1.0",
  features = ["unstable"] }`; `apps/desktop/src-tauri/Cargo.lock` sha256
  `6cef800158cc20cf3f55750a3259568aff3596d616f10c749d5b6b90c9bfcbff` had ACP 2.1.0, schema 1.7.0,
  derive 2.1.0.
- Probe lock: 151 packages (150 registry + 1 path `nekooffice-agent-acp-vendor-probe`), 0 git
  sources. Every registry checksum is recorded in `evidence/probe-lock-registry.tsv`; cached
  `.crate` files total 19,656,137 bytes and all 150 SHA-256 values match the lock.
- `evidence/probe-lock-registry.tsv` columns: name, version, checksum, cached crate bytes,
  cached SHA-256 match.

## Probe manifest / lock / config

No vendored crate was modified; `vendor/registry/` is the unmodified output of
`cargo vendor --respect-source-config --locked` (each crate keeps Cargo's `.cargo-checksum.json`).
Crates with the same name at two versions were placed by Cargo in `name` and `name-<version>`
directories (e.g. `schemars` + `schemars-0.9.0`, `jiff` + `jiff-0.2.46`).

| file | sha256 |
|---|---|
| `Cargo.toml` | `a96aab186d44422d3efdd5fefd90454b447836587db81cf88c208fc4e27ae2c3` |
| `Cargo.lock` | `51661d424fe223e1f009069407c04f0a941d6fd7d2f51992f6fc52a930f8842c` |
| `.cargo/config.toml` | `ec626c6da1d9d6d517e8803634ad985e0885a44d8310dfd141f3febc39a443b9` |
| `src/main.rs` | `40057c1ed7525129f08b5733a598e16d3a3b853d88bf147e5232acc6e4049ed1` |
| `scripts/analyze_probe.py` | `099304848b5233e4cc9619894341b675d0d644aa5ade03df7176f5dd2a848363` |

`.cargo/config.toml` replaces `crates.io` with directory source `vendor/registry` and sets
`[net] offline = true`. During lock generation/fetching, source replacement came from the
repo-local Cargo home's `config.toml`.

## Root lock snapshot

- Read-only snapshot copied to `evidence/root-Cargo.lock.snapshot` at 2026-12-26T07:55:13Z.
- Root `Cargo.lock` sha256 `6581c40229159c5f6a941d308d4e45207f8164199898c875582ba8c50a0f7355`,
  mtime `2026-12-26 15:08:28.946538998 +0800`, 470 packages; root `Cargo.toml` sha256
  `9c4385fa4a2e8e5fbabe8981c9cc98dff0ac60dbd1a9d13572b41ebfdfdf79fb`.
- Re-read after the probe completed: unchanged (`evidence/root-snapshot.txt`).

## Vendor inventory

- `vendor/registry/`: 150 crate directories (matching the 150 registry lock entries).
- Whole `vendor/` tree: 7,840 files, 116,291,264 bytes (~110.9 MiB; `du -sh` 132M), 0 symlinks,
  1,756 directories (`evidence/vendor-size.txt`).
- Per-file SHA-256 manifest: `evidence/vendor-files.sha256` (7,840 sorted entries); its own
  SHA-256 is `94a801b48ce7f13e5072b7ca7caa474dddabff70f9d0635ff367a5cb29a37ad2`.
- Licence/notice inventory: `evidence/vendor-licenses.txt` (277 files matching `LICENSE*`,
  `LICENCE*`, `COPYING*`, `NOTICE*`, `SOURCE.json`, `ATTRIBUTION*`).
- Cargo `license` metadata for all 150 vendored crates: `evidence/vendor-license-metadata.tsv`
  (no licence judgement).
- No `references/` path appears in `Cargo.toml`, `Cargo.lock`, `.cargo/`, `src/` or `vendor/`
  (`evidence/self-contained-rg.txt`, rg exit 1); `cargo metadata --locked --offline` reports one
  path package, whose manifest is inside this spike (`evidence/self-contained-check.txt`).

## Cold build evidence

- Empty cold `CARGO_HOME`: `references/nekooffice/.spike-agent-acp/vendor-cold-cargo-home`
  (only Cargo's 60K registry skeleton after the build; no `.crate` downloads).
- Cold target: `apps/desktop/src-tauri/target/nko-agent-acp-vendor-cold`.
- `cargo build --locked --offline` exit 0, 11.81s (`evidence/vendor-cold-build.log`); cold binary
  run exit 0, 4ms (`evidence/vendor-cold-probe-run.log`).
- Warm repo-local build exit 0, 1.09s / 1.10s (`evidence/build.log`,
  `evidence/build-locked-after-vendor.log`, `evidence/build-time.txt`).
- `cargo metadata --locked --offline` exit 0 (`evidence/cargo-metadata-offline.json`);
  dependency trees: `evidence/dependency-tree.txt`, `evidence/dependency-features.txt`.
- Full command/result record: `evidence/vendor-commands.txt`.
