#!/usr/bin/env python3
"""Verify patch file hashes and manifest.tsv before/after_sha256 + line counts.

The fixed archives are extracted to vendor/deckcraft and vendor/deckcraft-craft-libs,
then the four recorded patches are applied in manifest order. This script checks the
patch/manifest SHA-256 pins and the per-row before_* (extracted tree) or after_* state.
Any mismatch exits non-zero so a bad landing stops immediately.
"""
import argparse
import csv
import hashlib
import sys
from pathlib import Path

VL = Path(__file__).resolve().parents[1]
ROOT = VL.parents[2]
PATCH_DIR = ROOT / "spikes/nekooffice-deckcraft/patched-slides-preview/patches"
MANIFEST = PATCH_DIR / "manifest.tsv"

EXPECTED_SHA256 = {
    "craft-libs-preview-limits.diff": "b483a5f73556a7feb32d8e4278ea1b02337a779344c4696bac5551f252376421",
    "deckcraft-render-fallible.diff": "8d32fc2aeb9710715014649ebe67fb617cc44f4a685584e96160bc343e9cabd8",
    "deckcraft-preview-limits.diff": "531e977f9b153da276da03df5960f38ee1946c17c93ceafae56262253cfdcbf0",
    "deckcraft-isolated-fonts.diff": "1464bdee8cd8bf8a08469eb21102c683f405573af3ca39151201a91dc87422e4",
    "manifest.tsv": "c4867277723c9908a68a64b91b33431f73c2b77f9e911459bc084a86ac47ee1d",
}

REPO_DIRS = {
    "deckcraft": ROOT / "vendor/deckcraft",
    "craft-libs": ROOT / "vendor/deckcraft-craft-libs",
}

PATCH_ORDER = [
    "craft-libs-preview-limits.diff",
    "deckcraft-render-fallible.diff",
    "deckcraft-preview-limits.diff",
    "deckcraft-isolated-fonts.diff",
]


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def line_count(path: Path) -> int:
    return len(path.read_bytes().splitlines())


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--stage", choices=["pins", "before", "after"], required=True,
                    help="pins: verify patch+manifest SHA; before: verify extracted tree; "
                         "after: verify patched tree (optionally one order)")
    ap.add_argument("--order", type=int, default=None,
                    help="after stage: only rows whose order equals this value")
    args = ap.parse_args()

    failures = []
    for name, expected in EXPECTED_SHA256.items():
        path = PATCH_DIR / name
        if not path.exists():
            failures.append(f"missing patch input: {path}")
            continue
        actual = sha256(path)
        status = "OK" if actual == expected else "MISMATCH"
        print(f"{status} sha256 {name} {actual}")
        if actual != expected:
            failures.append(f"{name}: {actual} != {expected}")

    rows = list(csv.DictReader(MANIFEST.open(newline=""), delimiter="\t"))
    print(f"manifest rows: {len(rows)}")

    # Verify manifest order follows the recorded patch application order and that each
    # patch contributes a contiguous block of rows.
    seen_patches = []
    for row in rows:
        if not seen_patches or seen_patches[-1] != row["patch"]:
            seen_patches.append(row["patch"])
    if seen_patches != PATCH_ORDER:
        failures.append(f"manifest patch order {seen_patches} != {PATCH_ORDER}")
    else:
        print(f"OK manifest patch order: {' -> '.join(seen_patches)}")

    if args.stage in ("before", "after"):
        check_rows = rows
        if args.order is not None:
            check_rows = [r for r in rows if int(r["order"]) == args.order]
        for row in check_rows:
            target = REPO_DIRS[row["upstream_repo"]] / row["target_file"]
            if args.stage == "before":
                exp_lines = int(row["before_lines"])
                exp_sha = row["before_sha256"]
            else:
                exp_lines = int(row["after_lines"])
                exp_sha = row["after_sha256"]
            if exp_sha == "-":
                if target.exists():
                    failures.append(f"order {row['order']} {row['target_file']}: expected absent, exists")
                    print(f"MISMATCH unexpected {row['target_file']}")
                else:
                    print(f"OK absent {row['target_file']} (order {row['order']})")
                continue
            if not target.exists():
                failures.append(f"order {row['order']} {row['target_file']}: expected present, missing")
                print(f"MISMATCH missing {row['target_file']}")
                continue
            actual_lines = line_count(target)
            actual_sha = sha256(target)
            ok = actual_lines == exp_lines and actual_sha == exp_sha
            print(f"{'OK' if ok else 'MISMATCH'} order={row['order']} {row['target_file']} "
                  f"lines={actual_lines}/{exp_lines} sha={actual_sha[:12]}/{exp_sha[:12]}")
            if not ok:
                failures.append(
                    f"order {row['order']} {row['target_file']}: lines {actual_lines}/{exp_lines}, "
                    f"sha {actual_sha} != {exp_sha}")

    if failures:
        print(f"FAILURES ({len(failures)}):", file=sys.stderr)
        for f in failures:
            print(f"  {f}", file=sys.stderr)
        return 1
    print("verification passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
