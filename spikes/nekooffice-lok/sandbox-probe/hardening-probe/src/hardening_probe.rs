// Hardening probe for the real ely-lok-worker: bwrap seccomp/mount flags,
// supervisor user-namespace mounts, resource limits, and teardown cleanup.
#[allow(dead_code)]
#[path = "bwrap.rs"]
mod bwrap;
#[allow(dead_code)]
#[path = "wire.rs"]
mod wire;
#[allow(dead_code)]
#[path = "media_fixture.rs"]
mod media_fixture;
#[allow(dead_code)]
#[path = "proc_monitor.rs"]
mod proc_monitor;
#[allow(dead_code)]
#[path = "media_probe.rs"]
mod media_probe;
#[allow(dead_code)]
#[path = "timeout_probe.rs"]
mod timeout_probe;

use bwrap::{
    Launched, Plan, RuntimeFile, launch, make_private_dir, read_pgrp, scan_token, signal_pgrp,
    status_text, wait_token_gone,
};
use std::collections::BTreeMap;
use std::env;
use std::ffi::{CString, c_char, c_int, c_ulong, c_void};
use std::fs;
use std::io::{self, Read};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::thread;
use std::time::{Duration, Instant};
use wire::{
    Conn, Reply, Unpack, VERSION, T_BUILD_ID, T_CLOSE_DOC, T_LOAD, T_POST_UNO, T_SAVE_AS,
    T_SHUTDOWN, T_OK, expect_ok, file_url_of, pack_u64, parse_load, payload_for_load,
    payload_for_save, payload_for_uno,
};

const READY: &str = "ely-lok-worker: listening";
const EXPECTED_BUILD: &str = "8221e31b3ac356a1623c672912a3d2b492f7e3d1";

unsafe extern "C" {
    fn getuid() -> u32;
    fn getgid() -> u32;
    fn unshare(flags: i32) -> i32;
    fn mount(
        source: *const c_char,
        target: *const c_char,
        fstype: *const c_char,
        flags: c_ulong,
        data: *const c_void,
    ) -> c_int;
}

const CLONE_NEWNS: i32 = 0x0002_0000;
const CLONE_NEWUSER: i32 = 0x1000_0000;
const MS_NOSUID: c_ulong = 2;
const MS_NODEV: c_ulong = 4;
const MS_NOEXEC: c_ulong = 8;
const MS_RDONLY: c_ulong = 1;
const MS_REMOUNT: c_ulong = 32;
const MS_BIND: c_ulong = 4096;
const MS_REC: c_ulong = 16384;
const MS_PRIVATE: c_ulong = 1 << 18;

const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;
const SECCOMP_RET_ERRNO: u32 = 0x0005_0000;
const SECCOMP_RET_KILL_PROCESS: u32 = 0x8000_0000;
const AUDIT_ARCH_X86_64: u32 = 0xc000_003e;
const EPERM: u32 = 1;

#[derive(Clone, Copy, Default)]
struct Variant {
    supervisor: bool,
    seccomp: bool,
    deny_sockets: bool,
}

fn parse_variant(text: &str) -> io::Result<Variant> {
    let variant = match text {
        "baseline" => Variant::default(),
        "seccomp" => Variant {
            seccomp: true,
            deny_sockets: true,
            ..Variant::default()
        },
        "seccomp-escape" => Variant {
            seccomp: true,
            ..Variant::default()
        },
        "supervisor" => Variant {
            supervisor: true,
            ..Variant::default()
        },
        "hardened" => Variant {
            supervisor: true,
            seccomp: true,
            deny_sockets: true,
        },
        "hardened-escape" => Variant {
            supervisor: true,
            seccomp: true,
            ..Variant::default()
        },
        other => return err(format!("unknown variant {other}")),
    };
    Ok(variant)
}

fn err<T>(what: impl Into<String>) -> io::Result<T> {
    Err(io::Error::other(what.into()))
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SockFilter {
    code: u16,
    jt: u8,
    jf: u8,
    k: u32,
}

fn bpf_ld(offset: u32) -> SockFilter {
    SockFilter { code: 0x20, jt: 0, jf: 0, k: offset }
}

fn bpf_jeq(k: u32, jt: u8, jf: u8) -> SockFilter {
    SockFilter { code: 0x15, jt, jf, k }
}

fn bpf_ret(k: u32) -> SockFilter {
    SockFilter { code: 0x06, jt: 0, jf: 0, k }
}

fn build_bpf(deny_sockets: bool) -> Vec<u8> {
    let mut ins = Vec::new();
    ins.push(bpf_ld(4)); // seccomp_data.arch
    ins.push(bpf_jeq(AUDIT_ARCH_X86_64, 1, 0));
    ins.push(bpf_ret(SECCOMP_RET_KILL_PROCESS));
    ins.push(bpf_ld(0)); // seccomp_data.nr
    // Escape/privilege syscalls that the worker has no legitimate use for.
    let deny = [
        101u32, // ptrace
        103,    // syslog
        155,    // pivot_root
        159,    // adjtimex
        161,    // chroot
        163,    // acct
        164,    // settimeofday
        165,    // mount
        166,    // umount2
        167,    // swapon
        168,    // swapoff
        169,    // reboot
        170,    // sethostname
        171,    // setdomainname
        172,    // iopl
        173,    // ioperm
        175,    // init_module
        176,    // delete_module
        227,    // clock_settime
        246,    // kexec_load
        248,    // add_key
        249,    // request_key
        250,    // keyctl
        272,    // unshare
        298,    // perf_event_open
        304,    // open_by_handle_at
        305,    // clock_adjtime
        308,    // setns
        310,    // process_vm_readv
        311,    // process_vm_writev
        313,    // finit_module
        320,    // kexec_file_load
        321,    // bpf
        323,    // userfaultfd
    ];
    for nr in deny {
        ins.push(bpf_jeq(nr, 0, 1));
        ins.push(bpf_ret(SECCOMP_RET_ERRNO | EPERM));
    }
    if deny_sockets {
        // Allow only AF_UNIX sockets; the network namespace already isolates
        // routing, this is defence in depth and proves argument filtering.
        ins.push(bpf_jeq(41, 0, 3)); // socket
        ins.push(bpf_ld(16)); // args[0] low 32 bits
        ins.push(bpf_jeq(1 /* AF_UNIX */, 1, 0));
        ins.push(bpf_ret(SECCOMP_RET_ERRNO | EPERM));
    }
    ins.push(bpf_ret(SECCOMP_RET_ALLOW));
    let mut bytes = Vec::with_capacity(ins.len() * 8);
    for insn in ins {
        bytes.extend_from_slice(&insn.code.to_le_bytes());
        bytes.push(insn.jt);
        bytes.push(insn.jf);
        bytes.extend_from_slice(&insn.k.to_le_bytes());
    }
    bytes
}

fn cpath(path: &Path) -> io::Result<CString> {
    CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| io::Error::other("path contains NUL"))
}

fn mount_raw(
    source: Option<&Path>,
    target: &Path,
    fstype: Option<&str>,
    flags: c_ulong,
    data: Option<&str>,
) -> io::Result<()> {
    let src = source.map(cpath).transpose()?;
    let dst = cpath(target)?;
    let fs = fstype
        .map(|s| CString::new(s).map_err(|_| io::Error::other("fstype NUL")))
        .transpose()?;
    let dat = data
        .map(|s| CString::new(s).map_err(|_| io::Error::other("data NUL")))
        .transpose()?;
    let rc = unsafe {
        mount(
            src.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            dst.as_ptr(),
            fs.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            flags,
            dat.as_ref().map_or(std::ptr::null(), |s| s.as_ptr().cast()),
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn write_file(path: &str, value: &str) -> io::Result<()> {
    fs::write(path, value).map_err(|e| io::Error::new(e.kind(), format!("{path}: {e}")))
}

// Trusted parent supervisor: enter a private user+mount namespace, map the
// current uid/gid to itself, and make mount propagation private so nothing
// leaks back to the host mount namespace.
fn enter_supervisor_ns() -> io::Result<()> {
    let uid = unsafe { getuid() };
    let gid = unsafe { getgid() };
    let rc = unsafe { unshare(CLONE_NEWUSER | CLONE_NEWNS) };
    if rc != 0 {
        return Err(io::Error::new(
            io::Error::last_os_error().kind(),
            format!("unshare NEWUSER|NEWNS: {}", io::Error::last_os_error()),
        ));
    }
    write_file("/proc/self/setgroups", "deny\n")?;
    write_file("/proc/self/uid_map", &format!("{uid} {uid} 1\n"))?;
    write_file("/proc/self/gid_map", &format!("{gid} {gid} 1\n"))?;
    mount_raw(None, Path::new("/"), None, MS_REC | MS_PRIVATE, None)?;
    println!("SUPERVISOR uid={uid} gid={gid} userns_map={uid}->{uid} propagation=private");
    Ok(())
}

struct CaseDirs {
    root: PathBuf,
    out_dir: PathBuf,
    profile_dir: PathBuf,
    runtime_dir: PathBuf,
    endpoint: String,
    mark: String,
    log_path: PathBuf,
}

fn random_mark() -> String {
    let mut bytes = [0u8; 16];
    if let Ok(mut file) = fs::File::open("/dev/urandom") {
        let _ = file.read_exact(&mut bytes);
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn new_dirs(workdir: &Path, name: &str) -> io::Result<CaseDirs> {
    let root = workdir.join(name);
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&root)?;
    let out_dir = root.join("out");
    let profile_dir = root.join("profile");
    let runtime_dir = root.join("runtime");
    fs::create_dir_all(&out_dir)?;
    fs::create_dir_all(&profile_dir)?;
    make_private_dir(&runtime_dir)?;
    let endpoint = format!("lok-hard-{}-{}", std::process::id(), name);
    fs::create_dir_all(profile_dir.join("tmp").join(&endpoint))?;
    for sub in ["home", "cache", "config", "data"] {
        fs::create_dir_all(profile_dir.join(sub))?;
    }
    let mark = random_mark();
    let log_path = root.join("worker.log");
    Ok(CaseDirs {
        root,
        out_dir,
        profile_dir,
        runtime_dir,
        endpoint,
        mark,
        log_path,
    })
}

// Stage each case's /in from the shared fixtures so the supervisor namespace
// can remount that directory ro,noexec,nosuid,nodev without touching the host
// fixture tree. An optional executable copy proves exec denial from /in.
fn stage_input_dir(
    root: &Path,
    fixture_dir: &Path,
    exec_probe: Option<&Path>,
) -> io::Result<PathBuf> {
    let dest = root.join("input");
    if dest.exists() {
        fs::remove_dir_all(&dest)?;
    }
    fs::create_dir_all(&dest)?;
    fn copy_tree(src: &Path, dst: &Path) -> io::Result<()> {
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let ty = entry.file_type()?;
            let target = dst.join(entry.file_name());
            if ty.is_dir() {
                fs::create_dir_all(&target)?;
                copy_tree(&entry.path(), &target)?;
            } else if ty.is_file() {
                fs::copy(entry.path(), &target)?;
            } else if ty.is_symlink() {
                let link = fs::read_link(entry.path())?;
                std::os::unix::fs::symlink(link, &target)?;
            }
        }
        Ok(())
    }
    copy_tree(fixture_dir, &dest)?;
    if let Some(probe) = exec_probe {
        let target = dest.join(".hardening-exec-probe");
        fs::copy(probe, &target)?;
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
    }
    Ok(dest)
}

fn dir_stats(path: &Path) -> (u64, u64) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return (0, 0);
    };
    if meta.is_file() {
        return (1, meta.len());
    }
    if !meta.is_dir() {
        return (0, 0);
    }
    let mut files = 0u64;
    let mut bytes = 0u64;
    let Ok(entries) = fs::read_dir(path) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let (f, b) = dir_stats(&entry.path());
        files += f;
        bytes += b;
    }
    (files, bytes)
}

// Bind-mount each host private directory onto itself and remount it with
// noexec/nosuid/nodev in the supervisor mount namespace; the staged input is
// additionally read-only. Mount a fresh noexec tmpfs for /tmp. The worker
// still sees ordinary host-visible files, but mount flags apply only inside
// this private namespace.
fn prepare_hardened_mounts(dirs: &CaseDirs, input_dir: &Path) -> io::Result<PathBuf> {
    for dir in [&dirs.out_dir, &dirs.profile_dir, &dirs.runtime_dir] {
        mount_raw(Some(dir), dir, None, MS_BIND, None)?;
        mount_raw(
            None,
            dir,
            None,
            MS_BIND | MS_REMOUNT | MS_NOSUID | MS_NODEV | MS_NOEXEC,
            None,
        )?;
    }
    mount_raw(Some(input_dir), input_dir, None, MS_BIND, None)?;
    mount_raw(
        None,
        input_dir,
        None,
        MS_BIND | MS_REMOUNT | MS_RDONLY | MS_NOSUID | MS_NODEV | MS_NOEXEC,
        None,
    )?;
    let tmpfs = dirs.root.join("tmpfs-tmp");
    fs::create_dir_all(&tmpfs)?;
    mount_raw(
        Some(Path::new("tmpfs")),
        &tmpfs,
        Some("tmpfs"),
        MS_NOSUID | MS_NODEV | MS_NOEXEC,
        Some("size=16777216,mode=1777"),
    )?;
    println!(
        "SUPERVISOR_MOUNTS out={} profile={} runtime={} input={} tmpfs={}",
        dirs.out_dir.display(),
        dirs.profile_dir.display(),
        dirs.runtime_dir.display(),
        input_dir.display(),
        tmpfs.display()
    );
    Ok(tmpfs)
}

fn runtime_mounts(workdir: &Path, worker: &Path, instdir: &Path) -> io::Result<Vec<RuntimeFile>> {
    fs::create_dir_all(workdir)?;
    let cache = workdir.join("runtime-mounts.tsv");
    let header = format!(
        "# {} {}",
        fs::canonicalize(worker)?.display(),
        fs::canonicalize(instdir)?.display()
    );
    if let Ok(text) = fs::read_to_string(&cache) {
        let mut lines = text.lines();
        if lines.next() == Some(header.as_str()) {
            let mut files = Vec::new();
            for line in lines {
                if line.is_empty() {
                    continue;
                }
                let (host, guest) = line
                    .split_once('\t')
                    .ok_or_else(|| io::Error::other("bad runtime cache line"))?;
                files.push(RuntimeFile {
                    host: PathBuf::from(host),
                    guest: PathBuf::from(guest),
                });
            }
            if !files.is_empty() {
                return Ok(files);
            }
        }
    }
    let files = bwrap::discover_runtime(Path::new("/usr/bin/ldd"), worker, instdir)?;
    let mut text = header;
    text.push('\n');
    for file in &files {
        text.push_str(&format!("{}\t{}\n", file.host.display(), file.guest.display()));
    }
    fs::write(&cache, text)?;
    println!("RUNTIME discovered={}", files.len());
    Ok(files)
}

fn sha256_host(path: &Path) -> String {
    match std::process::Command::new("/usr/bin/sha256sum").arg(path).output() {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .next()
            .unwrap_or("?")
            .to_string(),
        _ => "unavailable".to_string(),
    }
}

fn mount_options_for(pid: u32, wanted: &[&str]) -> Vec<(String, String, String, String)> {
    let text = fs::read_to_string(format!("/proc/{pid}/mountinfo")).unwrap_or_default();
    let mut found = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 7 {
            continue;
        }
        let mount_point = fields[4];
        if !wanted.contains(&mount_point) {
            continue;
        }
        let Some(dash) = fields.iter().position(|f| *f == "-") else {
            continue;
        };
        let fstype = fields.get(dash + 1).copied().unwrap_or("?").to_string();
        let source = fields.get(dash + 2).copied().unwrap_or("?").to_string();
        found.push((
            mount_point.to_string(),
            fields[5].to_string(),
            fstype,
            source,
        ));
    }
    found
}

fn parse_kv(lines: &[String]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

fn helper_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, helper_bin, workdir, limits, name, variant_text] = args
    else {
        return err("usage: helper <worker> <instdir> <fixture-dir> <helper-bin> <workdir> <limits> <name> <variant>");
    };
    let (worker, instdir, fixture_dir, helper_bin, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(helper_bin),
        Path::new(workdir),
    );
    let variant = parse_variant(variant_text)?;
    if variant.supervisor {
        enter_supervisor_ns()?;
    }
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let dirs = new_dirs(workdir, name)?;
    let input_dir = stage_input_dir(&dirs.root, fixture_dir, Some(helper_bin))?;
    let tmpfs_bind = if variant.supervisor {
        Some(prepare_hardened_mounts(&dirs, &input_dir)?)
    } else {
        None
    };
    let plan = Plan {
        runtime,
        instdir: Some(instdir.to_path_buf()),
        extra_programs: vec![(helper_bin.to_path_buf(), PathBuf::from("/app/hardening_check"))],
        exec: "/app/hardening_check".into(),
        args: vec!["diag-full".into()],
        input_dir,
        out_dir: dirs.out_dir.clone(),
        profile_dir: dirs.profile_dir.clone(),
        runtime_dir: dirs.runtime_dir.clone(),
        endpoint: dirs.endpoint.clone(),
        mark: dirs.mark.clone(),
        omit_guest: None,
        seccomp_bpf: variant.seccomp.then(|| build_bpf(variant.deny_sockets)),
        tmpfs_bind,
        home_in_profile: variant.supervisor,
    };
    let mut launched = launch(&plan, limits, &dirs.log_path)?;
    println!(
        "LAUNCH case={name} variant={variant_text} limits={limits} status_line={:?} child_pid={:?}",
        launched.status_line, launched.child_pid
    );
    let status = launched.wait_exit(Duration::from_secs(30))?;
    let lines = launched.drain_stdout();
    for line in &lines {
        println!("HELPER {line}");
    }
    println!("HELPER_EXIT {}", status_text(&status));
    let kv = parse_kv(&lines);
    let raw = lines.join("\n");
    let mut failures = Vec::new();
    let mut check = |name: &str, ok: bool, detail: String| {
        println!("CHECK {name} pass={ok} {detail}");
        if !ok {
            failures.push(format!("{name}: {detail}"));
        }
    };
    check("exit", status.success(), status_text(&status));
    check(
        "caps_zero",
        kv.get("caps_eff").map(String::as_str) == Some("0000000000000000")
            && kv.get("caps_prm").map(String::as_str) == Some("0000000000000000"),
        format!(
            "eff={:?} prm={:?}",
            kv.get("caps_eff"),
            kv.get("caps_prm")
        ),
    );
    check(
        "no_new_privs",
        kv.get("no_new_privs").map(String::as_str) == Some("1"),
        format!("{:?}", kv.get("no_new_privs")),
    );
    check(
        "nested_userns_denied",
        kv.get("nested_userns").is_some_and(|v| v.starts_with("err:")),
        format!("{:?}", kv.get("nested_userns")),
    );
    if variant.seccomp {
        check(
            "seccomp_active",
            kv.get("seccomp").map(String::as_str) == Some("2")
                && kv.get("seccomp_filters").map(String::as_str) == Some("1"),
            format!(
                "seccomp={:?} filters={:?}",
                kv.get("seccomp"),
                kv.get("seccomp_filters")
            ),
        );
        check(
            "socket_unix_allowed",
            kv.get("socket_unix").map(String::as_str) == Some("ok"),
            format!("{:?}", kv.get("socket_unix")),
        );
        if variant.deny_sockets {
            check(
                "socket_inet_denied",
                kv.get("socket_inet").is_some_and(|v| v.starts_with("err:1:")),
                format!("{:?}", kv.get("socket_inet")),
            );
            check(
                "socket_inet6_denied",
                kv.get("socket_inet6").is_some_and(|v| v.starts_with("err:1:")),
                format!("{:?}", kv.get("socket_inet6")),
            );
        }
    } else {
        check(
            "seccomp_off",
            kv.get("seccomp").map(String::as_str) == Some("0"),
            format!("{:?}", kv.get("seccomp")),
        );
    }
    for dir in ["out", "tmp", "profile", "run"] {
        check(
            &format!("write_{dir}"),
            kv.get(&format!("write_{dir}")).map(String::as_str) == Some("ok"),
            format!("{:?}", kv.get(&format!("write_{dir}"))),
        );
    }
    if variant.supervisor {
        for mount in ["/out", "/tmp", "/profile", "/run"] {
            let options = get_mount_options(&raw, mount);
            let noexec = options.includes("noexec");
            let nosuid = options.includes("nosuid");
            let nodev = options.includes("nodev");
            check(
                &format!("mount_flags_{}", mount.trim_start_matches('/')),
                noexec && nosuid && nodev,
                format!("options={options:?}"),
            );
        }
        let input_options = get_mount_options(&raw, "/in");
        check(
            "mount_flags_in",
            input_options.includes("noexec")
                && input_options.includes("nosuid")
                && input_options.includes("nodev")
                && input_options.includes("ro"),
            format!("options={input_options:?}"),
        );
        check(
            "home_profile_env",
            kv.get("env_home").map(String::as_str) == Some("/profile/home")
                && kv.get("env_xdg_cache").map(String::as_str) == Some("/profile/cache"),
            format!(
                "HOME={:?} XDG_CACHE_HOME={:?}",
                kv.get("env_home"),
                kv.get("env_xdg_cache")
            ),
        );
        for dir in ["out", "tmp", "profile", "run"] {
            check(
                &format!("exec_denied_{dir}"),
                kv.get(&format!("exec_{dir}"))
                    .is_some_and(|v| v.starts_with("err:13:")),
                format!("{:?}", kv.get(&format!("exec_{dir}"))),
            );
        }
        check(
            "exec_denied_in",
            kv.get("exec_in").is_some_and(|v| v.starts_with("err:13:")),
            format!("{:?}", kv.get("exec_in")),
        );
    } else {
        for dir in ["out", "tmp", "profile", "run"] {
            check(
                &format!("exec_allowed_baseline_{dir}"),
                kv.get(&format!("exec_{dir}"))
                    .is_some_and(|v| v.starts_with("ok:")),
                format!("{:?}", kv.get(&format!("exec_{dir}"))),
            );
        }
        let input_options = get_mount_options(&raw, "/in");
        check(
            "mount_flags_in_baseline_no_noexec",
            input_options.includes("ro") && !input_options.includes("noexec"),
            format!("options={input_options:?}"),
        );
        check(
            "exec_allowed_baseline_in",
            kv.get("exec_in").is_some_and(|v| v.starts_with("ok:")),
            format!("{:?}", kv.get("exec_in")),
        );
        check(
            "home_out_baseline_env",
            kv.get("env_home").map(String::as_str) == Some("/out"),
            format!("HOME={:?}", kv.get("env_home")),
        );
    }
    println!("HELPER_RESULT pass={} failures={failures:?}", failures.is_empty());
    if !failures.is_empty() {
        return err(format!("helper checks failed: {failures:?}"));
    }
    Ok(())
}

fn get_mount_options(raw: &str, path: &str) -> String {
    raw.lines()
        .find_map(|line| {
            let rest = line.strip_prefix(&format!("MOUNT {path} options="))?;
            Some(rest.split_whitespace().next().unwrap_or("").to_string())
        })
        .unwrap_or_default()
}

trait StrIncludes {
    fn includes(&self, needle: &str) -> bool;
}

impl StrIncludes for String {
    fn includes(&self, needle: &str) -> bool {
        self.split(',').any(|part| part == needle)
    }
}

struct Case {
    dirs: CaseDirs,
    launched: Launched,
    conn: Option<Conn>,
    ready_line: String,
    variant: Variant,
}

fn launch_case(
    workdir: &Path,
    name: &str,
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    runtime: &[RuntimeFile],
    limits: &str,
    variant: Variant,
) -> io::Result<Case> {
    let dirs = new_dirs(workdir, name)?;
    let input_dir = stage_input_dir(&dirs.root, fixture_dir, None)?;
    let tmpfs_bind = if variant.supervisor {
        Some(prepare_hardened_mounts(&dirs, &input_dir)?)
    } else {
        None
    };
    let plan = Plan {
        runtime: runtime.to_vec(),
        instdir: Some(instdir.to_path_buf()),
        extra_programs: vec![(worker.to_path_buf(), PathBuf::from("/app/ely-lok-worker"))],
        exec: "/app/ely-lok-worker".into(),
        args: vec![
            "/opt/lo/program".into(),
            "/profile".into(),
            dirs.endpoint.clone(),
        ],
        input_dir,
        out_dir: dirs.out_dir.clone(),
        profile_dir: dirs.profile_dir.clone(),
        runtime_dir: dirs.runtime_dir.clone(),
        endpoint: dirs.endpoint.clone(),
        mark: dirs.mark.clone(),
        omit_guest: None,
        seccomp_bpf: variant.seccomp.then(|| build_bpf(variant.deny_sockets)),
        tmpfs_bind,
        home_in_profile: variant.supervisor,
    };
    let mut launched = launch(&plan, limits, &dirs.log_path)?;
    let ready_line = launched.wait_ready(Duration::from_secs(15));
    Ok(Case {
        dirs,
        launched,
        conn: None,
        ready_line,
        variant,
    })
}

impl Case {
    fn ready_ok(&self) -> bool {
        self.ready_line.trim() == READY
    }
    fn temp_host(&self) -> PathBuf {
        self.dirs.profile_dir.join("tmp").join(&self.dirs.endpoint)
    }
    fn socket_host(&self) -> PathBuf {
        self.dirs
            .runtime_dir
            .join("ely-office")
            .join(format!("{}.sock", self.dirs.endpoint))
    }
    fn connect(&mut self) -> io::Result<()> {
        let relative = PathBuf::from("runtime")
            .join("ely-office")
            .join(format!("{}.sock", self.dirs.endpoint));
        let old = env::current_dir()?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let result = loop {
            env::set_current_dir(&self.dirs.root)?;
            let attempt = UnixStream::connect(&relative);
            env::set_current_dir(&old)?;
            match attempt {
                Ok(stream) => break Ok(stream),
                Err(e) if Instant::now() < deadline => {
                    let _ = e;
                    thread::sleep(Duration::from_millis(20));
                }
                Err(e) => break Err(e),
            }
        };
        self.conn = Some(Conn::new(result?)?);
        Ok(())
    }
    fn hello(&mut self, kernel_id: &str) -> io::Result<()> {
        let began = Instant::now();
        self.connect()?;
        let frame = self.conn.as_mut().expect("connected").hello(VERSION, kernel_id)?;
        if frame.0 != T_OK || frame.1 != 0 {
            let text = Unpack::new(&frame.2).str().unwrap_or_default();
            return err(format!("hello refused tag={} id={} text={text:?}", frame.0, frame.1));
        }
        let pid = Unpack::new(&frame.2).u64()?;
        self.launched.stdin.take();
        println!(
            "HANDSHAKE kernel_id={kernel_id} bwrap_child_pid={:?} worker_pid={pid} ms={}",
            self.launched.child_pid,
            began.elapsed().as_millis()
        );
        Ok(())
    }
    fn reply(&mut self, tag: u8, payload: &[u8]) -> io::Result<Reply> {
        self.conn
            .as_mut()
            .ok_or_else(|| io::Error::other("not connected"))?
            .reply(tag, payload)
    }
    fn build_id(&mut self) -> io::Result<()> {
        let t = Instant::now();
        let body = expect_ok(self.reply(T_BUILD_ID, &[])?, "BUILD_ID")?;
        let json = Unpack::new(&body).str()?;
        println!("BUILD_ID ms={} json={json}", t.elapsed().as_millis());
        if !json.contains(EXPECTED_BUILD)
            || !json.contains("\"ProductVersion\": \"26.2\"")
            || !json.contains("\"ElyLogMark\": \"1\"")
        {
            return err(format!("unexpected version info: {json}"));
        }
        Ok(())
    }
    fn load(&mut self, guest: &str) -> io::Result<(u64, usize)> {
        let t = Instant::now();
        let reply = self.reply(T_LOAD, &payload_for_load(&file_url_of(Path::new(guest)), ""))?;
        let (doc_id, kind) = parse_load(reply)?;
        let ms = t.elapsed().as_millis() as usize;
        println!("LOAD guest={guest} doc_id={doc_id} kind={kind} ms={ms}");
        Ok((doc_id, ms))
    }
    fn edit(&mut self, format: &str, doc_id: u64) -> io::Result<usize> {
        let t = Instant::now();
        let (command, values): (&str, Vec<&str>) = match format {
            "docx" => (
                "text.replace",
                vec![
                    "Detail 1.1",
                    "false",
                    "3",
                    "0",
                    "0",
                    "1",
                    "ElyHardeningEdit Detail 1.1",
                    "true",
                ],
            ),
            "xlsx" => ("cell.set", vec!["t!C3", "ElyHardeningEdit"]),
            "pptx" => ("notes.set", vec!["ElyHardeningEdit", "0"]),
            other => return err(format!("unknown format {other}")),
        };
        expect_ok(
            self.reply(T_POST_UNO, &payload_for_uno(doc_id, command, &values))?,
            command,
        )?;
        let ms = t.elapsed().as_millis() as usize;
        println!("EDIT format={format} command={command} ms={ms}");
        Ok(ms)
    }
    fn save(&mut self, format: &str, doc_id: u64, guest: &str) -> io::Result<(PathBuf, usize)> {
        let t = Instant::now();
        let reply = self.reply(
            T_SAVE_AS,
            &payload_for_save(doc_id, &file_url_of(Path::new(guest)), format),
        )?;
        expect_ok(reply, "SAVE_AS")?;
        let host = self.dirs.out_dir.join(Path::new(guest).file_name().unwrap());
        let meta = fs::metadata(&host)?;
        let mut magic = [0u8; 2];
        {
            let mut file = fs::File::open(&host)?;
            file.read_exact(&mut magic)?;
        }
        let ms = t.elapsed().as_millis() as usize;
        println!(
            "SAVE format={format} host={} bytes={} zip={} sha256={} ms={ms}",
            host.display(),
            meta.len(),
            magic == *b"PK",
            sha256_host(&host)
        );
        if meta.len() == 0 || magic != *b"PK" {
            return err("saved output empty or not a ZIP");
        }
        Ok((host, ms))
    }
    fn close(&mut self, doc_id: u64) -> io::Result<usize> {
        let mut payload = Vec::new();
        pack_u64(&mut payload, doc_id);
        let t = Instant::now();
        expect_ok(self.reply(T_CLOSE_DOC, &payload)?, "CLOSE_DOC")?;
        let ms = t.elapsed().as_millis() as usize;
        println!("CLOSE ms={ms}");
        Ok(ms)
    }
    fn shutdown(&mut self) -> io::Result<ExitStatus> {
        let t = Instant::now();
        let reply = self.reply(T_SHUTDOWN, &[])?;
        if let Reply::Err(text) = reply {
            let status = self.launched.wait_exit(Duration::from_secs(15));
            return err(format!(
                "shutdown refused: {text}; exit={:?}",
                status.map(|s| status_text(&s))
            ));
        }
        let status = self.launched.wait_exit(Duration::from_secs(30))?;
        println!("SHUTDOWN exit={} ms={}", status_text(&status), t.elapsed().as_millis());
        Ok(status)
    }
    fn cleanup(&self, label: &str) -> (Vec<u32>, bool, bool) {
        let left = scan_token(&self.dirs.endpoint);
        let socket = self.socket_host().exists();
        let temp = self.temp_host().exists();
        println!("CLEANUP {label} token_pids={left:?} socket_exists={socket} temp_exists={temp}");
        (left, socket, temp)
    }
    fn fail_cleanup(&mut self, label: &str, error: &io::Error) {
        if self.conn.is_some() {
            let _ = self.reply(T_SHUTDOWN, &[]);
        }
        let status = self.launched.wait_exit(Duration::from_secs(8));
        let left = scan_token(&self.dirs.endpoint);
        let socket_pre = self.socket_host().exists();
        let temp_pre = self.temp_host().exists();
        let _ = fs::remove_file(self.socket_host());
        if temp_pre {
            let _ = fs::remove_dir_all(self.temp_host());
        }
        println!(
            "FAIL {label} error={error} exit={:?} token_left={left:?} pre_socket={socket_pre} pre_temp={temp_pre} post_socket={} post_temp={}",
            status.map(|s| status_text(&s)),
            self.socket_host().exists(),
            self.temp_host().exists()
        );
    }
}

fn sample_worker(case: &Case, label: &str) {
    for pid in scan_token(&case.dirs.endpoint) {
        let comm = fs::read_to_string(format!("/proc/{pid}/comm"))
            .unwrap_or_default()
            .trim()
            .to_string();
        if comm != "ely-lok-worker" {
            continue;
        }
        let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let get = |prefix: &str| -> String {
            status
                .lines()
                .find_map(|line| line.strip_prefix(prefix))
                .unwrap_or("")
                .trim()
                .to_string()
        };
        println!(
            "WORKER_STATUS {label} pid={pid} seccomp={} filters={} nnp={} cap_eff={} cap_prm={} threads={} vmsize_kb={} rss_kb={} vmpeak_kb={} vmhwm_kb={}",
            get("Seccomp:"),
            get("Seccomp_filters:"),
            get("NoNewPrivs:"),
            get("CapEff:"),
            get("CapPrm:"),
            get("Threads:"),
            get("VmSize:").split_whitespace().next().unwrap_or(""),
            get("VmRSS:").split_whitespace().next().unwrap_or(""),
            get("VmPeak:").split_whitespace().next().unwrap_or(""),
            get("VmHWM:").split_whitespace().next().unwrap_or(""),
        );
        let limits = fs::read_to_string(format!("/proc/{pid}/limits")).unwrap_or_default();
        let limit = |name: &str| -> String {
            for line in limits.lines() {
                if line.starts_with(name) {
                    let fields: Vec<&str> = line[name.len()..].split_whitespace().collect();
                    if fields.len() >= 2 {
                        return format!("{}:{}", fields[0], fields[1]);
                    }
                }
            }
            "unreadable".to_string()
        };
        println!(
            "WORKER_LIMITS {label} pid={pid} cpu={} as={} fsize={} nofile={} core={} nproc={}",
            limit("Max cpu time"),
            limit("Max address space"),
            limit("Max file size"),
            limit("Max open files"),
            limit("Max core file size"),
            limit("Max processes")
        );
        for (mount, options, fstype, source) in
            mount_options_for(pid, &["/", "/out", "/tmp", "/profile", "/run", "/in", "/opt/lo"])
        {
            println!("WORKER_MOUNT {label} path={mount} options={options} fstype={fstype} source={source}");
        }
    }
}

fn verify_worker_hardening(case: &Case, label: &str) -> io::Result<()> {    let variant = case.variant;
    let mut seen = false;
    for pid in scan_token(&case.dirs.endpoint) {
        let comm = fs::read_to_string(format!("/proc/{pid}/comm"))
            .unwrap_or_default()
            .trim()
            .to_string();
        if comm != "ely-lok-worker" {
            continue;
        }
        seen = true;
        let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let get = |prefix: &str| -> String {
            status
                .lines()
                .find_map(|line| line.strip_prefix(prefix))
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let seccomp = get("Seccomp:");
        let filters = get("Seccomp_filters:");
        let nnp = get("NoNewPrivs:");
        let cap_eff = get("CapEff:");
        let cap_prm = get("CapPrm:");
        let ok_seccomp = !variant.seccomp || (seccomp == "2" && filters == "1");
        let ok_caps = cap_eff == "0000000000000000" && cap_prm == "0000000000000000";
        println!(
            "WORKER_CHECK {label} pid={pid} seccomp={seccomp} filters={filters} nnp={nnp} caps_zero={} seccomp_ok={ok_seccomp}",
            cap_eff == "0000000000000000" && cap_prm == "0000000000000000"
        );
        if !ok_seccomp {
            return err(format!(
                "worker seccomp state unexpected: Seccomp={seccomp} filters={filters}"
            ));
        }
        if !ok_caps {
            return err(format!(
                "worker capabilities not zero: CapEff={cap_eff} CapPrm={cap_prm}"
            ));
        }
        if variant.supervisor {
            for (mount, readonly) in [
                ("/out", false),
                ("/tmp", false),
                ("/profile", false),
                ("/run", false),
                ("/in", true),
            ] {
                let entries = mount_options_for(pid, &[mount]);
                let Some((_, options, _, _)) = entries.first() else {
                    return err(format!("worker mount {mount} not found"));
                };
                let ok = options.includes("noexec")
                    && options.includes("nosuid")
                    && options.includes("nodev")
                    && (!readonly || options.includes("ro"));
                println!("WORKER_CHECK {label} mount={mount} options={options} hardened={ok}");
                if !ok {
                    return err(format!(
                        "worker mount {mount} lacks noexec/nosuid/nodev/ro: {options}"
                    ));
                }
            }
        }
    }
    if !seen {
        return err("worker pid not visible to host");
    }
    Ok(())
}

fn format_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, limits, name, format, variant_text] = args else {
        return err("usage: format <worker> <instdir> <fixture-dir> <workdir> <limits> <name> <format> <variant>");
    };
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    let variant = parse_variant(variant_text)?;
    if variant.supervisor {
        enter_supervisor_ns()?;
    }
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let began = Instant::now();
    let mut case = launch_case(
        workdir,
        name,
        worker,
        instdir,
        fixture_dir,
        &runtime,
        limits,
        variant,
    )?;
    println!(
        "LAUNCH case={name} format={format} variant={variant_text} limits={limits} ready_ok={} bwrap_child_pid={:?} status_line={:?}",
        case.ready_ok(),
        case.launched.child_pid,
        case.launched.status_line
    );
    if !case.ready_ok() {
        let status = case.launched.wait_exit(Duration::from_secs(10));
        let log = case.launched.log_text();
        case.cleanup(name);
        return err(format!(
            "worker did not listen; exit={:?}; log_tail={}",
            status.map(|s| status_text(&s)),
            log.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ")
        ));
    }
    let ctx = format!("format={format} limits={limits} case={name}");
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id)?;
        sample_worker(&case, &format!("{ctx} phase=HELLO"));
        verify_worker_hardening(&case, &format!("{ctx} phase=HELLO"))?;
        case.build_id()?;
        let guest_in = format!("/in/input.{format}");
        let (doc_id, _) = case.load(&guest_in)?;
        sample_worker(&case, &format!("{ctx} phase=LOAD"));
        let _ = case.edit(format, doc_id)?;
        let guest_out = format!("/out/saved.{format}");
        case.save(format, doc_id, &guest_out)?;
        sample_worker(&case, &format!("{ctx} phase=SAVE"));
        let _ = case.close(doc_id)?;
        let status = case.shutdown()?;
        let (left, socket, temp) = case.cleanup(name);
        let out_cache = case.dirs.out_dir.join(".cache");
        let profile_cache = case.dirs.profile_dir.join("cache");
        let (out_cache_files, out_cache_bytes) = dir_stats(&out_cache);
        let (profile_cache_files, profile_cache_bytes) = dir_stats(&profile_cache);
        println!(
            "CACHE format={format} variant={variant_text} case={name} out_cache_exists={} out_cache_files={out_cache_files} out_cache_bytes={out_cache_bytes} profile_cache_exists={} profile_cache_files={profile_cache_files} profile_cache_bytes={profile_cache_bytes}",
            out_cache.exists(),
            profile_cache.exists()
        );
        println!(
            "RESULT format={format} limits={limits} variant={variant_text} case={name} status={} total_ms={} events={}",
            status_text(&status),
            began.elapsed().as_millis(),
            case.conn.as_ref().map_or(0, |c| c.events)
        );
        if !status.success() || !left.is_empty() || socket || temp {
            return err(format!(
                "cleanup failed: exit={} left={left:?} socket={socket} temp={temp}",
                status_text(&status)
            ));
        }
        Ok(())
    })();
    if let Err(error) = outcome {
        case.fail_cleanup(name, &error);
        return Err(error);
    }
    println!("FORMAT_OK case={name} format={format} variant={variant_text} limits={limits}");
    Ok(())
}

fn tail(text: &str, lines: usize) -> String {
    text.lines()
        .rev()
        .take(lines)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" | ")
}

fn teardown_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, variant_text] = args else {
        return err("usage: teardown <worker> <instdir> <fixture-dir> <workdir> <variant>");
    };
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    let variant = parse_variant(variant_text)?;
    if variant.supervisor {
        enter_supervisor_ns()?;
    }
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let mut failures: Vec<String> = Vec::new();

    // 1. Abrupt hangup after LOAD; supervisor must remove residual temp/socket.
    {
        let mut case = launch_case(
            workdir,
            "hard-teardown-hangup",
            worker,
            instdir,
            fixture_dir,
            &runtime,
            "hard4096",
            variant,
        )?;
        if !case.ready_ok() {
            return err("hard-teardown-hangup did not listen");
        }
        case.hello(&kernel_id)?;
        sample_worker(&case, "hangup:hello");
        case.build_id()?;
        let _ = case.load("/in/input.docx")?;
        let began = Instant::now();
        let conn = case.conn.take().expect("connected");
        let _ = conn.stream.shutdown(std::net::Shutdown::Both);
        drop(conn);
        let status = case.launched.wait_exit(Duration::from_secs(30))?;
        let left = wait_token_gone(&case.dirs.endpoint, Duration::from_secs(5));
        let socket_pre = case.socket_host().exists();
        let temp_pre = case.temp_host().exists();
        let worker_self_clean = status.success() && !socket_pre && !temp_pre;
        // Supervisor cleanup, as production must do after any non-zero exit.
        let _ = fs::remove_file(case.socket_host());
        if temp_pre {
            let _ = fs::remove_dir_all(case.temp_host());
        }
        let socket_post = case.socket_host().exists();
        let temp_post = case.temp_host().exists();
        let supervisor_clean = left.is_empty() && !socket_post && !temp_post;
        let pass = supervisor_clean;
        println!(
            "TEARDOWN_HARDENED hangup pass={pass} elapsed_ms={} worker_exit={} worker_self_clean={worker_self_clean} pre_socket={socket_pre} pre_temp={temp_pre} supervisor_clean={supervisor_clean} token_left={left:?} post_socket={socket_post} post_temp={temp_post}",
            began.elapsed().as_millis(),
            status_text(&status)
        );
        println!("LOG hangup tail={}", tail(&case.launched.log_text(), 4));
        if !pass {
            failures.push("hangup".to_string());
        }
    }

    // 2. SIGKILL all live process groups; supervisor must remove temp/socket.
    {
        let mut case = launch_case(
            workdir,
            "hard-teardown-kill",
            worker,
            instdir,
            fixture_dir,
            &runtime,
            "hard4096",
            variant,
        )?;
        if !case.ready_ok() {
            return err("hard-teardown-kill did not listen");
        }
        case.hello(&kernel_id)?;
        case.build_id()?;
        let doc = case.load("/in/input.docx")?;
        case.edit("docx", doc.0)?;
        sample_worker(&case, "kill:after-edit");
        let pids = scan_token(&case.dirs.endpoint);
        let mut pgrps = std::collections::BTreeSet::new();
        for pid in &pids {
            if let Some(pgrp) = read_pgrp(*pid) {
                pgrps.insert(pgrp);
            }
        }
        let mut signalled = Vec::new();
        for pgid in &pgrps {
            signalled.push((*pgid, signal_pgrp(*pgid, 9)));
        }
        let left = wait_token_gone(&case.dirs.endpoint, Duration::from_secs(5));
        let status = case.launched.wait_exit(Duration::from_secs(15))?;
        let socket_pre = case.socket_host().exists();
        let temp_pre = case.temp_host().exists();
        let _ = fs::remove_file(case.socket_host());
        if temp_pre {
            let _ = fs::remove_dir_all(case.temp_host());
        }
        let socket_post = case.socket_host().exists();
        let temp_post = case.temp_host().exists();
        let pass = !pids.is_empty() && left.is_empty() && !socket_post && !temp_post;
        println!(
            "TEARDOWN_HARDENED kill pass={pass} pids={pids:?} pgrps={pgrps:?} signalled={signalled:?} status={} token_left={left:?} pre_socket={socket_pre} pre_temp={temp_pre} supervisor_clean={} post_socket={socket_post} post_temp={temp_post}",
            status_text(&status),
            left.is_empty() && !socket_post && !temp_post
        );
        if !pass {
            failures.push("kill".to_string());
        }
    }

    // 3. No HELLO: worker waits, then exits 1 on close; supervisor cleans.
    {
        let mut case = launch_case(
            workdir,
            "hard-teardown-nohello",
            worker,
            instdir,
            fixture_dir,
            &runtime,
            "hard4096",
            variant,
        )?;
        if !case.ready_ok() {
            return err("hard-teardown-nohello did not listen");
        }
        case.connect()?;
        let began = Instant::now();
        thread::sleep(Duration::from_millis(500));
        let alive = !scan_token(&case.dirs.endpoint).is_empty();
        let waited = began.elapsed().as_millis();
        let conn = case.conn.take().expect("connected");
        let _ = conn.stream.shutdown(std::net::Shutdown::Both);
        drop(conn);
        let status = case.launched.wait_exit(Duration::from_secs(15))?;
        let left = wait_token_gone(&case.dirs.endpoint, Duration::from_secs(5));
        let socket_pre = case.socket_host().exists();
        let temp_pre = case.temp_host().exists();
        let _ = fs::remove_file(case.socket_host());
        if temp_pre {
            let _ = fs::remove_dir_all(case.temp_host());
        }
        let log = case.launched.log_text();
        let socket_post = case.socket_host().exists();
        let temp_post = case.temp_host().exists();
        let pass = alive
            && status.code() == Some(1)
            && left.is_empty()
            && log.contains("no hello")
            && !socket_post
            && !temp_post;
        println!(
            "TEARDOWN_HARDENED no_hello pass={pass} waited_ms={waited} alive_during_wait={alive} exit={} token_left={left:?} pre_socket={socket_pre} pre_temp={temp_pre} post_socket={socket_post} post_temp={temp_post} log_has_no_hello={}",
            status_text(&status),
            log.contains("no hello")
        );
        if !pass {
            failures.push("no_hello".to_string());
        }
    }
    println!("TEARDOWN_HARDENED_FAILURES failures={failures:?}");
    if failures.is_empty() {
        println!("TEARDOWN_HARDENED_OK");
        Ok(())
    } else {
        err(format!("hardened teardown failures: {failures:?}"))
    }
}

fn nproc_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, helper_bin, workdir, limits, variant_text, max] = args else {
        return err("usage: nproc <worker> <instdir> <fixture-dir> <helper-bin> <workdir> <limits> <variant> <max>");
    };
    let (worker, instdir, fixture_dir, helper_bin, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(helper_bin),
        Path::new(workdir),
    );
    let max = max.parse::<usize>().map_err(|_| io::Error::other("bad max"))?;
    let variant = parse_variant(variant_text)?;
    if variant.supervisor {
        enter_supervisor_ns()?;
    }
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let dirs = new_dirs(workdir, "nproc")?;
    let input_dir = stage_input_dir(&dirs.root, fixture_dir, None)?;
    let tmpfs_bind = if variant.supervisor {
        Some(prepare_hardened_mounts(&dirs, &input_dir)?)
    } else {
        None
    };
    let plan = Plan {
        runtime,
        instdir: Some(instdir.to_path_buf()),
        extra_programs: vec![(helper_bin.to_path_buf(), PathBuf::from("/app/hardening_check"))],
        exec: "/app/hardening_check".into(),
        args: vec!["nproc-test".into(), max.to_string()],
        input_dir,
        out_dir: dirs.out_dir.clone(),
        profile_dir: dirs.profile_dir.clone(),
        runtime_dir: dirs.runtime_dir.clone(),
        endpoint: dirs.endpoint.clone(),
        mark: dirs.mark.clone(),
        omit_guest: None,
        seccomp_bpf: variant.seccomp.then(|| build_bpf(variant.deny_sockets)),
        tmpfs_bind,
        home_in_profile: variant.supervisor,
    };
    let mut launched = launch(&plan, limits, &dirs.log_path)?;
    println!(
        "NPROC_LAUNCH variant={variant_text} limits={limits} max={max} status_line={:?}",
        launched.status_line
    );
    let status = launched.wait_exit(Duration::from_secs(30))?;
    let lines = launched.drain_stdout();
    for line in &lines {
        println!("NPROC_HELPER {line}");
    }
    let left = wait_token_gone(&dirs.endpoint, Duration::from_secs(5));
    println!(
        "NPROC_RESULT exit={} token_left={left:?} done={}",
        status_text(&status),
        lines.iter().any(|l| l == "NPROC_DONE")
    );
    if !status.success() || !left.is_empty() {
        return err("nproc probe failed");
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("helper") => helper_mode(&args[1..]),
        Some("format") => format_mode(&args[1..]),
        Some("teardown") => teardown_mode(&args[1..]),
        Some("nproc") => nproc_mode(&args[1..]),
        Some("media") => media_probe::media_mode(&args[1..]),
        Some("timeout") => timeout_probe::timeout_mode(&args[1..]),
        _ => err("usage: hardening_probe <helper|format|teardown|nproc|media|timeout> ..."),
    };
    if let Err(error) = result {
        eprintln!("hardening_probe: {error}");
        std::process::exit(1);
    }
}
