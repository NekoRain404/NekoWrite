// Memory/qualification budget probe for the real sandboxed ely-lok-worker.
// Modes: format | large
#[allow(dead_code)]
#[path = "bwrap.rs"]
mod bwrap;
#[path = "wire.rs"]
mod wire;

use bwrap::{RuntimeFile, Plan, Launched, launch, make_private_dir, scan_token, status_text};
use std::env;
use std::fs;
use std::io::{self, Read};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::time::{Duration, Instant};
use wire::{
    Conn, Reply, Unpack, VERSION, T_BUILD_ID, T_CLOSE_DOC, T_LOAD, T_POST_UNO, T_SAVE_AS,
    T_SHUTDOWN, T_OK, expect_ok, file_url_of, pack_u64, parse_load, payload_for_load,
    payload_for_save, payload_for_uno,
};

const READY: &str = "ely-lok-worker: listening";
const EXPECTED_BUILD: &str = "8221e31b3ac356a1623c672912a3d2b492f7e3d1";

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

struct Dirs {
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
    let endpoint = format!("lok-budget-{}-{}", std::process::id(), name);
    fs::create_dir_all(profile_dir.join("tmp").join(&endpoint))?;
    let mark = random_mark();
    let log_path = root.join("worker.log");
    Ok(Dirs {
        out_dir,
        profile_dir,
        runtime_dir,
        endpoint,
        mark,
        log_path,
    })
}

struct Case {
    dirs: Dirs,
    launched: Launched,
    conn: Option<Conn>,
    ready_line: String,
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
            env::set_current_dir(self.dirs.runtime_dir.parent().unwrap())?;
            let attempt = UnixStream::connect(&relative);
            env::set_current_dir(&old)?;
            match attempt {
                Ok(stream) => break Ok(stream),
                Err(e) if Instant::now() < deadline => {
                    let _ = e;
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => break Err(io::Error::new(e.kind(), format!("connect {}: {e}", self.socket_host().display()))),
            }
        };
        let stream = result?;
        self.conn = Some(Conn::new(stream)?);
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
                    "ElyProbeEdit Detail 1.1",
                    "true",
                ],
            ),
            "xlsx" => ("cell.set", vec!["t!C3", "ElyProbeEdit"]),
            "pptx" => ("notes.set", vec!["ElyProbeEdit", "0"]),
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
            "SAVE format={format} host={} bytes={} zip={} ms={ms}",
            host.display(),
            meta.len(),
            magic == *b"PK"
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
        println!(
            "CLEANUP {label} token_pids={left:?} socket_exists={socket} temp_exists={temp}"
        );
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

fn launch_case(
    workdir: &Path,
    name: &str,
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    runtime: &[RuntimeFile],
    limits: &str,
) -> io::Result<Case> {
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
        input_dir: fixture_dir.to_path_buf(),
        out_dir: dirs.out_dir.clone(),
        profile_dir: dirs.profile_dir.clone(),
        runtime_dir: dirs.runtime_dir.clone(),
        endpoint: dirs.endpoint.clone(),
        mark: dirs.mark.clone(),
        omit_guest: None,
        seccomp_bpf: None,
        tmpfs_bind: None,
        home_in_profile: false,
    };
    let mut launched = launch(&plan, limits, &dirs.log_path)?;
    let ready_line = launched.wait_ready(Duration::from_secs(15));
    Ok(Case {
        dirs,
        launched,
        conn: None,
        ready_line,
    })
}

fn max_vm_worker(case: &Case) -> (u64, u64, u64, u64) {
    let mut max = (0u64, 0u64, 0u64, 0u64);
    for pid in scan_token(&case.dirs.endpoint) {
        let comm = fs::read_to_string(format!("/proc/{pid}/comm"))
            .unwrap_or_default()
            .trim()
            .to_string();
        if comm != "ely-lok-worker" {
            continue;
        }
        let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let get = |prefix: &str| -> u64 {
            status
                .lines()
                .find_map(|line| line.strip_prefix(prefix))
                .and_then(|rest| rest.trim().split_whitespace().next())
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(0)
        };
        let (vm, rss, peak, hwm) = (
            get("VmSize:"),
            get("VmRSS:"),
            get("VmPeak:"),
            get("VmHWM:"),
        );
        max.0 = max.0.max(vm);
        max.1 = max.1.max(rss);
        max.2 = max.2.max(peak);
        max.3 = max.3.max(hwm);
    }
    max
}

fn sample_mem(case: &Case, ctx: &str, phase: &str) {
    let (vm, rss, peak, hwm) = max_vm_worker(case);
    println!(
        "MEM {ctx} phase={phase} vmsize_kb={vm} rss_kb={rss} vmpeak_kb={peak} vmhwm_kb={hwm}"
    );
}

fn format_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, limits, name, format] = args else {
        return err("usage: format <worker> <instdir> <fixture-dir> <workdir> <limits> <case-name> <format>");
    };
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let began = Instant::now();
    let mut case = launch_case(workdir, name, worker, instdir, fixture_dir, &runtime, limits)?;
    println!(
        "LAUNCH case={name} format={format} limits={limits} ready_ok={} bwrap_child_pid={:?} status_line={:?}",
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
        sample_mem(&case, &ctx, "HELLO");
        case.build_id()?;
        sample_mem(&case, &ctx, "BUILD_ID");
        let guest_in = format!("/in/input.{format}");
        let (doc_id, _) = case.load(&guest_in)?;
        sample_mem(&case, &ctx, "LOAD");
        let _ = case.edit(format, doc_id)?;
        sample_mem(&case, &ctx, "EDIT");
        let guest_out = format!("/out/saved.{format}");
        case.save(format, doc_id, &guest_out)?;
        sample_mem(&case, &ctx, "SAVE");
        let _ = case.close(doc_id)?;
        sample_mem(&case, &ctx, "CLOSE");
        let status = case.shutdown()?;
        let (left, socket, temp) = case.cleanup(name);
        println!(
            "RESULT format={format} limits={limits} case={name} status={} total_ms={} events={}",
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
    println!("FORMAT_OK case={name} format={format} limits={limits}");
    Ok(())
}

fn large_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, limits, sessions, cycles] = args else {
        return err("usage: large <worker> <instdir> <fixture-dir> <workdir> <limits> <worker-sessions> <doc-cycles>");
    };
    let worker_sessions: usize = sessions.parse().map_err(|_| io::Error::other("bad sessions"))?;
    let doc_cycles: usize = cycles.parse().map_err(|_| io::Error::other("bad cycles"))?;
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let overall = Instant::now();
    for session in 0..worker_sessions {
        let name = format!("large-{limits}-ws{session}");
        let began = Instant::now();
        let mut case = launch_case(workdir, &name, worker, instdir, fixture_dir, &runtime, limits)?;
        if !case.ready_ok() {
            let status = case.launched.wait_exit(Duration::from_secs(10));
            let log = case.launched.log_text();
            case.cleanup(&name);
            return err(format!(
                "worker session {session} did not listen; exit={:?}; log_tail={}",
                status.map(|s| status_text(&s)),
                log.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ")
            ));
        }
        let outcome = (|| -> io::Result<()> {
            case.hello(&kernel_id)?;
            let ctx = format!("format=docx-large limits={limits} session={session} cycle=0");
            sample_mem(&case, &ctx, "HELLO");
            case.build_id()?;
            sample_mem(&case, &ctx, "BUILD_ID");
            for cycle in 0..doc_cycles {
                let ctx = format!("format=docx-large limits={limits} session={session} cycle={cycle}");
                let (doc_id, _) = case.load("/in/input.docx")?;
                sample_mem(&case, &ctx, "LOAD");
                let _ = case.edit("docx", doc_id)?;
                sample_mem(&case, &ctx, "EDIT");
                let guest_out = format!("/out/saved-{cycle}.docx");
                case.save("docx", doc_id, &guest_out)?;
                sample_mem(&case, &ctx, "SAVE");
                let _ = case.close(doc_id)?;
                sample_mem(&case, &ctx, "CLOSE");
            }
            let status = case.shutdown()?;
            let (left, socket, temp) = case.cleanup(&name);
            println!(
                "SESSION result pass={} limits={limits} session={session} cycles={doc_cycles} status={} ms={}",
                status.success() && left.is_empty() && !socket && !temp,
                status_text(&status),
                began.elapsed().as_millis()
            );
            if !status.success() || !left.is_empty() || socket || temp {
                return err(format!("session cleanup failed"));
            }
            Ok(())
        })();
        if let Err(error) = outcome {
            case.fail_cleanup(&name, &error);
            return Err(error);
        }
    }
    println!(
        "LARGE_OK limits={limits} sessions={worker_sessions} cycles={doc_cycles} total_ms={}",
        overall.elapsed().as_millis()
    );
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("format") => format_mode(&args[1..]),
        Some("large") => large_mode(&args[1..]),
        _ => err("usage: budget_probe <format|large> ..."),
    };
    if let Err(error) = result {
        eprintln!("budget_probe: {error}");
        std::process::exit(1);
    }
}
