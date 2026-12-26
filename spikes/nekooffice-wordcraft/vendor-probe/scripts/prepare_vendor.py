#!/usr/bin/env python3
"""Prepare the self-contained vendor workspace under vendor-probe/.

- Wordcraft crates were extracted with git archive from 03aa92e...
- craft-libs crates were extracted with git archive from c09cc994...
- This script rewrites the two upstream root manifests to trimmed workspace roots,
  rewrites Wordcraft's craft-libs git deps to local path deps, and removes
  dev-dependencies / unused optional image codec features from vendored manifests
  so the read-only codec probe needs only the minimal closure.
The edits are recorded as unified diffs under manifest-diff/.
"""
import json
import subprocess
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
VP = ROOT / "spikes/nekooffice-wordcraft/vendor-probe"
WC_REV = "03aa92e062aef3b340476a6aca43a7f24d775e37"
CL_REV = "c09cc994ba803972cbf7ae7f0c911035a6f43ce4"

WC = VP / "vendor/wordcraft"
CL = VP / "vendor/craft-libs"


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


def rewrite_image_codecs(text: str) -> str:
    drop_deps = ("craft-heif", "craft-jxl", "craft-video")
    empty_features = ("heif", "jxl", "avif-decode")
    out = []
    for line in text.splitlines(keepends=True):
        s = line.strip()
        if any(s.startswith(k + " =") or s.startswith(k + "=") for k in drop_deps):
            continue
        if any(s.startswith(k + " =") or s.startswith(k + "=") for k in empty_features):
            k = s.split("=", 1)[0].strip()
            out.append(f"{k} = []\n")
            continue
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


def write_dep_section(f, title, deps):
    f.write(f"[{title}]\n")
    for k in sorted(deps):
        f.write(f"{k} = {toml_val(deps[k])}\n")
    f.write("\n")


def workspace_keys(manifest_paths):
    keys = set()
    for p in manifest_paths:
        m = tomllib.loads(p.read_text())
        def walk(sec):
            for k, v in m.get(sec, {}).items():
                if isinstance(v, dict) and v.get("workspace"):
                    keys.add(k)
        walk("dependencies")
        for ts in m.get("target", {}).values():
            for k, v in ts.get("dependencies", {}).items():
                if isinstance(v, dict) and v.get("workspace"):
                    keys.add(k)
    return keys


def main():
    # ----- strip dev-dependencies and the unused optional codec links -----
    manifests = []
    for repo in (WC, CL):
        for p in sorted((repo / "crates").glob("*/Cargo.toml")):
            text = p.read_text()
            text = strip_dev_deps(text)
            if repo == CL and p.parent.name == "image-codecs":
                text = rewrite_image_codecs(text)
            p.write_text(text)
            manifests.append(p)

    # ----- craft-libs package-name -> extracted relative path map -----
    cl_pkg_path = {}
    for p in sorted((CL / "crates").glob("*/Cargo.toml")):
        m = tomllib.loads(p.read_text())
        cl_pkg_path[m["package"]["name"]] = p.parent.relative_to(CL).as_posix()

    wc_root_orig = tomllib.loads(
        subprocess.check_output(
            ["git", "-C", str(ROOT / "references/nekooffice/wordcraft"), "show", f"{WC_REV}:Cargo.toml"],
            text=True,
        )
    )
    cl_root_orig = tomllib.loads(
        subprocess.check_output(
            ["git", "-C", str(ROOT / "references/nekooffice/craft-libs"), "show", f"{CL_REV}:Cargo.toml"],
            text=True,
        )
    )

    # ----- Wordcraft trimmed root -----
    wc_manifests = [WC / d / "Cargo.toml" for d in ("crates/doc", "crates/docx", "crates/formats", "crates/geom")]
    wc_keys = workspace_keys(wc_manifests)
    wc_ws = wc_root_orig["workspace"]["dependencies"]
    missing = sorted(k for k in wc_keys if k not in wc_ws)
    assert not missing, f"wordcraft workspace keys missing: {missing}"
    wc_deps = {}
    for k in sorted(wc_keys):
        raw = wc_ws[k]
        if not isinstance(raw, dict):
            wc_deps[k] = raw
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
            assert (WC / v["path"] / "Cargo.toml").exists(), (k, v["path"])
        wc_deps[k] = v

    with (WC / "Cargo.toml").open("w") as f:
        f.write("[workspace]\nresolver = \"3\"\nmembers = [\n")
        for d in ("crates/doc", "crates/docx", "crates/formats", "crates/geom"):
            f.write(f'  "{d}",\n')
        f.write("]\n\n")
        f.write("[workspace.package]\n")
        for k, v in wc_root_orig["workspace"]["package"].items():
            f.write(f"{k} = {toml_val(v)}\n")
        f.write("\n[workspace.lints.rust]\n")
        for k, v in wc_root_orig["workspace"]["lints"]["rust"].items():
            f.write(f"{k} = {toml_val(v)}\n")
        f.write("\n[workspace.lints.clippy]\n")
        for k, v in wc_root_orig["workspace"]["lints"]["clippy"].items():
            f.write(f"{k} = {toml_val(v)}\n")
        f.write("\n")
        write_dep_section(f, "workspace.dependencies", wc_deps)

    # ----- craft-libs trimmed root -----
    cl_manifests = sorted((CL / "crates").glob("*/Cargo.toml"))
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
        for p in sorted((CL / "crates").glob("*/Cargo.toml")):
            f.write(f'  "{p.parent.relative_to(CL).as_posix()}",\n')
        f.write("]\n\n")
        f.write("[workspace.package]\n")
        for k, v in cl_root_orig["workspace"]["package"].items():
            f.write(f"{k} = {toml_val(v)}\n")
        for lname in ("rust", "cargo", "clippy"):
            lints = cl_root_orig["workspace"]["lints"].get(lname)
            if lints:
                f.write(f"\n[workspace.lints.{lname}]\n")
                for k, v in lints.items():
                    f.write(f"{k} = {toml_val(v)}\n")
        f.write("\n")
        write_dep_section(f, "workspace.dependencies", cl_deps)

    print(f"prepared: wordcraft deps={len(wc_deps)} craft-libs deps={len(cl_deps)} manifests={len(manifests)}")


if __name__ == "__main__":
    main()
