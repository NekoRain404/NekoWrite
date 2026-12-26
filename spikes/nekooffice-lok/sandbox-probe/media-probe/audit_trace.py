#!/usr/bin/env python3
"""Audit in-sandbox strace traces for the media probe.

Parses strace -ff output from a hardened worker run and reports:
- syscalls not present in the production allow-clone allowlist,
- ENOSYS returns (seccomp-denied) from the filtered trace,
- execve/execveat attempts beyond the launch chain,
- socket/connect domains and non-AF_UNIX attempts,
- openat/path access into system/codec/plugin paths,
- mmap/mprotect PROT_EXEC and clone flags.
Read-only over trace files; prints AUDIT_* lines.
"""
import collections
import pathlib
import re
import sys

PATH_SYSCALLS = {
    "openat", "open", "openat2", "access", "faccessat", "faccessat2",
    "newfstatat", "statx", "stat", "lstat", "readlink", "readlinkat",
    "unlink", "unlinkat", "rename", "renameat", "renameat2", "mkdir",
    "mkdirat", "chdir", "execve", "execveat", "symlink", "symlinkat",
    "link", "linkat", "truncate", "chmod", "fchmodat", "statfs", "fstatfs",
}
SANDBOX_PREFIXES = (
    "/opt", "/app", "/in", "/out", "/profile", "/cache", "/run", "/tmp",
    "/dev", "/proc", "/sys",
)
RUNTIME_LIB_PREFIXES = ("/usr/lib", "/lib", "/lib64")
CODEC_PLUGIN_RE = re.compile(
    r"(?i)(gstreamer|gst[-_.]|ffmpeg|libav|avcodec|libvlc|/vlc|pulse|pipewire|alsa|codec|plugin)"
)
LINE_RE = re.compile(r"^(?:\[pid\s+\d+\]\s+|\d+\s+)?([a-zA-Z_][a-zA-Z0-9_]*)\((.*)$")


def load_syscall_numbers():
    numbers = {}
    path = pathlib.Path("/usr/include/asm/unistd_64.h")
    try:
        text = path.read_text()
    except OSError:
        return numbers
    for name, nr in re.findall(r"#define\s+__NR_(\w+)\s+(\d+)", text):
        numbers[name] = int(nr)
    return numbers


def split_call(line):
    """Return (name, args, result) for a completed strace syscall line."""
    if line.startswith("<...") or line.lstrip().startswith("+++") or " --- " in line[:8]:
        return None
    m = LINE_RE.match(line)
    if not m:
        return None
    name, rest = m.group(1), m.group(2)
    if "<unfinished" in rest:
        return None
    last = None
    for m2 in re.finditer(r"\)\s+=\s+", rest):
        last = m2
    if last is None:
        # e.g. `+++ exited with 0 +++` or resumed lines
        return None
    return name, rest[:last.start()], rest[last.end():].strip()


def quoted(args):
    return re.findall(r'"((?:[^"\\]|\\.)*)"', args)


def classify_path(path):
    if path == "/" or any(path == p or path.startswith(p + "/") for p in SANDBOX_PREFIXES):
        return "sandbox"
    if any(path.startswith(p) for p in RUNTIME_LIB_PREFIXES):
        return "runtime"
    return "external"


def result_ok(result):
    return result.startswith(("0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0x"))


def result_errno(result):
    if not result.startswith("-1"):
        return ""
    parts = result.split()
    return parts[1] if len(parts) > 1 else "?"


def main() -> int:
    if len(sys.argv) < 4:
        print("usage: audit_trace.py <trace-dir> <allowlist.rs> <plain|filtered> [label]",
              file=sys.stderr)
        return 2
    trace_dir = pathlib.Path(sys.argv[1])
    allowlist_rs = pathlib.Path(sys.argv[2])
    mode = sys.argv[3]
    label = sys.argv[4] if len(sys.argv) > 4 else trace_dir.name

    allow_src = allowlist_rs.read_text()
    allowed = set(re.findall(r'\(\s*\d+,\s*"([a-z0-9_]+)"\s*\)', allow_src))
    # Production filter is allow-clone: clone3 removed, clone(thread-only) added.
    prod_allowed = (allowed - {"clone3"}) | {"clone"}
    syscall_numbers = load_syscall_numbers()

    counts = collections.Counter()
    sample = {}
    enosys = collections.Counter()
    enosys_sample = {}
    eperm = collections.Counter()
    execs = collections.Counter()
    exec_extra = collections.Counter()
    socket_domains = collections.Counter()
    socket_err = collections.Counter()
    net_calls = collections.Counter()
    non_unix_net = collections.Counter()
    paths = collections.Counter()
    path_results = collections.defaultdict(collections.Counter)
    fd_paths = {}
    mmap_exec = 0
    mmap_exec_anon = 0
    mmap_exec_files = collections.Counter()
    mprotect_exec = 0
    clone_total = 0
    clone_threadlike = 0
    clone_other = collections.Counter()
    clone3_total = 0

    files = sorted(
        p for p in trace_dir.iterdir()
        if p.is_file() and p.name.startswith("trace")
    )
    lines_total = 0
    for path in files:
        for line in path.read_text(errors="replace").splitlines():
            lines_total += 1
            parsed = split_call(line)
            if not parsed:
                continue
            name, args, result = parsed
            counts[name] += 1
            if name not in sample:
                sample[name] = line[:200]
            if "ENOSYS" in result:
                enosys[name] += 1
                enosys_sample.setdefault(name, line[:200])
            if "= -1 EPERM" in result or " EPERM " in result:
                eperm[name] += 1

            if name in PATH_SYSCALLS:
                for q in quoted(args):
                    if q.startswith("/"):
                        paths[q] += 1
                        path_results[q][result_errno(result) or "ok"] += 1
                        if name == "openat" or name == "open":
                            try:
                                fd = int(result.strip())
                                fd_paths[fd] = q
                            except ValueError:
                                pass
            if name == "close":
                try:
                    fd_paths.pop(int(args.strip()), None)
                except ValueError:
                    pass

            if name in ("execve", "execveat"):
                qs = quoted(args)
                target = qs[0] if qs else "?"
                key = (name, target)
                execs[key] += 1
                if target not in ("/app/ely-lok-worker", "/app/media_probe"):
                    exec_extra[target] += 1
            if name == "socket":
                dom = args.split(",", 1)[0].strip()
                socket_domains[dom] += 1
                if dom != "AF_UNIX":
                    socket_err[dom] += 1
            if name in ("connect", "bind", "listen", "accept", "accept4", "sendto", "recvfrom"):
                net_calls[name] += 1
                if ("AF_INET" in args or "sin_port" in args or "sin6_port" in args
                        or "AF_INET6" in args or "AF_NETLINK" in args or "AF_PACKET" in args):
                    non_unix_net[name] += 1

            if name == "mmap" and "PROT_EXEC" in args:
                mmap_exec += 1
                parts = [p.strip() for p in args.split(",")]
                flags = parts[3] if len(parts) >= 4 else ""
                if "MAP_ANONYMOUS" in flags:
                    mmap_exec_anon += 1
                else:
                    fd_field = parts[4] if len(parts) >= 5 else "?"
                    try:
                        fd = int(fd_field)
                    except ValueError:
                        fd = -1
                    fname = fd_paths.get(fd, f"fd={fd_field}")
                    mmap_exec_files[fname] += 1
            if name == "mprotect" and "PROT_EXEC" in args:
                mprotect_exec += 1
            if name == "clone":
                clone_total += 1
                m = re.search(r"flags=([A-Z0-9_|]+)", args)
                flags = m.group(1) if m else ""
                if "CLONE_VM" in flags and "CLONE_THREAD" in flags:
                    clone_threadlike += 1
                else:
                    clone_other[flags or "?"] += 1
            if name == "clone3":
                clone3_total += 1

    missing_all = {
        name: count for name, count in counts.items()
        if name not in prod_allowed and not (mode == "filtered" and name == "seccomp")
    }
    clone3_missing = missing_all.get("clone3", 0)
    missing = {k: v for k, v in missing_all.items() if k != "clone3"}
    enosys_unexpected = sum(
        c for name, c in enosys.items() if name != "clone3"
    )
    external_paths = {
        p: c for p, c in paths.items() if classify_path(p) == "external"
    }
    codec_paths = {
        p: c for p, c in paths.items() if CODEC_PLUGIN_RE.search(p)
    }
    codec_mmap = {
        p: c for p, c in mmap_exec_files.items() if CODEC_PLUGIN_RE.search(p)
    }
    external_mmap = {
        p: c for p, c in mmap_exec_files.items()
        if not p.startswith("/") or classify_path(p) == "external"
    }

    print(f"AUDIT label={label} mode={mode} trace_files={len(files)} trace_lines={lines_total}")
    print(f"SYSCALL_DISTINCT n={len(counts)}")
    print(f"SYSCALL_TOTAL n={sum(counts.values())}")
    print(
        f"SYSCALL_MISSING_FROM_ALLOWLIST count={len(missing)} "
        f"names={sorted(missing)} expected_clone3_fallback={clone3_missing}"
    )
    for name in sorted(missing, key=lambda n: (-missing[n], n)):
        nr = syscall_numbers.get(name, "?")
        print(
            f"SYSCALL_MISSING name={name} nr={nr} count={missing[name]} "
            f"sample={sample[name]!r}"
        )
    print(f"ENOSYS_TOTAL n={sum(enosys.values())} unexpected={enosys_unexpected}")
    for name in sorted(enosys, key=lambda n: (-enosys[n], n)):
        nr = syscall_numbers.get(name, "?")
        expected = name == "clone3"
        print(
            f"ENOSYS syscall={name} nr={nr} count={enosys[name]} "
            f"expected_fallback={expected} sample={enosys_sample[name]!r}"
        )
    if eperm:
        print(f"EPERM_BY_SYSCALL {dict(eperm)}")
    print(
        f"EXEC_AUDIT total={sum(execs.values())} distinct_targets={len(execs)} "
        f"extra={dict(exec_extra)}"
    )
    for (name, target), count in sorted(execs.items()):
        print(f"EXEC_CALL name={name} target={target} count={count}")
    print(
        f"SOCKET_AUDIT domains={dict(socket_domains)} non_unix={dict(socket_err)} "
        f"net_calls={dict(net_calls)} non_unix_net={dict(non_unix_net)}"
    )
    print(f"PATH_AUDIT distinct={len(paths)}")
    print(
        f"PATH_EXTERNAL distinct={len(external_paths)} "
        f"total={sum(external_paths.values())}"
    )
    for p in sorted(external_paths, key=lambda x: (-external_paths[x], x))[:40]:
        results = dict(path_results[p])
        print(f"PATH_EXTERNAL_ENTRY path={p} count={external_paths[p]} results={results}")
    print(
        f"PATH_CODEC_PLUGIN distinct={len(codec_paths)} total={sum(codec_paths.values())} "
        f"paths={sorted(codec_paths)}"
    )
    print(
        f"MMAP_EXEC total={mmap_exec} anonymous={mmap_exec_anon} "
        f"file_backed={mmap_exec - mmap_exec_anon} distinct_files={len(mmap_exec_files)}"
    )
    for p, c in sorted(mmap_exec_files.items(), key=lambda kv: (-kv[1], kv[0]))[:20]:
        print(f"MMAP_EXEC_FILE path={p} count={c}")
    print(
        f"MPROTECT_EXEC total={mprotect_exec} "
        f"mmap_codec_plugin={sorted(codec_mmap)} mmap_external={sorted(external_mmap)}"
    )
    print(
        f"CLONE_AUDIT clone={clone_total} thread_like={clone_threadlike} "
        f"non_thread={dict(clone_other)} clone3={clone3_total}"
    )
    audit_ok = (
        not missing
        and enosys_unexpected == 0
        and not exec_extra
        and not socket_err
        and not non_unix_net
        and not codec_paths
        and not codec_mmap
    )
    print(
        f"AUDIT_RESULT label={label} mode={mode} clean={audit_ok} "
        f"missing_allowlist={len(missing)} enosys_unexpected={enosys_unexpected} "
        f"exec_extra={len(exec_extra)} non_unix_socket={sum(socket_err.values())} "
        f"external_paths={len(external_paths)} codec_plugin_paths={len(codec_paths)} "
        f"mmap_exec={mmap_exec}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
