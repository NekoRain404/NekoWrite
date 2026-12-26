// Hardened supervisor helpers for the output-quota spike: userns+mountns,
// hardened bind-remounts, 16MiB /tmp, runtime discovery, worker sampling and
// verification. Copied/adapted read-only from qualification-probe.
use crate::allowlist;
use crate::bpf;
use crate::bwrap::{self, RuntimeFile, make_private_dir, scan_token};
use crate::probe_core::Case;
use std::ffi::{CString, c_char, c_int, c_ulong, c_void};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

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
const MS_REMOUNT: c_ulong = 32;
const MS_BIND: c_ulong = 4096;
const MS_REC: c_ulong = 16384;
const MS_PRIVATE: c_ulong = 1 << 18;

pub fn err<T>(what: impl Into<String>) -> io::Result<T> {
    Err(io::Error::other(what.into()))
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

pub fn enter_supervisor() -> io::Result<()> {
    let uid = unsafe { getuid() };
    let gid = unsafe { getgid() };
    let rc = unsafe { unshare(CLONE_NEWUSER | CLONE_NEWNS) };
    if rc != 0 {
        let err = io::Error::last_os_error();
        return Err(io::Error::new(
            err.kind(),
            format!("unshare NEWUSER|NEWNS: {err}"),
        ));
    }
    write_file("/proc/self/setgroups", "deny\n")?;
    write_file("/proc/self/uid_map", &format!("{uid} {uid} 1\n"))?;
    write_file("/proc/self/gid_map", &format!("{gid} {gid} 1\n"))?;
    mount_raw(None, Path::new("/"), None, MS_REC | MS_PRIVATE, None)?;
    println!("SUPERVISOR uid={uid} gid={gid} userns_map={uid}->{uid} propagation=private");
    Ok(())
}

pub struct CaseDirs {
    pub root: PathBuf,
    pub out_dir: PathBuf,
    pub profile_dir: PathBuf,
    pub runtime_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub endpoint: String,
    pub mark: String,
    pub log_path: PathBuf,
}

fn random_mark() -> String {
    let mut bytes = [0u8; 16];
    if let Ok(mut file) = fs::File::open("/dev/urandom") {
        let _ = file.read_exact(&mut bytes);
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn new_dirs(workdir: &Path, name: &str) -> io::Result<CaseDirs> {
    let root = workdir.join(name);
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&root)?;
    let out_dir = root.join("out");
    let profile_dir = root.join("profile");
    let runtime_dir = root.join("runtime");
    let cache_dir = root.join("cache");
    fs::create_dir_all(&out_dir)?;
    fs::create_dir_all(&profile_dir)?;
    fs::create_dir_all(&cache_dir)?;
    make_private_dir(&runtime_dir)?;
    let endpoint = format!("lok-sec-{}-{}", std::process::id(), name);
    fs::create_dir_all(profile_dir.join("tmp").join(&endpoint))?;
    Ok(CaseDirs {
        root,
        out_dir,
        profile_dir,
        runtime_dir,
        cache_dir,
        endpoint,
        mark: random_mark(),
        log_path: workdir.join(name).join("worker.log"),
    })
}

pub fn prepare_hardened_mounts(dirs: &CaseDirs) -> io::Result<PathBuf> {
    for dir in [&dirs.out_dir, &dirs.profile_dir, &dirs.runtime_dir, &dirs.cache_dir] {
        mount_raw(Some(dir), dir, None, MS_BIND, None)?;
        mount_raw(
            None,
            dir,
            None,
            MS_BIND | MS_REMOUNT | MS_NOSUID | MS_NODEV | MS_NOEXEC,
            None,
        )?;
    }
    let tmpfs = dirs.root.join("tmpfs-tmp");
    fs::create_dir_all(&tmpfs)?;
    mount_raw(
        Some(Path::new("tmpfs")),
        &tmpfs,
        Some("tmpfs"),
        MS_NOSUID | MS_NODEV | MS_NOEXEC,
        Some("size=16777216,mode=1777"),
    )?;
    Ok(tmpfs)
}

pub fn runtime_mounts(
    workdir: &Path,
    worker: &Path,
    instdir: &Path,
) -> io::Result<Vec<RuntimeFile>> {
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
    let files = bwrap::discover_runtime_with_extra(
        Path::new("/usr/bin/ldd"),
        worker,
        instdir,
        &[],
    )?;
    let mut text = header;
    text.push('\n');
    for file in &files {
        text.push_str(&format!("{}\t{}\n", file.host.display(), file.guest.display()));
    }
    fs::write(&cache, text)?;
    println!("RUNTIME discovered={}", files.len());
    Ok(files)
}

pub fn sha256_host(path: &Path) -> String {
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
        found.push((
            mount_point.to_string(),
            fields[5].to_string(),
            fields.get(dash + 1).copied().unwrap_or("?").to_string(),
            fields.get(dash + 2).copied().unwrap_or("?").to_string(),
        ));
    }
    found
}

fn proc_status_value(status: &str, prefix: &str) -> String {
    status
        .lines()
        .find_map(|line| line.strip_prefix(prefix))
        .unwrap_or("")
        .trim()
        .to_string()
}

fn proc_limit(limits: &str, name: &str) -> String {
    for line in limits.lines() {
        if line.starts_with(name) {
            let fields: Vec<&str> = line[name.len()..].split_whitespace().collect();
            if fields.len() >= 2 {
                return format!("{}:{}", fields[0], fields[1]);
            }
        }
    }
    "unreadable".to_string()
}

pub fn sample_worker(case: &Case, label: &str) {
    for pid in scan_token(&case.dirs.endpoint) {
        let comm = fs::read_to_string(format!("/proc/{pid}/comm"))
            .unwrap_or_default()
            .trim()
            .to_string();
        if comm != "ely-lok-worker" {
            continue;
        }
        let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let limits = fs::read_to_string(format!("/proc/{pid}/limits")).unwrap_or_default();
        println!(
            "WORKER_STATUS {label} pid={pid} seccomp={} filters={} nnp={} cap_eff={} cap_prm={} threads={} vmsize_kb={} rss_kb={}",
            proc_status_value(&status, "Seccomp:"),
            proc_status_value(&status, "Seccomp_filters:"),
            proc_status_value(&status, "NoNewPrivs:"),
            proc_status_value(&status, "CapEff:"),
            proc_status_value(&status, "CapPrm:"),
            proc_status_value(&status, "Threads:"),
            proc_status_value(&status, "VmSize:").split_whitespace().next().unwrap_or(""),
            proc_status_value(&status, "VmRSS:").split_whitespace().next().unwrap_or("")
        );
        println!(
            "WORKER_LIMITS {label} pid={pid} cpu={} as={} fsize={} nofile={} core={} nproc={}",
            proc_limit(&limits, "Max cpu time"),
            proc_limit(&limits, "Max address space"),
            proc_limit(&limits, "Max file size"),
            proc_limit(&limits, "Max open files"),
            proc_limit(&limits, "Max core file size"),
            proc_limit(&limits, "Max processes")
        );
        for (mount, options, fstype, source) in
            mount_options_for(pid, &["/out", "/tmp", "/profile", "/run", "/cache"])
        {
            let hardened = ["noexec", "nosuid", "nodev"]
                .iter()
                .all(|flag| options.split(',').any(|part| part == *flag));
            println!(
                "WORKER_MOUNT {label} path={mount} options={options} fstype={fstype} source={source} hardened={hardened}"
            );
        }
    }
}

pub fn verify_worker(case: &Case, label: &str) -> io::Result<()> {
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
        let seccomp = proc_status_value(&status, "Seccomp:");
        let filters = proc_status_value(&status, "Seccomp_filters:");
        let nnp = proc_status_value(&status, "NoNewPrivs:");
        let eff = proc_status_value(&status, "CapEff:");
        let prm = proc_status_value(&status, "CapPrm:");
        let threads = proc_status_value(&status, "Threads:");
        let ok_caps = eff == "0000000000000000" && prm == "0000000000000000";
        let ok_seccomp = seccomp == "2" && filters == "1";
        println!(
            "WORKER_CHECK {label} pid={pid} seccomp={seccomp} filters={filters} nnp={nnp} caps_zero={ok_caps} threads={threads} seccomp_ok={ok_seccomp}"
        );
        if !ok_seccomp || !ok_caps || nnp != "1" {
            return err(format!(
                "worker seccomp/caps state unexpected: seccomp={seccomp} filters={filters} nnp={nnp} eff={eff} prm={prm}"
            ));
        }
        for mount in ["/out", "/tmp", "/profile", "/run", "/cache"] {
            let entries = mount_options_for(pid, &[mount]);
            let Some((_, options, _, _)) = entries.first() else {
                return err(format!("worker mount {mount} not found"));
            };
            let ok = ["noexec", "nosuid", "nodev"]
                .iter()
                .all(|flag| options.split(',').any(|part| part == *flag));
            println!("WORKER_CHECK {label} mount={mount} options={options} hardened={ok}");
            if !ok {
                return err(format!("worker mount {mount} lacks noexec/nosuid/nodev: {options}"));
            }
        }
    }
    if !seen {
        return err("worker pid not visible to host");
    }
    Ok(())
}

pub fn allow_clone_filter() -> Vec<u8> {
    let mut nums: Vec<u32> = allowlist::ALLOWED
        .iter()
        .map(|(nr, _)| *nr)
        .filter(|nr| *nr != 435 && *nr != 56)
        .collect();
    nums.push(56);
    bpf::build_allowlist_inner(&nums, 38, true, true)
}
