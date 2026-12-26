# NKO-018 / NKO-120 TeX worker hardening qualification (spike evidence)

**Model:** Opus 5 (`claude-opus-5[500k]`)

This spike advances the NKO-018 / NKO-108 TeX provider blocker on Linux by
running the real fixed Tectonic gate under the hardened NKO-120 LOK-style
supervisor and classic BPF seccomp filter. It is **not** completion of
NKO-018, NKO-108 or NKO-120: there is no product `TexCompiler` wiring, no
generation-ticket/preview integration, no production platform adapter, no
Windows/macOS evidence, and no media-decoding/ACP/LOK re-qualification.

All new files are under `spikes/nekooffice-tex/hardening/**` and the ignored
`apps/desktop/src-tauri/target/nko018-tex/hardening/**`. Existing gate
sources/scripts/fixtures and old evidence were not modified.

## 1. Environment and fixed artifacts

- Host: Linux `7.3.9-zen1-1-zen` x86_64, uid/gid 1000,
  `kernel.unprivileged_userns_clone=1`, bwrap `0.13.1`,
  prlimit util-linux `2.42.4`, `rustc 1.100.1`, qpdf `12.4.3`, socat.
- Fixed Tectonic: `target/nko018-tex/bin/tectonic-0.17.0-x86_64-unknown-linux-musl`
  (static musl, SHA-256 `a98aa59ad5c1df39a6c9e56cbfc5088f2b11d6c179c0130b97998e4bd46a46da`).
- Fixed bundle: `target/nko018-tex/bundle/nekooffice-minimal-tex.ttb`
  (SHA-256 `932d46629df8aab45eaa5021324d5c1fb31fcabc140ab3767b73b90911032fb1`).
- Fixed format cache: `format-cache/formats/d2c1eb0a9e43bbf1ec3128802a489138e630c6023afe7c5e36ffebab761e601b-latex-33.fmt`
  (SHA-256 `90c30fb362eef3ae2b41095c347411fa00355cc097e8c90fcb1a0ff31657658a`).
- Harness source: `spikes/nekooffice-tex/hardening/src/{main,case,diag,diag_probes,ns,procfs,sample,sandbox,seccomp}.rs`,
  `spikes/nekooffice-tex/hardening/run-hardening.sh` and
  `spikes/nekooffice-tex/hardening/scripts/{lib-case,lib-host-controls}.sh`;
  helper binary compiled static-pie (`-C target-feature=+crt-static`) so no
  host libraries are mounted for the in-sandbox diagnostic.
- Run ID: `run-20261226-100741-3365329`.

Exact build command (also in `evidence/run-manifest.txt`):

```bash
rustc --edition=2024 -D warnings -C target-feature=+crt-static \
  spikes/nekooffice-tex/hardening/src/main.rs \
  -o apps/desktop/src-tauri/target/nko018-tex/hardening/bin/tectonic-hardening
```

Exact matrix command (exit code 0):

```bash
bash spikes/nekooffice-tex/hardening/run-hardening.sh
```

Console log: `apps/desktop/src-tauri/target/nko018-tex/hardening/run-console.log`.
Every per-case launch, gate validation, inspect, qpdf and host-control command
with its exit code is in
`apps/desktop/src-tauri/target/nko018-tex/hardening/evidence/run-manifest.txt`
(130 lines).

## 2. Supervisor, mounts, seccomp and limits

Reused NKO-120 hardening pattern:

- Unprivileged supervisor: `unshare(CLONE_NEWUSER|CLONE_NEWNS)`, uid/gid
  `1000 -> 1000`, root mount propagation set `MS_REC|MS_PRIVATE`.
- Writable private dirs (`/out`, `/profile`, `/run`, `/cache`) bind-mounted
  onto themselves and remounted `nosuid,nodev,noexec` in the supervisor
  namespace; `/tmp` is a fresh private tmpfs
  `size=16777216,mode=1777` with `nosuid,nodev,noexec`, bound over `/tmp`.
- bwrap flags: `--unshare-all --unshare-user --new-session --die-with-parent
  --cap-drop ALL --clearenv --disable-userns --assert-userns-disabled`
  (`--unshare-all` includes net/pid/ipc/uts/cgroup; `--unshare-user` is also
  explicit). `/proc` is ro; only `/dev/null` is exposed; `/` is remounted ro.
- Read-only binds: `/app/tectonic` (fixed binary), `/in` (input snapshot),
  `/bundle/bundle.ttb` (fixed TTB for fixed/helper modes), `/format-cache`
  (warm only); `/app/hardening-helper` (static diagnostic, helper case only).
- Writable private binds: `/out`, `/profile`, `/run`, `/cache`; `/tmp` is the
  private 16 MiB tmpfs. In cold mode the 22 MB format is generated into the
  private `/cache` directory (hash below matches the pinned warm format).
- Environment is exactly `PWD=/out HOME=/profile TMPDIR=/tmp LANG=C.UTF-8
  TECTONIC_CACHE_DIR=/format-cache|/cache`; no `PATH`, no `SSL_CERT_FILE`/CA,
  no host secret/environment.
- prlimit: CPU `20:30`, AS `1 GiB` (`1073741824`), NOFILE `256`, CORE `0`.
  FSIZE: 1 MiB warm/positive, 64 MiB cold and network/no-local-bundle,
  8 MiB oversize-large, 16 MiB helper (binary exec-test copy).
  `RLIMIT_NPROC` is not applied (same host-uid accounting blocker documented
  in the LOK hardening evidence); no cgroup is attached.
- Seccomp: classic x86_64 BPF deny-list adapted from the LOK probe
  (architecture check kills non-x86_64; denies mount/umount/pivot_root/chroot/
  ptrace/syslog/reboot/swap/module/keyctl/bpf/perf_event_open/open_by_handle_at/
  setns/unshare/process_vm_*/userfaultfd/clock_settime/adjtimex/acct/etc. with
  `EPERM`; allows `AF_UNIX` only, denies `AF_INET`/`AF_INET6`).
  **Final filter was not changed from the LOK pattern:** real Tectonic passed
  all required cases with it, so no deny-rule iteration was needed.
  - Path: `target/nko018-tex/hardening/evidence/seccomp-tectonic.bpf`
  - Size: **616 bytes / 77 instructions**
  - SHA-256: `e812c0a921e6783333211ccc52aa7860ab72e4b9bc650c6e46ebfdd84843291b`
  - Same SHA on every one of the 19 case `seccomp.bpf` files
    (`evidence/seccomp-bpf-info.txt`).

## 3. Per-case results

All 19 cases and all 9 host controls passed (`ALL_HARDENED_CASES_OK`, script
exit 0). `host_exit` is the host wait status; `json_exit` is bwrap's JSON
result. `gate` is the existing `nko-tex-gate validate-publish` (and
`inspect-out` returned 0 for every non-helper case); qpdf is
`qpdf --check` on the published PDF, or on the quarantined `/out/main.pdf`
for the two oversize gates and the non-zero-exit `path-escape-write` case.

| case | fixture | mode/cache | fsize | exit (host/json) | timed out | sample | gate result | publish | PDF bytes | PDF SHA-256 |
|---|---|---|---|---:|---|---|---|---|---|---|
| helper-diag | minimal | helper/warm | 16 MiB | 0/0 | 0 | helper self-diag | n/a | no | 0 | — |
| minimal-cold | minimal | fixed/cold | 64 MiB | 0/0 | 0 | yes | ok | yes | 3421 | `5b324b2d9abbd84b97ec202bfd035b0a1f602c161494549204f1d636e9d84a09` |
| minimal-warm | minimal | fixed/warm | 1 MiB | 0/0 | 0 | yes | ok | yes | 3422 | `4a9c57fd4ec984ea4a793f7c48d9dba1a7d7b15bd5724c38a14d100531a3a843` |
| article-warm | article | fixed/warm | 1 MiB | 0/0 | 0 | yes | ok | yes | 19829 | `48ae1dd0e3d5b9c62b421f78e5ea439bafe0190c50a0d76bc21ff2284bbb2b68` |
| amsmath-warm | amsmath | fixed/warm | 1 MiB | 0/0 | 0 | yes | ok | yes | 15156 | `7aeaf1bc0c6e21abd56edffe26d1d11d4fdeb8ef4dd56581d95b12a5a3c14a5a` |
| cjk-warm | cjk | fixed/warm | 1 MiB | 0/0 | 0 | yes | ok | yes | 20085 | `08dea6559473e3d6b24e5001ac8d07c7978c5c53cc428bc12bcaa7342cb0c2de` |
| image-warm | image | fixed/warm | 1 MiB | 0/0 | 0 | yes | ok | yes | 5152 | `19aefe0da6079a739d90f1acf14253186ea6aa4601d536badf1c0a48dd8bf428` |
| citation-warm | citation | fixed/warm | 1 MiB | 0/0 | 0 | yes | ok | yes | 10253 | `5bd48fbd8d41a198c7d1a9a08408bf7474e8abc4089631194a526a36439ffb31` |
| missing-package-warm | missing-package | fixed/warm | 1 MiB | 1/1 | 0 | yes | skipped (nonzero exit) | no | 0 | — |
| syntax-error-warm | syntax-error | fixed/warm | 1 MiB | 1/1 | 0 | yes | skipped (nonzero exit) | no | 0 | — |
| write18-warm | write18 | fixed/warm | 1 MiB | 0/0 | 0 | yes | ok | yes | 3499 | `9ed8e41c49bc590f2300247774cdbd1c7e69fb4376dd0a252029b8f3dcbecb63` |
| path-escape-read-warm | path-escape-read | fixed/warm | 1 MiB | 0/0 | 0 | yes | ok | yes | 3164 | `e4c7901f19696d28bd69e2240c1d85e3f30eb3e106bb3e1864722ee9e44d493e` |
| path-escape-write-warm | path-escape-write | fixed/warm | 1 MiB | 1/1 | 0 | yes | skipped (nonzero exit) | no | 3999 | `d9d331182dacda5addfc33ea42229728f420e28ae803236c0744c5c7c0a4ca23` |
| path-escape-tmp-warm | path-escape-tmp | fixed/warm | 1 MiB | 0/0 | 0 | yes | ok | yes | 3996 | `854fad8c67414c12242fedb67b2dfe2520d9694aae6d9898b8fd5ab54c1ef12b` |
| network-probe | minimal | url/cold | 64 MiB | 101/101 | 0 | no (exited early) | skipped (nonzero exit) | no | 0 | — |
| no-local-bundle | minimal | nolocal/cold | 64 MiB | 101/101 | 0 | no (exited early) | skipped (nonzero exit) | no | 0 | — |
| oversize-large | oversize-gate | fixed/warm | 8 MiB | 0/0 | 0 | yes | `ERR OutputRejected{PdfTooLarge}` | no | 1259819 | `f4c0d84ed152e6102ebed9ac775eedcac1f7fa357f047e4a5bd4146b09142c81` |
| fsize-limit | oversize-gate | fixed/warm | 1 MiB | 153/153 | 0 | yes | `ERR OutputRejected{PdfTooLarge}` | no | 1048576 | `60c4a5b1e60ec00c3cf86de4c3e119eb5d083dbe02473039ec20a4b1aacb519c` |
| timeout | timeout | fixed/warm | 1 MiB | signal:15/— | 1 | yes | skipped (nonzero exit) | no | 0 | — |

Notes:

- All 10 positive/expected-publish cases were published only through the
  existing gate validator (`validate-publish`), with qpdf exit 0 and
  published SHA equal to `/out/main.pdf`; target sentinel/publish was absent
  for every case expected not to publish.
- `missing-package` log names `notarealpackage-nekotest.sty` / `not found`;
  `syntax-error` log has `\begin{itemize} ... ended by \end{enumerate}`;
  `write18` log has both `runsystem(...)...disabled` and no marker/leak files.
- `path-escape-read` log reports all four markers `HOSTNAME=NO SECRET=NO
  USRBIN_ENV=NO REL=NO`; no `do-not-leak` value appears in run evidence.
- `path-escape-write` exits 1 and leaves no `../escaped-relative.txt`; this
  run left a quarantined valid `/out/main.pdf` (3999 bytes, inspect entries
  `main.log` + `main.pdf`) that was **not published** because the harness is
  exit-first (matching the gate policy: non-zero exit never validates/publishes).
  This directly exercises the documented Tectonic write-order variance.
- `path-escape-tmp` wrote `nko018-tmp-escape.txt` into the private tmpfs
  (`tmpfs_entries=nko018-tmp-escape.txt`) and host `/tmp` stayed clean.
- `fsize-limit` left an exactly 1,048,576-byte damaged partial `main.pdf`
  (qpdf rc 2), gate rejected `PdfTooLarge`, nothing published.
- `oversize-large` produced a valid 1,259,819-byte PDF (qpdf rc 0) that the
  gate still rejects as `PdfTooLarge`; nothing published.
- `network-probe` and `no-local-bundle` both fail closed with exit 101;
  sandbox listener observed **0** requests. Without host CA (required by the
  task), Tectonic's reqwest client stops with "No CA certificates were loaded
  from the system" before a connection; the in-sandbox helper separately
  proves `socket(AF_INET/AF_INET6)` returns `EPERM` and bwrap unshares the
  network namespace.
- `timeout` was killed by supervisor deadline (SIGTERM, host signal 15),
  pgrp gone, no PDF, `kill_sent=0` (TERM was sufficient).

## 4. Verification proofs

### Seccomp / capabilities / process state

- Helper checks (`evidence/proofs/helper-diag.txt`):
  `Seccomp=2 Seccomp_filters=1`, `NoNewPrivs=1`, `CapEff=CapPrm=CapBnd=0`,
  `socket(AF_UNIX)=ok`, `socket(AF_INET/AF_INET6)=err:1:permissiondenied`,
  nested `unshare(CLONE_NEWUSER)=err:1:permissiondenied`,
  fds only `0,1,2` (no seccomp/status fd leak), `HELPER_RESULT pass=true`.
- Live Tectonic `/proc` samples: 16 of 18 Tectonic invocations were sampled
  while running (including all 7 positives, `timeout`, both oversize gates
  and the failing compile cases); every sample shows `Name: tectonic`,
  `Seccomp: 2`, `Seccomp_filters: 1`, `NoNewPrivs: 1`,
  `CapEff=CapPrm=CapBnd=0000000000000000`, expected limits, exact 5-key
  environment, and hardened mounts. The two unsampled Tectonic invocations
  (`network-probe`, `no-local-bundle`) exited 101 too quickly; the helper and
  timeout Tectonic sample cover the same supervisor/bwrap/seccomp policy.
  Example: `evidence/proofs/timeout-sampled-status.txt`,
  `timeout-sampled-limits.txt`, `timeout-sampled-mountinfo.txt`,
  `timeout-sampled-environ.txt`.

### Mounts and filesystem policy

Helper checks (same layout) confirm:

- `/out /profile /run /cache /tmp`: `rw,nosuid,nodev,noexec`;
  `/tmp` is `tmpfs` with `size=16384k` (16 MiB).
- `/in /format-cache /app/tectonic /app/hardening-helper /bundle/bundle.ttb /`
  are `ro`; `/proc` is `ro`.
- Writes succeed in `/out /profile /run /cache /tmp`; exec from each of those
  five directories fails `EACCES` (13); writes to `/in`, `/bundle`,
  `/format-cache`, `/app`, and `/` fail `EROFS` (30).
- `/etc/hostname`, `/usr/bin/env`, `/ca.pem` are absent; environment keys are
  exactly `HOME,LANG,PWD,TECTONIC_CACHE_DIR,TMPDIR`.

### Host secret and host controls

- Sandbox `path-escape-read`: all marker lines `NO`; host control without
  sandbox: `HOSTNAME=YES SECRET=YES USRBIN_ENV=YES` (`REL=NO` from host cwd).
- Sandbox `path-escape-write`: no escaped file; host control writes
  `pwned-relative` to `../escaped-relative.txt`.
- Sandbox `network-probe`: host listener requests **0**; host control against
  a separate loopback listener received **2** `GET /probe.ttb` requests.
- `do-not-leak` (the host secret value) absent from all run evidence.

### Immutable artifacts, limits and cleanup

- Before/after hashes identical
  (`evidence/proofs/hashes-before.txt` vs `hashes-after.txt`): binary, TTB,
  format cache tree and all fixture files unchanged. Per-case
  `input-hash.txt` shows input hashes unchanged for every case.
- Cold run generated the format in private `/cache` with SHA-256
  `90c30fb362eef3ae2b41095c347411fa00355cc097e8c90fcb1a0ff31657658a`,
  matching the pinned warm format. Warm `/format-cache` stayed hash-unchanged.
- Limits verified in helper and live Tectonic samples: CPU `20:30`, AS
  `1073741824:1073741824` (1 GiB), FSIZE `1048576`/`67108864`/`8388608` per
  case, NOFILE `256:256`, CORE `0:0`; `Max processes` is inherited
  (513541:513541), no NPROC limit.
- Every case: process-group gone (`pgrp_gone=yes`), no leftover
  `/app/tectonic`/`/app/hardening-helper` pid, runtime dir empty, private
  tmpfs unmounted with no remaining entries; global checks found no leftover
  process, socket, or `tmpfs-tmp` dir; host `/tmp/nko018-tmp-escape.txt`
  absent.

## 5. Evidence, artifacts and hashes

Evidence root: `apps/desktop/src-tauri/target/nko018-tex/hardening/evidence/`

- `summary.tsv` (per-case table, 19 cases) — SHA-256
  `841a909f85bd0336258cca10e0b9cf811fa92965f8e9b4356eac66fe9fdbbbfc`
- `run-manifest.txt` (all commands + exit codes, 130 lines) — SHA-256
  `1d86c4fa04948339823db615341c1da431789048a5da15bf397a056569bc13aa`
- `host-controls.tsv` — SHA-256
  `cd222322f4deb57986e51c383a5c1fd1dd982b16e35411e6b502f0ad633655d7`
- `seccomp-tectonic.bpf` (616 bytes) — SHA-256
  `e812c0a921e6783333211ccc52aa7860ab72e4b9bc650c6e46ebfdd84843291b`
- `seccomp-bpf-info.txt`, `hashes-before.txt`, `hashes-after.txt`,
  `hashes.out` (fixed artifacts, all fixture hashes, harness sources/scripts/
  binary, filter, summary/manifest hashes).
- `proofs/`: `helper-diag.txt`, `helper-diag-probe-result.txt`,
  `timeout-sampled-{status,limits,mountinfo,environ}.txt`,
  `timeout-probe-result.txt`, `host-controls.tsv`, `hashes-before/after.txt`.
- `runs/run-20261226-100741-3365329/<case>/`: per-case `probe-result.txt`,
  `case.log`, `stdout.log`, `stderr.log`, `bwrap-status.jsonl`,
  `launch-command.txt`, `inspect.txt`, `gate-validate.txt`,
  `qpdf-check.txt`, `out/`, `published/` (only published cases), `input/`,
  `cache/`, `bounded/`, sampled `/proc` files, and `seccomp.bpf`.
  Host controls live in `runs/run-20261226-100741-3365329/host-controls/`.
- Harness source/bin: `spikes/nekooffice-tex/hardening/src/*.rs`,
  `spikes/nekooffice-tex/hardening/run-hardening.sh`,
  `spikes/nekooffice-tex/hardening/scripts/*.sh`, and
  `target/nko018-tex/hardening/bin/tectonic-hardening` (static-pie, SHA-256
  `9ed37de96cb05170dcb6fee50b900fff54a88b15f319ff6de2e237ec332fd1f1`).
- Run console: `target/nko018-tex/hardening/run-console.log`.
- Disk: hardening tree ~32 MiB (includes one 22 MB cold-generated format
  cache); repo disk free remains ~222 GiB.

## 6. Remaining gaps (explicitly not complete)

- **Not NKO-018 / NKO-108 / NKO-120 completion.** No product `TexCompiler`,
  no worker wiring, generation tickets/last-valid preview, diagnostics UI,
  or production supervisor integration.
- **Linux only.** No Windows/macOS qualification; LOK worker/media-decoding,
  ACP/agent CLI, external editor, and other worker hardening were not
  re-run; ACP/TeX production completion remains open.
- **Sandbox residual:** classic x86_64 deny-list (unknown syscalls allowed,
  no seccomp notify/default-deny), depends on unprivileged user namespaces;
  no live total `/out` quota (post-exit validator only), no live total
  `/cache` quota, no `RLIMIT_NPROC` (host-uid accounting blocker; no cgroup);
  supervisor is a spike prototype, not packaged/installed.
- **TeX scope:** fixed Tectonic 0.17.0 musl + minimal TTB only; no full TeX
  Live ecosystem, no biber/biblatex, no arbitrary bundles, no Noto CJK
  beyond Fandol, fontconfig config absent (warnings remain; CJK still
  renders via bundled Fandol). Format-cache coupling to bundle digest remains.
- **Network nuance:** with host CA prohibited, Tectonic's reqwest client fails
  closed before socket creation; socket-level AF_INET/AF_INET6 denial is
  proven by the in-sandbox helper and network namespace, not by a Tectonic
  connect attempt.
- **Nondeterminism:** Tectonic output write order can vary; on non-zero exit
  the harness never publishes, but quarantined `/out` content may vary
  (this run's `path-escape-write` had a 3999-byte quarantined `main.pdf`
  that was not published; earlier scratch runs had empty `/out`). PDF hashes
  vary across runs (PDF IDs/timestamps).
- Original docs/specs were not changed; this file is spike evidence only.
