#!/usr/bin/env python3
"""Union syscall sets across media-probe trace dirs (plain + filtered).

Read-only; prints UNION_* lines. Production filter is allow-clone
(allowlist minus clone3 plus thread-only clone).
"""
import pathlib
import re
import sys

LINE_RE = re.compile(r"^(?:\[pid\s+\d+\]\s+|\d+\s+)?([a-zA-Z_][a-zA-Z0-9_]*)\(")


def names_in_dir(d):
    names = set()
    for f in sorted(d.glob("trace*")):
        for line in f.read_text(errors="replace").splitlines():
            m = LINE_RE.match(line)
            if m and not line.startswith("<..."):
                names.add(m.group(1))
    return names


def main() -> int:
    root = pathlib.Path(sys.argv[1])
    allow_src = pathlib.Path(sys.argv[2]).read_text()
    allowed = set(re.findall(r'\(\s*\d+,\s*"([a-z0-9_]+)"\s*\)', allow_src))
    prod = (allowed - {"clone3"}) | {"clone"}
    ok = True
    for mode in ("plain", "filtered"):
        union = set()
        per_sample = {}
        for sample_dir in sorted(p for p in root.iterdir() if p.is_dir()):
            d = sample_dir / mode
            if not d.is_dir():
                continue
            names = names_in_dir(d)
            per_sample[sample_dir.name] = len(names)
            union |= names
        allowed_extra = {"seccomp"} if mode == "filtered" else set()
        missing_all = union - prod - allowed_extra
        missing = sorted(missing_all - {"clone3"})
        if missing:
            ok = False
        print(
            f"UNION mode={mode} samples={len(per_sample)} distinct={len(union)} "
            f"missing_from_allowlist={missing} expected_clone3_fallback={'clone3' in missing_all} "
            f"clone3_present={'clone3' in union} clone_present={'clone' in union} "
            f"launcher_seccomp={'seccomp' in union}"
        )
        print(f"UNION_PER_SAMPLE mode={mode} {per_sample}")
        print(f"UNION_NAMES mode={mode} {sorted(union)}")
    print(f"UNION_RESULT clean={ok}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
