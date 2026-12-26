// Narrow real-worker probe for the pinned ElyOffice ely-lok wire contract.
// Std-only on purpose: compile with rustc --edition=2024 and run against the
// built kernel + worker without touching any product crate or manifest.
//
// Modes:
//   lifecycle <worker> <program-dir> <workdir> <input.docx> <output.docx>
//   negatives <worker> <program-dir> <workdir> <input.docx>
//
// It does not claim NKO-003/004/015/116/120 complete: this is a wire-level
// spike probe, not the host save/commit or sandbox qualification.

use std::env;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const READY: &str = "ely-lok-worker: listening";
const VERSION: &str = "0.1.22+wire13";
const EXPECTED_BUILD: &str = "8221e31b3ac356a1623c672912a3d2b492f7e3d1";
const MARK: &str = "ElyProbeEdit";

const T_BUILD_ID: u8 = 1;
const T_LOAD: u8 = 2;
const T_DOC_SIZE: u8 = 3;
const T_SAVE_AS: u8 = 4;
const T_CLOSE_DOC: u8 = 5;
const T_SHUTDOWN: u8 = 6;
const T_EVENTS: u8 = 13;
const T_POST_UNO: u8 = 14;
const T_REVISION: u8 = 34;
const T_HELLO: u8 = 38;
const T_OK: u8 = 100;
const T_ERR: u8 = 101;
const READ_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug)]
enum Reply {
    Ok(Vec<u8>),
    Err(String),
}

fn err<T>(what: impl Into<String>) -> io::Result<T> {
    Err(io::Error::other(what.into()))
}

fn pack_u64(buf: &mut Vec<u8>, value: u64) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn pack_str(buf: &mut Vec<u8>, text: &str) {
    buf.extend_from_slice(&(text.len() as u32).to_le_bytes());
    buf.extend_from_slice(text.as_bytes());
}

struct Unpack<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Unpack<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }
    fn take(&mut self, len: usize) -> io::Result<&'a [u8]> {
        let end = self.at.checked_add(len).ok_or_else(|| io::Error::other("short frame"))?;
        let slice = self
            .bytes
            .get(self.at..end)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "a short frame"))?;
        self.at = end;
        Ok(slice)
    }
    fn str(&mut self) -> io::Result<String> {
        let len = u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize;
        String::from_utf8(self.take(len)?.to_vec())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "payload is no text"))
    }
    fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn i64(&mut self) -> io::Result<i64> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
}

fn write_frame(out: &mut impl Write, tag: u8, id: u64, payload: &[u8]) -> io::Result<()> {
    out.write_all(&(payload.len() as u32).to_le_bytes())?;
    out.write_all(&[tag])?;
    out.write_all(&id.to_le_bytes())?;
    out.write_all(payload)?;
    out.flush()
}

fn read_frame(input: &mut impl Read) -> io::Result<Option<(u8, u64, Vec<u8>)>> {
    let mut len = [0u8; 4];
    let mut got = 0;
    while got < 4 {
        match input.read(&mut len[got..]) {
            Ok(0) if got == 0 => return Ok(None),
            Ok(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "cut header")),
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    let len = u32::from_le_bytes(len) as usize;
    if len > 64 * 1024 * 1024 {
        return err(format!("oversized frame {len}"));
    }
    let mut tag = [0u8; 1];
    input.read_exact(&mut tag)?;
    let mut id = [0u8; 8];
    input.read_exact(&mut id)?;
    let mut payload = vec![0u8; len];
    input.read_exact(&mut payload)?;
    Ok(Some((tag[0], u64::from_le_bytes(id), payload)))
}

fn file_url_of(path: &Path) -> String {
    let mut url = "file://".to_string();
    for byte in path.to_string_lossy().as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                url.push(*byte as char)
            }
            other => url.push_str(&format!("%{other:02X}")),
        }
    }
    url
}

fn random_mark() -> String {
    let mut bytes = [0u8; 16];
    if let Ok(mut file) = File::open("/dev/urandom") {
        let _ = file.read_exact(&mut bytes);
    } else {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        bytes[..8].copy_from_slice(&now.to_le_bytes());
        bytes[8..].copy_from_slice(&u64::from(std::process::id()).to_le_bytes());
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

struct Case {
    name: String,
    root: PathBuf,
    runtime: PathBuf,
    temp: PathBuf,
    log: PathBuf,
    endpoint: String,
    child: Child,
    stdin: Option<ChildStdin>,
    stream: Option<UnixStream>,
    ready_line: String,
    events: usize,
    next_id: u64,
}

struct SpawnOpts {
    unset_runtime: bool,
    temp_override: Option<PathBuf>,
}

impl Default for SpawnOpts {
    fn default() -> Self {
        Self {
            unset_runtime: false,
            temp_override: None,
        }
    }
}

fn spawn_case(
    workdir: &Path,
    name: &str,
    worker_bin: &Path,
    install: &Path,
    opts: SpawnOpts,
) -> io::Result<Case> {
    let root = workdir.join(name);
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&root)?;
    let profile = root.join("profile");
    let runtime = root.join("runtime");
    fs::create_dir_all(&profile)?;
    fs::create_dir_all(&runtime)?;
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700))?;
    let endpoint = format!(
        "lok-probe-{}-{}",
        std::process::id(),
        name.replace('_', "-")
    );
    let temp = match &opts.temp_override {
        Some(path) => {
            fs::create_dir_all(path)?;
            path.clone()
        }
        None => {
            let tmp = profile.join("tmp");
            fs::create_dir_all(&tmp)?;
            let temp = tmp.join(&endpoint);
            fs::create_dir_all(&temp)?;
            temp
        }
    };
    let log = root.join("worker.log");
    let log_file = File::create(&log)?;
    let mark = random_mark();
    let mut command = Command::new(worker_bin);
    command
        .arg(install)
        .arg(&profile)
        .arg(&endpoint)
        .env("ELY_RECORD_MARK", &mark)
        .env("SAL_FORCE_HIDPI_SCALING", "1")
        .env("SAL_NOLOCK_PROFILE", "1")
        .env("SAL_DISABLE_OPENCL", "1")
        .env("SAL_DISABLESKIA", "1")
        .env("SAL_DISABLE_WATCHDOG", "1")
        .env("SAL_LOK_OPTIONS", "unipoll:sc_print_twips_msgs")
        .env("SAL_DISABLE_PRINTERLIST", "1")
        .env("SAL_DISABLE_DEFAULTPRINTER", "1")
        .env("LOK_ALLOWLIST_LANGUAGES", "en")
        .env("TMPDIR", &temp)
        .env("TMP", &temp)
        .env("TEMP", &temp)
        .env_remove("SAL_LOG_FILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log_file));
    // Unix socket paths have a 108-byte limit; the repo path alone is long,
    // so run the worker in the case root with a short relative runtime name.
    command.current_dir(&root);
    if opts.unset_runtime {
        command.env_remove("XDG_RUNTIME_DIR");
    } else {
        command.env("XDG_RUNTIME_DIR", "runtime");
    }
    let mut child = command.spawn()?;
    let stdout = child.stdout.take().expect("stdout pipe");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        let mut reader = BufReader::new(stdout);
        let result = reader.read_line(&mut line);
        let _ = tx.send((result, line));
    });
    let ready_line = match rx.recv_timeout(Duration::from_secs(20)) {
        Ok((Ok(_), line)) => line,
        Ok((Err(e), _)) => {
            let _ = child.kill();
            return Err(e);
        }
        Err(_) => {
            let _ = child.kill();
            return err(format!("{name}: worker did not announce within 20s"));
        }
    };
    let stdin = child.stdin.take();
    Ok(Case {
        name: name.to_string(),
        root,
        runtime,
        temp,
        log,
        endpoint,
        child,
        stdin,
        stream: None,
        ready_line,
        events: 0,
        next_id: 0,
    })
}

impl Case {
    fn ready_ok(&self) -> bool {
        self.ready_line.trim_end() == READY
    }

    fn socket_path(&self) -> PathBuf {
        self.runtime
            .join("ely-office")
            .join(format!("{}.sock", self.endpoint))
    }

    fn connect(&mut self) -> io::Result<()> {
        let path = self.socket_path();
        let relative = PathBuf::from("runtime")
            .join("ely-office")
            .join(format!("{}.sock", self.endpoint));
        let old = env::current_dir()?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let result = loop {
            env::set_current_dir(&self.root)?;
            let attempt = UnixStream::connect(&relative);
            env::set_current_dir(&old)?;
            match attempt {
                Ok(stream) => break Ok(stream),
                Err(e) if Instant::now() < deadline => {
                    let _ = e;
                    thread::sleep(Duration::from_millis(20));
                }
                Err(e) => break Err(io::Error::new(e.kind(), format!("connect {}: {e}", path.display()))),
            }
        };
        let stream = result?;
        stream.set_read_timeout(Some(READ_TIMEOUT))?;
        stream.set_write_timeout(Some(READ_TIMEOUT))?;
        self.stream = Some(stream);
        Ok(())
    }

    fn send_hello(&mut self, version: &str, kernel_id: &str) -> io::Result<(u8, u64, Vec<u8>)> {
        let mut payload = Vec::new();
        pack_str(&mut payload, version);
        pack_str(&mut payload, kernel_id);
        let stream = self.stream.as_mut().ok_or_else(|| io::Error::other("not connected"))?;
        write_frame(stream, T_HELLO, 0, &payload)?;
        match read_frame(stream)? {
            Some(frame) => Ok(frame),
            None => err("worker closed before hello answer"),
        }
    }

    fn parse_hello_ok(&self, frame: &(u8, u64, Vec<u8>)) -> io::Result<u32> {
        if frame.0 != T_OK || frame.1 != 0 {
            return err(format!("hello refused: {frame:?}"));
        }
        let pid = Unpack::new(&frame.2).u64()?;
        let pid = u32::try_from(pid).map_err(|_| io::Error::other("bad pid"))?;
        if pid != self.child.id() {
            return err(format!("worker said pid {pid}, child is {}", self.child.id()));
        }
        Ok(pid)
    }

    fn hello_ok(&mut self, kernel_id: &str) -> io::Result<(u32, Duration)> {
        let began = Instant::now();
        self.connect()?;
        let frame = self.send_hello(VERSION, kernel_id)?;
        let pid = self.parse_hello_ok(&frame)?;
        self.stdin.take(); // connected: peer no longer watches stdin
        Ok((pid, began.elapsed()))
    }

    fn reply(&mut self, tag: u8, payload: &[u8]) -> io::Result<Reply> {
        self.next_id += 1;
        let id = self.next_id;
        let stream = self.stream.as_mut().ok_or_else(|| io::Error::other("not connected"))?;
        write_frame(stream, tag, id, payload)?;
        loop {
            match read_frame(stream)? {
                Some((T_EVENTS, _, _)) => {
                    self.events += 1;
                }
                Some((rtag, rid, body)) => {
                    if rid != id {
                        return err(format!("answer id {rid}, asked {id}"));
                    }
                    return match rtag {
                        T_OK => Ok(Reply::Ok(body)),
                        T_ERR => {
                            let text = Unpack::new(&body).str().unwrap_or_else(|_| {
                                format!("<unreadable error {} bytes>", body.len())
                            });
                            Ok(Reply::Err(text))
                        }
                        other => err(format!("unknown reply tag {other}")),
                    };
                }
                None => return err("worker closed its output"),
            }
        }
    }

    fn wait_exit(&mut self, timeout: Duration) -> io::Result<std::process::ExitStatus> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.child.try_wait()? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return err(format!("{}: worker did not exit in {timeout:?}", self.name));
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn log_text(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }
}

fn status_text(status: &std::process::ExitStatus) -> String {
    match (status.code(), status.signal()) {
        (Some(code), _) => format!("code={code}"),
        (None, Some(signal)) => format!("signal={signal}"),
        _ => "unknown".to_string(),
    }
}

fn request_text(reply: &Reply) -> String {
    match reply {
        Reply::Err(text) => text.clone(),
        Reply::Ok(body) => format!("ok({} bytes)", body.len()),
    }
}

fn payload_for_load(url: &str, password: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_str(&mut buf, url);
    pack_str(&mut buf, password);
    buf
}

fn payload_for_save(doc_id: u64, url: &str, format: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_str(&mut buf, url);
    pack_str(&mut buf, format);
    pack_str(&mut buf, "");
    buf
}

fn payload_for_uno(doc_id: u64, name: &str, values: &[&str]) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_str(&mut buf, name);
    pack_u64(&mut buf, values.len() as u64);
    for value in values {
        pack_str(&mut buf, value);
    }
    buf
}

fn parse_load(reply: &Reply) -> io::Result<(u64, u64)> {
    match reply {
        Reply::Ok(body) => {
            let mut ul = Unpack::new(body);
            Ok((ul.u64()?, ul.u64()?))
        }
        Reply::Err(text) => err(format!("load refused: {text}")),
    }
}

fn expect_ok(reply: Reply, what: &str) -> io::Result<Vec<u8>> {
    match reply {
        Reply::Ok(body) => Ok(body),
        Reply::Err(text) => err(format!("{what} refused: {text}")),
    }
}

fn shutdown_case(case: &mut Case) -> io::Result<(Duration, std::process::ExitStatus)> {
    let began = Instant::now();
    let reply = case.reply(T_SHUTDOWN, &[])?;
    let reply_at = began.elapsed();
    match reply {
        Reply::Ok(_) => {}
        Reply::Err(text) => {
            let status = case.wait_exit(Duration::from_secs(15))?;
            return Err(io::Error::other(format!(
                "shutdown refused: {text}; exit {}",
                status_text(&status)
            )));
        }
    }
    let status = case.wait_exit(Duration::from_secs(15))?;
    Ok((reply_at, status))
}

fn lifecycle(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    input: &Path,
    output: &Path,
) -> io::Result<()> {
    if output.exists() {
        return err(format!("output already exists: {}", output.display()));
    }
    let kernel_id = fs::read_to_string(install.join("ely-kernel-id"))?.trim().to_string();
    let started = Instant::now();
    let mut case = spawn_case(workdir, "lifecycle", worker_bin, install, SpawnOpts::default())?;
    let ready_at = started.elapsed();
    println!(
        "SPAWN ready_line={:?} ready_ok={} spawn_ms={}",
        case.ready_line.trim_end(),
        case.ready_ok(),
        ready_at.as_millis()
    );
    if !case.ready_ok() {
        let status = case.wait_exit(Duration::from_secs(5))?;
        return err(format!(
            "worker did not listen ({}); log: {}",
            status_text(&status),
            case.log_text()
        ));
    }
    let (pid, hello_ms) = case.hello_ok(&kernel_id)?;
    println!(
        "HANDSHAKE pid={pid} version={VERSION} kernel_id={kernel_id} handshake_ms={}",
        hello_ms.as_millis()
    );

    let t = Instant::now();
    let body = expect_ok(case.reply(T_BUILD_ID, &[])?, "BUILD_ID")?;
    let build_json = Unpack::new(&body).str()?;
    println!("BUILD_ID_MS={} BUILD_ID_JSON={}", t.elapsed().as_millis(), build_json);
    if !build_json.contains(EXPECTED_BUILD)
        || !build_json.contains("\"ProductVersion\": \"26.2\"")
        || !build_json.contains("\"ElyLogMark\": \"1\"")
    {
        return err(format!("unexpected version info: {build_json}"));
    }

    let t = Instant::now();
    let url = file_url_of(input);
    let reply = case.reply(T_LOAD, &payload_for_load(&url, ""))?;
    let (doc_id, kind) = parse_load(&reply)?;
    println!("LOAD doc_id={doc_id} kind={kind} load_ms={} url={url}", t.elapsed().as_millis());
    if kind != 0 {
        return err(format!("wanted text document, got kind {kind}"));
    }

    let t = Instant::now();
    let mut size_payload = Vec::new();
    pack_u64(&mut size_payload, doc_id);
    let size_body = expect_ok(case.reply(T_DOC_SIZE, &size_payload)?, "DOC_SIZE")?;
    let mut su = Unpack::new(&size_body);
    let page = (su.i64()?, su.i64()?, su.i64()?, su.i64()?);
    println!("DOC_SIZE page_twips={}x{} client_scale={}x{} docsize_ms={}", page.0, page.1, page.2, page.3, t.elapsed().as_millis());

    let t = Instant::now();
    let replacement = format!("{MARK} Detail 1.1");
    let values = [
        "Detail 1.1", "false", "3", "0", "0", "1", replacement.as_str(), "true",
    ];
    let reply = case.reply(T_POST_UNO, &payload_for_uno(doc_id, "text.replace", &values))?;
    expect_ok(reply, "text.replace")?;
    println!("EDIT text.replace edit_ms={}", t.elapsed().as_millis());

    let t = Instant::now();
    let rev_body = expect_ok(case.reply(T_REVISION, &size_payload)?, "REVISION")?;
    let mut ru = Unpack::new(&rev_body);
    let rev = (ru.u64()?, ru.u64()?, ru.u64()?, ru.u64()?);
    println!("REVISION rev={} generation={} blind={} heard={} revision_ms={}", rev.0, rev.1, rev.2, rev.3, t.elapsed().as_millis());
    if rev.0 == 0 {
        return err("edit did not bump revision");
    }

    let t = Instant::now();
    let out_url = file_url_of(output);
    let reply = case.reply(T_SAVE_AS, &payload_for_save(doc_id, &out_url, "docx"))?;
    expect_ok(reply, "SAVE_AS docx")?;
    let save_ms = t.elapsed().as_millis();
    let meta = fs::metadata(output)?;
    println!("SAVE path={} bytes={} save_ms={save_ms}", output.display(), meta.len());
    if meta.len() == 0 {
        return err("saved docx is empty");
    }

    let t = Instant::now();
    let mut close_payload = Vec::new();
    pack_u64(&mut close_payload, doc_id);
    let reply = case.reply(T_CLOSE_DOC, &close_payload)?;
    expect_ok(reply, "CLOSE_DOC")?;
    println!("CLOSE close_ms={}", t.elapsed().as_millis());

    let t = Instant::now();
    let (reply_at, status) = shutdown_case(&mut case)?;
    println!(
        "SHUTDOWN reply_ms={} exit_ms={} status={} events_skipped={} socket_exists={} temp_exists={}",
        reply_at.as_millis(),
        t.elapsed().as_millis(),
        status_text(&status),
        case.events,
        case.socket_path().exists(),
        case.temp.exists()
    );
    if !status.success() {
        return err(format!("shutdown exit {}", status_text(&status)));
    }
    if case.socket_path().exists() {
        return err("socket file remained after shutdown");
    }
    if case.temp.exists() {
        return err("worker temp dir remained after clean shutdown");
    }

    // Fresh worker: reopen the saved copy and flatten it to FODT for readback.
    let mut verify = spawn_case(workdir, "reopen", worker_bin, install, SpawnOpts::default())?;
    if !verify.ready_ok() {
        return err("reopen worker did not listen");
    }
    let (_, _) = verify.hello_ok(&kernel_id)?;
    let reply = verify.reply(T_LOAD, &payload_for_load(&out_url, ""))?;
    let (rid, rkind) = parse_load(&reply)?;
    let flat = workdir.join("reopen-flat.fodt");
    let flat_url = file_url_of(&flat);
    let reply = verify.reply(T_SAVE_AS, &payload_for_save(rid, &flat_url, "fodt"))?;
    expect_ok(reply, "reopen SAVE_AS fodt")?;
    let mut close_payload = Vec::new();
    pack_u64(&mut close_payload, rid);
    expect_ok(verify.reply(T_CLOSE_DOC, &close_payload)?, "reopen CLOSE_DOC")?;
    let (_, vs) = shutdown_case(&mut verify)?;
    if !vs.success() || rkind != 0 {
        return err("reopen worker failed");
    }
    let flat_text = fs::read_to_string(&flat)?;
    let marked = flat_text.contains(MARK);
    println!(
        "REOPEN kind={rkind} flat={} flat_bytes={} contains_mark={marked} total_ms={}",
        flat.display(),
        flat_text.len(),
        started.elapsed().as_millis()
    );
    if !marked {
        return err("reopened flat copy lacks the edit mark");
    }
    println!("LIFECYCLE_OK");
    Ok(())
}

fn negatives(worker_bin: &Path, install: &Path, workdir: &Path, input: &Path) -> io::Result<()> {
    let mut passed = 0usize;
    let mut total = 0usize;
    let mut record = |ok: bool| {
        total += 1;
        if ok {
            passed += 1;
        }
    };
    let kernel_id = fs::read_to_string(install.join("ely-kernel-id"))?.trim().to_string();

    // 1. Missing kernel identity file: worker must fail before READY.
    {
        let fake = workdir.join("missing-kernel-id-install");
        fs::create_dir_all(&fake)?;
        let mut case = spawn_case(workdir, "missing_kernel_id", worker_bin, &fake, SpawnOpts::default())?;
        let status = case.wait_exit(Duration::from_secs(10))?;
        let log = case.log_text();
        let ok = status.code() == Some(1)
            && !case.ready_ok()
            && log.contains("ely-kernel-id");
        println!(
            "CASE missing_kernel_id pass={ok} status={} ready={} log_has_kernel_id={}",
            status_text(&status),
            case.ready_ok(),
            log.contains("ely-kernel-id")
        );
        if !ok {
            println!("  log={log}");
        }
        record(ok);
    }

    // 2. Missing XDG_RUNTIME_DIR: worker must fail before READY.
    {
        let mut opts = SpawnOpts::default();
        opts.unset_runtime = true;
        let mut case = spawn_case(workdir, "missing_xdg_runtime", worker_bin, install, opts)?;
        let status = case.wait_exit(Duration::from_secs(10))?;
        let log = case.log_text();
        let ok = status.code() == Some(1) && !case.ready_ok() && log.contains("XDG_RUNTIME_DIR");
        println!(
            "CASE missing_xdg_runtime pass={ok} status={} ready={} log_has_xdg={}",
            status_text(&status),
            case.ready_ok(),
            log.contains("XDG_RUNTIME_DIR")
        );
        if !ok {
            println!("  log={log}");
        }
        record(ok);
    }

    // 3. Valid kernel-id but no libmergedlo.so: handshake succeeds, hook fails, worker exits 1.
    {
        let fake = workdir.join("missing-library-install");
        fs::create_dir_all(&fake)?;
        fs::write(fake.join("ely-kernel-id"), format!("{kernel_id}\n"))?;
        let mut case = spawn_case(workdir, "missing_kernel_library", worker_bin, &fake, SpawnOpts::default())?;
        let ready = case.ready_ok();
        let mut handshake_ok = false;
        if ready {
            case.connect()?;
            let frame = case.send_hello(VERSION, &kernel_id)?;
            handshake_ok = case.parse_hello_ok(&frame).is_ok();
            case.stdin.take();
            let reply = case.reply(T_BUILD_ID, &[]);
            println!("  missing_kernel_library build_id_reply={:?}", reply.map(|r| request_text(&r)));
        }
        let status = case.wait_exit(Duration::from_secs(15))?;
        let log = case.log_text();
        let ok = ready && handshake_ok && status.code() == Some(1) && (log.contains("libmergedlo") || log.contains("dlopen"));
        println!(
            "CASE missing_kernel_library pass={ok} ready={ready} hello={handshake_ok} status={} log_has_dlopen={}",
            status_text(&status),
            log.contains("libmergedlo") || log.contains("dlopen")
        );
        if !ok {
            println!("  log={log}");
        }
        record(ok);
    }

    // 4. Wrong wire version in HELLO: ERR and exit 1.
    {
        let mut case = spawn_case(workdir, "wrong_wire_hello", worker_bin, install, SpawnOpts::default())?;
        case.connect()?;
        let frame = case.send_hello("0.1.22+wire12", &kernel_id)?;
        let text = Unpack::new(&frame.2).str().unwrap_or_default();
        let ok_tag = frame.0 == T_ERR && frame.1 == 0;
        let ok_text = text.contains("wire12") && text.contains("wire13") && text.contains(&kernel_id);
        let status = case.wait_exit(Duration::from_secs(10))?;
        let ok = ok_tag && ok_text && status.code() == Some(1);
        println!(
            "CASE wrong_wire_hello pass={ok} tag={} id={} status={} socket_exists={} message={text:?}",
            frame.0,
            frame.1,
            status_text(&status),
            case.socket_path().exists()
        );
        record(ok);
    }

    // 5. Wrong kernel id in HELLO: ERR and exit 1.
    {
        let mut case = spawn_case(workdir, "wrong_kernel_hello", worker_bin, install, SpawnOpts::default())?;
        case.connect()?;
        let wrong = "0".repeat(64);
        let frame = case.send_hello(VERSION, &wrong)?;
        let text = Unpack::new(&frame.2).str().unwrap_or_default();
        let status = case.wait_exit(Duration::from_secs(10))?;
        let ok = frame.0 == T_ERR && text.contains("this engine is") && text.contains(&kernel_id) && status.code() == Some(1);
        println!(
            "CASE wrong_kernel_hello pass={ok} tag={} status={} message={text:?}",
            frame.0,
            status_text(&status)
        );
        record(ok);
    }

    // 6. Malformed frames: unknown tag and short payload; worker survives both.
    {
        let mut case = spawn_case(workdir, "malformed_requests", worker_bin, install, SpawnOpts::default())?;
        if !case.ready_ok() {
            return err("malformed_requests worker did not listen");
        }
        case.hello_ok(&kernel_id)?;
        let unknown = case.reply(99, &[])?;
        let short = case.reply(T_LOAD, &(200u32).to_le_bytes())?;
        let alive = expect_ok(case.reply(T_BUILD_ID, &[])?, "BUILD_ID after malformed")?;
        let alive_ok = Unpack::new(&alive).str().map_or(false, |s| s.contains(EXPECTED_BUILD));
        let (_, status) = shutdown_case(&mut case)?;
        let ok = matches!(unknown, Reply::Err(ref t) if t.contains("unknown request 99"))
            && matches!(short, Reply::Err(ref t) if t.contains("a short frame"))
            && alive_ok
            && status.success();
        println!(
            "CASE malformed_requests pass={ok} unknown={:?} short={:?} survived={alive_ok} status={}",
            request_text(&unknown),
            request_text(&short),
            status_text(&status)
        );
        record(ok);
    }

    // 7. Loading a nonexistent path returns ERR; worker survives.
    {
        let mut case = spawn_case(workdir, "load_missing_file", worker_bin, install, SpawnOpts::default())?;
        if !case.ready_ok() {
            return err("load_missing_file worker did not listen");
        }
        case.hello_ok(&kernel_id)?;
        let missing = workdir.join("does-not-exist.docx");
        let reply = case.reply(T_LOAD, &payload_for_load(&file_url_of(&missing), ""))?;
        let alive = expect_ok(case.reply(T_BUILD_ID, &[])?, "BUILD_ID after bad load")?;
        let alive_ok = !alive.is_empty();
        let (_, status) = shutdown_case(&mut case)?;
        let ok = matches!(reply, Reply::Err(_)) && alive_ok && status.success();
        println!(
            "CASE load_missing_file pass={ok} reply={:?} survived={alive_ok} status={}",
            request_text(&reply),
            status_text(&status)
        );
        record(ok);
    }

    // 8. Save target already exists: record whether the wire save overwrites it.
    {
        let mut case = spawn_case(workdir, "save_target_exists", worker_bin, install, SpawnOpts::default())?;
        if !case.ready_ok() {
            return err("save_target_exists worker did not listen");
        }
        case.hello_ok(&kernel_id)?;
        let existing = workdir.join("save-target-exists.docx");
        fs::write(&existing, b"SENTINEL-EXISTING-FILE")?;
        let reply = case.reply(T_LOAD, &payload_for_load(&file_url_of(input), ""))?;
        let (doc_id, _) = parse_load(&reply)?;
        let save = case.reply(T_SAVE_AS, &payload_for_save(doc_id, &file_url_of(&existing), "docx"))?;
        let after = fs::read(&existing)?;
        let overwritten = after != b"SENTINEL-EXISTING-FILE";
        let zip_magic = after.starts_with(b"PK");
        let mut close_payload = Vec::new();
        pack_u64(&mut close_payload, doc_id);
        let _ = case.reply(T_CLOSE_DOC, &close_payload)?;
        let (_, status) = shutdown_case(&mut case)?;
        let ok = status.success() && matches!(save, Reply::Ok(_)) == overwritten;
        println!(
            "CASE save_target_exists pass={ok} save_reply={:?} overwritten={overwritten} bytes={} zip_magic={zip_magic} status={}",
            request_text(&save),
            after.len(),
            status_text(&status)
        );
        record(ok);
    }

    // 9. Closing stdin before connecting triggers the lifeline exit.
    {
        let began = Instant::now();
        let mut case = spawn_case(workdir, "lifeline_stdin_closed", worker_bin, install, SpawnOpts::default())?;
        let ready = case.ready_ok();
        drop(case.stdin.take());
        let status = case.wait_exit(Duration::from_secs(10))?;
        let log = case.log_text();
        let ok = ready && status.code() == Some(1) && log.contains("left before connecting");
        println!(
            "CASE lifeline_stdin_closed pass={ok} ready={ready} status={} elapsed_ms={} log_has_left={}",
            status_text(&status),
            began.elapsed().as_millis(),
            log.contains("left before connecting")
        );
        if !ok {
            println!("  log={log}");
        }
        record(ok);
    }

    // 10. Kill -9 after handshake: process dies by signal, teardown is skipped.
    {
        let mut case = spawn_case(workdir, "kill_worker", worker_bin, install, SpawnOpts::default())?;
        if !case.ready_ok() {
            return err("kill_worker worker did not listen");
        }
        case.hello_ok(&kernel_id)?;
        let pid = case.child.id();
        let killed = case.child.kill();
        let status = case.wait_exit(Duration::from_secs(10))?;
        let temp_left = case.temp.exists();
        let ok = killed.is_ok() && status.signal() == Some(9) && !status.success();
        println!(
            "CASE kill_worker pass={ok} pid={pid} status={} temp_left={temp_left} socket_exists={}",
            status_text(&status),
            case.socket_path().exists()
        );
        record(ok);
    }

    // 11. Abrupt client hangup: worker tears down and exits 0.
    {
        let began = Instant::now();
        let mut case = spawn_case(workdir, "abrupt_hangup", worker_bin, install, SpawnOpts::default())?;
        if !case.ready_ok() {
            return err("abrupt_hangup worker did not listen");
        }
        case.hello_ok(&kernel_id)?;
        if let Some(stream) = case.stream.take() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        let status = case.wait_exit(Duration::from_secs(15))?;
        let ok = status.success() && !case.temp.exists();
        println!(
            "CASE abrupt_hangup pass={ok} status={} elapsed_ms={} temp_exists={}",
            status_text(&status),
            began.elapsed().as_millis(),
            case.temp.exists()
        );
        record(ok);
    }

    // 12. TMPDIR outside the profile: shutdown refuses and exits 1.
    {
        let outside = workdir.join("outside-tmp");
        fs::create_dir_all(&outside)?;
        let mut opts = SpawnOpts::default();
        opts.temp_override = Some(outside.clone());
        let mut case = spawn_case(workdir, "wrong_tmpdir_shutdown", worker_bin, install, opts)?;
        if !case.ready_ok() {
            return err("wrong_tmpdir_shutdown worker did not listen");
        }
        case.hello_ok(&kernel_id)?;
        let _ = expect_ok(case.reply(T_BUILD_ID, &[])?, "BUILD_ID")?;
        let reply = case.reply(T_SHUTDOWN, &[])?;
        let status = case.wait_exit(Duration::from_secs(15))?;
        let ok = matches!(&reply, Reply::Err(text) if text.contains("temp dir") && text.contains("is not the profile"))
            && status.code() == Some(1);
        println!(
            "CASE wrong_tmpdir_shutdown pass={ok} reply={:?} status={}",
            request_text(&reply),
            status_text(&status)
        );
        record(ok);
    }

    // 13. Stalled partial frame: read times out locally; closing the stream kills the reader.
    {
        let mut case = spawn_case(workdir, "stalled_partial_frame", worker_bin, install, SpawnOpts::default())?;
        if !case.ready_ok() {
            return err("stalled_partial_frame worker did not listen");
        }
        case.hello_ok(&kernel_id)?;
        let read_result;
        {
            let stream = case.stream.as_mut().expect("connected");
            stream.set_read_timeout(Some(Duration::from_millis(400)))?;
            // Length 100, tag LOAD, id 1, then only 4 of the promised 100 bytes.
            let mut partial = Vec::new();
            partial.extend_from_slice(&100u32.to_le_bytes());
            partial.push(T_LOAD);
            partial.extend_from_slice(&1u64.to_le_bytes());
            partial.extend_from_slice(&[0u8; 4]);
            stream.write_all(&partial)?;
            stream.flush()?;
            let began = Instant::now();
            read_result = read_frame(stream);
            println!("  stalled_partial_frame read_wait_ms={}", began.elapsed().as_millis());
        }
        let timed_out = match &read_result {
            Err(e) => matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut),
            _ => false,
        };
        if let Some(stream) = case.stream.take() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        let status = case.wait_exit(Duration::from_secs(10))?;
        let log = case.log_text();
        let ok = timed_out && status.code() == Some(1) && log.contains("frame read failed");
        println!(
            "CASE stalled_partial_frame pass={ok} timed_out={timed_out} status={} log_has_frame_read_failed={}",
            status_text(&status),
            log.contains("frame read failed")
        );
        record(ok);
    }

    println!("NEGATIVES_OK {passed}/{total}");
    if passed != total {
        return err(format!("negative probe failures: {}/{total}", total - passed));
    }
    Ok(())
}

fn usage() -> io::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [mode, worker, install, workdir, input, output] if mode == "lifecycle" => {
            lifecycle(
                Path::new(worker),
                Path::new(install),
                Path::new(workdir),
                Path::new(input),
                Path::new(output),
            )
        }
        [mode, worker, install, workdir, input] if mode == "negatives" => {
            negatives(
                Path::new(worker),
                Path::new(install),
                Path::new(workdir),
                Path::new(input),
            )
        }
        _ => err("usage: worker_probe <lifecycle|negatives> <worker> <program-dir> <workdir> <input.docx> [output.docx]"),
    }
}

fn main() {
    if let Err(error) = usage() {
        eprintln!("worker_probe: {error}");
        std::process::exit(1);
    }
}
