// Sandbox case harness for the media probe. Adapted read-only from
// qualification-probe/src/qualification_probe.rs (same hardened supervisor,
// mounts, limits and bwrap --seccomp plumbing) without modifying that spike.
use crate::bwrap::{
    Launched, Plan, RuntimeFile, launch, make_private_dir, scan_token, status_text,
};
use crate::bpf;
use crate::allowlist;
use crate::bwrap;
use std::env;
use std::ffi::{CString, c_char, c_int, c_ulong, c_void};
use std::fs;
use std::io::{self, Read};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::thread;
use std::time::{Duration, Instant};
use crate::wire::{
    Conn, Reply, Unpack, VERSION, T_BUILD_ID, T_CLOSE_DOC, T_DOC_SIZE, T_EXPORT_PDF, T_LOAD,
    T_PAGES, T_SAVE_AS, T_SHUTDOWN, T_POST_UNO, T_OK, expect_ok, file_url_of, pack_u64,
    parse_load, payload_doc, payload_for_export_pdf, payload_for_load,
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
const MS_REMOUNT: c_ulong = 32;
const MS_BIND: c_ulong = 4096;
const MS_REC: c_ulong = 16384;
const MS_PRIVATE: c_ulong = 1 << 18;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Variant {
    Baseline,
    Hardened,
}

pub fn parse_variant(text: &str) -> io::Result<Variant> {
    match text {
        "baseline" => Ok(Variant::Baseline),
        "hardened" | "supervisor" => Ok(Variant::Hardened),
        other => err(format!("unknown variant {other}")),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FilterSpec {
    None,
    AllowClone,
}

pub fn parse_filter(text: &str) -> io::Result<FilterSpec> {
    match text {
        "none" => Ok(FilterSpec::None),
        "allow-clone" => Ok(FilterSpec::AllowClone),
        other => err(format!("unknown filter {other}")),
    }
}

pub fn allowed_numbers() -> Vec<u32> {
    allowlist::ALLOWED.iter().map(|(nr, _)| *nr).collect()
}

pub fn filter_bytes(spec: FilterSpec) -> Option<Vec<u8>> {
    match spec {
        FilterSpec::None => None,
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

pub fn enter_supervisor_if(variant: Variant) -> io::Result<()> {
    if variant == Variant::Hardened {
        enter_supervisor_ns()?;
    }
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

pub fn runtime_mounts(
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
    let files = bwrap::discover_runtime_with_extra(
        Path::new("/usr/bin/ldd"),
        worker,
        instdir,
        extra_elfs,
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

pub fn mount_options_for(pid: u32, wanted: &[&str]) -> Vec<(String, String, String, String)> {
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

pub fn worker_status(pid: u32) -> (String, String, String, String, String, String, String, String, String, String) {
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

pub fn sample_worker(case: &Case, label: &str) {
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
            "WORKER_LIMITS {label} pid={pid} cpu={} as={} fsize={} nofile={} core={}",
            limit("Max cpu time"),
            limit("Max address space"),
            limit("Max file size"),
            limit("Max open files"),
            limit("Max core file size"),
        );
        if case.variant == Variant::Hardened {
            for (mount, options, fstype, source) in
                mount_options_for(pid, &["/out", "/tmp", "/profile", "/run", "/cache", "/in"])
            {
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

pub fn verify_worker(case: &Case, expect_seccomp: bool, label: &str) -> io::Result<()> {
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
        let ok_seccomp = !expect_seccomp || (seccomp == "2" && filters == "1");
        let ok_off = expect_seccomp || seccomp == "0";
        let ok_caps = eff == "0000000000000000" && prm == "0000000000000000";
        println!(
            "WORKER_CHECK {label} pid={pid} seccomp={seccomp} filters={filters} nnp={nnp} caps_zero={ok_caps} threads={threads} seccomp_ok={ok_seccomp}"
        );
        if !ok_seccomp || !ok_off || !ok_caps || nnp != "1" {
            return err(format!(
                "worker seccomp/caps state unexpected: seccomp={seccomp} filters={filters} nnp={nnp} eff={eff} prm={prm}"
            ));
        }
        if case.variant == Variant::Hardened {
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

pub struct Case {
    pub dirs: CaseDirs,
    pub launched: Launched,
    pub conn: Option<Conn>,
    pub ready_line: String,
    pub variant: Variant,
}

pub struct LaunchSpec<'a> {
    pub exec: &'a str,
    pub args: Vec<String>,
    pub extra_programs_setup: bool,
    pub extra_elfs: &'a [PathBuf],
    pub additional_programs: &'a [(PathBuf, PathBuf)],
    pub cache: bool,
}

pub fn launch_case(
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
    let tmpfs_bind = if variant == Variant::Hardened {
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
        home_in_profile: variant == Variant::Hardened,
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
    pub fn ready_ok(&self) -> bool {
        self.ready_line.trim() == READY
    }
    pub fn temp_host(&self) -> PathBuf {
        self.dirs.profile_dir.join("tmp").join(&self.dirs.endpoint)
    }
    pub fn socket_host(&self) -> PathBuf {
        self.dirs
            .runtime_dir
            .join("ely-office")
            .join(format!("{}.sock", self.dirs.endpoint))
    }
    pub fn connect(&mut self) -> io::Result<()> {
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
    pub fn hello(&mut self, kernel_id: &str) -> io::Result<()> {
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
    pub fn reply(&mut self, tag: u8, payload: &[u8]) -> io::Result<Reply> {
        self.conn
            .as_mut()
            .ok_or_else(|| io::Error::other("not connected"))?
            .reply(tag, payload)
    }
    pub fn build_id(&mut self) -> io::Result<()> {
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
    pub fn load(&mut self, guest: &str) -> io::Result<(u64, usize)> {
        let t = Instant::now();
        let reply = self.reply(T_LOAD, &payload_for_load(&file_url_of(Path::new(guest)), ""))?;
        let (doc_id, kind) = parse_load(reply)?;
        let ms = t.elapsed().as_millis() as usize;
        println!("LOAD guest={guest} doc_id={doc_id} kind={kind} ms={ms}");
        Ok((doc_id, ms))
    }
    pub fn edit(&mut self, format: &str, doc_id: u64) -> io::Result<(String, usize)> {
        // Try a small set of generic table commands per format; samples carry
        // arbitrary text so the hardcoded fixture markers cannot be reused.
        let attempts: Vec<(&str, Vec<&str>)> = match format {
            "pptx" => vec![
                ("notes.set", vec!["MediaProbeEdit", "0"]),
                ("slide.insert", vec![]),
                ("slide.duplicate", vec![]),
            ],
            "docx" => vec![
                ("text.append", vec!["MediaProbeEdit", ""]),
                ("page.break", vec![]),
            ],
            "xlsx" => vec![
                ("sheet.insert", vec!["MediaProbeSheet", "1"]),
                ("cell.enter", vec!["MediaProbeEdit"]),
            ],
            other => return err(format!("unknown format {other}")),
        };
        let mut last_error = String::new();
        for (command, values) in attempts {
            let t = Instant::now();
            match self.reply(T_POST_UNO, &payload_for_uno(doc_id, command, &values))? {
                Reply::Ok(_) => {
                    let ms = t.elapsed().as_millis() as usize;
                    println!("EDIT format={format} command={command} ms={ms} result=ok");
                    return Ok((command.to_string(), ms));
                }
                Reply::Err(text) => {
                    println!(
                        "EDIT_ATTEMPT format={format} command={command} result=err text={text:?}"
                    );
                    last_error = text;
                }
            }
        }
        err(format!("all edit attempts refused for {format}: {last_error}"))
    }
    pub fn save(&mut self, format: &str, doc_id: u64, guest: &str) -> io::Result<(PathBuf, usize)> {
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
    pub fn close(&mut self, doc_id: u64) -> io::Result<usize> {
        let mut payload = Vec::new();
        pack_u64(&mut payload, doc_id);
        let t = Instant::now();
        expect_ok(self.reply(T_CLOSE_DOC, &payload)?, "CLOSE_DOC")?;
        let ms = t.elapsed().as_millis() as usize;
        println!("CLOSE ms={ms}");
        Ok(ms)
    }
    pub fn shutdown(&mut self) -> io::Result<ExitStatus> {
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
    pub fn cleanup(&self, label: &str) -> (Vec<u32>, bool, bool) {
        let left = scan_token(&self.dirs.endpoint);
        let socket = self.socket_host().exists();
        let temp = self.temp_host().exists();
        println!("CLEANUP {label} token_pids={left:?} socket_exists={socket} temp_exists={temp}");
        (left, socket, temp)
    }
    pub fn fail_cleanup(&mut self, label: &str, error: &io::Error) {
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
    pub fn log_tail(&self, label: &str, lines: usize) {
        let text = self.launched.log_text();
        let tail: Vec<&str> = text.lines().rev().take(lines).collect::<Vec<_>>().into_iter().rev().collect();
        println!("LOG {label} bytes={} tail={}", text.len(), tail.join(" | "));
    }
    pub fn request(&mut self, tag: u8, payload: &[u8], what: &str) -> io::Result<Vec<u8>> {
        expect_ok(self.reply(tag, payload)?, what)
    }
    pub fn doc_size(&mut self, doc_id: u64) -> io::Result<(i64, i64, i64, i64)> {
        let body = self.request(T_DOC_SIZE, &payload_doc(doc_id), "DOC_SIZE")?;
        let mut u = Unpack::new(&body);
        Ok((u.i64()?, u.i64()?, u.i64()?, u.i64()?))
    }
    pub fn pages(&mut self, doc_id: u64) -> io::Result<String> {
        let body = self.request(T_PAGES, &payload_doc(doc_id), "PAGES")?;
        Unpack::new(&body).str()
    }
    pub fn export_pdf(&mut self, doc_id: u64, guest: &str) -> io::Result<PathBuf> {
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
        println!(
            "EXPORT_PDF guest={guest} host={} bytes={} sha256={} header_pdf={} ms={}",
            host.display(),
            data.len(),
            sha256_host(&host),
            data.starts_with(b"%PDF"),
            t.elapsed().as_millis()
        );
        if !data.starts_with(b"%PDF") || data.len() < 1000 {
            return err(format!("export pdf invalid: bytes={}", data.len()));
        }
        Ok(host)
    }
}
