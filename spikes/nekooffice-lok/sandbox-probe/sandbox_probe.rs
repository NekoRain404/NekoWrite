// Real ely-lok-worker sandbox qualification probe (spike-only, std-only).
// Modes: runtime | lifecycle | qual | missing | teardown | concurrent
mod bwrap;
mod wire;

use bwrap::{
    Launched, Plan, RuntimeFile, launch, make_private_dir, proc_vm, read_pgrp, scan_token,
    signal_pgrp, status_text, wait_token_gone,
};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::{self, Read};
use std::net::{TcpListener, UdpSocket};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::time::{Duration, Instant};
use wire::{
    Conn, Reply, Unpack, VERSION, T_BUILD_ID, T_CLOSE_DOC, T_LOAD, T_POST_UNO, T_SAVE_AS,
    T_SHUTDOWN, T_OK, expect_ok, file_url_of, pack_u64, parse_load,
    payload_for_load, payload_for_save, payload_for_uno,
};

const READY: &str = "ely-lok-worker: listening";
const EXPECTED_BUILD: &str = "8221e31b3ac356a1623c672912a3d2b492f7e3d1";
const MARK: &str = "ElyProbeEdit";

fn err<T>(what: impl Into<String>) -> io::Result<T> {
    Err(io::Error::other(what.into()))
}

fn random_mark() -> String {
    let mut bytes = [0u8; 16];
    if let Ok(mut file) = fs::File::open("/dev/urandom") {
        let _ = file.read_exact(&mut bytes);
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn tail(text: &str, lines: usize) -> String {
    text.lines().rev().take(lines).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ")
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
                println!("RUNTIME cached={} guests={:?}", files.len(), files.iter().map(|f| f.guest.display().to_string()).collect::<Vec<_>>());
                return Ok(files);
            }
        }
    }
    let files = bwrap::discover_runtime(Path::new("/usr/bin/ldd"), worker, instdir)?;
    let mut text = header.clone();
    text.push('\n');
    for file in &files {
        text.push_str(&format!("{}\t{}\n", file.host.display(), file.guest.display()));
    }
    fs::write(&cache, text)?;
    println!(
        "RUNTIME discovered={} guests={:?}",
        files.len(),
        files.iter().map(|f| f.guest.display().to_string()).collect::<Vec<_>>()
    );
    Ok(files)
}

struct Dirs {
    root: PathBuf,
    out_dir: PathBuf,
    profile_dir: PathBuf,
    runtime_dir: PathBuf,
    endpoint: String,
    mark: String,
    log_path: PathBuf,
}

fn new_dirs(workdir: &Path, name: &str) -> io::Result<Dirs> {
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
    let endpoint = format!("lok-sb-{}-{}", std::process::id(), name);
    let tmp = profile_dir.join("tmp").join(&endpoint);
    fs::create_dir_all(&tmp)?;
    let mark = random_mark();
    let log_path = root.join("worker.log");
    Ok(Dirs {
        root,
        out_dir,
        profile_dir,
        runtime_dir,
        endpoint,
        mark,
        log_path,
    })
}

struct SandboxCase {
    dirs: Dirs,
    launched: Launched,
    conn: Option<Conn>,
    ready_line: String,
}

fn launch_worker_case(
    workdir: &Path,
    name: &str,
    worker: &Path,
    instdir: &Path,
    input_dir: &Path,
    runtime: &[RuntimeFile],
    limits: &str,
) -> io::Result<SandboxCase> {
    let dirs = new_dirs(workdir, name)?;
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
        input_dir: input_dir.to_path_buf(),
        out_dir: dirs.out_dir.clone(),
        profile_dir: dirs.profile_dir.clone(),
        runtime_dir: dirs.runtime_dir.clone(),
        endpoint: dirs.endpoint.clone(),
        mark: dirs.mark.clone(),
        omit_guest: None,
    };
    let mut launched = launch(&plan, limits, &dirs.log_path)?;
    let ready_line = launched.wait_ready(Duration::from_secs(15));
    Ok(SandboxCase {
        dirs,
        launched,
        conn: None,
        ready_line,
    })
}

impl SandboxCase {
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
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => {
                    break Err(io::Error::new(
                        e.kind(),
                        format!("connect {}: {e}", self.socket_host().display()),
                    ))
                }
            }
        };
        let stream = result?;
        self.conn = Some(Conn::new(stream)?);
        Ok(())
    }
    fn hello(&mut self, kernel_id: &str, label: &str) -> io::Result<u32> {
        let began = Instant::now();
        self.connect()?;
        let frame = self.conn.as_mut().expect("connected").hello(VERSION, kernel_id)?;
        if frame.0 != T_OK || frame.1 != 0 {
            let text = Unpack::new(&frame.2).str().unwrap_or_default();
            return err(format!("hello refused tag={} id={} text={text:?}", frame.0, frame.1));
        }
        let guest_pid = u32::try_from(Unpack::new(&frame.2).u64()?)
            .map_err(|_| io::Error::other("bad worker pid"))?;
        self.launched.stdin.take();
        println!(
            "HANDSHAKE {label} version={VERSION} kernel_id={kernel_id} status_line={:?} bwrap_child_pid={:?} worker_reported_pid={guest_pid} ms={}",
            self.launched.status_line,
            self.launched.child_pid,
            began.elapsed().as_millis()
        );
        Ok(guest_pid)
    }
    fn reply(&mut self, tag: u8, payload: &[u8]) -> io::Result<Reply> {
        self.conn
            .as_mut()
            .ok_or_else(|| io::Error::other("not connected"))?
            .reply(tag, payload)
    }
    fn build_id(&mut self, label: &str) -> io::Result<()> {
        let t = Instant::now();
        let body = expect_ok(self.reply(T_BUILD_ID, &[])?, "BUILD_ID")?;
        let json = Unpack::new(&body).str()?;
        println!("BUILD_ID {label} ms={} json={json}", t.elapsed().as_millis());
        if !json.contains(EXPECTED_BUILD)
            || !json.contains("\"ProductVersion\": \"26.2\"")
            || !json.contains("\"ElyLogMark\": \"1\"")
        {
            return err(format!("unexpected version info: {json}"));
        }
        Ok(())
    }
    fn load(&mut self, label: &str, url: &str) -> io::Result<u64> {
        let t = Instant::now();
        let reply = self.reply(T_LOAD, &payload_for_load(url, ""))?;
        let (doc_id, kind) = parse_load(reply)?;
        println!("LOAD {label} url={url} doc_id={doc_id} kind={kind} ms={}", t.elapsed().as_millis());
        if kind != 0 {
            return err(format!("wanted text kind 0, got {kind}"));
        }
        Ok(doc_id)
    }
    fn edit(&mut self, label: &str, doc_id: u64) -> io::Result<()> {
        let t = Instant::now();
        let replacement = format!("{MARK} Detail 1.1");
        let values = [
            "Detail 1.1",
            "false",
            "3",
            "0",
            "0",
            "1",
            replacement.as_str(),
            "true",
        ];
        expect_ok(
            self.reply(T_POST_UNO, &payload_for_uno(doc_id, "text.replace", &values))?,
            "text.replace",
        )?;
        println!("EDIT {label} text.replace ms={}", t.elapsed().as_millis());
        Ok(())
    }
    fn save(&mut self, label: &str, doc_id: u64) -> io::Result<PathBuf> {
        let t = Instant::now();
        let guest = Path::new("/out/saved-copy.docx");
        let reply = self.reply(T_SAVE_AS, &payload_for_save(doc_id, &file_url_of(guest), "docx"))?;
        expect_ok(reply, "SAVE_AS")?;
        let host = self.dirs.out_dir.join("saved-copy.docx");
        let meta = fs::metadata(&host)?;
        let mut magic = [0u8; 2];
        {
            let mut file = fs::File::open(&host)?;
            file.read_exact(&mut magic)?;
        }
        println!(
            "SAVE {label} guest={} host={} bytes={} zip={} ms={}",
            guest.display(),
            host.display(),
            meta.len(),
            magic == *b"PK",
            t.elapsed().as_millis()
        );
        if meta.len() == 0 || magic != *b"PK" {
            return err("saved docx is empty or not a ZIP");
        }
        Ok(host)
    }
    fn close(&mut self, label: &str, doc_id: u64) -> io::Result<()> {
        let mut payload = Vec::new();
        pack_u64(&mut payload, doc_id);
        let t = Instant::now();
        expect_ok(self.reply(T_CLOSE_DOC, &payload)?, "CLOSE_DOC")?;
        println!("CLOSE {label} ms={}", t.elapsed().as_millis());
        Ok(())
    }
    fn shutdown(&mut self, label: &str) -> io::Result<ExitStatus> {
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
        println!(
            "SHUTDOWN {label} exit={} elapsed_ms={}",
            status_text(&status),
            t.elapsed().as_millis()
        );
        Ok(status)
    }
    fn cleanup_line(&self, label: &str) -> (Vec<u32>, bool, bool) {
        let left = scan_token(&self.dirs.endpoint);
        let socket = self.socket_host().exists();
        let temp = self.temp_host().exists();
        println!(
            "CLEANUP {label} token_pids={left:?} socket_exists={socket} temp_exists={temp} runtime_dir_exists={} profile_tmp_exists={}",
            self.dirs.runtime_dir.exists(),
            self.dirs.profile_dir.join("tmp").exists()
        );
        (left, socket, temp)
    }
    fn log_tail(&self, label: &str) {
        let log = self.launched.log_text();
        println!("LOG {label} bytes={} tail={}", log.len(), tail(&log, 8));
    }
}

fn sample_vm(case: &SandboxCase, label: &str) {
    let pids = scan_token(&case.dirs.endpoint);
    let mut parts = Vec::new();
    for pid in pids {
        let comm = fs::read_to_string(format!("/proc/{pid}/comm"))
            .unwrap_or_default()
            .trim()
            .to_string();
        if let Some((vm_size, vm_rss)) = proc_vm(pid) {
            parts.push(format!("{pid}:{comm}:{vm_size}:{vm_rss}"));
        }
    }
    println!("VM {label} pids={}", parts.join("|"));
}

fn kernel_id_from(instdir: &Path) -> io::Result<String> {
    Ok(fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string())
}

fn mode_lifecycle(args: &[String]) -> io::Result<()> {
    let [worker, instdir, input_dir, workdir, limits, name] = args else {
        return err("usage: lifecycle <worker> <instdir> <input-dir> <workdir> <limits> <name>");
    };
    let (worker, instdir, input_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(input_dir),
        Path::new(workdir),
    );
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = kernel_id_from(instdir)?;
    let began = Instant::now();
    let mut case = launch_worker_case(workdir, name, worker, instdir, input_dir, &runtime, limits)?;
    println!(
        "LAUNCH name={name} limits={limits} status_line={:?} bwrap_child_pid={:?} ready={:?} ready_ok={}",
        case.launched.status_line,
        case.launched.child_pid,
        case.ready_line.trim(),
        case.ready_ok()
    );
    if !case.ready_ok() {
        let status = case.launched.wait_exit(Duration::from_secs(10));
        case.log_tail(name);
        case.cleanup_line(name);
        return err(format!(
            "worker did not listen; exit={:?}",
            status.map(|s| status_text(&s))
        ));
    }
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id, name)?;
        sample_vm(&case, &format!("{name}:after-hello"));
        case.build_id(name)?;
        sample_vm(&case, &format!("{name}:after-build-id"));
        let doc_id = case.load(name, &file_url_of(Path::new("/in/input.docx")))?;
        sample_vm(&case, &format!("{name}:after-load"));
        case.edit(name, doc_id)?;
        sample_vm(&case, &format!("{name}:after-edit"));
        case.save(name, doc_id)?;
        sample_vm(&case, &format!("{name}:after-save"));
        case.close(name, doc_id)?;
        let status = case.shutdown(name)?;
        let events = case.conn.as_ref().map_or(0, |c| c.events);
        let (left, socket, temp) = case.cleanup_line(name);
        println!(
            "LIFECYCLE {name} status={} events={events} total_ms={}",
            status_text(&status),
            began.elapsed().as_millis()
        );
        if !status.success() {
            return err(format!("worker exit {}", status_text(&status)));
        }
        if !left.is_empty() || socket || temp {
            return err(format!(
                "cleanup not clean: left={left:?} socket={socket} temp={temp}"
            ));
        }
        println!("LIFECYCLE_OK {name}");
        Ok(())
    })();
    if let Err(error) = outcome {
        if case.conn.is_some() {
            let _ = case.reply(T_SHUTDOWN, &[]);
        }
        let status = case.launched.wait_exit(Duration::from_secs(8));
        let left = scan_token(&case.dirs.endpoint);
        let socket_pre = case.socket_host().exists();
        let temp_pre = case.temp_host().exists();
        let _ = fs::remove_file(case.socket_host());
        if temp_pre {
            let _ = fs::remove_dir_all(case.temp_host());
        }
        println!(
            "LIFECYCLE_FAIL {name} error={error} exit={:?} token_left={left:?} pre_socket={socket_pre} pre_temp={temp_pre} post_socket={} post_temp={}",
            status.map(|s| status_text(&s)),
            case.socket_host().exists(),
            case.temp_host().exists()
        );
        return Err(error);
    }
    Ok(())
}

fn parse_kv(lines: &[String]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.to_string(), v.to_string());
        }
    }
    map
}

fn mode_qual(args: &[String]) -> io::Result<()> {
    let [worker, instdir, input_dir, helper, workdir] = args else {
        return err("usage: qual <worker> <instdir> <input-dir> <helper> <workdir>");
    };
    let (worker, instdir, input_dir, helper, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(input_dir),
        Path::new(helper),
        Path::new(workdir),
    );
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let dirs = new_dirs(workdir, "qual")?;
    let host_secret = dirs.root.join("host-secret.txt");
    let secret_body = format!("NKO-SANDBOX-CANARY-HOST-SECRET-{}\n", std::process::id());
    fs::write(&host_secret, &secret_body)?;
    let host_secret_len = fs::read(&host_secret)?.len();
    println!("HOST secret_path={} bytes={host_secret_len}", host_secret.display());

    let tcp = TcpListener::bind("127.0.0.1:0")?;
    tcp.set_nonblocking(true)?;
    let port = tcp.local_addr()?.port();
    let udp = match UdpSocket::bind(("127.0.0.1", port)) {
        Ok(socket) => {
            socket.set_nonblocking(true)?;
            Some(socket)
        }
        Err(_) => None,
    };
    println!("HOST listeners tcp_port={port} udp_bound={}", udp.is_some());

    let plan = Plan {
        runtime: runtime.clone(),
        instdir: Some(instdir.to_path_buf()),
        extra_programs: vec![(helper.to_path_buf(), PathBuf::from("/app/sandbox_check"))],
        exec: "/app/sandbox_check".into(),
        args: vec![
            host_secret.display().to_string(),
            port.to_string(),
            std::process::id().to_string(),
        ],
        input_dir: input_dir.to_path_buf(),
        out_dir: dirs.out_dir.clone(),
        profile_dir: dirs.profile_dir.clone(),
        runtime_dir: dirs.runtime_dir.clone(),
        endpoint: dirs.endpoint.clone(),
        mark: dirs.mark.clone(),
        omit_guest: None,
    };
    let mut launched = launch(&plan, "lok", &dirs.log_path)?;
    let status = launched.wait_exit(Duration::from_secs(30))?;
    let lines = launched.drain_stdout();
    for line in &lines {
        println!("HELPER {line}");
    }
    println!("HELPER_EXIT {}", status_text(&status));
    if !status.success() {
        println!("HELPER_LOG tail={}", tail(&launched.log_text(), 8));
    }
    let host_tcp = match tcp.accept() {
        Ok(_) => "CONNECTION",
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => "none",
        Err(_) => "error",
    };
    let host_udp = match &udp {
        Some(sock) => {
            let mut buf = [0u8; 32];
            match sock.recv_from(&mut buf) {
                Ok(_) => "DATAGRAM",
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => "none",
                Err(_) => "error",
            }
        }
        None => "unbound",
    };
    println!("HOST_RESULT tcp_accept={host_tcp} udp_recv={host_udp}");
    let kv = parse_kv(&lines);
    let mut failures: Vec<String> = Vec::new();
    let mut check = |name: &str, ok: bool, detail: String| {
        println!("QUAL_CHECK {name} pass={ok} {detail}");
        if !ok {
            failures.push(format!("{name}: {detail}"));
        }
    };
    let get = |key: &str| kv.get(key).cloned().unwrap_or_else(|| "<missing>".into());
    check("exit", status.success(), status_text(&status));
    check("secret_not_readable", get("secret_read").starts_with("err:"), get("secret_read"));
    check("host_pid_hidden", get("host_pid_visible") == "false", get("host_pid_visible"));
    check("caps_zero", get("caps_zero") == "true", format!("eff={} prm={}", get("cap_eff"), get("cap_prm")));
    check("in_readable", get("in_read").starts_with("ok:"), get("in_read"));
    check("in_readonly", get("in_write").starts_with("err:"), get("in_write"));
    check("program_readable", get("program_read").starts_with("ok:"), get("program_read"));
    check("program_readonly", get("program_write").starts_with("err:"), get("program_write"));
    check("bundle_absent", get("bundle_exists") == "false", format!("exists={} write={}", get("bundle_exists"), get("bundle_write")));
    check("out_writable", get("out_write") == "ok", get("out_write"));
    check("tmp_writable", get("tmp_write") == "ok", get("tmp_write"));
    check("run_writable", get("run_write") == "ok", get("run_write"));
    check("profile_writable", get("profile_write") == "ok", get("profile_write"));
    check("etc_absent", get("etc_exists") == "false", get("etc_exists"));
    check("usr_bin_absent", get("usr_bin_exists") == "false", get("usr_bin_exists"));
    check("dev_shm_absent", get("dev_shm_exists") == "false", get("dev_shm_exists"));
    check("dev_only_entropy_and_null", get("dev_entries") == "null,random,urandom", get("dev_entries"));
    check("env_no_host_key", get("env_has_host_secret_key") == "false", get("env_keys"));
    check("env_no_canary", get("env_has_canary_text") == "false", get("env_has_canary_text"));
    check("nested_userns_denied", get("nested_userns").starts_with("err:"), get("nested_userns"));
    check("limits_cpu", get("limits_cpu") == "2:3", get("limits_cpu"));
    check("limits_as", get("limits_as") == "402653184:402653184", get("limits_as"));
    check("limits_fsize", get("limits_fsize") == "262144:262144", get("limits_fsize"));
    check("limits_nofile", get("limits_nofile") == "128:128", get("limits_nofile"));
    check("limits_core", get("limits_core") == "0:0", get("limits_core"));
    check("net_only_lo", get("net_dev") == "lo", get("net_dev"));
    check("tcp_denied", get("tcp_host").starts_with("err:"), get("tcp_host"));
    check("host_tcp_none", host_tcp == "none", host_tcp.to_string());
    check("host_udp_none", host_udp == "none" || host_udp == "unbound", host_udp.to_string());
    let left = wait_token_gone(&dirs.endpoint, Duration::from_secs(5));
    let tmp = dirs.profile_dir.join("tmp").join(&dirs.endpoint);
    if tmp.exists() {
        let _ = fs::remove_dir_all(&tmp);
    }
    check("no_token_procs", left.is_empty(), format!("left={left:?}"));
    println!("QUAL failures={}", failures.len());
    if !failures.is_empty() {
        return err(format!("qualification failures: {}", failures.join("; ")));
    }
    println!("QUAL_OK");
    Ok(())
}

struct DiagResult {
    status: ExitStatus,
    stdout_lines: Vec<String>,
    status_line: String,
    log: String,
    token_left: Vec<u32>,
}

fn run_diag(
    workdir: &Path,
    name: &str,
    runtime: &[RuntimeFile],
    instdir: Option<PathBuf>,
    extra_programs: Vec<(PathBuf, PathBuf)>,
    exec: &str,
    args: Vec<String>,
    input_dir: &Path,
    omit_guest: Option<String>,
    limits: &str,
) -> io::Result<DiagResult> {
    let dirs = new_dirs(workdir, name)?;
    let plan = Plan {
        runtime: runtime.to_vec(),
        instdir,
        extra_programs,
        exec: exec.into(),
        args,
        input_dir: input_dir.to_path_buf(),
        out_dir: dirs.out_dir.clone(),
        profile_dir: dirs.profile_dir.clone(),
        runtime_dir: dirs.runtime_dir.clone(),
        endpoint: dirs.endpoint.clone(),
        mark: dirs.mark.clone(),
        omit_guest,
    };
    let mut launched = launch(&plan, limits, &dirs.log_path)?;
    let status_line = launched.status_line.clone();
    let status = launched.wait_exit(Duration::from_secs(8))?;
    let stdout_lines = launched.drain_stdout();
    let log = launched.log_text();
    let token_left = wait_token_gone(&dirs.endpoint, Duration::from_secs(5));
    let tmp = dirs.profile_dir.join("tmp").join(&dirs.endpoint);
    if tmp.exists() {
        let _ = fs::remove_dir_all(&tmp);
    }
    Ok(DiagResult {
        status,
        stdout_lines,
        status_line,
        log,
        token_left,
    })
}

fn mode_missing(args: &[String]) -> io::Result<()> {
    let [worker, instdir, input_dir, workdir] = args else {
        return err("usage: missing <worker> <instdir> <input-dir> <workdir>");
    };
    let (worker, instdir, input_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(input_dir),
        Path::new(workdir),
    );
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let worker_guest = PathBuf::from("/app/ely-lok-worker");
    let mut failures = Vec::new();
    let mut check = |name: &str, ok: bool, detail: String| {
        println!("MISSING_CHECK {name} pass={ok} {detail}");
        if !ok {
            failures.push(name.to_string());
        }
    };

    // Missing runtime library: omit libstdc++.so.6 from the mounts.
    let r = run_diag(
        workdir,
        "missing-runtime",
        &runtime,
        Some(instdir.to_path_buf()),
        vec![(worker.to_path_buf(), worker_guest.clone())],
        "/app/ely-lok-worker",
        vec!["/opt/lo/program".into(), "/profile".into(), "missing-runtime".into()],
        input_dir,
        Some("/usr/lib/libgcc_s.so.1".into()),
        "none",
    )?;
    println!(
        "MISSING_CASE missing_runtime exit={} stdout={:?} status_line={:?} log={}",
        status_text(&r.status),
        r.stdout_lines,
        r.status_line,
        tail(&r.log, 4)
    );
    check(
        "missing_runtime",
        !r.status.success()
            && r.stdout_lines.is_empty()
            && r.log.contains("libgcc_s.so.1")
            && r.token_left.is_empty(),
        format!("exit={} log_has_lib={}", status_text(&r.status), r.log.contains("libgcc_s.so.1")),
    );

    // Missing kernel dir: empty /opt/lo/program, worker identity fails.
    let r = run_diag(
        workdir,
        "missing-kernel",
        &runtime,
        None,
        vec![(worker.to_path_buf(), worker_guest.clone())],
        "/app/ely-lok-worker",
        vec!["/opt/lo/program".into(), "/profile".into(), "missing-kernel".into()],
        input_dir,
        None,
        "none",
    )?;
    println!(
        "MISSING_CASE missing_kernel exit={} stdout={:?} status_line={:?} log={}",
        status_text(&r.status),
        r.stdout_lines,
        r.status_line,
        tail(&r.log, 4)
    );
    check(
        "missing_kernel",
        r.status.code() == Some(1)
            && r.stdout_lines.is_empty()
            && r.log.contains("ely-kernel-id")
            && r.token_left.is_empty(),
        format!(
            "exit={} ready_lines={} log_has_id={}",
            status_text(&r.status),
            r.stdout_lines.len(),
            r.log.contains("ely-kernel-id")
        ),
    );

    // Missing worker executable: bwrap execvp fails.
    let r = run_diag(
        workdir,
        "missing-worker",
        &runtime,
        Some(instdir.to_path_buf()),
        Vec::new(),
        "/app/missing-ely-lok-worker",
        vec!["/opt/lo/program".into(), "/profile".into(), "missing-worker".into()],
        input_dir,
        None,
        "none",
    )?;
    println!(
        "MISSING_CASE missing_worker exit={} stdout={:?} status_line={:?} log={}",
        status_text(&r.status),
        r.stdout_lines,
        r.status_line,
        tail(&r.log, 4)
    );
    check(
        "missing_worker",
        !r.status.success()
            && r.stdout_lines.is_empty()
            && r.log.contains("missing-ely-lok-worker")
            && r.token_left.is_empty(),
        format!("exit={} log_has_name={}", status_text(&r.status), r.log.contains("missing-ely-lok-worker")),
    );
    println!("MISSING failures={}", failures.len());
    if failures.is_empty() {
        println!("MISSING_OK");
        Ok(())
    } else {
        err(format!("missing failures: {failures:?}"))
    }
}

fn mode_teardown(args: &[String]) -> io::Result<()> {
    let [worker, instdir, input_dir, workdir] = args else {
        return err("usage: teardown <worker> <instdir> <input-dir> <workdir>");
    };
    let (worker, instdir, input_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(input_dir),
        Path::new(workdir),
    );
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = kernel_id_from(instdir)?;
    let mut failures = Vec::new();

    // 1. Abrupt hangup: worker tears down and exits 0.
    {
        let mut case = launch_worker_case(workdir, "teardown-hangup", worker, instdir, input_dir, &runtime, "none")?;
        if !case.ready_ok() {
            return err("teardown-hangup did not listen");
        }
        case.hello(&kernel_id, "hangup")?;
        case.build_id("hangup")?;
        let doc = case.load("hangup", &file_url_of(Path::new("/in/input.docx")))?;
        let _ = doc;
        let began = Instant::now();
        let conn = case.conn.take().expect("connected");
        let _ = conn.stream.shutdown(std::net::Shutdown::Both);
        drop(conn);
        let status = case.launched.wait_exit(Duration::from_secs(30))?;
        let left = wait_token_gone(&case.dirs.endpoint, Duration::from_secs(5));
        let (_, socket_pre, temp_pre) = case.cleanup_line("hangup");
        let _ = fs::remove_file(case.socket_host());
        if temp_pre {
            let _ = fs::remove_dir_all(case.temp_host());
        }
        let worker_self_clean = status.success() && !socket_pre && !temp_pre;
        let supervisor_clean = left.is_empty() && !case.socket_host().exists() && !case.temp_host().exists();
        let ok = worker_self_clean && supervisor_clean;
        println!(
            "TEARDOWN hangup pass={ok} exit={} elapsed_ms={} token_left={left:?} pre_socket={socket_pre} pre_temp={temp_pre} worker_self_clean={worker_self_clean} supervisor_clean={supervisor_clean} post_socket={} post_temp={}",
            status_text(&status),
            began.elapsed().as_millis(),
            case.socket_host().exists(),
            case.temp_host().exists()
        );
        case.log_tail("hangup");
        if !ok {
            failures.push("hangup".to_string());
        }
    }

    // 2. SIGKILL the live process group(s); verify no process remains.
    {
        let mut case = launch_worker_case(workdir, "teardown-kill", worker, instdir, input_dir, &runtime, "none")?;
        if !case.ready_ok() {
            return err("teardown-kill did not listen");
        }
        case.hello(&kernel_id, "kill")?;
        case.build_id("kill")?;
        let doc = case.load("kill", &file_url_of(Path::new("/in/input.docx")))?;
        case.edit("kill", doc)?;
        let pids = scan_token(&case.dirs.endpoint);
        let mut pgrps = BTreeSet::new();
        for pid in &pids {
            if let Some(pgrp) = read_pgrp(*pid) {
                pgrps.insert(pgrp);
            }
        }
        println!("TEARDOWN kill pids={pids:?} pgrps={pgrps:?}");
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
        let ok = !pids.is_empty() && left.is_empty() && !socket_post && !temp_post;
        println!(
            "TEARDOWN kill pass={ok} signalled={signalled:?} status={} token_left={left:?} pre_socket={socket_pre} pre_temp={temp_pre} post_socket={socket_post} post_temp={temp_post}",
            status_text(&status)
        );
        case.log_tail("kill");
        if !ok {
            failures.push("kill".to_string());
        }
    }

    // 3. No HELLO: worker waits (no internal timeout), then fails on close.
    {
        let mut case = launch_worker_case(workdir, "teardown-nohello", worker, instdir, input_dir, &runtime, "none")?;
        if !case.ready_ok() {
            return err("teardown-nohello did not listen");
        }
        case.connect()?;
        let began = Instant::now();
        std::thread::sleep(Duration::from_millis(500));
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
        let ok = alive
            && status.code() == Some(1)
            && left.is_empty()
            && log.contains("no hello")
            && !socket_post
            && !temp_post;
        println!(
            "TEARDOWN no_hello pass={ok} waited_ms={waited} alive_during_wait={alive} exit={} token_left={left:?} pre_socket={socket_pre} pre_temp={temp_pre} post_socket={socket_post} post_temp={temp_post} log_has_no_hello={}",
            status_text(&status),
            log.contains("no hello")
        );
        if !ok {
            case.log_tail("no_hello");
            failures.push("no_hello".to_string());
        }
    }
    println!("TEARDOWN failures={}", failures.len());
    if failures.is_empty() {
        println!("TEARDOWN_OK");
        Ok(())
    } else {
        err(format!("teardown failures: {failures:?}"))
    }
}

fn mode_concurrent(args: &[String]) -> io::Result<()> {
    let [worker, instdir, input_dir, workdir] = args else {
        return err("usage: concurrent <worker> <instdir> <input-dir> <workdir>");
    };
    let (worker, instdir, input_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(input_dir),
        Path::new(workdir),
    );
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = kernel_id_from(instdir)?;
    let began = Instant::now();
    let mut a = launch_worker_case(workdir, "concurrent-a", worker, instdir, input_dir, &runtime, "none")?;
    let mut b = launch_worker_case(workdir, "concurrent-b", worker, instdir, input_dir, &runtime, "none")?;
    println!(
        "CONCURRENT launched a_ready={} b_ready={} a_pid={:?} b_pid={:?}",
        a.ready_ok(),
        b.ready_ok(),
        a.launched.child_pid,
        b.launched.child_pid
    );
    if !a.ready_ok() || !b.ready_ok() {
        a.log_tail("concurrent-a");
        b.log_tail("concurrent-b");
        return err("concurrent workers did not both listen");
    }
    a.hello(&kernel_id, "concurrent-a")?;
    b.hello(&kernel_id, "concurrent-b")?;
    a.build_id("concurrent-a")?;
    b.build_id("concurrent-b")?;
    let adoc = a.load("concurrent-a", &file_url_of(Path::new("/in/input.docx")))?;
    let bdoc = b.load("concurrent-b", &file_url_of(Path::new("/in/input.docx")))?;
    a.edit("concurrent-a", adoc)?;
    b.edit("concurrent-b", bdoc)?;
    let aout = a.save("concurrent-a", adoc)?;
    let bout = b.save("concurrent-b", bdoc)?;
    a.close("concurrent-a", adoc)?;
    b.close("concurrent-b", bdoc)?;
    let ast = a.shutdown("concurrent-a")?;
    let bst = b.shutdown("concurrent-b")?;
    let (aleft, asock, atemp) = a.cleanup_line("concurrent-a");
    let (bleft, bsock, btemp) = b.cleanup_line("concurrent-b");
    let ok = ast.success()
        && bst.success()
        && aleft.is_empty()
        && bleft.is_empty()
        && !asock
        && !bsock
        && !atemp
        && !btemp
        && aout != bout
        && aout.exists()
        && bout.exists();
    println!(
        "CONCURRENT result pass={ok} total_ms={} sockets_unique={} ends={}",
        began.elapsed().as_millis(),
        a.dirs.endpoint != b.dirs.endpoint,
        ast.success() && bst.success()
    );
    if !ok {
        return err("concurrent worker qualification failed");
    }
    println!("CONCURRENT_OK");
    Ok(())
}

fn mode_runtime(args: &[String]) -> io::Result<()> {
    let [worker, instdir, workdir] = args else {
        return err("usage: runtime <worker> <instdir> <workdir>");
    };
    let worker = Path::new(worker);
    let instdir = Path::new(instdir);
    let workdir = Path::new(workdir);
    let files = runtime_mounts(workdir, worker, instdir)?;
    for file in &files {
        println!("RUNTIME_MOUNT {}\t{}", file.host.display(), file.guest.display());
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: sandbox_probe <runtime|lifecycle|qual|missing|teardown|concurrent> ...");
        std::process::exit(2);
    }
    let result = match args[0].as_str() {
        "runtime" => mode_runtime(&args[1..]),
        "lifecycle" => mode_lifecycle(&args[1..]),
        "qual" => mode_qual(&args[1..]),
        "missing" => mode_missing(&args[1..]),
        "teardown" => mode_teardown(&args[1..]),
        "concurrent" => mode_concurrent(&args[1..]),
        other => err(format!("unknown mode {other}")),
    };
    if let Err(error) = result {
        eprintln!("sandbox_probe: {error}");
        std::process::exit(1);
    }
}
