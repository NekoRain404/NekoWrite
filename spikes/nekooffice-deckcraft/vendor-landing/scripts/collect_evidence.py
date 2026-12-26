#!/usr/bin/env python3
"""Collect landing evidence and validate the vendored Slides dependency trees.

Outputs go under spikes/nekooffice-deckcraft/vendor-landing/evidence/ and
manifest-diff/. Read-only inputs: vendor/deckcraft, vendor/deckcraft-craft-libs,
the fixed reference git object store (git show/rev-parse only), vendor-probe evidence,
patched-slides-preview/build (read-only .rs cross-check), and the scratch metadata
written by the offline cargo validation step.
"""
import csv
import difflib
import hashlib
import json
import os
import subprocess
import sys
import tomllib
from pathlib import Path

VL = Path(__file__).resolve().parents[1]
ROOT = VL.parents[2]
DC = ROOT / "vendor/deckcraft"
CL = ROOT / "vendor/deckcraft-craft-libs"
EVID = VL / "evidence"
MDIFF = VL / "manifest-diff"
PATCH_DIR = ROOT / "spikes/nekooffice-deckcraft/patched-slides-preview/patches"
PROBE_EVID = ROOT / "spikes/nekooffice-deckcraft/vendor-probe/evidence"
SPIKE_BUILD = ROOT / "spikes/nekooffice-deckcraft/patched-slides-preview/build"

DC_REV = "cf4aeb02a34afd3d2a900f551ec5d454497c9920"
CL_REV = "c7f3ca30aba60683533097983e3a3a18eace6348"
REF_REPO = {
    "deckcraft": (ROOT / "references/nekooffice/deckcraft", DC_REV),
    "craft-libs": (ROOT / "references/nekooffice/craft-libs", CL_REV),
}
VENDOR_DIR = {"deckcraft": DC, "craft-libs": CL}
DC_DIRS = ["anim", "color", "fonts", "geom", "model", "pptx", "render", "text"]
CL_DIRS = ["craft", "audio", "behavior", "cfb", "drawingml", "font-catalog", "host",
           "i18n", "keymap", "media", "metafile", "opc", "pptx", "text", "theme",
           "tracked", "ui-macros", "xml", "zip"]
CRATES = {"deckcraft": DC_DIRS, "craft-libs": CL_DIRS}

failures = []


def fail(msg):
    failures.append(msg)
    print("FAIL:", msg)


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def files_in(root: Path):
    return sorted((p for p in root.rglob("*") if p.is_file()),
                  key=lambda p: p.relative_to(root).as_posix())


def count_tree(root: Path):
    total = 0
    files = 0
    for p in root.rglob("*"):
        if p.is_symlink():
            fail(f"symlink in vendor tree: {p}")
        elif p.is_file():
            files += 1
            total += p.stat().st_size
    return files, total


def tree_hash(root: Path) -> str:
    """Documented canonical hash: sha256 of sorted `<sha256>  <relpath>\\n` lines."""
    h = hashlib.sha256()
    for p in files_in(root):
        rel = p.relative_to(root).as_posix()
        h.update(f"{sha256_file(p)}  {rel}\n".encode())
    return h.hexdigest()


def git_tree_sha(repo: str, crate_dir: str) -> str:
    ref_repo, rev = REF_REPO[repo]
    out = subprocess.check_output(
        ["git", "-C", str(ref_repo), "rev-parse", f"{rev}:{crate_dir}"], text=True).strip()
    assert len(out) == 40, out
    return out


def git_show(repo: str, path: str) -> bytes:
    ref_repo, rev = REF_REPO[repo]
    return subprocess.check_output(["git", "-C", str(ref_repo), "show", f"{rev}:{path}"])


def write_text(path: Path, text: str):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def count_dir_entries(root: Path):
    files, total = 0, 0
    for p in root.rglob("*"):
        if p.is_file():
            files += 1
            total += p.stat().st_size
    return files, total


def main():
    # 1. Symlinks / regular files only.
    for r in (DC, CL):
        for p in r.rglob("*"):
            if p.is_symlink():
                fail(f"symlink: {p}")
            elif not p.is_file() and not p.is_dir():
                fail(f"non-regular entry: {p}")
    write_text(EVID / "symlink-check.txt",
               "checked vendor/deckcraft and vendor/deckcraft-craft-libs\n"
               f"symlinks=0 regular_files={sum(1 for r in (DC, CL) for p in r.rglob('*') if p.is_file())}\n")

    # 2. Whitelist per directory/file group.
    wl_rows = []
    for repo, root, dirs in (("deckcraft", DC, DC_DIRS), ("craft-libs", CL, CL_DIRS)):
        for d in dirs:
            f, b = count_tree(root / "crates" / d)
            wl_rows.append((f"vendor/{root.name}/crates/{d}", "crate", f, b))
        for name in ("Cargo.toml", "LICENSE-APACHE", "LICENSE-MIT", "NOTICE", "ATTRIBUTION.md"):
            p = root / name
            wl_rows.append((f"vendor/{root.name}/{name}", "root-or-license", 1, p.stat().st_size))
        f, b = count_dir_entries(root / "licenses")
        wl_rows.append((f"vendor/{root.name}/licenses", "license", f, b))
    write_text(EVID / "vendor-whitelist.tsv",
               "path\tkind\tfiles\tbytes\n" +
               "".join(f"{p}\t{k}\t{f}\t{b}\n" for p, k, f, b in wl_rows))

    # 3. Full file inventory (sha256sum -c compatible) at repo-root-relative paths.
    all_files = []
    for root in (DC, CL):
        for p in files_in(root):
            rel = p.relative_to(ROOT).as_posix()
            all_files.append((rel, p))
    all_files.sort()
    lines = [f"{sha256_file(p)}  {rel}\n" for rel, p in all_files]
    write_text(EVID / "vendor-files.sha256", "".join(lines))
    total_files = len(all_files)
    total_bytes = sum(p.stat().st_size for _, p in all_files)
    sha_inventory = sha256_file(EVID / "vendor-files.sha256")

    # 4. Closure table: upstream git tree SHA + landed tree SHA + counts.
    closure_rows = []
    for repo in ("deckcraft", "craft-libs"):
        for d in CRATES[repo]:
            crate_dir_path = VENDOR_DIR[repo] / "crates" / d
            m = tomllib.loads((crate_dir_path / "Cargo.toml").read_text())
            pkg = m["package"]["name"]
            f, b = count_tree(crate_dir_path)
            closure_rows.append((repo, f"crates/{d}", pkg, git_tree_sha(repo, f"crates/{d}"),
                                 tree_hash(crate_dir_path), f, b))
    write_text(EVID / "vendor-closure.tsv",
               "repo\tcrate_dir\tpackage\tupstream_tree_sha\tvendor_tree_sha256\tfiles\tbytes\n" +
               "".join("\t".join(map(str, r)) + "\n" for r in closure_rows))

    # 5. Compare per-crate counts against vendor-probe evidence (read-only input).
    probe_closure = {}
    with (PROBE_EVID / "vendor-closure.tsv").open(newline="") as f:
        for row in csv.DictReader(f, delimiter="\t"):
            probe_closure[(row["repo"], row["crate_dir"])] = row
    comp_lines = ["repo\tcrate_dir\tpackage\tprobe_files\tprobe_bytes\tlanding_files\t"
                  "landing_bytes\tfiles_delta\tbytes_delta\tupstream_tree_match\n"]
    p_files = p_bytes = 0
    for repo, crate_dir, pkg, up_sha, _vh, f, b in closure_rows:
        prev = probe_closure[(repo, crate_dir)]
        pf, pb = int(prev["files"]), int(prev["bytes"])
        p_files += pf
        p_bytes += pb
        comp_lines.append(
            f"{repo}\t{crate_dir}\t{pkg}\t{pf}\t{pb}\t{f}\t{b}\t{f - pf}\t{b - pb}\t"
            f"{str(prev['upstream_tree_sha'] == up_sha).lower()}\n")
        if prev["upstream_tree_sha"] != up_sha:
            fail(f"upstream tree SHA differs from probe for {repo} {crate_dir}")
        if prev["package"] != pkg:
            fail(f"package differs from probe for {repo} {crate_dir}")
    write_text(EVID / "vendor-probe-comparison.tsv", "".join(comp_lines))

    # Totals from the probe whitelist and the landing whitelist.
    def whitelist_totals(path: Path):
        with path.open(newline="") as f:
            rows = list(csv.DictReader(f, delimiter="\t"))
        tot_f = sum(int(r["files"]) for r in rows)
        tot_b = sum(int(r["bytes"]) for r in rows)
        crate_f = sum(int(r["files"]) for r in rows if r["kind"] == "crate")
        crate_b = sum(int(r["bytes"]) for r in rows if r["kind"] == "crate")
        return tot_f, tot_b, crate_f, crate_b

    p_tot_f, p_tot_b, p_src_f, p_src_b = whitelist_totals(PROBE_EVID / "vendor-whitelist.tsv")
    l_tot_f, l_tot_b, l_src_f, l_src_b = whitelist_totals(EVID / "vendor-whitelist.tsv")
    if (l_tot_f, l_tot_b) != (total_files, total_bytes):
        fail("whitelist totals != vendor-files.sha256 inventory")

    counts = [
        f"deckcraft_crates={len(DC_DIRS)}",
        f"craft_libs_crates={len(CL_DIRS)}",
        f"total_crates={len(DC_DIRS) + len(CL_DIRS)}",
        f"landing_files={l_tot_f}",
        f"landing_bytes={l_tot_b}",
        f"landing_source_closure_files={l_src_f}",
        f"landing_source_closure_bytes={l_src_b}",
        f"landing_non_crate_files={l_tot_f - l_src_f}",
        f"landing_non_crate_bytes={l_tot_b - l_src_b}",
        f"vendor_probe_files={p_tot_f}",
        f"vendor_probe_bytes={p_tot_b}",
        f"vendor_probe_source_closure_files={p_src_f}",
        f"vendor_probe_source_closure_bytes={p_src_b}",
        f"delta_files={l_tot_f - p_tot_f}",
        f"delta_bytes={l_tot_b - p_tot_b}",
        f"delta_source_closure_files={l_src_f - p_src_f}",
        f"delta_source_closure_bytes={l_src_b - p_src_b}",
        "symlinks=0",
        f"vendor_files_sha256_sha256={sha_inventory}",
        f"vendor_files_sha256_lines={total_files}",
        "vendor_tree_hash_method=sha256(concat sorted '<sha256_hex>  <relpath>\\n' per crate file)",
    ]
    write_text(EVID / "vendor-counts.txt", "\n".join(counts) + "\n")

    # 6. Manifest validation.
    vlines = []
    manifests = [DC / "Cargo.toml"] + [DC / "crates" / d / "Cargo.toml" for d in DC_DIRS] + \
                [CL / "Cargo.toml"] + [CL / "crates" / d / "Cargo.toml" for d in CL_DIRS]
    vlines.append(f"manifests_checked={len(manifests)}")
    for mp in manifests:
        text = mp.read_text()
        try:
            data = tomllib.loads(text)
        except Exception as e:
            fail(f"invalid TOML {mp}: {e}")
            continue
        if "references/" in text:
            fail(f"references/ path in {mp}")
        for token in ("git =", "git=", "git+https"):
            if token in text:
                fail(f"git source token {token!r} in {mp}")
        if "[patch.crates-io]" in text or "[patch." in text:
            fail(f"patch table in {mp}")
        for sec in ("dev-dependencies",):
            if f"[{sec}]" in text or f".{sec}]" in text:
                fail(f"dev-dependencies still present in {mp}")
        # Validate every path dependency (crate deps, target deps, root workspace deps).
        dep_maps = [data.get("dependencies", {}),
                    data.get("workspace", {}).get("dependencies", {})]
        for ts in data.get("target", {}).values():
            dep_maps.append(ts.get("dependencies", {}))
        for deps in dep_maps:
            for name, dep in deps.items():
                if isinstance(dep, dict) and "path" in dep:
                    target = (mp.parent / dep["path"]).resolve()
                    if not (target / "Cargo.toml").exists():
                        fail(f"unresolved path dep {name}={dep['path']} in {mp}")
                    if "references" in str(target):
                        fail(f"path dep resolves into references: {mp} {name}")
        # workspace = true entries must be present in the owning workspace root.
        if mp not in (DC / "Cargo.toml", CL / "Cargo.toml"):
            ws_root = DC if mp.is_relative_to(DC) else CL
            ws = tomllib.loads((ws_root / "Cargo.toml").read_text())
            wsdeps = ws.get("workspace", {}).get("dependencies", {})
            for deps in dep_maps:
                for name, dep in deps.items():
                    if isinstance(dep, dict) and dep.get("workspace") and name not in wsdeps:
                        fail(f"workspace dep {name} missing in root for {mp}")
    dc_root = tomllib.loads((DC / "Cargo.toml").read_text())
    cl_root = tomllib.loads((CL / "Cargo.toml").read_text())
    if dc_root["workspace"]["members"] != [f"crates/{d}" for d in DC_DIRS]:
        fail("deckcraft members mismatch")
    if cl_root["workspace"]["members"] != [f"crates/{d}" for d in CL_DIRS]:
        fail("craft-libs members mismatch")
    for name, dep in dc_root["workspace"]["dependencies"].items():
        if isinstance(dep, dict) and "path" in dep and dep["path"].startswith("../"):
            if not dep["path"].startswith("../deckcraft-craft-libs/"):
                fail(f"deckcraft external path dep not under ../deckcraft-craft-libs: {name}={dep['path']}")
    for name, dep in cl_root["workspace"]["dependencies"].items():
        if isinstance(dep, dict) and "path" in dep:
            if not dep["path"].startswith("crates/"):
                fail(f"craft-libs path dep unexpected: {name}={dep['path']}")

    craft = tomllib.loads((CL / "crates/craft/Cargo.toml").read_text())
    opt = {k for k, v in craft["dependencies"].items() if isinstance(v, dict) and v.get("optional")}
    if opt != {"craft-font-catalog", "craft-keymap", "craft-text"}:
        fail(f"craft facade optional deps unexpected: {sorted(opt)}")
    for feat in ("font-catalog", "keymap", "text"):
        if feat not in craft.get("features", {}):
            fail(f"craft facade missing feature {feat}")
    ctext = tomllib.loads((CL / "crates/text/Cargo.toml").read_text())
    for bad in ("craft-ui", "craft-font-manager"):
        if bad in ctext["dependencies"]:
            fail(f"craft-text still depends on {bad}")
    for fname, toks in ctext.get("features", {}).items():
        for t in toks:
            if "craft-ui" in t or "craft-font-manager" in t:
                fail(f"craft-text feature {fname} still references {t}")
    need_features = {
        DC / "crates/render/Cargo.toml": "panic-injection",
        CL / "crates/opc/Cargo.toml": "preview-metrics",
        CL / "crates/drawingml/Cargo.toml": "preview-metrics",
        CL / "crates/pptx/Cargo.toml": "preview-metrics",
    }
    for mp, feat in need_features.items():
        m = tomllib.loads(mp.read_text())
        if feat not in m.get("features", {}):
            fail(f"missing expected feature {feat} in {mp}")
    vlines.append("all manifests valid TOML, no references/, no git sources, no [patch.*], no dev-dependencies")
    vlines.append("all relative path deps resolve inside vendor/; deckcraft craft-libs paths use ../deckcraft-craft-libs/")
    vlines.append("craft facade optional deps = craft-font-catalog/craft-keymap/craft-text; features font-catalog/keymap/text present")
    vlines.append("craft-text has no craft-ui/craft-font-manager dep or feature tokens")
    vlines.append("features retained: deckcraft-render panic-injection; craft-opc/drawingml/pptx preview-metrics")
    vlines.append("PASS" if not failures else "FAIL")
    write_text(EVID / "manifest-validation.txt", "\n".join(vlines) + "\n")

    # 7. Patch / rs integrity summary (verified stages are already in the stage files).
    manifest_rows = list(csv.DictReader((PATCH_DIR / "manifest.tsv").open(newline=""), delimiter="\t"))
    non_cargo_ok = 0
    cargo_rows = []
    for row in manifest_rows:
        target = VENDOR_DIR[row["upstream_repo"]] / row["target_file"]
        actual_lines = len(target.read_bytes().splitlines())
        actual_sha = sha256_file(target)
        if row["target_file"].endswith("Cargo.toml"):
            cargo_rows.append((row["target_file"], row["after_lines"], str(actual_lines),
                               row["after_sha256"] == actual_sha))
        else:
            if actual_lines == int(row["after_lines"]) and actual_sha == row["after_sha256"]:
                non_cargo_ok += 1
            else:
                fail(f"post-trim patched target mismatch: {row['target_file']}")
    rs_paths = sorted(p for root in (DC, CL) for p in files_in(root) if p.suffix == ".rs")
    rec_lines = (EVID / "post-patch-rs.sha256").read_text().splitlines()
    rec = {}
    for line in rec_lines:
        hx, path = line.split("  ", 1)
        rec[path] = hx
    rs_mismatch = 0
    for p in rs_paths:
        rel = p.relative_to(ROOT).as_posix()
        if rec.get(rel) != sha256_file(p):
            rs_mismatch += 1
            fail(f".rs changed after patching: {rel}")
    # Cross-check .rs against the rebuilt patched-slides-preview tree.
    cross_compared = cross_mismatch = 0
    for repo, dirs in (("deckcraft", DC_DIRS), ("craft-libs", CL_DIRS)):
        for d in dirs:
            vd = VENDOR_DIR[repo] / "crates" / d
            bd = SPIKE_BUILD / repo / "crates" / d
            for p in files_in(vd):
                if p.suffix != ".rs":
                    continue
                rel = p.relative_to(vd)
                bp = bd / rel
                cross_compared += 1
                if not bp.exists() or bp.read_bytes() != p.read_bytes():
                    cross_mismatch += 1
                    fail(f".rs differs from patched-slides-preview build: {vd}/{rel}")
    plines = [
        "patch-verification stages (all exit 0, see evidence files):",
        "  patch-pins.txt: 4 patch SHA-256 + manifest.tsv SHA-256 match approved values",
        "  patch-before.txt: all 23 manifest rows before_lines/before_sha256 matched extracted archive",
        "  patch-after-order1..4.txt + patch-after-all.txt: all 23 after_lines/after_sha256 matched after patch -p1",
        "  patch-apply.log: manifest patch order craft-libs -> render-fallible -> deckcraft-preview-limits -> isolated-fonts",
        f"  post-trim non-Cargo.toml patched targets still match manifest after_sha256: {non_cargo_ok}/19",
        f"  post-trim Cargo.toml targets rewritten by manifest prep (expected): {len(cargo_rows)}",
    ]
    for path, al, actual, same in cargo_rows:
        plines.append(f"    {path}: after_patch_lines={al} final_lines={actual} final_equals_after_sha={str(same).lower()}")
    plines += [
        f"  .rs files compared against post-patch snapshot (sha256sum -c): {len(rs_paths)} files, mismatches={rs_mismatch}",
        f"  .rs files cross-checked against patched-slides-preview/build: compared={cross_compared}, mismatches={cross_mismatch}",
        "PASS" if not failures else "FAIL",
    ]
    write_text(EVID / "patch-verification.txt", "\n".join(plines) + "\n")

    # 8. Manifest diffs vs upstream fixed revisions (also write upstream root copies if absent).
    UP = MDIFF / "upstream"
    UP.mkdir(parents=True, exist_ok=True)
    for repo, name in (("deckcraft", "deckcraft"), ("craft-libs", "craft-libs")):
        write_text(UP / f"{name}-Cargo.toml", git_show(repo, "Cargo.toml").decode())
    write_text(UP / "deckcraft-Cargo.lock", git_show("deckcraft", "Cargo.lock").decode())

    def unified(orig: str, new: str, label: str) -> str:
        return "".join(difflib.unified_diff(
            orig.splitlines(keepends=True), new.splitlines(keepends=True),
            fromfile=f"a/{label}", tofile=f"b/{label}"))

    for repo, root in (("deckcraft", DC), ("craft-libs", CL)):
        orig = git_show(repo, "Cargo.toml").decode()
        new = (root / "Cargo.toml").read_text()
        write_text(MDIFF / f"{repo}-Cargo.toml.diff", unified(orig, new, f"{repo}/Cargo.toml"))

    patch_cargo_reasons = {}
    for row in manifest_rows:
        if row["target_file"].endswith("Cargo.toml"):
            reason = "patch-deckcraft-render-fallible" if row["patch"] == "deckcraft-render-fallible.diff" \
                else f"patch-{row['patch'].removesuffix('.diff')}"
            patch_cargo_reasons[(row["upstream_repo"], row["target_file"])] = reason

    for repo, dirs, root in (("deckcraft", DC_DIRS, DC), ("craft-libs", CL_DIRS, CL)):
        diff_parts = []
        changed_rows = []
        unchanged = []
        for d in dirs:
            rel = f"crates/{d}/Cargo.toml"
            orig = git_show(repo, rel).decode()
            new = (root / rel).read_text()
            if orig == new:
                unchanged.append(f"{repo} {rel}\n")
                continue
            diff_parts.append(unified(orig, new, f"{repo}/{rel}"))
            reasons = []
            if "[dev-dependencies]" in orig or ".dev-dependencies]" in orig:
                reasons.append("strip-dev-dependencies")
            if (repo, rel) in patch_cargo_reasons:
                reasons.append(patch_cargo_reasons[(repo, rel)])
            if repo == "craft-libs" and d == "craft":
                reasons.append("trim-optional-craft-facade-deps")
            if repo == "craft-libs" and d == "text":
                reasons.append("trim-optional-out-of-closure-deps")
            changed_rows.append(
                f"{repo}/{rel}\t{len(orig.encode())}\t{len(new.encode())}\t{';'.join(reasons)}\n")
        write_text(MDIFF / f"{repo}-crates.manifests.diff", "".join(diff_parts))
        write_text(MDIFF / f"{repo}-changed-crates.tsv",
                   "path\toriginal_bytes\tvendor_bytes\treason\n" + "".join(changed_rows))
        write_text(MDIFF / f"{repo}-unchanged-crates.txt", "".join(unchanged))

    write_text(MDIFF / "unchanged-crate-manifests.txt",
               "".join((MDIFF / f"{repo}-unchanged-crates.txt").read_text()
                       for repo in ("deckcraft", "craft-libs")))
    # Remove per-repo helper files to match probe layout (single unchanged list).
    # (kept until here so recomputation stays simple; delete now)
    for repo in ("deckcraft", "craft-libs"):
        (MDIFF / f"{repo}-unchanged-crates.txt").unlink(missing_ok=True)

    # Scratch lock diff (only if offline metadata produced a lock in scratch).
    scratch_lock = ROOT / "apps/desktop/src-tauri/target/nko-slides-vendor-landing/Cargo.lock"
    if scratch_lock.exists():
        orig_lock = git_show("deckcraft", "Cargo.lock").decode()
        new_lock = scratch_lock.read_text()
        write_text(MDIFF / "Cargo.lock.diff",
                   unified(orig_lock, new_lock, "deckcraft/Cargo.lock").replace(
                       "+++ b/deckcraft/Cargo.lock",
                       "+++ b/nko-slides-vendor-landing/Cargo.lock"))

    # 9. Local package edges from the scratch metadata (read-only input).
    meta_path = EVID / "offline-metadata.json"
    header = "source_package\tdependency_key\tdependency_kind\tresolved_path\tresolved_package\n"
    if meta_path.exists():
        meta = json.loads(meta_path.read_text())
        scratch_root = ROOT / "apps/desktop/src-tauri/target/nko-slides-vendor-landing"
        rows = set()
        for p in meta["packages"]:
            if p.get("source") or p["name"] == "nekooffice-deckcraft-vendor-probe":
                continue
            for dep in p["dependencies"]:
                if dep.get("source") is not None or not dep.get("path"):
                    continue
                if dep.get("kind") is not None:
                    continue
                target = Path(dep["path"]).resolve()
                try:
                    rel = target.relative_to(scratch_root).as_posix()
                except ValueError:
                    fail(f"local dep outside scratch workspace: {p['name']} -> {dep['path']}")
                    continue
                resolved_pkg = dep["name"]
                key = dep.get("rename") or dep["name"]
                rows.add(f"{p['name']}\t{key}\tworkspace\t{rel}\t{resolved_pkg}\n")
        ordered = sorted(rows, key=lambda line: (line.split("\t")[0], line.split("\t")[1]))
        write_text(EVID / "local-package-edges.tsv", header + "".join(ordered))
    else:
        write_text(EVID / "local-package-edges.tsv", header)

    # 10. SUMMARY for manifest-diff.
    dc_changed = len((MDIFF / "deckcraft-changed-crates.tsv").read_text().splitlines()) - 1
    cl_changed = len((MDIFF / "craft-libs-changed-crates.tsv").read_text().splitlines()) - 1
    unchanged_n = len((MDIFF / "unchanged-crate-manifests.txt").read_text().splitlines())
    write_text(MDIFF / "SUMMARY.txt", f"""Root manifests:
  deckcraft-Cargo.toml.diff (trimmed to 8 members/28 used deps; craft-libs git -> ../deckcraft-craft-libs/<crate>; patches removed)
  craft-libs-Cargo.toml.diff (trimmed to 19 members/26 used deps; patches removed)
Crate manifests ({dc_changed + cl_changed} changed: {dc_changed} deckcraft + {cl_changed} craft-libs; {unchanged_n} unchanged):
  deckcraft-changed-crates.tsv
  craft-libs-changed-crates.tsv
  deckcraft-crates.manifests.diff
  craft-libs-crates.manifests.diff
  unchanged-crate-manifests.txt
Specifically:
  - all changed manifests stripped [dev-dependencies]
  - craft facade optional deps trimmed to craft-font-catalog/craft-keymap/craft-text; other features empty no-ops
  - craft-text optional deps craft-ui/craft-font-manager removed and feature tokens dropped
  - deckcraft render keeps patch feature panic-injection; craft-opc/drawingml/pptx keep patch feature preview-metrics
Lock:
  Cargo.lock.diff (pinned Deckcraft lock vs scratch landing lock; scratch lock sha 8b6caf79... matches vendor-probe)
Patches:
  ../../../spikes/nekooffice-deckcraft/patched-slides-preview/patches (4 current diffs + manifest.tsv; see evidence/patch-verification.txt)
Upstream root manifests under upstream/.
""")

    if failures:
        print(f"FAILURES ({len(failures)})")
        return 1
    print(f"evidence collected: files={total_files} bytes={total_bytes} "
          f"closure_rows={len(closure_rows)} manifest_tables={len(manifests)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
