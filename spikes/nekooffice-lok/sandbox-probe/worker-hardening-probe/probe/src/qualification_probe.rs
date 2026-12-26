// Seccomp production-feasibility probe for the real ely-lok-worker.
// Modes: trace | lifecycle | probe | coverage (spike-only; std-only).
#[allow(dead_code)]
#[path = "bwrap.rs"]
mod bwrap;
#[path = "bpf.rs"]
mod bpf;
#[path = "allowlist.rs"]
mod allowlist;
#[allow(dead_code)]
#[path = "media_fixture.rs"]
mod media_fixture;
#[allow(dead_code)]
#[path = "wire.rs"]
mod wire;
#[path = "worker_modes.rs"]
mod worker_modes;

use bwrap::{
    Launched, Plan, RuntimeFile, launch, make_private_dir, proc_vm, scan_token, status_text,
    wait_token_gone,
};
use std::collections::HashSet;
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
    Conn, Reply, Unpack, VERSION, T_BUILD_ID, T_CLOSE_DOC, T_DOC_SIZE, T_EXPECT, T_EXPORT_PDF,
    T_LOAD, T_PAGES, T_PAINT_PART, T_PAINT_TILE, T_POST_KEY, T_POST_MOUSE, T_POST_TEXT, T_POST_UNO,
    T_REVISION, T_SAVE_AS, T_SELECTION_TEXT, T_SHUTDOWN, T_OK, T_VISIBLE_AREA, T_WAIT, expect_ok,
    file_url_of, pack_u64, parse_load, payload_doc, payload_expect, payload_for_export_pdf,
    payload_for_load, payload_for_save, payload_for_uno, payload_key, payload_mouse,
    payload_paint_part, payload_paint_tile, payload_text, payload_visible_area, write_frame,
};

const READY: &str = "ely-lok-worker: listening";
const EXPECTED_BUILD: &str = "8221e31b3ac356a1623c672912a3d2b492f7e3d1";
const EDIT_MARK: &str = "ElySeccompEdit";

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

#[derive(Clone, Copy, Default)]
struct Variant {
    supervisor: bool,
}

fn parse_variant(text: &str) -> io::Result<Variant> {
    match text {
        "baseline" => Ok(Variant { supervisor: false }),
        "hardened" | "supervisor" => Ok(Variant { supervisor: true }),
        other => err(format!("unknown variant {other}")),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FilterSpec {
    None,
    Deny,
    Allow,
    AllowEperm,
    AllowInet,
    AllowClone,
}

fn parse_filter(text: &str) -> io::Result<FilterSpec> {
    match text {
        "none" => Ok(FilterSpec::None),
        "deny" => Ok(FilterSpec::Deny),
        "allow" => Ok(FilterSpec::Allow),
        "allow-eperm" => Ok(FilterSpec::AllowEperm),
        "allow-inet" => Ok(FilterSpec::AllowInet),
        "allow-clone" => Ok(FilterSpec::AllowClone),
        other => err(format!("unknown filter {other}")),
    }
}

fn allowed_numbers() -> Vec<u32> {
    allowlist::ALLOWED.iter().map(|(nr, _)| *nr).collect()
}

fn filter_bytes(spec: FilterSpec) -> Option<Vec<u8>> {
    match spec {
        FilterSpec::None => None,
        FilterSpec::Deny => Some(bpf::build_denylist(true)),
        FilterSpec::Allow => Some(bpf::build_allowlist(&allowed_numbers(), 38, true)),
        FilterSpec::AllowEperm => Some(bpf::build_allowlist(&allowed_numbers(), 1, true)),
        FilterSpec::AllowInet => Some(bpf::build_allowlist(&allowed_numbers(), 38, false)),
        FilterSpec::AllowClone => {
            let mut nums: Vec<u32> = allowed_numbers()
                .into_iter()
                .filter(|nr| *nr != 435 /* clone3 */ && *nr != 56 /* clone */)
                .collect();
            nums.push(56);
            Some(bpf::build_allowlist_inner(&nums, 38, true, true))
        }
    }
}

fn err<T>(what: impl Into<String>) -> io::Result<T> {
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

fn enter_supervisor_ns() -> io::Result<()> {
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

struct CaseDirs {
    root: PathBuf,
    out_dir: PathBuf,
    profile_dir: PathBuf,
    runtime_dir: PathBuf,
    cache_dir: PathBuf,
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

fn prepare_hardened_mounts(dirs: &CaseDirs) -> io::Result<PathBuf> {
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

fn runtime_mounts(
    workdir: &Path,
    worker: &Path,
    instdir: &Path,
    extra_elfs: &[PathBuf],
) -> io::Result<Vec<RuntimeFile>> {
    fs::create_dir_all(workdir)?;
    let cache_name = if extra_elfs.is_empty() {
        "runtime-mounts.tsv".to_string()
    } else {
        "runtime-mounts-extra.tsv".to_string()
    };
    let cache = workdir.join(cache_name);
    let mut header = format!(
        "# {} {}",
        fs::canonicalize(worker)?.display(),
        fs::canonicalize(instdir)?.display()
    );
    for extra in extra_elfs {
        header.push(' ');
        header.push_str(&fs::canonicalize(extra)?.display().to_string());
    }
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
    let files = bwrap::discover_runtime_with_extra(Path::new("/usr/bin/ldd"), worker, instdir, extra_elfs)?;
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
        found.push((
            mount_point.to_string(),
            fields[5].to_string(),
            fields.get(dash + 1).copied().unwrap_or("?").to_string(),
            fields.get(dash + 2).copied().unwrap_or("?").to_string(),
        ));
    }
    found
}

fn worker_status(pid: u32) -> (String, String, String, String, String, String, String, String, String, String) {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let get = |prefix: &str| -> String {
        status
            .lines()
            .find_map(|line| line.strip_prefix(prefix))
            .unwrap_or("")
            .trim()
            .to_string()
    };
    (
        get("Seccomp:"),
        get("Seccomp_filters:"),
        get("NoNewPrivs:"),
        get("CapEff:"),
        get("CapPrm:"),
        get("Threads:"),
        get("VmSize:").split_whitespace().next().unwrap_or("").to_string(),
        get("VmRSS:").split_whitespace().next().unwrap_or("").to_string(),
        get("VmPeak:").split_whitespace().next().unwrap_or("").to_string(),
        get("VmHWM:").split_whitespace().next().unwrap_or("").to_string(),
    )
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
        let (seccomp, filters, nnp, eff, prm, threads, vm, rss, peak, hwm) = worker_status(pid);
        println!(
            "WORKER_STATUS {label} pid={pid} seccomp={seccomp} filters={filters} nnp={nnp} cap_eff={eff} cap_prm={prm} threads={threads} vmsize_kb={vm} rss_kb={rss} vmpeak_kb={peak} vmhwm_kb={hwm}"
        );
        let cgroup = fs::read_to_string(format!("/proc/{pid}/cgroup"))
            .unwrap_or_default()
            .trim()
            .replace('\n', ";");
        println!("WORKER_CGROUP {label} pid={pid} cgroup={cgroup}");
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
        if case.variant.supervisor {
            for (mount, options, fstype, source) in
                mount_options_for(pid, &["/out", "/tmp", "/profile", "/run"])
            {
                let hardened = ["noexec", "nosuid", "nodev"]
                    .iter()
                    .all(|flag| options.split(',').any(|p| p == *flag));
                println!(
                    "WORKER_MOUNT {label} path={mount} options={options} fstype={fstype} source={source} hardened={hardened}"
                );
            }
            for (mount, options, fstype, source) in mount_options_for(pid, &["/cache"]) {
                let hardened = ["noexec", "nosuid", "nodev"]
                    .iter()
                    .all(|flag| options.split(',').any(|p| p == *flag));
                println!(
                    "WORKER_MOUNT {label} path={mount} options={options} fstype={fstype} source={source} hardened={hardened}"
                );
            }
        }
    }
}

fn verify_worker(case: &Case, filter: FilterSpec, label: &str) -> io::Result<()> {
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
        let (seccomp, filters, nnp, eff, prm, threads, _, _, _, _) = worker_status(pid);
        let expect_filter = !matches!(filter, FilterSpec::None);
        let ok_seccomp = !expect_filter || (seccomp == "2" && filters == "1");
        let ok_off = expect_filter || seccomp == "0";
        let ok_caps = eff == "0000000000000000" && prm == "0000000000000000";
        println!(
            "WORKER_CHECK {label} pid={pid} seccomp={seccomp} filters={filters} nnp={nnp} caps_zero={ok_caps} threads={threads} seccomp_ok={ok_seccomp}"
        );
        if !ok_seccomp || !ok_off || !ok_caps || nnp != "1" {
            return err(format!(
                "worker seccomp/caps state unexpected: seccomp={seccomp} filters={filters} nnp={nnp} eff={eff} prm={prm}"
            ));
        }
        if case.variant.supervisor {
            for mount in ["/out", "/tmp", "/profile", "/run"] {
                let entries = mount_options_for(pid, &[mount]);
                let Some((_, options, _, _)) = entries.first() else {
                    return err(format!("worker mount {mount} not found"));
                };
                let ok = ["noexec", "nosuid", "nodev"]
                    .iter()
                    .all(|flag| options.split(',').any(|p| p == *flag));
                println!("WORKER_CHECK {label} mount={mount} options={options} hardened={ok}");
                if !ok {
                    return err(format!("worker mount {mount} lacks noexec/nosuid/nodev: {options}"));
                }
            }
        }
    }
    if !seen {
        return err("worker pid not visible to host");
    }
    Ok(())
}

struct Case {
    dirs: CaseDirs,
    launched: Launched,
    conn: Option<Conn>,
    ready_line: String,
    variant: Variant,
}

struct LaunchSpec<'a> {
    exec: &'a str,
    args: Vec<String>,
    extra_programs_setup: bool,
    extra_elfs: &'a [PathBuf],
    additional_programs: &'a [(PathBuf, PathBuf)],
    cache: bool,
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
    filter_spec: FilterSpec,
    spec: LaunchSpec,
) -> io::Result<Case> {
    let dirs = new_dirs(workdir, name)?;
    let tmpfs_bind = if variant.supervisor {
        Some(prepare_hardened_mounts(&dirs)?)
    } else {
        None
    };
    let mut extra_programs = vec![(worker.to_path_buf(), PathBuf::from("/app/ely-lok-worker"))];
    if spec.extra_programs_setup {
        let strace = spec
            .extra_elfs
            .first()
            .ok_or_else(|| io::Error::other("missing extra program"))?;
        extra_programs.push((strace.to_path_buf(), PathBuf::from("/app/strace")));
    }
    for (host, guest) in spec.additional_programs {
        extra_programs.push((host.clone(), guest.clone()));
    }
    let filter_bytes = filter_bytes(filter_spec);
    if let Some(bytes) = &filter_bytes {
        println!(
            "FILTER spec={:?} bytes={} insns={}",
            filter_spec,
            bytes.len(),
            bytes.len() / 8
        );
    }
    let plan = Plan {
        runtime: runtime.to_vec(),
        instdir: Some(instdir.to_path_buf()),
        extra_programs,
        exec: spec.exec.into(),
        args: spec.args,
        input_dir: fixture_dir.to_path_buf(),
        out_dir: dirs.out_dir.clone(),
        profile_dir: dirs.profile_dir.clone(),
        runtime_dir: dirs.runtime_dir.clone(),
        cache_dir: if spec.cache { Some(dirs.cache_dir.clone()) } else { None },
        endpoint: dirs.endpoint.clone(),
        mark: dirs.mark.clone(),
        omit_guest: None,
        seccomp_bpf: filter_bytes,
        tmpfs_bind,
        home_in_profile: variant.supervisor,
    };
    let mut launched = launch(&plan, limits, &dirs.log_path)?;
    let ready_line = launched.wait_ready(Duration::from_secs(20));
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
                    "ElySeccompEdit Detail 1.1",
                    "true",
                ],
            ),
            "xlsx" => ("cell.set", vec!["t!C3", EDIT_MARK]),
            "pptx" => ("notes.set", vec![EDIT_MARK, "0"]),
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
    fn log_tail(&self, label: &str, lines: usize) {
        let text = self.launched.log_text();
        let tail: Vec<&str> = text.lines().rev().take(lines).collect::<Vec<_>>().into_iter().rev().collect();
        println!("LOG {label} bytes={} tail={}", text.len(), tail.join(" | "));
    }
}

const TILE_TWIPS: i64 = 3840;
const KEY_A: i64 = 512;
const KEY_HOME: i64 = 1028;
const KEY_BACKSPACE: i64 = 1283;
const MOD1: i64 = 0x2000;

struct Tile {
    generation: u64,
    rtl: bool,
    pixels: Vec<u8>,
    nonwhite: usize,
    dark: usize,
    light: usize,
}

fn tile_stats(pixels: &[u8]) -> (usize, usize, usize, usize, usize) {
    let mut nonwhite = 0usize;
    let mut dark = 0usize;
    let mut light = 0usize;
    let mut alpha255 = 0usize;
    let mut unique = HashSet::new();
    for px in pixels.as_chunks::<4>().0 {
        let (b, g, r, a) = (px[0], px[1], px[2], px[3]);
        if !(b == 255 && g == 255 && r == 255) {
            nonwhite += 1;
        }
        let ink = u32::from(b) + u32::from(g) + u32::from(r);
        if ink < 720 {
            dark += 1;
        } else if ink > 720 {
            light += 1;
        }
        if a == 255 {
            alpha255 += 1;
        }
        unique.insert(u32::from_le_bytes([b, g, r, a]));
    }
    (nonwhite, dark, light, unique.len(), alpha255)
}

fn count_bytes(haystack: &[u8], needle: &[u8]) -> usize {
    if needle.is_empty() || haystack.len() < needle.len() {
        return 0;
    }
    let mut count = 0;
    let mut i = 0;
    while i + needle.len() <= haystack.len() {
        if &haystack[i..i + needle.len()] == needle {
            count += 1;
            i += needle.len();
        } else {
            i += 1;
        }
    }
    count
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

fn worker_env(pid: u32) -> Vec<(String, String)> {
    let raw = fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
    raw.split(|b| *b == 0)
        .filter_map(|chunk| {
            let text = String::from_utf8_lossy(chunk);
            let (k, v) = text.split_once('=')?;
            Some((k.to_string(), v.to_string()))
        })
        .collect()
}

fn env_value(env: &[(String, String)], key: &str) -> Option<String> {
    env.iter()
        .find_map(|(k, v)| (k == key).then(|| v.clone()))
}

fn find_worker_pid(case: &Case) -> Option<u32> {
    for pid in scan_token(&case.dirs.endpoint) {
        let comm = fs::read_to_string(format!("/proc/{pid}/comm"))
            .unwrap_or_default()
            .trim()
            .to_string();
        if comm == "ely-lok-worker" {
            return Some(pid);
        }
    }
    None
}

impl Case {
    fn request(&mut self, tag: u8, payload: &[u8], what: &str) -> io::Result<Vec<u8>> {
        expect_ok(self.reply(tag, payload)?, what)
    }
    fn doc_size(&mut self, doc_id: u64) -> io::Result<(i64, i64, i64, i64)> {
        let body = self.request(T_DOC_SIZE, &payload_doc(doc_id), "DOC_SIZE")?;
        let mut u = Unpack::new(&body);
        Ok((u.i64()?, u.i64()?, u.i64()?, u.i64()?))
    }
    fn pages(&mut self, doc_id: u64) -> io::Result<String> {
        let body = self.request(T_PAGES, &payload_doc(doc_id), "PAGES")?;
        Unpack::new(&body).str()
    }
    fn visible_area(
        &mut self,
        doc_id: u64,
        rect: (i64, i64, i64, i64),
        scale: (i64, i64),
    ) -> io::Result<()> {
        self.request(
            T_VISIBLE_AREA,
            &payload_visible_area(doc_id, rect, scale),
            "VISIBLE_AREA",
        )?;
        Ok(())
    }
    fn paint_tile(
        &mut self,
        doc_id: u64,
        rect: (i64, i64, i64, i64),
        (pw, ph): (i64, i64),
        label: &str,
    ) -> io::Result<Tile> {
        let t = Instant::now();
        let body = self.request(
            T_PAINT_TILE,
            &payload_paint_tile(doc_id, rect, (pw, ph)),
            "PAINT_TILE",
        )?;
        let mut u = Unpack::new(&body);
        let generation = u.u64()?;
        let rtl = u.u64()? != 0;
        let pixels = u.rest().to_vec();
        let want = (pw as usize) * (ph as usize) * 4;
        if pixels.len() != want {
            return err(format!(
                "tile pixel bytes {} != expected {want} ({pw}x{ph})",
                pixels.len()
            ));
        }
        let (nonwhite, dark, light, unique, alpha255) = tile_stats(&pixels);
        println!(
            "COVERAGE_TILE label={label} twips={},{},{},{} pixels={}x{} bytes={} generation={generation} rtl={rtl} nonwhite={nonwhite} dark={dark} light={light} unique={unique} alpha255={alpha255} ms={}",
            rect.0, rect.1, rect.2, rect.3, pw, ph, pixels.len(), t.elapsed().as_millis()
        );
        Ok(Tile {
            generation,
            rtl,
            pixels,
            nonwhite,
            dark,
            light,
        })
    }
    fn paint_part(&mut self, doc_id: u64, part: u64, pw: u64, ph: u64) -> io::Result<usize> {
        let t = Instant::now();
        let body = self.request(
            T_PAINT_PART,
            &payload_paint_part(doc_id, part, false, pw, ph),
            "PAINT_PART",
        )?;
        let (nonwhite, dark, light, unique, alpha255) = tile_stats(&body);
        println!(
            "COVERAGE_PART part={part} pixels={}x{} bytes={} nonwhite={nonwhite} dark={dark} light={light} unique={unique} alpha255={alpha255} ms={}",
            pw, ph, body.len(), t.elapsed().as_millis()
        );
        Ok(body.len())
    }
    fn revision(&mut self, doc_id: u64) -> io::Result<(u64, u64, u64, u64)> {
        let body = self.request(T_REVISION, &payload_doc(doc_id), "REVISION")?;
        let mut u = Unpack::new(&body);
        Ok((u.u64()?, u.u64()?, u.u64()?, u.u64()?))
    }
    fn selection_text(&mut self, doc_id: u64) -> io::Result<String> {
        let body = self.request(T_SELECTION_TEXT, &payload_doc(doc_id), "SELECTION_TEXT")?;
        Unpack::new(&body).str()
    }
    fn post_mouse(
        &mut self,
        doc_id: u64,
        kind: i64,
        x: i64,
        y: i64,
        count: i64,
        buttons: i64,
        modifiers: i64,
    ) -> io::Result<()> {
        self.request(
            T_POST_MOUSE,
            &payload_mouse(doc_id, kind, x, y, count, buttons, modifiers),
            "POST_MOUSE",
        )?;
        Ok(())
    }
    fn post_key(&mut self, doc_id: u64, char_code: i64, key_code: i64) -> io::Result<()> {
        self.request(
            T_POST_KEY,
            &payload_key(doc_id, char_code, key_code),
            "POST_KEY",
        )?;
        Ok(())
    }
    fn post_text(&mut self, doc_id: u64, kind: i64, text: &str) -> io::Result<()> {
        self.request(
            T_POST_TEXT,
            &payload_text(doc_id, kind, text),
            "POST_TEXT",
        )?;
        Ok(())
    }
    fn expect_ok_revision(&mut self, doc_id: u64, revision: u64) -> io::Result<()> {
        self.request(T_EXPECT, &payload_expect(doc_id, revision), "EXPECT")?;
        Ok(())
    }
    fn export_pdf(&mut self, doc_id: u64, guest: &str) -> io::Result<PathBuf> {
        let t = Instant::now();
        let reply = self.reply(
            T_EXPORT_PDF,
            &payload_for_export_pdf(doc_id, &file_url_of(Path::new(guest))),
        )?;
        expect_ok(reply, "EXPORT_PDF")?;
        let host = self
            .dirs
            .out_dir
            .join(Path::new(guest).file_name().ok_or_else(|| io::Error::other("no pdf name"))?);
        let data = fs::read(&host)?;
        let images = count_bytes(&data, b"/Subtype /Image") + count_bytes(&data, b"/Subtype/Image");
        println!(
            "COVERAGE_PDF guest={guest} host={} bytes={} sha256={} header_pdf={} image_objects={images} width_160={} height_100={} ms={}",
            host.display(),
            data.len(),
            sha256_host(&host),
            data.starts_with(b"%PDF"),
            count_bytes(&data, b"/Width 160") > 0,
            count_bytes(&data, b"/Height 100") > 0,
            t.elapsed().as_millis()
        );
        if !data.starts_with(b"%PDF") || data.len() < 1000 {
            return err(format!("export pdf invalid: bytes={}", data.len()));
        }
        Ok(host)
    }
    fn settle(&mut self, doc_id: u64) -> io::Result<()> {
        thread::sleep(Duration::from_millis(80));
        for _ in 0..2 {
            let _ = self.revision(doc_id)?;
            thread::sleep(Duration::from_millis(40));
        }
        Ok(())
    }
}

fn run_viewinput_ops(case: &mut Case) -> io::Result<()> {
    let (doc_id, _) = case.load("/in/input.docx")?;
    let (width, height, scale_px, scale_twips) = case.doc_size(doc_id)?;
    println!(
        "COVERAGE_DOC_SIZE page_twips={width}x{height} client_scale={scale_px}x{scale_twips}"
    );
    let pages = case.pages(doc_id)?;
    println!("COVERAGE_PAGES bytes={} text={pages}", pages.len());
    let first_page = pages
        .split(';')
        .find(|part| !part.trim().is_empty())
        .and_then(|part| {
            let nums: Vec<i64> = part
                .split(',')
                .filter_map(|n| n.trim().parse().ok())
                .collect();
            (nums.len() == 4).then(|| (nums[0], nums[1], nums[2], nums[3]))
        });
    let page = first_page.unwrap_or((0, 0, width, height));
    println!("COVERAGE_PAGE_RECT first={page:?}");
    let rev0 = case.revision(doc_id)?;
    println!(
        "COVERAGE_REVISION label=initial rev={} gen={} blind={} heard={}",
        rev0.0, rev0.1, rev0.2, rev0.3
    );

    // Tile rendering at 100% and 200% plus repeat/adjacent checks.
    case.visible_area(doc_id, page, (256, TILE_TWIPS))?;
    let (_, _, spx, stw) = case.doc_size(doc_id)?;
    if (spx, stw) != (256, TILE_TWIPS) {
        return err(format!("client scale after 100% VISIBLE_AREA is {spx}x{stw}"));
    }
    let rect = (0, 0, TILE_TWIPS, TILE_TWIPS);
    let tile100 = case.paint_tile(doc_id, rect, (256, 256), "zoom100_0_0")?;
    if tile100.nonwhite == 0 || tile100.dark == 0 || tile100.light == 0 {
        return err(format!(
            "zoom100 tile lacks ink/paper contrast: nonwhite={} dark={} light={}",
            tile100.nonwhite, tile100.dark, tile100.light
        ));
    }
    let tile100_repeat = case.paint_tile(doc_id, rect, (256, 256), "zoom100_repeat")?;
    if tile100.pixels != tile100_repeat.pixels
        || tile100.generation != tile100_repeat.generation
        || tile100.rtl != tile100_repeat.rtl
    {
        return err("100% repeated PAINT_TILE was not deterministic");
    }
    let adjacent = case.paint_tile(
        doc_id,
        (TILE_TWIPS, 0, TILE_TWIPS, TILE_TWIPS),
        (256, 256),
        "zoom100_adjacent",
    )?;
    if adjacent.pixels == tile100.pixels {
        return err("adjacent tile equals origin tile");
    }
    case.visible_area(doc_id, page, (512, TILE_TWIPS))?;
    let (_, _, spx2, stw2) = case.doc_size(doc_id)?;
    if (spx2, stw2) != (512, TILE_TWIPS) {
        return err(format!("client scale after 200% VISIBLE_AREA is {spx2}x{stw2}"));
    }
    let tile200 = case.paint_tile(doc_id, rect, (512, 512), "zoom200_0_0")?;
    if tile200.dark == 0 || tile200.light == 0 {
        return err(format!(
            "zoom200 tile lacks ink/paper contrast: dark={} light={}",
            tile200.dark, tile200.light
        ));
    }
    if tile200.pixels == tile100.pixels {
        return err("200% tile pixels equal 100% tile pixels");
    }
    let tile200_repeat = case.paint_tile(doc_id, rect, (512, 512), "zoom200_repeat")?;
    if tile200.pixels != tile200_repeat.pixels
        || tile200.generation != tile200_repeat.generation
    {
        return err("200% repeated PAINT_TILE was not deterministic");
    }
    let part_bytes = case.paint_part(doc_id, 0, 256, 256)?;
    if part_bytes != 256 * 256 * 4 {
        return err(format!("PAINT_PART bytes {part_bytes} != 262144"));
    }
    println!("COVERAGE_TILE_OK");

    // Input: mouse click, keyboard selection/edit, wire IME compose+commit.
    let sel0 = case.selection_text(doc_id)?;
    println!("COVERAGE_SELECTION label=initial bytes={} text={:?}", sel0.len(), sel0);
    case.post_mouse(doc_id, 0, 1600, 1560, 1, 1, 0)?;
    case.post_mouse(doc_id, 1, 1600, 1560, 1, 1, 0)?;
    case.settle(doc_id)?;
    let rev_click = case.revision(doc_id)?;
    println!(
        "COVERAGE_INPUT label=mouse_click rev_before={} rev_after={} delta={}",
        rev0.0,
        rev_click.0,
        rev_click.0 as i64 - rev0.0 as i64
    );
    let sel_click = case.selection_text(doc_id)?;
    println!(
        "COVERAGE_SELECTION label=after_click bytes={} text={:?}",
        sel_click.len(),
        sel_click
    );
    let rev_pre_keys = case.revision(doc_id)?.0;
    case.post_key(doc_id, 0, MOD1 | KEY_A)?;
    case.settle(doc_id)?;
    let sel_all = case.selection_text(doc_id)?;
    println!(
        "COVERAGE_INPUT label=key_ctrl_a selection_bytes={} contains_detail={}",
        sel_all.len(),
        sel_all.contains("Detail 1.1")
    );
    case.post_key(doc_id, 0, MOD1 | KEY_HOME)?;
    case.settle(doc_id)?;
    for (kind, text) in [(0i64, "ni"), (0, ""), (2, "")] {
        case.post_text(doc_id, kind, text)?;
    }
    case.settle(doc_id)?;
    for (kind, text) in [(0i64, "n"), (0, "ni"), (0, "你"), (2, "")] {
        case.post_text(doc_id, kind, text)?;
    }
    case.settle(doc_id)?;
    let rev_pre_type = case.revision(doc_id)?.0;
    for (char_code, key_code) in [('X' as i64, 0i64), ('Y' as i64, 0i64), (0, KEY_BACKSPACE)] {
        case.post_key(doc_id, char_code, key_code)?;
    }
    case.settle(doc_id)?;
    let rev_after = case.revision(doc_id)?;
    println!(
        "COVERAGE_INPUT label=key_type_ey_backspace rev_before={rev_pre_type} rev_after={} delta={}",
        rev_after.0,
        rev_after.0 as i64 - rev_pre_type as i64
    );
    if rev_after.0 <= rev_pre_keys {
        return err(format!(
            "input edits did not bump revision: before={rev_pre_keys} after={}",
            rev_after.0
        ));
    }
    let sel_after = case.selection_text(doc_id)?;
    println!(
        "COVERAGE_SELECTION label=after_input bytes={} text={:?}",
        sel_after.len(),
        sel_after
    );
    case.expect_ok_revision(doc_id, rev_after.0)?;
    println!("COVERAGE_INPUT_OK rev={}", rev_after.0);

    // Export PDF on the edited plain DOCX.
    let pdf = case.export_pdf(doc_id, "/out/export.pdf")?;
    let pdf_meta = fs::metadata(&pdf)?;
    if pdf_meta.len() < 1000 {
        return err("exported pdf too small");
    }
    let saved = case.save("docx", doc_id, "/out/saved.docx")?;
    println!(
        "COVERAGE_SAVE bytes={} sha256={}",
        fs::metadata(&saved.0)?.len(),
        sha256_host(&saved.0)
    );
    println!("COVERAGE_VIEWINPUT_OK");
    Ok(())
}

fn run_format_ops(case: &mut Case, format: &str) -> io::Result<()> {
    let guest_in = format!("/in/input.{format}");
    let (doc_id, _) = case.load(&guest_in)?;
    let _ = case.edit(format, doc_id)?;
    let guest_out = format!("/out/saved.{format}");
    case.save(format, doc_id, &guest_out)?;
    case.close(doc_id)?;
    println!("CACHE_FORMAT_OK format={format} doc_id={doc_id}");
    Ok(())
}

fn verify_cache_mount(case: &Case, label: &str) -> io::Result<()> {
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
        let entries = mount_options_for(pid, &["/cache"]);
        let Some((_, options, fstype, source)) = entries.first() else {
            return err(format!("CACHE_MOUNT {label} pid={pid} missing /cache mount"));
        };
        let ok = ["noexec", "nosuid", "nodev"]
            .iter()
            .all(|flag| options.split(',').any(|part| part == *flag));
        println!("CACHE_MOUNT {label} pid={pid} path=/cache options={options} fstype={fstype} source={source} hardened={ok}");
        if !ok {
            return err(format!("/cache lacks noexec/nosuid/nodev: {options}"));
        }
    }
    if !seen {
        return err("CACHE_MOUNT worker pid not found");
    }
    Ok(())
}

fn run_media_ops(case: &mut Case) -> io::Result<()> {
    let (doc_id, _) = case.load("/in/input.docx")?;
    let _ = case.edit("docx", doc_id)?;
    let pdf = case.export_pdf(doc_id, "/out/export.pdf")?;
    let data = fs::read(&pdf)?;
    let images = count_bytes(&data, b"/Subtype /Image") + count_bytes(&data, b"/Subtype/Image");
    let width = count_bytes(&data, b"/Width 160") > 0;
    let height = count_bytes(&data, b"/Height 100") > 0;
    println!(
        "MEDIA_PDF bytes={} sha256={} image_objects={images} width_160={width} height_100={height}",
        data.len(),
        sha256_host(&pdf)
    );
    if !data.starts_with(b"%PDF") || data.len() < 1000 || images == 0 || !width || !height {
        return err(format!(
            "embedded PNG media export invalid: bytes={} images={images} width160={width} height100={height}",
            data.len()
        ));
    }
    let saved = case.save("docx", doc_id, "/out/saved.docx")?;
    let saved_meta = fs::metadata(&saved.0)?;
    let saved_bytes = fs::read(&saved.0)?;
    let has_media = count_bytes(&saved_bytes, b"word/media/image1.png") > 0;
    println!(
        "MEDIA_SAVED bytes={} has_word_media_image1_png={has_media}",
        saved_meta.len()
    );
    if saved_meta.len() < 1000 || !has_media {
        return err("saved media docx too small or missing word/media/image1.png");
    }
    println!("MEDIA_OPS_OK saved_sha256={}", sha256_host(&saved.0));
    Ok(())
}

fn run_coverage_case(
    workdir: &Path,
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    limits: &str,
    name: &str,
    ops: &str,
    variant: Variant,
    filter_spec: FilterSpec,
    strace_bin: Option<&Path>,
) -> io::Result<()> {
    enter_supervisor_if(variant)?;
    let cache_requested = ops.starts_with("cache-");
    let media_fixtures = if ops == "media" || ops == "cache-media" {
        Some(media_fixture::write_fixtures(workdir)?)
    } else {
        None
    };
    let input_dir = media_fixtures
        .as_ref()
        .map(|f| f.dir.clone())
        .unwrap_or_else(|| fixture_dir.to_path_buf());
    if let Some(f) = &media_fixtures {
        println!(
            "MEDIA_FIXTURE dir={} docx={} bytes={} sha256={} png={} png_bytes={} png_sha256={}",
            f.dir.display(),
            f.input_docx.display(),
            fs::metadata(&f.input_docx)?.len(),
            sha256_host(&f.input_docx),
            f.probe_png.display(),
            f.png.len(),
            sha256_host(&f.probe_png)
        );
    }
    let extra_elfs: Vec<PathBuf> = strace_bin.map(|p| p.to_path_buf()).into_iter().collect();
    let runtime = runtime_mounts(workdir, worker, instdir, &extra_elfs)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let began = Instant::now();
    let endpoint = format!("lok-sec-{}-{}", std::process::id(), name);
    let (exec, args, extra_programs_setup) = match strace_bin {
        Some(_) => (
            "/app/strace",
            vec![
                "-f".into(),
                "-ff".into(),
                "-qq".into(),
                "-s".into(),
                "64".into(),
                "-o".into(),
                "/out/trace".into(),
                "/app/ely-lok-worker".into(),
                "/opt/lo/program".into(),
                "/profile".into(),
                endpoint,
            ],
            true,
        ),
        None => (
            "/app/ely-lok-worker",
            vec![
                "/opt/lo/program".into(),
                "/profile".into(),
                endpoint,
            ],
            false,
        ),
    };
    let mut case = launch_case(
        workdir,
        name,
        worker,
        instdir,
        &input_dir,
        &runtime,
        limits,
        variant,
        filter_spec,
        LaunchSpec {
            exec,
            args,
            extra_programs_setup,
            extra_elfs: &extra_elfs,
            additional_programs: &[],
            cache: ops.starts_with("cache-"),
        },
    )?;
    println!(
        "COVERAGE_LAUNCH case={name} ops={ops} variant={} filter={filter_spec:?} trace={} limits={limits} ready_ok={} bwrap_child_pid={:?} status_line={:?}",
        if variant.supervisor { "hardened" } else { "baseline" },
        strace_bin.is_some(),
        case.ready_ok(),
        case.launched.child_pid,
        case.launched.status_line
    );
    if !case.ready_ok() {
        let status = case.launched.wait_exit(Duration::from_secs(10));
        case.log_tail(name, 8);
        case.cleanup(name);
        return err(format!(
            "worker did not listen; exit={:?}",
            status.map(|s| status_text(&s))
        ));
    }
    let ctx = format!("ops={ops} limits={limits} case={name}");
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id)?;
        sample_worker(&case, &format!("{ctx} phase=HELLO"));
        verify_worker(&case, filter_spec, &format!("{ctx} phase=HELLO"))?;
        if let Some(pid) = find_worker_pid(&case) {
            let env = worker_env(pid);
            let home = env_value(&env, "HOME");
            let xdg_cache = env_value(&env, "XDG_CACHE_HOME");
            println!(
                "COVERAGE_ENV {ctx} pid={pid} env_keys={} home={home:?} xdg_cache={xdg_cache:?} xdg_config={:?} xdg_data={:?}",
                env.len(),
                env_value(&env, "XDG_CONFIG_HOME"),
                env_value(&env, "XDG_DATA_HOME")
            );
            if variant.supervisor {
                let expected_cache = if cache_requested { "/cache" } else { "/profile/cache" };
                if home.as_deref() != Some("/profile/home")
                    || xdg_cache.as_deref() != Some(expected_cache)
                {
                    return err(format!(
                        "font/cache env redirect unexpected: HOME={home:?} XDG_CACHE_HOME={xdg_cache:?} expected={expected_cache}"
                    ));
                }
            }
        }
        case.build_id()?;
        match ops {
            "viewinput" => run_viewinput_ops(&mut case)?,
            "media" | "cache-media" => run_media_ops(&mut case)?,
            "cache-docx" => run_format_ops(&mut case, "docx")?,
            "cache-xlsx" => run_format_ops(&mut case, "xlsx")?,
            "cache-pptx" => run_format_ops(&mut case, "pptx")?,
            other => return err(format!("unknown ops {other}")),
        }
        let out_cache = case.dirs.out_dir.join(".cache");
        let profile_cache = case.dirs.profile_dir.join("cache");
        let cache_dir = &case.dirs.cache_dir;
        let (out_files, out_bytes) = dir_stats(&out_cache);
        let (prof_files, prof_bytes) = dir_stats(&profile_cache);
        let (cache_files, cache_bytes) = dir_stats(cache_dir);
        println!(
            "COVERAGE_CACHE {ctx} out_cache_exists={} out_cache_files={out_files} out_cache_bytes={out_bytes} profile_cache_exists={} profile_cache_files={prof_files} profile_cache_bytes={prof_bytes} canonical_cache_exists={} canonical_cache_files={cache_files} canonical_cache_bytes={cache_bytes}",
            out_cache.exists(),
            profile_cache.exists(),
            cache_dir.exists(),
        );
        if variant.supervisor && (out_cache.exists() && out_bytes > 0) {
            return err(format!("fontconfig wrote /out/.cache: bytes={out_bytes}"));
        }
        if variant.supervisor {
            if cache_requested {
                if prof_bytes > 0 {
                    return err(format!("non-canonical profile cache wrote bytes={prof_bytes}"));
                }
                if cache_bytes <= 100_000 {
                    return err(format!("canonical /cache missing/small: bytes={cache_bytes}"));
                }
                verify_cache_mount(&case, &ctx)?;
            } else if prof_bytes <= 100_000 {
                return err(format!("profile cache missing/small: bytes={prof_bytes}"));
            }
        }
        let status = case.shutdown()?;
        let (left, socket, temp) = case.cleanup(name);
        if strace_bin.is_some() {
            let mut trace_files: Vec<String> = fs::read_dir(&case.dirs.out_dir)
                .map(|it| {
                    it.flatten()
                        .filter_map(|e| {
                            let n = e.file_name().to_string_lossy().to_string();
                            n.starts_with("trace").then_some(n)
                        })
                        .collect()
                })
                .unwrap_or_default();
            trace_files.sort();
            let bytes: u64 = trace_files
                .iter()
                .map(|n| fs::metadata(case.dirs.out_dir.join(n)).map(|m| m.len()).unwrap_or(0))
                .sum();
            println!(
                "TRACE_FILES case={name} ops={ops} count={} bytes={bytes} files={trace_files:?}",
                trace_files.len()
            );
        }
        println!(
            "RESULT ops={ops} limits={limits} variant={} filter={filter_spec:?} trace={} case={name} status={} total_ms={} events={}",
            if variant.supervisor { "hardened" } else { "baseline" },
            strace_bin.is_some(),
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
        println!("COVERAGE_OK case={name} ops={ops}");
        Ok(())
    })();
    if let Err(error) = outcome {
        case.fail_cleanup(name, &error);
        return Err(error);
    }
    Ok(())
}

fn coverage_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, limits, name, ops, variant_text, filter_text, rest @ ..] = args
    else {
        return err("usage: coverage <worker> <instdir> <fixture-dir> <workdir> <limits> <name> <viewinput|media> <variant> <filter> [strace-bin]");
    };
    let strace_bin = rest
        .first()
        .filter(|s| s.as_str() != "-")
        .map(PathBuf::from);
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    let variant = parse_variant(variant_text)?;
    let filter_spec = parse_filter(filter_text)?;
    run_coverage_case(
        workdir,
        worker,
        instdir,
        fixture_dir,
        limits,
        name,
        ops,
        variant,
        filter_spec,
        strace_bin.as_deref(),
    )
}

fn run_format_lifecycle(
    workdir: &Path,
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    limits: &str,
    name: &str,
    format: &str,
    variant: Variant,
    filter_spec: FilterSpec,
) -> io::Result<()> {
    enter_supervisor_if(variant)?;
    let runtime = runtime_mounts(workdir, worker, instdir, &[])?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let began = Instant::now();
    let endpoint = format!("lok-sec-{}-{}", std::process::id(), name);
    let mut case = launch_case(
        workdir,
        name,
        worker,
        instdir,
        fixture_dir,
        &runtime,
        limits,
        variant,
        filter_spec,
        LaunchSpec {
            exec: "/app/ely-lok-worker",
            args: vec![
                "/opt/lo/program".into(),
                "/profile".into(),
                endpoint,
            ],
            extra_programs_setup: false,
            extra_elfs: &[],
            additional_programs: &[],
            cache: false,
        },
    )?;
    println!(
        "LAUNCH case={name} format={format} variant={:?} filter={:?} limits={limits} ready_ok={} bwrap_child_pid={:?} status_line={:?}",
        match variant.supervisor { true => "hardened", false => "baseline" },
        filter_spec,
        case.ready_ok(),
        case.launched.child_pid,
        case.launched.status_line
    );
    if !case.ready_ok() {
        let status = case.launched.wait_exit(Duration::from_secs(10));
        case.log_tail(name, 6);
        case.cleanup(name);
        return err(format!(
            "worker did not listen; exit={:?}",
            status.map(|s| status_text(&s))
        ));
    }
    let ctx = format!("format={format} limits={limits} case={name}");
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id)?;
        sample_worker(&case, &format!("{ctx} phase=HELLO"));
        verify_worker(&case, filter_spec, &format!("{ctx} phase=HELLO"))?;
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
        println!(
            "RESULT format={format} limits={limits} variant={} filter={:?} case={name} status={} total_ms={} events={}",
            if variant.supervisor { "hardened" } else { "baseline" },
            filter_spec,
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
    println!("FORMAT_OK case={name} format={format}");
    Ok(())
}

fn enter_supervisor_if(variant: Variant) -> io::Result<()> {
    if variant.supervisor {
        enter_supervisor_ns()?;
    }
    Ok(())
}

fn lifecycle_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, limits, name, format, variant_text, filter_text] = args
    else {
        return err("usage: lifecycle <worker> <instdir> <fixture-dir> <workdir> <limits> <name> <format> <variant> <filter>");
    };
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    let variant = parse_variant(variant_text)?;
    let filter_spec = parse_filter(filter_text)?;
    run_format_lifecycle(
        workdir,
        worker,
        instdir,
        fixture_dir,
        limits,
        name,
        format,
        variant,
        filter_spec,
    )
}

fn trace_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, strace_bin, workdir, limits, name, format, variant_text] = args
    else {
        return err("usage: trace <worker> <instdir> <fixture-dir> <strace-bin> <workdir> <limits> <name> <format> <variant>");
    };
    let (worker, instdir, fixture_dir, strace_bin, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(strace_bin),
        Path::new(workdir),
    );
    let variant = parse_variant(variant_text)?;
    enter_supervisor_if(variant)?;
    let extra = vec![strace_bin.to_path_buf()];
    let runtime = runtime_mounts(workdir, worker, instdir, &extra)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let began = Instant::now();
    let endpoint = format!("lok-sec-{}-{}", std::process::id(), name);
    let mut case = launch_case(
        workdir,
        name,
        worker,
        instdir,
        fixture_dir,
        &runtime,
        limits,
        variant,
        FilterSpec::None,
        LaunchSpec {
            exec: "/app/strace",
            args: vec![
                "-f".into(),
                "-ff".into(),
                "-qq".into(),
                "-s".into(),
                "64".into(),
                "-o".into(),
                "/out/trace".into(),
                "/app/ely-lok-worker".into(),
                "/opt/lo/program".into(),
                "/profile".into(),
                endpoint,
            ],
            extra_programs_setup: true,
            extra_elfs: &extra,
            additional_programs: &[],
            cache: false,
        },
    )?;
    println!(
        "TRACE_LAUNCH case={name} format={format} variant={} limits={limits} ready_ok={} bwrap_child_pid={:?} status_line={:?}",
        if variant.supervisor { "hardened" } else { "baseline" },
        case.ready_ok(),
        case.launched.child_pid,
        case.launched.status_line
    );
    if !case.ready_ok() {
        let status = case.launched.wait_exit(Duration::from_secs(10));
        case.log_tail(name, 8);
        case.cleanup(name);
        return err(format!(
            "traced worker did not listen; exit={:?}",
            status.map(|s| status_text(&s))
        ));
    }
    let ctx = format!("format={format} limits={limits} case={name}");
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id)?;
        sample_worker(&case, &format!("{ctx} phase=HELLO"));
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
        let mut trace_files: Vec<PathBuf> = fs::read_dir(&case.dirs.out_dir)
            .map(|it| {
                it.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.starts_with("trace"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        trace_files.sort();
        let mut trace_bytes = 0u64;
        for file in &trace_files {
            trace_bytes += fs::metadata(file).map(|m| m.len()).unwrap_or(0);
        }
        println!(
            "TRACE_FILES case={name} format={format} count={} bytes={trace_bytes} files={:?}",
            trace_files.len(),
            trace_files
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
                .collect::<Vec<_>>()
        );
        println!(
            "RESULT format={format} limits={limits} variant={} filter=None case={name} status={} total_ms={} events={}",
            if variant.supervisor { "hardened" } else { "baseline" },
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
    println!("TRACE_OK case={name} format={format}");
    Ok(())
}

fn probe_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, helper_bin, workdir, limits, name, variant_text, filter_text] = args
    else {
        return err("usage: probe <worker> <instdir> <fixture-dir> <helper-bin> <workdir> <limits> <name> <variant> <filter>");
    };
    let (worker, instdir, fixture_dir, helper_bin, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(helper_bin),
        Path::new(workdir),
    );
    let variant = parse_variant(variant_text)?;
    let filter_spec = parse_filter(filter_text)?;
    enter_supervisor_if(variant)?;
    let runtime = runtime_mounts(workdir, worker, instdir, &[])?;
    let dirs = new_dirs(workdir, name)?;
    let tmpfs_bind = if variant.supervisor {
        Some(prepare_hardened_mounts(&dirs)?)
    } else {
        None
    };
    let filter_bytes = filter_bytes(filter_spec);
    if let Some(bytes) = &filter_bytes {
        println!(
            "FILTER spec={:?} bytes={} insns={}",
            filter_spec,
            bytes.len(),
            bytes.len() / 8
        );
    }
    let plan = Plan {
        runtime,
        instdir: Some(instdir.to_path_buf()),
        extra_programs: vec![(helper_bin.to_path_buf(), PathBuf::from("/app/syscall_check"))],
        exec: "/app/syscall_check".into(),
        args: vec![],
        input_dir: fixture_dir.to_path_buf(),
        out_dir: dirs.out_dir.clone(),
        profile_dir: dirs.profile_dir.clone(),
        runtime_dir: dirs.runtime_dir.clone(),
        cache_dir: None,
        endpoint: dirs.endpoint.clone(),
        mark: dirs.mark.clone(),
        omit_guest: None,
        seccomp_bpf: filter_bytes,
        tmpfs_bind,
        home_in_profile: variant.supervisor,
    };
    let mut launched = launch(&plan, limits, &dirs.log_path)?;
    println!(
        "PROBE_LAUNCH case={name} variant={variant_text} filter={filter_text} status_line={:?} child_pid={:?}",
        launched.status_line, launched.child_pid
    );
    let status = launched.wait_exit(Duration::from_secs(30))?;
    let lines = launched.drain_stdout();
    for line in &lines {
        println!("HELPER {line}");
    }
    println!("HELPER_EXIT {}", status_text(&status));
    let left = wait_token_gone(&dirs.endpoint, Duration::from_secs(5));
    let socket_path = dirs
        .runtime_dir
        .join("ely-office")
        .join(format!("{}.sock", dirs.endpoint));
    let _ = fs::remove_file(&socket_path);
    let temp = dirs.profile_dir.join("tmp").join(&dirs.endpoint);
    if temp.exists() {
        let _ = fs::remove_dir_all(&temp);
    }
    println!(
        "PROBE_CLEANUP token_left={left:?} socket_exists={} temp_exists={}",
        socket_path.exists(),
        temp.exists()
    );
    let mut check_fail = Vec::new();
    let get = |key: &str| -> Option<String> {
        lines
            .iter()
            .find_map(|line| line.strip_prefix(&format!("{key}=")))
            .map(|v| v.trim().to_string())
    };
    let seccomp = get("seccomp").unwrap_or_default();
    let filters = get("seccomp_filters").unwrap_or_default();
    let caps_ok = get("caps_eff").as_deref() == Some("0000000000000000")
        && get("caps_prm").as_deref() == Some("0000000000000000");
    if !caps_ok {
        check_fail.push("caps_not_zero".to_string());
    }
    if matches!(filter_spec, FilterSpec::None) {
        if seccomp != "0" {
            check_fail.push(format!("expected seccomp=0 got {seccomp}"));
        }
    } else if seccomp != "2" || filters != "1" {
        check_fail.push(format!("expected seccomp=2/filters=1 got {seccomp}/{filters}"));
    }
    let mut expect = |key: &str, pred: &dyn Fn(&str) -> bool| {
        let val = get(key).unwrap_or_default();
        let ok = pred(&val);
        println!("PROBE_CHECK {key} pass={ok} value={val}");
        if !ok {
            check_fail.push(format!("{key}={val}"));
        }
    };
    expect("sys_socket_unix", &|v| v.starts_with("ok:"));
    if matches!(
        filter_spec,
        FilterSpec::Allow
            | FilterSpec::AllowEperm
            | FilterSpec::AllowInet
            | FilterSpec::AllowClone
    ) {
        if matches!(filter_spec, FilterSpec::AllowInet) {
            expect("sys_socket_inet", &|v| v.starts_with("ok:"));
        } else {
            expect("sys_socket_inet", &|v| v.starts_with("err:1:"));
        }
    } else {
        expect("sys_socket_inet", &|v| v.starts_with("ok:"));
    }
    if matches!(filter_spec, FilterSpec::AllowClone) {
        expect("sys_clone_invalid", &|v| v.starts_with("err:1:"));
        expect("sys_clone3_null", &|v| v.starts_with("err:38:"));
    }
    if !matches!(filter_spec, FilterSpec::None) {
        for key in [
            "sys_unshare_userns",
            "sys_mount",
            "sys_pivot_root",
            "sys_chroot",
            "sys_ptrace",
            "sys_bpf",
            "sys_setns",
            "sys_keyctl",
            "sys_vhangup",
            "sys_quotactl",
            "sys_migrate_pages",
        ] {
            expect(key, &|v| v.starts_with("err:38:") || v.starts_with("err:1:"));
        }
    }
    let _ = &get;
    println!(
        "PROBE_RESULT case={name} variant={variant_text} filter={filter_text} pass={} failures={check_fail:?} token_left={left:?}",
        status.success() && left.is_empty() && check_fail.is_empty()
    );
    if !status.success() || !left.is_empty() || !check_fail.is_empty() {
        return err(format!("probe failed: {check_fail:?}"));
    }
    Ok(())
}

fn rss_kb(pid: u32) -> Option<u64> {
    let (_, rss) = proc_vm(pid)?;
    rss.split_whitespace().next()?.parse::<u64>().ok()
}

fn cache_helper_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, helper_bin, workdir, limits, name] = args else {
        return err("usage: cache-helper <worker> <instdir> <fixture-dir> <helper-bin> <workdir> <limits> <name>");
    };
    let (worker, instdir, fixture_dir, helper_bin, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(helper_bin),
        Path::new(workdir),
    );
    let variant = Variant { supervisor: true };
    enter_supervisor_if(variant)?;
    let runtime = runtime_mounts(workdir, worker, instdir, &[])?;
    let dirs = new_dirs(workdir, name)?;
    let tmpfs_bind = prepare_hardened_mounts(&dirs)?;
    let plan = Plan {
        runtime,
        instdir: Some(instdir.to_path_buf()),
        extra_programs: vec![
            (worker.to_path_buf(), PathBuf::from("/app/ely-lok-worker")),
            (helper_bin.to_path_buf(), PathBuf::from("/app/hardening_check")),
        ],
        exec: "/app/hardening_check".into(),
        args: vec!["diag-full".into()],
        input_dir: fixture_dir.to_path_buf(),
        out_dir: dirs.out_dir.clone(),
        profile_dir: dirs.profile_dir.clone(),
        runtime_dir: dirs.runtime_dir.clone(),
        cache_dir: Some(dirs.cache_dir.clone()),
        endpoint: dirs.endpoint.clone(),
        mark: dirs.mark.clone(),
        omit_guest: None,
        seccomp_bpf: None,
        tmpfs_bind: Some(tmpfs_bind),
        home_in_profile: true,
    };
    let mut launched = launch(&plan, limits, &dirs.log_path)?;
    let status = launched.wait_exit(Duration::from_secs(30))?;
    let lines = launched.drain_stdout();
    let mut cache_mount = None;
    let mut write_cache = None;
    let mut exec_cache = None;
    for line in &lines {
        if line.starts_with("MOUNT /cache ") {
            cache_mount = Some(line.clone());
        }
        if let Some(v) = line.strip_prefix("write_cache=") {
            write_cache = Some(v.to_string());
        }
        if let Some(v) = line.strip_prefix("exec_cache=") {
            exec_cache = Some(v.to_string());
        }
    }
    println!("CACHE_HELPER_EXIT {}", status_text(&status));
    for line in &lines {
        if line.starts_with("MOUNT /") || line.starts_with("write_") || line.starts_with("exec_") {
            println!("CACHE_HELPER {line}");
        }
    }
    let mount_ok = cache_mount.as_deref().is_some_and(|line| {
        ["noexec", "nosuid", "nodev"]
            .iter()
            .all(|flag| line.contains(flag))
    });
    let write_ok = write_cache.as_deref() == Some("ok");
    let exec_denied = exec_cache.as_deref().is_some_and(|v| v.starts_with("err:13:"));
    let left = wait_token_gone(&dirs.endpoint, Duration::from_secs(5));
    let socket_path = dirs.runtime_dir.join("ely-office").join(format!("{}.sock", dirs.endpoint));
    let _ = fs::remove_file(&socket_path);
    let temp = dirs.profile_dir.join("tmp").join(&dirs.endpoint);
    if temp.exists() {
        let _ = fs::remove_dir_all(&temp);
    }
    println!(
        "CACHE_HELPER_RESULT mount_ok={mount_ok} write_ok={write_ok} exec_denied={exec_denied} status={} token_left={left:?} socket_exists={} temp_exists={}",
        status_text(&status),
        socket_path.exists(),
        temp.exists()
    );
    if !status.success() || !mount_ok || !write_ok || !exec_denied || !left.is_empty() {
        return err("cache helper flags/exec/write check failed");
    }
    println!("CACHE_HELPER_OK");
    Ok(())
}

fn stage_multi_input(workdir: &Path, fixture_root: &Path, name: &str) -> io::Result<PathBuf> {
    let input = workdir.join(format!("{name}-input"));
    if input.exists() {
        fs::remove_dir_all(&input)?;
    }
    fs::create_dir_all(&input)?;
    for (fmt, file) in [("docx", "input.docx"), ("xlsx", "input.xlsx"), ("pptx", "input.pptx")] {
        let src = fixture_root.join(fmt).join(file);
        let dst = input.join(file);
        fs::copy(&src, &dst)?;
    }
    Ok(input)
}

fn try_second_connect(dirs: &CaseDirs) -> io::Result<()> {
    let relative = PathBuf::from("runtime")
        .join("ely-office")
        .join(format!("{}.sock", dirs.endpoint));
    let old = env::current_dir()?;
    env::set_current_dir(&dirs.root)?;
    let result = UnixStream::connect(&relative);
    env::set_current_dir(&old)?;
    result.map(|_| ()).map_err(|e| e)
}

fn multi_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_root, workdir, limits, name, filter_text] = args else {
        return err("usage: multi <worker> <instdir> <fixture-root> <workdir> <limits> <name> <filter>");
    };
    let (worker, instdir, fixture_root, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_root),
        Path::new(workdir),
    );
    let variant = Variant { supervisor: true };
    let filter_spec = parse_filter(filter_text)?;
    enter_supervisor_if(variant)?;
    let input_dir = stage_multi_input(workdir, fixture_root, name)?;
    let runtime = runtime_mounts(workdir, worker, instdir, &[])?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let endpoint = format!("lok-sec-{}-{}", std::process::id(), name);
    let mut case = launch_case(
        workdir,
        name,
        worker,
        instdir,
        &input_dir,
        &runtime,
        limits,
        variant,
        filter_spec,
        LaunchSpec {
            exec: "/app/ely-lok-worker",
            args: vec!["/opt/lo/program".into(), "/profile".into(), endpoint],
            extra_programs_setup: false,
            extra_elfs: &[],
            additional_programs: &[],
            cache: false,
        },
    )?;
    println!(
        "MULTI_LAUNCH case={name} filter={filter_spec:?} limits={limits} ready_ok={} bwrap_child_pid={:?}",
        case.ready_ok(),
        case.launched.child_pid
    );
    if !case.ready_ok() {
        let status = case.launched.wait_exit(Duration::from_secs(10));
        case.log_tail(name, 8);
        case.cleanup(name);
        return err(format!("worker did not listen; exit={:?}", status.map(|s| status_text(&s))));
    }
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id)?;
        sample_worker(&case, &format!("multi case={name} phase=HELLO"));
        verify_worker(&case, filter_spec, &format!("multi case={name}"))?;
        case.build_id()?;
        let second = try_second_connect(&case.dirs);
        println!(
            "MULTI_SESSION active_second_connect_ok={} err={:?}",
            second.is_ok(),
            second.as_ref().err().map(|e| e.kind())
        );
        if second.is_ok() {
            return err("second client unexpectedly connected to active worker");
        }
        let (doc_docx, _) = case.load("/in/input.docx")?;
        let (doc_xlsx, _) = case.load("/in/input.xlsx")?;
        println!("MULTI_DOC docs docx={doc_docx} xlsx={doc_xlsx} distinct={}", doc_docx != doc_xlsx);
        if doc_docx == doc_xlsx {
            return err("two loaded documents got the same id");
        }
        let s1 = case.doc_size(doc_docx)?;
        let s2 = case.doc_size(doc_xlsx)?;
        println!("MULTI_DOC sizes docx={s1:?} xlsx={s2:?}");
        let _ = case.edit("docx", doc_docx)?;
        let _ = case.edit("xlsx", doc_xlsx)?;
        case.save("docx", doc_docx, "/out/concurrent.docx")?;
        case.save("xlsx", doc_xlsx, "/out/concurrent.xlsx")?;
        case.close(doc_docx)?;
        let _ = case.doc_size(doc_xlsx)?;
        println!("MULTI_DOC after_close_docx xlsx_still_alive=true");
        case.close(doc_xlsx)?;
        thread::sleep(Duration::from_millis(250));
        let alive = find_worker_pid(&case).is_some();
        case.build_id()?;
        println!("IDLE_RELEASE sleep_ms=250 worker_alive={alive} build_id_after_idle=true");
        if !alive {
            return err("worker exited after idle with no docs");
        }
        {
            let conn = case.conn.as_mut().expect("connected");
            conn.stream.set_read_timeout(Some(Duration::from_millis(300)))?;
            write_frame(&mut conn.stream, T_WAIT, 9001, &1u64.to_le_bytes())?;
            let t = Instant::now();
            let reply = wire::read_frame(&mut conn.stream);
            let timed_out = reply.is_err();
            println!(
                "HEALTH wait_note reply_received={} timed_out={timed_out} elapsed_ms={} err={:?}",
                reply.is_ok(),
                t.elapsed().as_millis(),
                reply.as_ref().err().map(|e| e.kind())
            );
            conn.stream.set_read_timeout(Some(Duration::from_secs(60)))?;
            write_frame(&mut conn.stream, T_WAIT, 9002, &0u64.to_le_bytes())?;
            if !timed_out {
                return err("WAIT note unexpectedly produced a reply");
            }
        }
        case.build_id()?;
        println!("HEALTH wait_no_reply=true alive_after=true ping_tag_present=false");
        let status = case.shutdown()?;
        let (left, socket, temp) = case.cleanup(name);
        println!(
            "MULTI_RESULT status={} token_left={left:?} socket={socket} temp={temp}",
            status_text(&status)
        );
        if !status.success() || !left.is_empty() || socket || temp {
            return err(format!("multi cleanup failed: status={} left={left:?} socket={socket} temp={temp}", status_text(&status)));
        }
        println!("MULTI_OK case={name}");
        Ok(())
    })();
    if let Err(error) = outcome {
        case.fail_cleanup(name, &error);
        return Err(error);
    }
    Ok(())
}

fn backpressure_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, limits, name, filter_text] = args else {
        return err("usage: backpressure <worker> <instdir> <fixture-dir> <workdir> <limits> <name> <filter>");
    };
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    let variant = Variant { supervisor: true };
    let filter_spec = parse_filter(filter_text)?;
    enter_supervisor_if(variant)?;
    let runtime = runtime_mounts(workdir, worker, instdir, &[])?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let endpoint = format!("lok-sec-{}-{}", std::process::id(), name);
    let mut case = launch_case(
        workdir,
        name,
        worker,
        instdir,
        fixture_dir,
        &runtime,
        limits,
        variant,
        filter_spec,
        LaunchSpec {
            exec: "/app/ely-lok-worker",
            args: vec!["/opt/lo/program".into(), "/profile".into(), endpoint],
            extra_programs_setup: false,
            extra_elfs: &[],
            additional_programs: &[],
            cache: false,
        },
    )?;
    println!(
        "BACKPRESSURE_LAUNCH case={name} filter={filter_spec:?} limits={limits} ready_ok={} bwrap_child_pid={:?}",
        case.ready_ok(),
        case.launched.child_pid
    );
    if !case.ready_ok() {
        let status = case.launched.wait_exit(Duration::from_secs(10));
        case.log_tail(name, 8);
        case.cleanup(name);
        return err(format!("worker did not listen; exit={:?}", status.map(|s| status_text(&s))));
    }
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id)?;
        verify_worker(&case, filter_spec, &format!("backpressure case={name}"))?;
        case.build_id()?;
        let pid = find_worker_pid(&case).ok_or_else(|| io::Error::other("worker pid missing"))?;
        let rss_before = rss_kb(pid).unwrap_or(0);
        let payload = payload_text(0, 0, &"B".repeat(4096));
        let count = 2048usize;
        let began = Instant::now();
        let mut sent = 0usize;
        let mut send_error = None;
        {
            let conn = case.conn.as_mut().expect("connected");
            conn.stream.set_write_timeout(Some(Duration::from_secs(10)))?;
            for i in 1..=count {
                match write_frame(&mut conn.stream, T_POST_TEXT, i as u64, &payload) {
                    Ok(()) => sent += 1,
                    Err(e) => {
                        send_error = Some(format!("{:?}:{e}", e.kind()));
                        break;
                    }
                }
            }
        }
        let send_ms = began.elapsed().as_millis();
        let rss_after_send = rss_kb(pid).unwrap_or(0);
        let alive_after_send = find_worker_pid(&case).is_some();
        println!(
            "BACKPRESSURE send count={count} sent={sent} bytes_payload={} elapsed_ms={send_ms} send_error={send_error:?} worker_alive={alive_after_send} rss_before_kb={rss_before} rss_after_send_kb={rss_after_send} delta_kb={}",
            payload.len(),
            rss_after_send as i64 - rss_before as i64
        );
        let mut replies = 0usize;
        let mut reply_tags = std::collections::BTreeMap::new();
        let mut read_error = None;
        {
            let conn = case.conn.as_mut().expect("connected");
            conn.stream.set_read_timeout(Some(Duration::from_secs(15)))?;
            for _ in 0..sent {
                match wire::read_frame(&mut conn.stream) {
                    Ok(Some((tag, _, _))) => {
                        replies += 1;
                        *reply_tags.entry(tag).or_insert(0usize) += 1;
                    }
                    Ok(None) => {
                        read_error = Some("eof".to_string());
                        break;
                    }
                    Err(e) => {
                        read_error = Some(format!("{:?}:{e}", e.kind()));
                        break;
                    }
                }
            }
            conn.stream.set_write_timeout(None)?;
            conn.stream.set_read_timeout(Some(Duration::from_secs(60)))?;
        }
        let rss_after_drain = rss_kb(pid).unwrap_or(0);
        println!(
            "BACKPRESSURE drain replies={replies}/{sent} reply_tags={reply_tags:?} read_error={read_error:?} rss_after_drain_kb={rss_after_drain}"
        );
        if sent != count || replies != sent || read_error.is_some() || !alive_after_send {
            return err(format!("backpressure test incomplete: sent={sent} replies={replies} read_error={read_error:?} alive={alive_after_send}"));
        }
        let status = case.shutdown()?;
        let (left, socket, temp) = case.cleanup(name);
        println!(
            "BACKPRESSURE_RESULT status={} token_left={left:?} socket={socket} temp={temp} rss_before_kb={rss_before} rss_after_send_kb={rss_after_send} rss_after_drain_kb={rss_after_drain}",
            status_text(&status)
        );
        if !status.success() || !left.is_empty() || socket || temp {
            return err(format!("backpressure cleanup failed: status={} left={left:?} socket={socket} temp={temp}", status_text(&status)));
        }
        println!("BACKPRESSURE_OK case={name}");
        Ok(())
    })();
    if let Err(error) = outcome {
        case.fail_cleanup(name, &error);
        return Err(error);
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("trace") => trace_mode(&args[1..]),
        Some("lifecycle") => lifecycle_mode(&args[1..]),
        Some("probe") => probe_mode(&args[1..]),
        Some("coverage") => coverage_mode(&args[1..]),
        Some("cache-helper") => cache_helper_mode(&args[1..]),
        Some("multi") => multi_mode(&args[1..]),
        Some("backpressure") => backpressure_mode(&args[1..]),
        Some("teardown") => worker_modes::teardown_mode(&args[1..]),
        Some("listener-close") => worker_modes::listener_close_mode(&args[1..]),
        Some("backpressure-bounded") => worker_modes::backpressure_bounded_mode(&args[1..]),
        _ => err("usage: qualification_probe <cache-helper|multi|backpressure|backpressure-bounded|teardown|listener-close|coverage|lifecycle|probe|trace> ..."),
    };
    if let Err(error) = result {
        eprintln!("qualification_probe: {error}");
        std::process::exit(1);
    }
}
