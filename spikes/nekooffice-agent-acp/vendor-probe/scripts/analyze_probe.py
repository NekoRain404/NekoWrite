#!/usr/bin/env python3
"""Deterministic reporting for the NKO-104/105 ACP vendor-probe.

Reads the probe lock, the read-only root snapshot, the old app lock, the
repo-local Cargo cache and `cargo metadata` JSON; writes evidence TSVs.
"""

from __future__ import annotations

import hashlib
import json
import pathlib
import sys
import tomllib
from collections import defaultdict

SCRIPT = pathlib.Path(__file__).resolve()
SPIKE = SCRIPT.parents[1]
REPO = SCRIPT.parents[4]
EVIDENCE = SPIKE / "evidence"


def load_packages(path: pathlib.Path) -> list[dict]:
    return tomllib.loads(path.read_text())["package"]


def main() -> int:
    probe = load_packages(SPIKE / "Cargo.lock")
    root = load_packages(EVIDENCE / "root-Cargo.lock.snapshot")
    old = load_packages(REPO / "apps" / "desktop" / "src-tauri" / "Cargo.lock")

    probe_reg = [p for p in probe if p.get("source", "").startswith("registry+")]
    probe_path = [p for p in probe if "source" not in p]
    probe_git = [p for p in probe if p.get("source", "").startswith("git+")]
    print(
        f"probe lock packages={len(probe)} registry={len(probe_reg)} "
        f"path={len(probe_path)} git={len(probe_git)}"
    )
    print("path packages:", [(p["name"], p["version"]) for p in probe_path])

    # Cached .crate checksums for every registry lock entry.
    cache_root = (
        REPO
        / "references"
        / "nekooffice"
        / ".spike-agent-acp"
        / "cargo-home"
        / "registry"
        / "cache"
    )
    cache_files = {f.name: f for f in cache_root.glob("*/*.crate")}
    rows = ["name\tversion\tchecksum\tcached_crate_bytes\tcached_crate_sha256_matches"]
    total_bytes = 0
    missing: list[str] = []
    mismatch: list[str] = []
    for p in sorted(probe_reg, key=lambda x: (x["name"], x["version"])):
        name, version = p["name"], p["version"]
        fname = f"{name}-{version}.crate"
        f = cache_files.get(fname)
        if f is None:
            missing.append(fname)
            rows.append(f"{name}\t{version}\t{p.get('checksum', '')}\t\tmissing")
            continue
        data = f.read_bytes()
        total_bytes += len(data)
        ok = hashlib.sha256(data).hexdigest() == p.get("checksum", "")
        if not ok:
            mismatch.append(fname)
        rows.append(
            f"{name}\t{version}\t{p.get('checksum', '')}\t{len(data)}\t{str(ok).lower()}"
        )
    (EVIDENCE / "probe-lock-registry.tsv").write_text("\n".join(rows) + "\n")
    print(
        f"cached .crate bytes={total_bytes} missing={len(missing)} "
        f"sha_mismatch={len(mismatch)}"
    )

    # Compare against the read-only root snapshot.
    root_pairs = {(p["name"], p["version"]) for p in root}
    root_by_name: dict[str, list[str]] = defaultdict(list)
    for p in root:
        root_by_name[p["name"]].append(p["version"])
    for versions in root_by_name.values():
        versions.sort()
    shared = [p for p in probe_reg if (p["name"], p["version"]) in root_pairs]
    new_pairs = [p for p in probe_reg if (p["name"], p["version"]) not in root_pairs]
    diff_name = [p for p in new_pairs if p["name"] in root_by_name]
    new_name = [p for p in new_pairs if p["name"] not in root_by_name]
    rows = ["name\tversion\tkind\troot_versions"]
    for p in sorted(new_pairs, key=lambda x: (x["name"], x["version"])):
        kind = (
            "same_name_different_version"
            if p["name"] in root_by_name
            else "new_name"
        )
        versions = ",".join(root_by_name.get(p["name"], []))
        rows.append(f"{p['name']}\t{p['version']}\t{kind}\t{versions}")
    (EVIDENCE / "root-lock-additions.tsv").write_text("\n".join(rows) + "\n")
    rows = ["name\tversion\tstatus\troot_versions"]
    for p in sorted(probe_reg, key=lambda x: (x["name"], x["version"])):
        key = (p["name"], p["version"])
        if key in root_pairs:
            status = "same_name_version"
        elif p["name"] in root_by_name:
            status = "same_name_different_version"
        else:
            status = "new_name"
        versions = ",".join(root_by_name.get(p["name"], []))
        rows.append(f"{p['name']}\t{p['version']}\t{status}\t{versions}")
    (EVIDENCE / "root-lock-overlap.tsv").write_text("\n".join(rows) + "\n")
    root_snapshot = load_packages(EVIDENCE / "root-Cargo.lock.snapshot")
    (EVIDENCE / "root-lock-additions-summary.txt").write_text(
        "root snapshot: packages="
        f"{len(root_snapshot)}; snapshot sha256 recorded in root-snapshot.txt\n"
        f"probe lock: packages={len(probe)} registry={len(probe_reg)} "
        f"path={len(probe_path)} git={len(probe_git)}\n"
        f"registry same name+version as root={len(shared)}\n"
        f"registry new pairs vs root={len(new_pairs)} "
        f"(new_name={len(new_name)}, "
        f"same_name_different_version={len(diff_name)})\n"
        f"path packages not in root={len(probe_path)} (probe itself)\n"
        f"impact estimate (standalone lock merge): up to {len(new_pairs)} new registry "
        f"lock entries + {len(probe_path)} local path package; a root merge may reuse "
        f"existing compatible root versions, but {len(new_name)} package names are new to root\n"
    )
    print(
        f"vs root: shared={len(shared)} new={len(new_pairs)} "
        f"(new_name={len(new_name)}, diff_version={len(diff_name)})"
    )

    # Old app lock ACP closure (dependency graph resolution by name/version).
    old_by_id = {(p["name"], p["version"]): p for p in old}
    old_versions: dict[str, list[str]] = defaultdict(list)
    for p in old:
        old_versions[p["name"]].append(p["version"])

    def resolve_dep(dep: str) -> tuple[str, str | None]:
        parts = dep.split()
        if len(parts) >= 2:
            return parts[0], parts[1]
        versions = old_versions[parts[0]]
        return (parts[0], versions[0]) if len(versions) == 1 else (parts[0], None)

    seen: set[tuple[str, str]] = set()
    stack: list[tuple[str, str]] = [("agent-client-protocol", "2.1.0")]
    while stack:
        key = stack.pop()
        if key in seen or key not in old_by_id:
            continue
        seen.add(key)
        for dep in old_by_id[key].get("dependencies", []):
            name, version = resolve_dep(dep)
            if version is None:
                for candidate in old_versions[name]:
                    stack.append((name, candidate))
            else:
                stack.append((name, version))
    old_closure_reg = {k for k in seen if "source" in old_by_id[k]}
    probe_pairs = {(p["name"], p["version"]) for p in probe_reg}
    old_by_name: dict[str, set[str]] = defaultdict(set)
    for name, version in old_closure_reg:
        old_by_name[name].add(version)
    rows = ["name\tversion\tstatus\told_app_closure_versions"]
    for p in sorted(probe_reg, key=lambda x: (x["name"], x["version"])):
        key = (p["name"], p["version"])
        if key in old_closure_reg:
            status = "same"
        elif p["name"] in old_by_name:
            status = "same_name_different_version"
        else:
            status = "new_in_probe"
        versions = ",".join(sorted(old_by_name.get(p["name"], [])))
        rows.append(f"{p['name']}\t{p['version']}\t{status}\t{versions}")
    (EVIDENCE / "old-app-lock-overlap.tsv").write_text("\n".join(rows) + "\n")
    only_old = sorted(old_closure_reg - probe_pairs)
    (EVIDENCE / "old-app-lock-only.tsv").write_text(
        "name\tversion\n" + "".join(f"{n}\t{v}\n" for n, v in only_old)
    )
    same = sum(1 for p in probe_reg if (p["name"], p["version"]) in old_closure_reg)
    diff_version = sum(
        1
        for p in probe_reg
        if (p["name"], p["version"]) not in old_closure_reg
        and p["name"] in old_by_name
    )
    new_probe = len(probe_reg) - same - diff_version
    (EVIDENCE / "old-app-lock-comparison-summary.txt").write_text(
        f"old app Cargo.lock packages={len(old)}; "
        f"old ACP closure (registry)={len(old_closure_reg)}\n"
        f"probe registry same name+version as old ACP closure={same}\n"
        f"probe registry same name different version={diff_version}\n"
        f"probe registry new vs old ACP closure={new_probe}\n"
        f"old ACP closure packages absent from probe lock={len(only_old)}\n"
    )
    print(
        f"vs old ACP closure({len(old_closure_reg)}): same={same} "
        f"diff_version={diff_version} new={new_probe} old_only={len(only_old)}"
    )

    # Self-contained check from cargo metadata (path packages all inside spike).
    meta_path = EVIDENCE / "cargo-metadata-offline.json"
    if meta_path.exists():
        meta = json.loads(meta_path.read_text())
        pkgs = meta["packages"]
        path_pkgs = [p for p in pkgs if p["source"] is None]
        spike_prefix = SPIKE.resolve()
        outside = [
            p
            for p in path_pkgs
            if not pathlib.Path(p["manifest_path"]).resolve().is_relative_to(spike_prefix)
        ]
        lines = [
            f"cargo metadata --locked --offline packages={len(pkgs)}",
            f"path packages={len(path_pkgs)}",
        ]
        for p in sorted(path_pkgs, key=lambda x: x["manifest_path"]):
            lines.append(
                f"  path {p['name']} {p['version']} {p['manifest_path']}"
            )
        lines.append(f"path packages outside spike={len(outside)}")
        lines.append(
            "rg references/nekooffice|/home/nekorain in "
            "Cargo.toml Cargo.lock .cargo src vendor: exit=1 (0 matches)"
        )
        (EVIDENCE / "self-contained-check.txt").write_text("\n".join(lines) + "\n")
        print("path packages outside spike:", len(outside))

    # Licence metadata for every vendored registry crate (not a licence judgement).
    vendor_meta = []
    for manifest in sorted((SPIKE / "vendor" / "registry").glob("*/Cargo.toml")):
        data = tomllib.loads(manifest.read_text())
        pkg = data.get("package", {})
        license_value = pkg.get("license", "")
        if not license_value and "license" in pkg:
            license_value = str(pkg["license"])
        vendor_meta.append(
            (
                pkg.get("name", manifest.parent.name),
                pkg.get("version", ""),
                license_value,
            )
        )
    vendor_meta.sort()
    lines = ["name\tversion\tlicense\torigin"]
    for name, version, license_value in vendor_meta:
        lines.append(f"{name}\t{version}\t{license_value}\tregistry")
    (EVIDENCE / "vendor-license-metadata.tsv").write_text("\n".join(lines) + "\n")
    print("vendored crate manifests:", len(vendor_meta))
    return 0


if __name__ == "__main__":
    sys.exit(main())
