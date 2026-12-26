# NKO-008 Wordcraft spike

Fixed-revision evidence (Wordcraft `03aa92e`, craft-libs `c09cc994`) is kept unchanged under
`evidence/`. The original `run-offline.sh` and default `run-lo-reference.sh` paths still use
`references/nekooffice/wordcraft` and the original evidence locations.

Patched ODT kept-bridge validation lives in a separate, .git-less copy:

- `patched/wordcraft/` — copy of the Wordcraft crates used by the spike; only the files in
  `patches/odt-kept-bridge.diff` differ from the fixed revision.
- `patched-probe/` — copy of the probe with configurable evidence/samples paths and focused
  `fdo60842.odt` / `tdf112123.odt` checks.
- `patches/odt-kept-bridge.diff` — unified patch relative to the patched Wordcraft copy.
- `evidence/patched-odt-kept/` — new evidence only; old evidence is not overwritten.

Reproduce offline (repo-local cache and target, no network):

```bash
# Full patched test subset + patched probe
bash spikes/nekooffice-wordcraft/run-offline-patched.sh

# System LibreOffice reference phase into the patched evidence directory
NKO_WORDCRAFT_EVIDENCE_DIR="$PWD/spikes/nekooffice-wordcraft/evidence/patched-odt-kept" \
NKO_WORDCRAFT_PROBE_MANIFEST="$PWD/spikes/nekooffice-wordcraft/patched-probe/Cargo.toml" \
bash spikes/nekooffice-wordcraft/run-lo-reference.sh
```

See `evidence/patched-odt-kept/summary.txt` for the results and remaining open items. The LO
script still exits 1 only for the same three pre-existing system-LO `comment-in-footnote.docx`
SIGABRT conversions as the fixed baseline.
