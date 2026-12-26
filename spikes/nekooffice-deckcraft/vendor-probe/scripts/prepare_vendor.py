#!/usr/bin/env python3
"""Prepare the self-contained Deckcraft HOLD vendor workspace under vendor-probe/.

Inputs are the git-archive extractions of Deckcraft cf4aeb02 and craft-libs c7f3ca30
followed by the four recorded patches (patches/manifest.tsv hashes verified).
This script trims the two workspace roots, rewrites Deckcraft's craft-libs git deps
to relative path deps, strips dev-dependencies and unused optional workspace deps
from the facade crates, so only the minimal closure builds offline.
All edits are captured in manifest-diff/.
"""
import json
import subprocess
import tomllib
from pathlib import Path

VP = Path(__file__).resolve().parents[1]
ROOT = VP.parents[2]
DC = VP / "vendor/deckcraft"
CL = VP / "vendor/craft-libs"
DC_REV = "cf4aeb02a34afd3d2a900f551ec5d454497c9920"
CL_REV = "c7f3ca30aba60683533097983e3a3a18eace6348"

CRAFT_MP = CL / "crates/craft/Cargo.toml"
CRAFT_TEXT_MP = CL / "crates/text/Cargo.toml"


def strip_dev_deps(text: str) -> str:
    out = []
    skip = False
    for line in text.splitlines(keepends=True):
        s = line.strip()
        if s.startswith("[") and s.endswith("]"):
            sec = s[1:-1].strip()
            skip = sec == "dev-dependencies" or sec.endswith(".dev-dependencies")
        if not skip:
            out.append(line)
    return "".join(out)


def section_text(text: str, name: str) -> str:
    out = []
    inside = False
    for line in text.splitlines(keepends=True):
        s = line.strip()
        if s.startswith("[") and s.endswith("]"):
            inside = s[1:-1].strip() == name
            if inside:
                continue
        if inside:
            out.append(line)
    return "".join(out)


def toml_val(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, (int, float)):
        return str(v)
    if isinstance(v, str):
        return json.dumps(v)
    if isinstance(v, list):
        return "[" + ", ".join(toml_val(x) for x in v) + "]"
    if isinstance(v, dict):
        return "{ " + ", ".join(f"{k} = {toml_val(x)}" for k, x in v.items()) + " }"
    raise TypeError(type(v))


def rewrite_craft_facade():
    orig = tomllib.loads(CRAFT_MP.read_text())
    deps = orig["dependencies"]
    keep_opt = {"craft-font-catalog", "craft-text", "craft-keymap"}
    out = []
    out.append("[package]\n")
    for k in ("name", "description", "version", "edition", "license", "rust-version", "repository"):
        if k in orig["package"]:
            v = orig["package"][k]
            out.append(f"{k} = {v}\n" if isinstance(v, str) else f"{k}.workspace = true\n")
    # The package fields above that were workspace-inherited are written in the same
    # "version.workspace = true" spelling; rebuild them precisely below.
    out = ["[package]\n", f'name = "{orig["package"]["name"]}"\n',
           f'description = {toml_val(orig["package"]["description"])}\n']
    for k in ("version", "edition", "license", "rust-version", "repository"):
        if k in orig["package"]:
            out.append(f"{k}.workspace = true\n")
    out.append("\n[lints]\nworkspace = true\n\n[dependencies]\n")
    for k, v in deps.items():
        optional = isinstance(v, dict) and v.get("optional")
        if optional and k not in keep_opt:
            continue
        out.append(f"{k} = {toml_val(v)}\n")
    out.append("\n[features]\n")
    need = {
        "font-catalog": orig["features"]["font-catalog"],
        "keymap": orig["features"]["keymap"],
        "text": orig["features"]["text"],
    }
    for k in orig["features"]:
        out.append(f"{k} = {toml_val(need.get(k, []))}\n")
    CRAFT_MP.write_text("".join(out))


def rewrite_craft_text():
    text = CRAFT_TEXT_MP.read_text()
    orig = tomllib.loads(text)
    unwanted_deps = {"craft-ui", "craft-font-manager"}
    # Drop the two optional workspace dependency lines from [dependencies].
    new_text = []
    sec = None
    for line in text.splitlines(keepends=True):
        s = line.strip()
        if s.startswith("[") and s.endswith("]"):
            sec = s[1:-1].strip()
        if sec == "dependencies" and any(
            s.startswith(k + " =") or s.startswith(k + "=") for k in unwanted_deps
        ):
            continue
        new_text.append(line)
    text = "".join(new_text)
    # Remove references to those two deps from feature lists; keep every other token.
    features = {}
    for k, v in orig["features"].items():
        toks = []
        for t in v:
            if "craft-ui" in t or "craft-font-manager" in t:
                continue
            toks.append(t)
        features[k] = toks
    # Replace the [features] section with the filtered one.
    lines = text.splitlines(keepends=True)
    out = []
    i = 0
    while i < len(lines):
        line = lines[i]
        s = line.strip()
        if s == "[features]":
            # Skip until next section header.
            i += 1
            while i < len(lines):
                s2 = lines[i].strip()
                if s2.startswith("[") and s2.endswith("]"):
                    break
                i += 1
            out.append("[features]\n")
            for k, v in orig["features"].items():
                out.append(f"{k} = {toml_val(features[k])}\n")
            out.append("\n")
            continue
        out.append(line)
        i += 1
    CRAFT_TEXT_MP.write_text("".join(out))


def workspace_keys(manifest_paths):
    keys = set()
    for p in manifest_paths:
        m = tomllib.loads(p.read_text())
        for k, v in m.get("dependencies", {}).items():
            if isinstance(v, dict) and v.get("workspace"):
                keys.add(k)
        for ts in m.get("target", {}).values():
            for k, v in ts.get("dependencies", {}).items():
                if isinstance(v, dict) and v.get("workspace"):
                    keys.add(k)
    return keys


def main():
    # Verify selected crate sets are present.
    dc_dirs = ["anim", "color", "fonts", "geom", "model", "pptx", "render", "text"]
    cl_dirs = ["craft", "audio", "behavior", "cfb", "drawingml", "font-catalog", "host",
               "i18n", "keymap", "media", "metafile", "opc", "pptx", "text", "theme",
               "tracked", "ui-macros", "xml", "zip"]
    for d in dc_dirs:
        assert (DC / "crates" / d / "Cargo.toml").exists(), d
    for d in cl_dirs:
        assert (CL / "crates" / d / "Cargo.toml").exists(), d

    # Strip dev-dependencies from every vendored crate manifest first.
    for repo in (DC, CL):
        for mp in sorted((repo / "crates").glob("*/Cargo.toml")):
            mp.write_text(strip_dev_deps(mp.read_text()))
    rewrite_craft_facade()
    rewrite_craft_text()

    # Map craft-libs package names to their extracted crate directories.
    cl_pkg_path = {}
    for mp in sorted((CL / "crates").glob("*/Cargo.toml")):
        m = tomllib.loads(mp.read_text())
        cl_pkg_path[m["package"]["name"]] = mp.parent.relative_to(CL).as_posix()

    dc_root_orig = tomllib.loads(subprocess.check_output(
        ["git", "-C", str(ROOT / "references/nekooffice/deckcraft"), "show", f"{DC_REV}:Cargo.toml"], text=True))
    cl_root_orig = tomllib.loads(subprocess.check_output(
        ["git", "-C", str(ROOT / "references/nekooffice/craft-libs"), "show", f"{CL_REV}:Cargo.toml"], text=True))

    # ----- Deckcraft trimmed root -----
    dc_manifests = [DC / "crates" / d / "Cargo.toml" for d in dc_dirs]
    dc_keys = workspace_keys(dc_manifests)
    dc_ws = dc_root_orig["workspace"]["dependencies"]
    missing = sorted(k for k in dc_keys if k not in dc_ws)
    assert not missing, f"deckcraft workspace keys missing: {missing}"
    dc_deps = {}
    for k in sorted(dc_keys):
        raw = dc_ws[k]
        if not isinstance(raw, dict):
            dc_deps[k] = raw
            continue
        v = dict(raw)
        if "git" in v:
            assert "craft-libs" in v["git"], (k, v)
            pkg = v.get("package", k)
            assert pkg in cl_pkg_path, (k, pkg)
            v.pop("git", None)
            v.pop("rev", None)
            v["path"] = f"../craft-libs/{cl_pkg_path[pkg]}"
        elif "path" in v:
            assert (DC / v["path"] / "Cargo.toml").exists(), (k, v["path"])
        dc_deps[k] = v

    with (DC / "Cargo.toml").open("w") as f:
        f.write("[workspace]\nresolver = \"3\"\nmembers = [\n")
        for d in dc_dirs:
            f.write(f'  "crates/{d}",\n')
        f.write("]\n\n[workspace.package]\n")
        for k, v in dc_root_orig["workspace"]["package"].items():
            f.write(f"{k} = {toml_val(v)}\n")
        for lname, lints in dc_root_orig["workspace"].get("lints", {}).items():
            f.write(f"\n[workspace.lints.{lname}]\n")
            for k, v in lints.items():
                f.write(f"{k} = {toml_val(v)}\n")
        f.write("\n[workspace.dependencies]\n")
        for k in sorted(dc_deps):
            f.write(f"{k} = {toml_val(dc_deps[k])}\n")
        f.write("\n")

    # ----- craft-libs trimmed root -----
    cl_manifests = [CL / "crates" / d / "Cargo.toml" for d in cl_dirs]
    cl_keys = workspace_keys(cl_manifests)
    cl_ws = cl_root_orig["workspace"]["dependencies"]
    missing = sorted(k for k in cl_keys if k not in cl_ws)
    assert not missing, f"craft-libs workspace keys missing: {missing}"
    cl_deps = {}
    for k in sorted(cl_keys):
        raw = cl_ws[k]
        if not isinstance(raw, dict):
            cl_deps[k] = raw
            continue
        v = dict(raw)
        assert "git" not in v, (k, v)
        if "path" in v:
            assert (CL / v["path"] / "Cargo.toml").exists(), (k, v["path"])
        cl_deps[k] = v

    with (CL / "Cargo.toml").open("w") as f:
        f.write("[workspace]\nresolver = \"3\"\nmembers = [\n")
        for d in cl_dirs:
            f.write(f'  "crates/{d}",\n')
        f.write("]\n\n[workspace.package]\n")
        for k, v in cl_root_orig["workspace"]["package"].items():
            f.write(f"{k} = {toml_val(v)}\n")
        for lname, lints in cl_root_orig["workspace"].get("lints", {}).items():
            f.write(f"\n[workspace.lints.{lname}]\n")
            for k, v in lints.items():
                f.write(f"{k} = {toml_val(v)}\n")
        f.write("\n[workspace.dependencies]\n")
        for k in sorted(cl_deps):
            f.write(f"{k} = {toml_val(cl_deps[k])}\n")
        f.write("\n")

    print(f"prepared: deckcraft deps={len(dc_deps)} craft-libs deps={len(cl_deps)}")


if __name__ == "__main__":
    main()
