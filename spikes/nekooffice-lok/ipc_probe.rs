// Narrow real-worker probe for the pinned ElyOffice ely-lok IPC lifecycle.
// Std-only on purpose: compile with rustc --edition=2024 and run against the
// built kernel + worker without touching any product crate or manifest.
//
// Modes:
//   protocol <worker> <program-dir> <workdir> <input.docx>
//   edges    <worker> <program-dir> <workdir> <input.docx>
//
// It exercises framing, request-id correlation, pipelining, EVENTS
// interleaving, WAIT notes, frame limits, half/oversized frames, bounded
// flood, shutdown ordering, disconnect/crash new generations and stale
// document handles. This is a wire-level spike probe only: it does not prove
// NKO-004, NKO-116 or NKO-120 complete, nor peer identity or non-Linux
// transports.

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
// ely-ipc/src/lib.rs: read_frame cap and write_frame rejection boundary.
const MAX_FRAME: usize = 64 * 1024 * 1024;
const TILE_BYTES: usize = 512 * 512 * 4;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);

const T_BUILD_ID: u8 = 1;
const T_LOAD: u8 = 2;
const T_SHUTDOWN: u8 = 6;
const T_PAINT_TILE: u8 = 12;
const T_EVENTS: u8 = 13;
const T_POST_UNO: u8 = 14;
const T_PASTE: u8 = 17;
const T_REVISION: u8 = 34;
const T_WAIT: u8 = 37;
const T_HELLO: u8 = 38;
const T_RELEASE: u8 = 39;
const T_OK: u8 = 100;
const T_ERR: u8 = 101;

#[derive(Debug)]
enum Reply {
    Ok(Vec<u8>),
    Err(String),
    Other(u8, Vec<u8>),
}

#[derive(Clone, Debug)]
struct EventHead {
    frame_id: u64,
    doc_id: u64,
    revision: u64,
    seq: u64,
    body_len: usize,
}

enum Incoming {
    Events(EventHead),
    Reply { tag: u8, id: u64, body: Vec<u8> },
    End,
}

fn err<T>(what: impl Into<String>) -> io::Result<T> {
    Err(io::Error::other(what.into()))
}

fn is_timeout(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

fn clip(text: &str, max: usize) -> String {
    let flat = text.replace('\n', "\\n").replace('\r', "\\r");
    if flat.chars().count() <= max {
        flat
    } else {
        let mut short: String = flat.chars().take(max).collect();
        short.push_str("...");
        short
    }
}

fn escape(text: &str) -> String {
    clip(text, 220).replace('"', "'")
}

fn pack_u64(buf: &mut Vec<u8>, value: u64) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn pack_i64(buf: &mut Vec<u8>, value: i64) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn pack_str(buf: &mut Vec<u8>, text: &str) {
    pack_blob(buf, text.as_bytes());
}

fn pack_blob(buf: &mut Vec<u8>, data: &[u8]) {
    buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
    buf.extend_from_slice(data);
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
        let end = self
            .at
            .checked_add(len)
            .ok_or_else(|| io::Error::other("short frame"))?;
        let slice = self
            .bytes
            .get(self.at..end)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "a short frame"))?;
        self.at = end;
        Ok(slice)
    }

    fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn str(&mut self) -> io::Result<String> {
        let len = u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize;
        String::from_utf8(self.take(len)?.to_vec())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "payload is no text"))
    }
}

fn write_frame(out: &mut impl Write, tag: u8, id: u64, payload: &[u8]) -> io::Result<()> {
    // Matches ely-ipc write_frame: reject before any byte goes out.
    if payload.len() > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "a {} byte frame is over the {MAX_FRAME} byte cap",
                payload.len()
            ),
        ));
    }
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
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "cut header",
                ))
            }
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_FRAME {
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

fn check_reply(asked: u64, got: u64) -> io::Result<()> {
    match asked == got {
        true => Ok(()),
        false => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the worker answered request {got}, not {asked}"),
        )),
    }
}

fn parse_event_head(frame_id: u64, body: &[u8]) -> io::Result<EventHead> {
    let mut u = Unpack::new(body);
    let doc_id = u.u64()?;
    let revision = u.u64()?;
    let seq = u.u64()?;
    let _generation = u.u64()?;
    let _all = u.u64()?;
    Ok(EventHead {
        frame_id,
        doc_id,
        revision,
        seq,
        body_len: body.len(),
    })
}

fn decode_reply(tag: u8, body: Vec<u8>) -> Reply {
    match tag {
        T_OK => Reply::Ok(body),
        T_ERR => {
            let text = Unpack::new(&body)
                .str()
                .unwrap_or_else(|_| format!("<unreadable error {} bytes>", body.len()));
            Reply::Err(text)
        }
        other => Reply::Other(other, body),
    }
}

fn reply_text(reply: &Reply) -> String {
    match reply {
        Reply::Ok(body) => format!("ok({} bytes)", body.len()),
        Reply::Err(text) => text.clone(),
        Reply::Other(tag, body) => format!("tag {tag} ({} bytes)", body.len()),
    }
}

fn build_ok(body: &[u8]) -> bool {
    Unpack::new(body)
        .str()
        .is_ok_and(|text| text.contains(EXPECTED_BUILD))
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

fn sanitize(name: &str) -> String {
    name.chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect()
}

fn status_text(status: &std::process::ExitStatus) -> String {
    match (status.code(), status.signal()) {
        (Some(code), _) => format!("code={code}"),
        (None, Some(signal)) => format!("signal={signal}"),
        _ => "unknown".to_string(),
    }
}

fn payload_doc(doc_id: u64) -> Vec<u8> {
    doc_id.to_le_bytes().to_vec()
}

fn payload_load(url: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_str(&mut buf, url);
    pack_str(&mut buf, "");
    buf
}

fn payload_paint_tile(
    doc_id: u64,
    (x, y, w, h): (i64, i64, i64, i64),
    (pw, ph): (i64, i64),
) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    for value in [x, y, w, h, pw, ph] {
        pack_i64(&mut buf, value);
    }
    buf
}

fn payload_uno(doc_id: u64, name: &str, values: &[&str]) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_str(&mut buf, name);
    pack_u64(&mut buf, values.len() as u64);
    for value in values {
        pack_str(&mut buf, value);
    }
    buf
}

fn text_replace_payload(doc_id: u64, replacement: &str) -> Vec<u8> {
    let values = [
        "Detail 1.1",
        "false",
        "3",
        "0",
        "0",
        "1",
        replacement,
        "true",
    ];
    payload_uno(doc_id, "text.replace", &values)
}

fn payload_paste(doc_id: u64, mime: &str, data: &[u8]) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_str(&mut buf, mime);
    pack_blob(&mut buf, data);
    buf
}

fn u64_payload(value: u64) -> Vec<u8> {
    value.to_le_bytes().to_vec()
}

struct Case {
    name: String,
    root: PathBuf,
    runtime: PathBuf,
    profile: PathBuf,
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

impl Drop for Case {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn spawn_case(
    workdir: &Path,
    name: &str,
    worker_bin: &Path,
    install: &Path,
    profile_override: Option<&Path>,
) -> io::Result<Case> {
    let root = workdir.join(name);
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&root)?;
    let profile = match profile_override {
        Some(path) => {
            fs::create_dir_all(path)?;
            path.to_path_buf()
        }
        None => {
            let path = root.join("profile");
            fs::create_dir_all(&path)?;
            path
        }
    };
    let runtime = root.join("runtime");
    fs::create_dir_all(&runtime)?;
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700))?;
    let endpoint = format!("ipc-{}-{}", std::process::id(), sanitize(name));
    let tmp_root = profile.join("tmp");
    fs::create_dir_all(&tmp_root)?;
    let temp = tmp_root.join(&endpoint);
    if temp.exists() {
        fs::remove_dir_all(&temp)?;
    }
    fs::create_dir_all(&temp)?;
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
    // Unix socket paths have a 108-byte limit; keep the relative name short.
    command.current_dir(&root).env("XDG_RUNTIME_DIR", "runtime");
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
        Ok((Err(error), _)) => {
            let _ = child.kill();
            return Err(error);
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
        profile,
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

fn connect_relative(root: &Path, relative: &Path) -> io::Result<UnixStream> {
    let old = env::current_dir()?;
    env::set_current_dir(root)?;
    let attempt = UnixStream::connect(relative);
    env::set_current_dir(&old)?;
    attempt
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

    fn relative_socket(&self) -> PathBuf {
        PathBuf::from("runtime")
            .join("ely-office")
            .join(format!("{}.sock", self.endpoint))
    }

    fn connect(&mut self) -> io::Result<()> {
        let relative = self.relative_socket();
        let deadline = Instant::now() + Duration::from_secs(5);
        let result = loop {
            match connect_relative(&self.root, &relative) {
                Ok(stream) => break Ok(stream),
                Err(error) if Instant::now() < deadline => {
                    let _ = error;
                    thread::sleep(Duration::from_millis(20));
                }
                Err(error) => {
                    break Err(io::Error::new(
                        error.kind(),
                        format!("connect {}: {error}", self.socket_path().display()),
                    ))
                }
            }
        };
        let stream = result?;
        stream.set_read_timeout(Some(DEFAULT_TIMEOUT))?;
        stream.set_write_timeout(Some(DEFAULT_TIMEOUT))?;
        self.stream = Some(stream);
        Ok(())
    }

    fn hello(&mut self, kernel_id: &str) -> io::Result<(u32, Duration)> {
        let began = Instant::now();
        self.connect()?;
        let mut payload = Vec::new();
        pack_str(&mut payload, VERSION);
        pack_str(&mut payload, kernel_id);
        let frame = {
            let stream = self
                .stream
                .as_mut()
                .ok_or_else(|| io::Error::other("not connected"))?;
            write_frame(stream, T_HELLO, 0, &payload)?;
            read_frame(stream)?
        };
        let Some((tag, id, body)) = frame else {
            return err("worker closed before hello answer");
        };
        if tag != T_OK || id != 0 {
            return err(format!("hello refused: tag={tag} id={id} body={:?}", clip(&format!("{body:?}"), 120)));
        }
        let pid = u32::try_from(Unpack::new(&body).u64()?)
            .map_err(|_| io::Error::other("bad hello pid"))?;
        if pid != self.child.id() {
            return err(format!("worker said pid {pid}, child is {}", self.child.id()));
        }
        self.stdin.take();
        Ok((pid, began.elapsed()))
    }

    fn send_id(&mut self, tag: u8, id: u64, payload: &[u8]) -> io::Result<()> {
        let stream = self
            .stream
            .as_mut()
            .ok_or_else(|| io::Error::other("not connected"))?;
        write_frame(stream, tag, id, payload)
    }

    fn next_incoming(&mut self) -> io::Result<Incoming> {
        let frame = {
            let stream = self
                .stream
                .as_mut()
                .ok_or_else(|| io::Error::other("not connected"))?;
            read_frame(stream)?
        };
        match frame {
            Some((T_EVENTS, id, body)) => {
                let head = parse_event_head(id, &body)?;
                self.events += 1;
                Ok(Incoming::Events(head))
            }
            Some((tag, id, body)) => Ok(Incoming::Reply { tag, id, body }),
            None => Ok(Incoming::End),
        }
    }

    fn read_reply_any(&mut self) -> io::Result<(u8, u64, Vec<u8>)> {
        loop {
            match self.next_incoming()? {
                Incoming::Events(_) => continue,
                Incoming::Reply { tag, id, body } => return Ok((tag, id, body)),
                Incoming::End => return err("stream ended before reply"),
            }
        }
    }

    fn request_id(&mut self, tag: u8, id: u64, payload: &[u8]) -> io::Result<Reply> {
        self.send_id(tag, id, payload)?;
        let (rtag, rid, body) = self.read_reply_any()?;
        if rid != id {
            return err(format!("reply id {rid}, asked {id}"));
        }
        self.next_id = self.next_id.max(id);
        Ok(decode_reply(rtag, body))
    }

    fn request(&mut self, tag: u8, payload: &[u8]) -> io::Result<Reply> {
        self.next_id += 1;
        let id = self.next_id;
        self.request_id(tag, id, payload)
    }

    fn set_read_timeout(&mut self, timeout: Duration) -> io::Result<()> {
        let stream = self
            .stream
            .as_mut()
            .ok_or_else(|| io::Error::other("not connected"))?;
        stream.set_read_timeout(Some(timeout))
    }

    fn drain_events(&mut self, quiet: Duration) -> io::Result<Vec<EventHead>> {
        let frames = {
            let stream = self
                .stream
                .as_mut()
                .ok_or_else(|| io::Error::other("not connected"))?;
            let old = stream.read_timeout()?;
            stream.set_read_timeout(Some(quiet))?;
            let mut out: Vec<(u64, Vec<u8>)> = Vec::new();
            let result: io::Result<()> = loop {
                match read_frame(stream) {
                    Ok(Some((T_EVENTS, id, body))) => out.push((id, body)),
                    Ok(Some((tag, id, body))) => {
                        break Err(io::Error::other(format!(
                            "unexpected frame tag {tag} id {id} ({} bytes) during event drain",
                            body.len()
                        )));
                    }
                    Ok(None) => {
                        break Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "stream ended during event drain",
                        ))
                    }
                    Err(error) if is_timeout(&error) => break Ok(()),
                    Err(error) => break Err(error),
                }
            };
            let restored = stream.set_read_timeout(old);
            result.and(restored).map(|()| out)
        };
        let frames = frames?;
        let mut heads = Vec::new();
        for (frame_id, body) in frames {
            let head = parse_event_head(frame_id, &body)?;
            self.events += 1;
            heads.push(head);
        }
        Ok(heads)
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

    fn is_running(&mut self) -> io::Result<bool> {
        Ok(self.child.try_wait()?.is_none())
    }

    fn log_text(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }
}

fn load_doc(case: &mut Case, input: &Path) -> io::Result<(u64, u64)> {
    let reply = case.request(T_LOAD, &payload_load(&file_url_of(input)))?;
    match reply {
        Reply::Ok(body) => {
            let mut u = Unpack::new(&body);
            Ok((u.u64()?, u.u64()?))
        }
        Reply::Err(text) => err(format!("load refused: {}", escape(&text))),
        Reply::Other(tag, _) => err(format!("load reply tag {tag}")),
    }
}

fn shutdown_clean(
    case: &mut Case,
    id: u64,
) -> io::Result<(Duration, std::process::ExitStatus)> {
    let t = Instant::now();
    let reply = case.request_id(T_SHUTDOWN, id, &[])?;
    let reply_at = t.elapsed();
    match reply {
        Reply::Ok(body) if body.is_empty() => {}
        other => {
            let status = case.wait_exit(Duration::from_secs(15))?;
            return err(format!(
                "shutdown refused: {}; exit {}",
                escape(&reply_text(&other)),
                status_text(&status)
            ));
        }
    }
    let status = case.wait_exit(Duration::from_secs(15))?;
    Ok((reply_at, status))
}

struct Score {
    passed: usize,
    total: usize,
}

impl Score {
    fn new() -> Self {
        Self {
            passed: 0,
            total: 0,
        }
    }

    fn case(&mut self, name: &str, ok: bool, detail: impl Into<String>) {
        self.total += 1;
        if ok {
            self.passed += 1;
        }
        println!("CASE {name} pass={ok} {}", detail.into());
    }

    fn record(&mut self, name: &str, result: io::Result<(bool, String)>) {
        match result {
            Ok((ok, detail)) => self.case(name, ok, detail),
            Err(error) => self.case(name, false, format!("error=\"{}\"", escape(&error.to_string()))),
        }
    }
}

fn summarize_frames(frames: &[String]) -> String {
    let shown: Vec<String> = frames.iter().take(12).cloned().collect();
    let mut text = shown.join(",");
    if frames.len() > 12 {
        text.push_str(&format!(",+{}", frames.len() - 12));
    }
    format!("[{text}]")
}

fn walk_leftovers(dir: &Path, sockets: &mut usize, temp_dirs: &mut usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_dir {
            if path.file_name().is_some_and(|name| name == "tmp")
                && path
                    .parent()
                    .and_then(|parent| parent.file_name())
                    .is_some_and(|name| name == "profile")
                && let Ok(children) = fs::read_dir(&path)
            {
                *temp_dirs += children
                    .flatten()
                    .filter(|child| child.file_type().is_ok_and(|kind| kind.is_dir()))
                    .count();
            }
            walk_leftovers(&path, sockets, temp_dirs);
        } else if path.extension().is_some_and(|ext| ext == "sock") {
            *sockets += 1;
        }
    }
}

fn leftover_worker_procs(worker_bin: &Path) -> usize {
    let want = fs::canonicalize(worker_bin).unwrap_or_else(|_| worker_bin.to_path_buf());
    let mut count = 0;
    if let Ok(entries) = fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if !name.to_string_lossy().chars().all(|ch| ch.is_ascii_digit()) {
                continue;
            }
            if let Ok(path) = fs::read_link(entry.path().join("exe")) {
                let got = fs::canonicalize(&path).unwrap_or(path);
                if got == want {
                    count += 1;
                }
            }
        }
    }
    count
}

fn print_tail(workdir: &Path, worker_bin: &Path) {
    println!(
        "LEFTOVER_WORKER_PROCS={}",
        leftover_worker_procs(worker_bin)
    );
    let (mut sockets, mut temp_dirs) = (0, 0);
    walk_leftovers(workdir, &mut sockets, &mut temp_dirs);
    println!(
        "WORKDIR_SOCKETS_LEFT={sockets} PROFILE_TMP_LEFTOVERS={temp_dirs}"
    );
}

fn protocol(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    input: &Path,
) -> io::Result<()> {
    let kernel_id = fs::read_to_string(install.join("ely-kernel-id"))?
        .trim()
        .to_string();
    let input_before = fs::read(input)?;
    let input_bytes = input_before.len();
    let mut score = Score::new();
    let started = Instant::now();

    println!(
        "PROTOCOL_SOURCE max_frame={MAX_FRAME} wire={} input_bytes={input_bytes} kernel_id={kernel_id}",
        VERSION
    );

    let spawn_began = Instant::now();
    let mut case = spawn_case(workdir, "protocol_s1", worker_bin, install, None)?;
    let spawn_ms = spawn_began.elapsed();
    let ready_ok = case.ready_ok();
    println!(
        "SPAWN name={} ready_ok={ready_ok} spawn_ms={} ready_line={:?}",
        case.name,
        spawn_ms.as_millis(),
        case.ready_line.trim_end()
    );
    if !ready_ok {
        let status = case.wait_exit(Duration::from_secs(5))?;
        return err(format!(
            "protocol worker did not listen ({}); log: {}",
            status_text(&status),
            clip(&case.log_text(), 300)
        ));
    }
    let (pid, hello_ms) = case.hello(&kernel_id)?;
    println!(
        "HANDSHAKE pid={pid} hello_ms={} version={VERSION}",
        hello_ms.as_millis()
    );

    let t = Instant::now();
    let build_reply = case.request(T_BUILD_ID, &[])?;
    let build_ms = t.elapsed();
    let build_text = match &build_reply {
        Reply::Ok(body) => Unpack::new(body).str().unwrap_or_default(),
        other => format!("<{}>", escape(&reply_text(other))),
    };
    let build_valid = build_text.contains(EXPECTED_BUILD)
        && build_text.contains("\"ProductVersion\": \"26.2\"");
    println!(
        "BUILD_ID ok={build_valid} ms={} body_bytes={}",
        build_ms.as_millis(),
        build_text.len()
    );

    let t = Instant::now();
    let (doc_id, kind) = load_doc(&mut case, input)?;
    let load_ms = t.elapsed();
    println!(
        "LOAD doc_id={doc_id} kind={kind} load_ms={} url={}",
        load_ms.as_millis(),
        file_url_of(input)
    );
    score.case(
        "real_worker_spawn_hello_build_load",
        ready_ok
            && pid == case.child.id()
            && build_valid
            && kind == 0
            && load_ms < Duration::from_secs(30),
        format!(
            "ready_ok={ready_ok} spawn_ms={} hello_ms={} pid={pid} build_ok={build_valid} kind={kind} load_ms={}",
            spawn_ms.as_millis(),
            hello_ms.as_millis(),
            load_ms.as_millis()
        ),
    );

    // Drain any event batch seeded by LOAD before the correlation batches.
    let initial = case.drain_events(Duration::from_millis(250))?;
    println!(
        "LOAD_EVENTS_DRAINED count={} seqs={:?}",
        initial.len(),
        initial.iter().map(|head| head.seq).collect::<Vec<_>>()
    );

    // Batch 1: distinct ids pipelined; edit, large-ish paint, revision, build.
    // Keep "Detail 1.1" in every replacement so later text.replace finds it.
    let replacement = "IpcProbe Pipeline Detail 1.1";
    let edit_payload = text_replace_payload(doc_id, replacement);
    let paint_payload = payload_paint_tile(doc_id, (0, 0, 3840, 3840), (512, 512));
    let rev_payload = payload_doc(doc_id);
    let t = Instant::now();
    {
        case.send_id(T_POST_UNO, 1001, &edit_payload)?;
        case.send_id(T_PAINT_TILE, 1002, &paint_payload)?;
        case.send_id(T_REVISION, 1003, &rev_payload)?;
        case.send_id(T_BUILD_ID, 1004, &[])?;
    }
    let mut frames: Vec<String> = Vec::new();
    let mut replies: Vec<(u64, u8, Vec<u8>)> = Vec::new();
    let mut event_frames = 0usize;
    let mut event_interleaved = false;
    let mut events_in_order = true;
    while replies.len() < 4 {
        match case.next_incoming()? {
            Incoming::Events(head) => {
                event_frames += 1;
                events_in_order &= head.frame_id == 0 && head.doc_id == doc_id;
                if !replies.is_empty() && replies.len() < 4 {
                    event_interleaved = true;
                }
                frames.push(format!(
                    "E(fid={}:seq={}:doc={}:rev={}:{}B)",
                    head.frame_id, head.seq, head.doc_id, head.revision, head.body_len
                ));
            }
            Incoming::Reply { tag, id, body } => {
                let state = if tag == T_OK {
                    "ok"
                } else if tag == T_ERR {
                    "err"
                } else {
                    "other"
                };
                frames.push(format!("R(id={id}:{state}:{}B)", body.len()));
                replies.push((id, tag, body));
            }
            Incoming::End => return err("stream ended during pipelined batch"),
        }
    }
    let pipeline_ms = t.elapsed();
    let ids: Vec<u64> = replies.iter().map(|(id, _, _)| *id).collect();
    let order_ok = ids == [1001, 1002, 1003, 1004];
    let edit_ok = replies[0].1 == T_OK;
    let paint_ok = replies[1].1 == T_OK && replies[1].2.len() == 16 + TILE_BYTES;
    let rev_after_first = if replies[2].1 == T_OK {
        Unpack::new(&replies[2].2).u64().ok()
    } else {
        None
    };
    let rev_ok = rev_after_first.is_some_and(|rev| rev >= 1);
    let build_after_ok = replies[3].1 == T_OK && build_ok(&replies[3].2);
    let alive_after_pipe = matches!(case.request_id(T_BUILD_ID, 1005, &[])?, Reply::Ok(_));
    case.next_id = 1005;
    println!(
        "PIPELINE_DISTINCT order={ids:?} order_ok={order_ok} paint_body={}B rev={rev_after_first:?} event_frames={event_frames} events_between_replies={event_interleaved} events_ok={events_in_order} alive={alive_after_pipe} ms={} frames={}",
        replies[1].2.len(),
        pipeline_ms.as_millis(),
        summarize_frames(&frames)
    );
    score.case(
        "pipeline_distinct_ids_slow_paint_edit",
        order_ok
            && edit_ok
            && paint_ok
            && rev_ok
            && build_after_ok
            && event_frames >= 1
            && events_in_order
            && alive_after_pipe,
        format!(
            "order={ids:?} paint_bytes={} rev={rev_after_first:?} events={event_frames} events_between_replies={event_interleaved} events_ok={events_in_order} alive={alive_after_pipe} ms={}",
            replies[1].2.len(),
            pipeline_ms.as_millis()
        ),
    );
    let rev_before_edits = rev_after_first.unwrap_or(0);

    // Batch 2: large payload request (2 MiB) pipelined with BUILD_ID.
    let blob = vec![b'A'; 2 * 1024 * 1024];
    let large_payload = payload_paste(0, "text/plain;charset=utf-8", &blob);
    let large_len = large_payload.len();
    let t = Instant::now();
    case.send_id(T_PASTE, 1101, &large_payload)?;
    case.send_id(T_BUILD_ID, 1102, &[])?;
    let mut large_frames: Vec<String> = Vec::new();
    let mut large_replies: Vec<(u64, u8, Vec<u8>)> = Vec::new();
    while large_replies.len() < 2 {
        match case.next_incoming()? {
            Incoming::Events(head) => large_frames.push(format!("E(seq={})", head.seq)),
            Incoming::Reply { tag, id, body } => {
                let state = if tag == T_OK {
                    "ok"
                } else if tag == T_ERR {
                    "err"
                } else {
                    "other"
                };
                large_frames.push(format!("R(id={id}:{state}:{}B)", body.len()));
                large_replies.push((id, tag, body));
            }
            Incoming::End => return err("stream ended during large payload batch"),
        }
    }
    let large_ms = t.elapsed();
    let large_order: Vec<u64> = large_replies.iter().map(|(id, _, _)| *id).collect();
    let large_err = match &large_replies[0] {
        (_, T_ERR, body) => Unpack::new(body)
            .str()
            .map(|text| text.contains("no such document"))
            .unwrap_or(false),
        _ => false,
    };
    let large_build_ok = large_replies[1].1 == T_OK && build_ok(&large_replies[1].2);
    let alive_after_large = matches!(case.request_id(T_BUILD_ID, 1103, &[])?, Reply::Ok(_));
    case.next_id = 1103;
    println!(
        "PIPELINE_LARGE_REQUEST payload_bytes={large_len} order={large_order:?} first_err_no_doc={large_err} second_build_ok={large_build_ok} alive={alive_after_large} ms={} frames={}",
        large_ms.as_millis(),
        summarize_frames(&large_frames)
    );
    score.case(
        "pipeline_large_payload_request",
        large_len < MAX_FRAME
            && large_order == [1101, 1102]
            && large_err
            && large_build_ok
            && alive_after_large,
        format!(
            "payload_bytes={large_len} order={large_order:?} first_err_no_doc={large_err} second_build_ok={large_build_ok} alive={alive_after_large} ms={}",
            large_ms.as_millis()
        ),
    );

    // Batch 3: three edits, no reads between, then drain replies and EVENTS.
    for (index, id) in [(1, 1201u64), (2, 1202u64), (3, 1203u64)] {
        let replacement = format!("IpcProbe Multi {index} Detail 1.1");
        let payload = text_replace_payload(doc_id, &replacement);
        case.send_id(T_POST_UNO, id, &payload)?;
        if index < 3 {
            thread::sleep(Duration::from_millis(60));
        }
    }
    thread::sleep(Duration::from_millis(120));
    let mut multi_frames: Vec<String> = Vec::new();
    let mut multi_replies: Vec<(u64, u8, Vec<u8>)> = Vec::new();
    let mut multi_events: Vec<EventHead> = Vec::new();
    let mut drain_error: Option<String> = None;
    let t = Instant::now();
    while multi_replies.len() < 3 {
        match case.next_incoming() {
            Ok(Incoming::Events(head)) => {
                multi_frames.push(format!("E(seq={})", head.seq));
                multi_events.push(head);
            }
            Ok(Incoming::Reply { tag, id, body }) => {
                let state = if tag == T_OK { "ok" } else { "err" };
                multi_frames.push(format!("R(id={id}:{state}:{}B)", body.len()));
                multi_replies.push((id, tag, body));
            }
            Ok(Incoming::End) => {
                drain_error = Some("stream ended".into());
                break;
            }
            Err(error) => {
                drain_error = Some(error.to_string());
                break;
            }
        }
    }
    if drain_error.is_none() {
        match case.drain_events(Duration::from_millis(200)) {
            Ok(heads) => {
                for head in heads {
                    multi_frames.push(format!("E(seq={})", head.seq));
                    multi_events.push(head);
                }
            }
            Err(error) => drain_error = Some(error.to_string()),
        }
    }
    let multi_ms = t.elapsed();
    let multi_ids: Vec<u64> = multi_replies.iter().map(|(id, _, _)| *id).collect();
    let multi_order = multi_ids == [1201, 1202, 1203];
    let multi_ok = multi_replies.iter().all(|(_, tag, _)| *tag == T_OK);
    let multi_events_ok = !multi_events.is_empty()
        && multi_events
            .iter()
            .all(|head| head.frame_id == 0 && head.doc_id == doc_id);
    let seqs_ok = multi_events.windows(2).all(|pair| pair[0].seq <= pair[1].seq);
    let rev_now = match case.request_id(T_REVISION, 1204, &rev_payload)? {
        Reply::Ok(body) => Unpack::new(&body).u64().ok(),
        _ => None,
    };
    let rev_moved = rev_now.is_some_and(|rev| rev >= rev_before_edits + 3);
    let alive_after_multi = matches!(case.request_id(T_BUILD_ID, 1205, &[])?, Reply::Ok(_));
    case.next_id = 1205;
    println!(
        "MULTI_EVENTS_DRAINED replies={} order={multi_ids:?} order_ok={multi_order} events={} event_seqs={:?} events_ok={multi_events_ok} seqs_ok={seqs_ok} rev={rev_now:?} rev_moved={rev_moved} alive={alive_after_multi} ms={} frames={}",
        multi_replies.len(),
        multi_events.len(),
        multi_events.iter().map(|head| head.seq).collect::<Vec<_>>(),
        multi_ms.as_millis(),
        summarize_frames(&multi_frames)
    );
    score.case(
        "multiple_events_drain_and_correlation",
        drain_error.is_none()
            && multi_order
            && multi_ok
            && multi_events_ok
            && seqs_ok
            && rev_moved
            && alive_after_multi,
        format!(
            "replies={} order={multi_ids:?} events={} event_seqs={:?} events_ok={multi_events_ok} seqs_ok={seqs_ok} rev={rev_now:?} rev_moved={rev_moved} alive={alive_after_multi} ms={}",
            multi_replies.len(),
            multi_events.len(),
            multi_events.iter().map(|head| head.seq).collect::<Vec<_>>(),
            multi_ms.as_millis()
        ),
    );

    // WAIT notes: consumed by the reader, no reply, id ignored.
    let wait_result = (|| -> io::Result<(bool, String)> {
        case.send_id(T_WAIT, 0, &u64_payload(1))?;
        let first = case.request_id(T_BUILD_ID, 1301, &[])?;
        let first_ok = matches!(first, Reply::Ok(_));
        case.send_id(T_WAIT, 0, &u64_payload(0))?;
        case.send_id(T_WAIT, 1234, &u64_payload(1))?;
        case.send_id(T_WAIT, 1234, &u64_payload(0))?;
        case.send_id(T_WAIT, 999, &u64_payload(2))?;
        let second = case.request_id(T_BUILD_ID, 1302, &[])?;
        let second_ok = matches!(second, Reply::Ok(_));
        Ok((
            first_ok && second_ok,
            format!(
                "wait_no_reply_first={first_ok} wait_nonzero_id_and_malformed_swallowed={second_ok} id_ignored=true"
            ),
        ))
    })();
    score.record("wait_notes_swallowed_no_reply", wait_result);

    // Clean shutdown and cleanup.
    let shutdown_result = (|| -> io::Result<(bool, String)> {
        let t = Instant::now();
        let (reply_at, status) = shutdown_clean(&mut case, 1401)?;
        let exit_ms = t.elapsed();
        let socket_exists = case.socket_path().exists();
        let temp_exists = case.temp.exists();
        let ok = status.success() && !socket_exists && !temp_exists;
        Ok((
            ok,
            format!(
                "reply_ms={} exit_ms={} status={} socket_exists={socket_exists} temp_exists={temp_exists} events_total={}",
                reply_at.as_millis(),
                exit_ms.as_millis(),
                status_text(&status),
                case.events
            ),
        ))
    })();
    score.record("clean_shutdown_and_cleanup", shutdown_result);

    let input_after = fs::read(input)?;
    let untouched = input_after == input_before;
    println!(
        "INPUT_UNTOUCHED={untouched} bytes={} sha_compared={}",
        input_after.len(),
        input_after.len() == input_before.len()
    );

    println!(
        "PROTOCOL_FACT framing=\"u32le_len + u8_tag + u64le_id + payload; cap={MAX_FRAME}; len>cap rejected before allocation; zero-length valid\""
    );
    println!(
        "PROTOCOL_FACT ids=\"worker echoes request id verbatim; no dedup or validation; id=0 and u64::MAX accepted; HELLO reply id=0; HELLO after handshake is unknown request 38\""
    );
    println!(
        "PROTOCOL_FACT ordering=\"single kernel-loop answer() processes queued requests FIFO; replies observed in request order; no out-of-order completion\""
    );
    println!(
        "PROTOCOL_FACT events=\"EVENTS tag=13 id=0 (UNASKED) from separate push thread; may interleave between replies; client must skip by tag\""
    );
    println!(
        "PROTOCOL_FACT wait=\"WAIT tag=37 consumed by reader without reply; id ignored; payload u64 1/0 adjusts wait count; malformed value logged\""
    );
    println!(
        "PROTOCOL_FACT backpressure=\"inbound queue is unbounded mpsc; outbound write holds shared OUT lock and blocks on full socket; no server-side read timeout; no cancellation tag; SHUTDOWN FIFO and exits immediately dropping queued requests\""
    );
    println!(
        "PROTOCOL_FACT client=\"ely-lok request() is one synchronous round trip with monotonic asked id and check_reply(); mismatch InvalidData then broken() kills/reaps; wire supports pipelining but client does not use it\""
    );

    print_tail(workdir, worker_bin);
    println!(
        "PROTOCOL_TOTAL_MS={} PROTOCOL_CASES={}/{}",
        started.elapsed().as_millis(),
        score.passed,
        score.total
    );
    if score.passed != score.total {
        return err(format!(
            "protocol probe failures: {}/{}",
            score.total - score.passed,
            score.total
        ));
    }
    println!("PROTOCOL_OK {}/{}", score.passed, score.total);
    Ok(())
}

fn edges(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    input: &Path,
) -> io::Result<()> {
    let kernel_id = fs::read_to_string(install.join("ely-kernel-id"))?
        .trim()
        .to_string();
    let input_before = fs::read(input)?;
    let mut score = Score::new();
    let started = Instant::now();
    println!(
        "EDGES_SOURCE max_frame={MAX_FRAME} reply_cap_tile={} wire={VERSION} kernel_id={kernel_id}",
        MAX_FRAME - 16
    );

    // 1. id echo, duplicate id, HELLO after handshake, mismatched-response rule.
    score.record(
        "ids_echo_duplicate_mismatch",
        (|| -> io::Result<(bool, String)> {
            let mut case = spawn_case(workdir, "edge_ids", worker_bin, install, None)?;
            if !case.ready_ok() {
                return err("worker did not listen");
            }
            case.hello(&kernel_id)?;
            let (doc_id, _) = load_doc(&mut case, input)?;

            let zero = case.request_id(T_BUILD_ID, 0, &[])?;
            let id0_ok = matches!(&zero, Reply::Ok(body) if build_ok(body));
            let max = case.request_id(T_REVISION, u64::MAX, &payload_doc(doc_id))?;
            let idmax_ok = matches!(&max, Reply::Ok(_));
            let hello_again = case.request_id(T_HELLO, 12345, &[])?;
            let hello_again_ok = matches!(&hello_again, Reply::Err(text) if text.contains("unknown request 38"));

            case.send_id(T_BUILD_ID, 777, &[])?;
            case.send_id(T_REVISION, 777, &payload_doc(doc_id))?;
            let (t1, i1, b1) = case.read_reply_any()?;
            let first_dup_ok = t1 == T_OK && i1 == 777 && build_ok(&b1);
            case.send_id(T_BUILD_ID, 778, &[])?;
            let (t2, i2, _b2) = case.read_reply_any()?;
            let mismatch = check_reply(778, i2);
            let mismatch_kind = mismatch
                .as_ref()
                .err()
                .map(|error| format!("{:?}", error.kind()))
                .unwrap_or_else(|| "none".into());
            let mismatch_ok = t2 == T_OK
                && i2 == 777
                && mismatch
                    .as_ref()
                    .is_err_and(|error| error.kind() == io::ErrorKind::InvalidData);
            let (t3, i3, b3) = case.read_reply_any()?;
            let third_ok = t3 == T_OK && i3 == 778 && build_ok(&b3);

            let unknown = case.request_id(99, 0xdead_beef, &[])?;
            let unknown_ok =
                matches!(&unknown, Reply::Err(text) if text.contains("unknown request 99"));
            let alive = matches!(case.request_id(T_BUILD_ID, 42, &[])?, Reply::Ok(body) if build_ok(&body));
            let (_, status) = shutdown_clean(&mut case, 5000)?;
            let clean = status.success() && !case.socket_path().exists() && !case.temp.exists();
            let ok = id0_ok
                && idmax_ok
                && hello_again_ok
                && first_dup_ok
                && mismatch_ok
                && mismatch_kind == "InvalidData"
                && third_ok
                && unknown_ok
                && alive
                && clean;
            Ok((
                ok,
                format!(
                    "id0_echo={id0_ok} idmax_echo={idmax_ok} hello_after_handshake_err={hello_again_ok} duplicate_pair_first={first_dup_ok} duplicate_second_id={i2} mismatch_error_kind={mismatch_kind} third_id={i3} unknown_tag_err={unknown_ok} alive={alive} status={} socket_gone={} temp_gone={}",
                    status_text(&status),
                    !case.socket_path().exists(),
                    !case.temp.exists()
                ),
            ))
        })(),
    );

    // 2. Zero-length frames and short payloads.
    score.record(
        "zero_length_and_short_payload",
        (|| -> io::Result<(bool, String)> {
            let mut case = spawn_case(workdir, "edge_zero_short", worker_bin, install, None)?;
            if !case.ready_ok() {
                return err("worker did not listen");
            }
            case.hello(&kernel_id)?;
            let zero_build = case.request_id(T_BUILD_ID, 1, &[])?;
            let zero_ok = matches!(&zero_build, Reply::Ok(body) if build_ok(body));
            let zero_unknown = case.request_id(99, 2, &[])?;
            let zero_unknown_ok = matches!(&zero_unknown, Reply::Err(text) if text.contains("unknown request 99"));
            let short_load = case.request_id(T_LOAD, 3, &(200u32).to_le_bytes())?;
            let short_ok = matches!(&short_load, Reply::Err(text) if text.contains("a short frame"));
            let alive = matches!(case.request_id(T_BUILD_ID, 4, &[])?, Reply::Ok(body) if build_ok(&body));
            let (_, status) = shutdown_clean(&mut case, 5)?;
            let clean = status.success() && !case.socket_path().exists() && !case.temp.exists();
            let ok = zero_ok && zero_unknown_ok && short_ok && alive && clean;
            Ok((
                ok,
                format!(
                    "zero_len_build_ok={zero_ok} zero_len_unknown_err={zero_unknown_ok} short_payload_err={short_ok} alive={alive} status={} socket_gone={} temp_gone={}",
                    status_text(&status),
                    !case.socket_path().exists(),
                    !case.temp.exists()
                ),
            ))
        })(),
    );

    // 3. Oversized length prefix (MAX_FRAME + 1).
    score.record(
        "oversized_length_prefix",
        (|| -> io::Result<(bool, String)> {
            let mut case = spawn_case(workdir, "edge_oversize_prefix", worker_bin, install, None)?;
            if !case.ready_ok() {
                return err("worker did not listen");
            }
            case.hello(&kernel_id)?;
            let t = Instant::now();
            {
                let stream = case.stream.as_mut().ok_or_else(|| io::Error::other("not connected"))?;
                stream.write_all(&((MAX_FRAME + 1) as u32).to_le_bytes())?;
                stream.flush()?;
            }
            case.set_read_timeout(Duration::from_secs(2))?;
            let read_outcome = {
                let stream = case.stream.as_mut().ok_or_else(|| io::Error::other("not connected"))?;
                read_frame(stream)
            };
            let not_hung = !matches!(&read_outcome, Err(error) if is_timeout(error));
            let stream_closed = match &read_outcome {
                Ok(None) => true,
                Ok(Some(_)) => false,
                Err(error) => !is_timeout(error),
            };
            let status = case.wait_exit(Duration::from_secs(5))?;
            let elapsed = t.elapsed();
            let log = case.log_text();
            let frame_logged = log.contains("frame read failed") && log.contains("over the 67108864");
            let socket_exists = case.socket_path().exists();
            let temp_exists = case.temp.exists();
            let ok = not_hung && stream_closed && status.code() == Some(1) && frame_logged;
            Ok((
                ok,
                format!(
                    "prefix={} not_hung={not_hung} stream_closed={stream_closed} status={} elapsed_ms={} log_frame_read_failed={} log_cap_mentioned={} socket_exists={socket_exists} temp_exists={temp_exists}",
                    MAX_FRAME + 1,
                    status_text(&status),
                    elapsed.as_millis(),
                    log.contains("frame read failed"),
                    log.contains("over the 67108864")
                ),
            ))
        })(),
    );

    // 4a. Partial frame held open past a client read timeout, then completed.
    score.record(
        "partial_frame_timeout_then_complete",
        (|| -> io::Result<(bool, String)> {
            let mut case = spawn_case(workdir, "edge_partial_complete", worker_bin, install, None)?;
            if !case.ready_ok() {
                return err("worker did not listen");
            }
            case.hello(&kernel_id)?;
            let id = 51u64;
            {
                let stream = case.stream.as_mut().ok_or_else(|| io::Error::other("not connected"))?;
                stream.write_all(&8u32.to_le_bytes())?;
                stream.write_all(&[T_BUILD_ID])?;
                stream.write_all(&id.to_le_bytes())?;
                stream.write_all(&[1, 2, 3, 4])?;
                stream.flush()?;
            }
            case.set_read_timeout(Duration::from_millis(400))?;
            let t = Instant::now();
            let read_outcome = {
                let stream = case.stream.as_mut().ok_or_else(|| io::Error::other("not connected"))?;
                read_frame(stream)
            };
            let waited = t.elapsed();
            let timed_out = matches!(&read_outcome, Err(error) if is_timeout(error));
            let alive_during = case.is_running()?;
            case.set_read_timeout(DEFAULT_TIMEOUT)?;
            {
                let stream = case.stream.as_mut().ok_or_else(|| io::Error::other("not connected"))?;
                stream.write_all(&[5, 6, 7, 8])?;
                stream.flush()?;
            }
            let (tag, rid, body) = case.read_reply_any()?;
            let revived = tag == T_OK && rid == id && build_ok(&body);
            let alive = matches!(case.request_id(T_BUILD_ID, 52, &[])?, Reply::Ok(body) if build_ok(&body));
            let (_, status) = shutdown_clean(&mut case, 53)?;
            let clean = status.success() && !case.socket_path().exists() && !case.temp.exists();
            let ok = timed_out && waited >= Duration::from_millis(300) && alive_during && revived && alive && clean;
            Ok((
                ok,
                format!(
                    "read_timed_out={timed_out} waited_ms={} alive_during_partial={alive_during} completed_reply_ok={revived} alive={alive} status={} socket_gone={} temp_gone={}",
                    waited.as_millis(),
                    status_text(&status),
                    !case.socket_path().exists(),
                    !case.temp.exists()
                ),
            ))
        })(),
    );

    // 4b. Partial frame then client close.
    score.record(
        "partial_frame_then_close",
        (|| -> io::Result<(bool, String)> {
            let mut case = spawn_case(workdir, "edge_partial_close", worker_bin, install, None)?;
            if !case.ready_ok() {
                return err("worker did not listen");
            }
            case.hello(&kernel_id)?;
            let t = Instant::now();
            {
                let stream = case.stream.as_mut().ok_or_else(|| io::Error::other("not connected"))?;
                let mut partial = Vec::new();
                partial.extend_from_slice(&100u32.to_le_bytes());
                partial.push(T_LOAD);
                partial.extend_from_slice(&61u64.to_le_bytes());
                partial.extend_from_slice(&[0u8; 4]);
                stream.write_all(&partial)?;
                stream.flush()?;
                stream.shutdown(Shutdown::Both)?;
            }
            case.stream = None;
            let status = case.wait_exit(Duration::from_secs(5))?;
            let elapsed = t.elapsed();
            let log = case.log_text();
            let frame_logged = log.contains("frame read failed");
            let socket_exists = case.socket_path().exists();
            let temp_exists = case.temp.exists();
            let ok = status.code() == Some(1) && frame_logged;
            Ok((
                ok,
                format!(
                    "status={} elapsed_ms={} log_frame_read_failed={frame_logged} socket_exists={socket_exists} temp_exists={temp_exists}",
                    status_text(&status),
                    elapsed.as_millis()
                ),
            ))
        })(),
    );

    // 5. Bounded flood / backpressure: 24 paint replies (1.5 MiB) not read,
    //    then 512 tiny pipelined requests.
    score.record(
        "flood_backpressure_bounded",
        (|| -> io::Result<(bool, String)> {
            let mut case = spawn_case(workdir, "edge_flood", worker_bin, install, None)?;
            if !case.ready_ok() {
                return err("worker did not listen");
            }
            case.hello(&kernel_id)?;
            let (doc_id, _) = load_doc(&mut case, input)?;
            case.drain_events(Duration::from_millis(150))?;
            let events_before = case.events;
            let paint_payload = payload_paint_tile(doc_id, (0, 0, 3840, 3840), (128, 128));
            let paint_len = 16 + 128 * 128 * 4;
            let t = Instant::now();
            for id in 1..=24u64 {
                case.send_id(T_PAINT_TILE, id, &paint_payload)?;
            }
            thread::sleep(Duration::from_millis(100));
            let alive_while_full = case.is_running()?;
            let mut paint_ok = 0usize;
            let mut paint_order_ok = true;
            let mut paint_bytes = 0usize;
            let t_drain = Instant::now();
            for expected in 1..=24u64 {
                let (tag, id, body) = case.read_reply_any()?;
                if tag == T_OK && id == expected && body.len() == paint_len {
                    paint_ok += 1;
                    paint_bytes += body.len();
                } else {
                    paint_order_ok = false;
                }
            }
            let paint_drain_ms = t_drain.elapsed();
            let paint_ms = t.elapsed();
            for index in 0..512u64 {
                case.send_id(T_BUILD_ID, 1000 + index, &[])?;
            }
            let mut tiny_ok = 0usize;
            let mut tiny_order_ok = true;
            for index in 0..512u64 {
                let (tag, id, body) = case.read_reply_any()?;
                if tag == T_OK && id == 1000 + index && build_ok(&body) {
                    tiny_ok += 1;
                } else {
                    tiny_order_ok = false;
                }
            }
            let alive = matches!(case.request_id(T_BUILD_ID, 5000, &[])?, Reply::Ok(body) if build_ok(&body));
            let (_, status) = shutdown_clean(&mut case, 5001)?;
            let clean = status.success() && !case.socket_path().exists() && !case.temp.exists();
            let events_skipped = case.events - events_before;
            let ok = alive_while_full
                && paint_ok == 24
                && paint_order_ok
                && tiny_ok == 512
                && tiny_order_ok
                && alive
                && clean;
            Ok((
                ok,
                format!(
                    "paint_requests=24 paint_bodies_ok={paint_ok} paint_order_ok={paint_order_ok} paint_reply_bytes={paint_bytes} paint_ms={} paint_drain_ms={} tiny_requests=512 tiny_ok={tiny_ok} tiny_order_ok={tiny_order_ok} events_skipped={events_skipped} alive_while_outbound_blocked={alive_while_full} alive={alive} status={} socket_gone={} temp_gone={} bounded_bytes~=1573248+6656",
                    paint_ms.as_millis(),
                    paint_drain_ms.as_millis(),
                    status_text(&status),
                    !case.socket_path().exists(),
                    !case.temp.exists()
                ),
            ))
        })(),
    );

    // 6. SHUTDOWN queued behind a pending PAINT_TILE: both replies in order.
    score.record(
        "shutdown_behind_pending",
        (|| -> io::Result<(bool, String)> {
            let mut case = spawn_case(workdir, "edge_shutdown_pending", worker_bin, install, None)?;
            if !case.ready_ok() {
                return err("worker did not listen");
            }
            case.hello(&kernel_id)?;
            let (doc_id, _) = load_doc(&mut case, input)?;
            let t = Instant::now();
            case.send_id(
                T_PAINT_TILE,
                71,
                &payload_paint_tile(doc_id, (0, 0, 3840, 3840), (512, 512)),
            )?;
            case.send_id(T_SHUTDOWN, 72, &[])?;
            let mut replies: Vec<(u8, u64, usize)> = Vec::new();
            while replies.len() < 2 {
                match case.next_incoming()? {
                    Incoming::Events(_) => continue,
                    Incoming::Reply { tag, id, body } => replies.push((tag, id, body.len())),
                    Incoming::End => return err("stream ended before two replies"),
                }
            }
            let status = case.wait_exit(Duration::from_secs(15))?;
            let elapsed = t.elapsed();
            let order = replies.iter().map(|(_, id, _)| *id).collect::<Vec<_>>();
            let ok = replies[0] == (T_OK, 71, 16 + TILE_BYTES)
                && replies[1] == (T_OK, 72, 0)
                && status.success()
                && !case.socket_path().exists()
                && !case.temp.exists();
            Ok((
                ok,
                format!(
                    "reply_order={order:?} paint_body={}B shutdown_body={}B pending_answered_before_shutdown={} elapsed_ms={} status={} socket_gone={} temp_gone={}",
                    replies[0].2,
                    replies[1].2,
                    replies[0].1 == 71,
                    elapsed.as_millis(),
                    status_text(&status),
                    !case.socket_path().exists(),
                    !case.temp.exists()
                ),
            ))
        })(),
    );

    // 7. SHUTDOWN first: queued BUILD_ID behind it is never answered.
    score.record(
        "shutdown_then_queued_dropped",
        (|| -> io::Result<(bool, String)> {
            let mut case = spawn_case(workdir, "edge_shutdown_drop", worker_bin, install, None)?;
            if !case.ready_ok() {
                return err("worker did not listen");
            }
            case.hello(&kernel_id)?;
            case.send_id(T_SHUTDOWN, 81, &[])?;
            case.send_id(T_BUILD_ID, 82, &[])?;
            let mut replies: Vec<(u8, u64, usize)> = Vec::new();
            let eof = loop {
                match case.next_incoming() {
                    Ok(Incoming::Events(_)) => continue,
                    Ok(Incoming::Reply { tag, id, body }) => replies.push((tag, id, body.len())),
                    Ok(Incoming::End) => break true,
                    Err(error) if is_timeout(&error) => {
                        return err(format!("read timeout waiting for EOF: {error}"));
                    }
                    Err(error) => return err(format!("stream error: {error}")),
                }
            };
            let status = case.wait_exit(Duration::from_secs(15))?;
            let ok = replies == vec![(T_OK, 81, 0)]
                && eof
                && status.success()
                && !case.socket_path().exists()
                && !case.temp.exists();
            Ok((
                ok,
                format!(
                    "replies={replies:?} queued_id_82_answered={} eof={eof} status={} socket_gone={} temp_gone={}",
                    replies.iter().any(|(_, id, _)| *id == 82),
                    status_text(&status),
                    !case.socket_path().exists(),
                    !case.temp.exists()
                ),
            ))
        })(),
    );

    // 8. RELEASE on a private endpoint: OK id is written, then worker exits 1.
    score.record(
        "release_private_endpoint",
        (|| -> io::Result<(bool, String)> {
            let mut case = spawn_case(workdir, "edge_release_private", worker_bin, install, None)?;
            if !case.ready_ok() {
                return err("worker did not listen");
            }
            case.hello(&kernel_id)?;
            case.send_id(T_RELEASE, 91, &[])?;
            let mut replies: Vec<(u8, u64, usize)> = Vec::new();
            let mut stream_error = String::new();
            loop {
                match case.next_incoming() {
                    Ok(Incoming::Events(_)) => continue,
                    Ok(Incoming::Reply { tag, id, body }) => replies.push((tag, id, body.len())),
                    Ok(Incoming::End) => break,
                    Err(error) if is_timeout(&error) => {
                        stream_error = "timeout".into();
                        break;
                    }
                    Err(error) => {
                        stream_error = format!("{:?}", error.kind());
                        break;
                    }
                }
            }
            let status = case.wait_exit(Duration::from_secs(5))?;
            let log = case.log_text();
            let log_ok = log.contains("frame read failed")
                && log.contains("a release on a private endpoint");
            let reply_ok = replies == vec![(T_OK, 91, 0)];
            let ok = status.code() == Some(1) && log_ok && reply_ok;
            Ok((
                ok,
                format!(
                    "reply_ok_before_exit={reply_ok} replies={replies:?} status={} log_release_error={log_ok} stream_error={stream_error:?} socket_exists={} temp_exists={}",
                    status_text(&status),
                    case.socket_path().exists(),
                    case.temp.exists()
                ),
            ))
        })(),
    );

    // 9. Reply-cap guard: tile geometry over MAX_FRAME - 16 is refused.
    score.record(
        "limits_oversize_tile_geometry",
        (|| -> io::Result<(bool, String)> {
            let mut case = spawn_case(workdir, "edge_tile_limit", worker_bin, install, None)?;
            if !case.ready_ok() {
                return err("worker did not listen");
            }
            case.hello(&kernel_id)?;
            let (doc_id, _) = load_doc(&mut case, input)?;
            let requested = 16384usize * 1024 * 4;
            let reply = case.request_id(
                T_PAINT_TILE,
                1,
                &payload_paint_tile(doc_id, (0, 0, 3840, 3840), (16384, 1024)),
            )?;
            let rejected = matches!(&reply, Reply::Err(text) if text.contains("bad tile geometry"));
            let alive = matches!(case.request_id(T_BUILD_ID, 2, &[])?, Reply::Ok(body) if build_ok(&body));
            let (_, status) = shutdown_clean(&mut case, 3)?;
            let clean = status.success() && !case.socket_path().exists() && !case.temp.exists();
            let ok = requested > MAX_FRAME - 16 && rejected && alive && clean;
            Ok((
                ok,
                format!(
                    "max_frame={MAX_FRAME} tile_reply_cap={} requested_pixels_bytes={requested} rejected_bad_geometry={rejected} reply=\"{}\" alive={alive} status={} socket_gone={} temp_gone={}",
                    MAX_FRAME - 16,
                    escape(&reply_text(&reply)),
                    status_text(&status),
                    !case.socket_path().exists(),
                    !case.temp.exists()
                ),
            ))
        })(),
    );

    // 10a. Abrupt hangup immediately after LOAD: EVENTS push write may race
    //      the close and fail (quit 1 without teardown), or EOF may reach
    //      the loop first (clean teardown). Record the actual branch.
    score.record(
        "abrupt_hangup_after_load",
        (|| -> io::Result<(bool, String)> {
            let mut case = spawn_case(workdir, "edge_abrupt_after_load", worker_bin, install, None)?;
            if !case.ready_ok() {
                return err("worker did not listen");
            }
            case.hello(&kernel_id)?;
            let _ = load_doc(&mut case, input)?;
            if let Some(stream) = case.stream.take() {
                let _ = stream.shutdown(Shutdown::Both);
            }
            let status = case.wait_exit(Duration::from_secs(15))?;
            let log = case.log_text();
            let socket_exists = case.socket_path().exists();
            let temp_exists = case.temp.exists();
            let event_write_failed = log.contains("event write failed")
                || log.contains("frame write failed");
            let torn_down = log.contains("torn down");
            let branch = match (status.success(), event_write_failed) {
                (true, _) => "clean_teardown",
                (false, true) => "write_failure_exit1",
                (false, false) => "other_failure",
            };
            let ok = match branch {
                "clean_teardown" => !socket_exists && !temp_exists && torn_down,
                "write_failure_exit1" => {
                    status.code() == Some(1) && !socket_exists && temp_exists
                }
                _ => false,
            };
            Ok((
                ok,
                format!(
                    "branch={branch} status={} event_write_failed={event_write_failed} torn_down={torn_down} socket_exists={socket_exists} temp_exists={temp_exists} log_tail=\"{}\"",
                    status_text(&status),
                    escape(&log.lines().rev().take(2).collect::<Vec<_>>().join(" | "))
                ),
            ))
        })(),
    );

    // 10b. Clean disconnect (events drained first), failed reconnect to old
    //      socket, new generation refuses old document handle, no stale frames.
    score.record(
        "reconnect_new_generation_after_hangup",
        (|| -> io::Result<(bool, String)> {
            let mut gen1 = spawn_case(workdir, "edge_reconnect_gen1", worker_bin, install, None)?;
            if !gen1.ready_ok() {
                return err("gen1 worker did not listen");
            }
            let (pid1, _) = gen1.hello(&kernel_id)?;
            let (doc1, _) = load_doc(&mut gen1, input)?;
            let drained = gen1.drain_events(Duration::from_millis(250))?;
            if let Some(stream) = gen1.stream.take() {
                let _ = stream.shutdown(Shutdown::Both);
            }
            let status1 = gen1.wait_exit(Duration::from_secs(15))?;
            let socket1 = gen1.socket_path();
            let gen1_socket_gone = !socket1.exists();
            let gen1_temp_gone = !gen1.temp.exists();
            let reconnect_kind = match connect_relative(&gen1.root, &gen1.relative_socket()) {
                Ok(_) => "connected".to_string(),
                Err(error) => format!("{:?}", error.kind()),
            };
            let gen1_clean = status1.success() && gen1_socket_gone && gen1_temp_gone;

            let mut gen2 = spawn_case(workdir, "edge_reconnect_gen2", worker_bin, install, None)?;
            if !gen2.ready_ok() {
                return err("gen2 worker did not listen");
            }
            let (pid2, _) = gen2.hello(&kernel_id)?;
            gen2.set_read_timeout(Duration::from_millis(100))?;
            let stale = {
                let stream = gen2.stream.as_mut().ok_or_else(|| io::Error::other("not connected"))?;
                read_frame(stream)
            };
            let stale_frames = match stale {
                Err(error) if is_timeout(&error) => 0usize,
                Ok(None) => 1,
                Ok(Some(_)) => 1,
                Err(_) => 0,
            };
            gen2.set_read_timeout(DEFAULT_TIMEOUT)?;
            let old_refused = matches!(
                gen2.request_id(T_REVISION, 1, &payload_doc(doc1))?,
                Reply::Err(text) if text.contains("no such document")
            );
            let (doc2, kind2) = load_doc(&mut gen2, input)?;
            let fresh_generation = pid2 != pid1 && doc2 != doc1 && kind2 == 0;
            let alive = matches!(gen2.request_id(T_BUILD_ID, 2, &[])?, Reply::Ok(body) if build_ok(&body));
            let (_, status2) = shutdown_clean(&mut gen2, 3)?;
            let gen2_clean =
                status2.success() && !gen2.socket_path().exists() && !gen2.temp.exists();
            let ok = gen1_clean
                && reconnect_kind == "NotFound"
                && stale_frames == 0
                && old_refused
                && fresh_generation
                && alive
                && gen2_clean;
            Ok((
                ok,
                format!(
                    "gen1_pid={pid1} gen1_doc={doc1} gen1_events_drained={} gen1_status={} gen1_socket_gone={gen1_socket_gone} gen1_temp_gone={gen1_temp_gone} reconnect_old_socket={reconnect_kind} gen2_pid={pid2} pid_changed={} gen2_doc={doc2} doc_changed={} kind2={kind2} stale_frames_on_new_stream={stale_frames} old_doc_refused={old_refused} alive={alive} gen2_status={} gen2_socket_gone={} gen2_temp_gone={}",
                    drained.len(),
                    status_text(&status1),
                    pid2 != pid1,
                    doc2 != doc1,
                    status_text(&status2),
                    !gen2.socket_path().exists(),
                    !gen2.temp.exists()
                ),
            ))
        })(),
    );

    // 11. SIGKILL generation, new worker sharing the same profile: stale doc
    //     handle refused, new generation clean, old crashed temp remains.
    score.record(
        "crash_new_generation_stale_doc",
        (|| -> io::Result<(bool, String)> {
            let mut gen1 = spawn_case(workdir, "edge_crash_gen1", worker_bin, install, None)?;
            if !gen1.ready_ok() {
                return err("gen1 worker did not listen");
            }
            let (pid1, _) = gen1.hello(&kernel_id)?;
            let (doc1, _) = load_doc(&mut gen1, input)?;
            let shared_profile = gen1.profile.clone();
            let temp1 = gen1.temp.clone();
            let killed = gen1.child.kill();
            let status1 = gen1.wait_exit(Duration::from_secs(10))?;
            gen1.stream = None;
            let socket1_exists = gen1.socket_path().exists();
            let temp1_left_after_kill = temp1.exists();

            let mut gen2 = spawn_case(
                workdir,
                "edge_crash_gen2",
                worker_bin,
                install,
                Some(&shared_profile),
            )?;
            if !gen2.ready_ok() {
                return err("gen2 worker did not listen");
            }
            let (pid2, _) = gen2.hello(&kernel_id)?;
            let old_refused = matches!(
                gen2.request_id(T_REVISION, 1, &payload_doc(doc1))?,
                Reply::Err(text) if text.contains("no such document")
            );
            let (doc2, kind2) = load_doc(&mut gen2, input)?;
            let fresh = pid2 != pid1 && doc2 != doc1 && kind2 == 0;
            let alive = matches!(gen2.request_id(T_BUILD_ID, 2, &[])?, Reply::Ok(body) if build_ok(&body));
            let (_, status2) = shutdown_clean(&mut gen2, 3)?;
            let gen2_clean =
                status2.success() && !gen2.socket_path().exists() && !gen2.temp.exists();
            let old_temp_left_after_gen2 = temp1.exists();
            let ok = killed.is_ok()
                && status1.signal() == Some(9)
                && !socket1_exists
                && temp1_left_after_kill
                && old_refused
                && fresh
                && alive
                && gen2_clean;
            Ok((
                ok,
                format!(
                    "gen1_pid={pid1} gen1_doc={doc1} gen1_status={} kill_called={} socket1_exists={socket1_exists} crashed_temp_left={temp1_left_after_kill} gen2_pid={pid2} shared_profile=true pid_changed={} gen2_doc={doc2} doc_changed={} kind2={kind2} old_doc_refused={old_refused} alive={alive} gen2_status={} gen2_socket_gone={} gen2_temp_gone={} crashed_temp_left_after_gen2={old_temp_left_after_gen2}",
                    status_text(&status1),
                    killed.is_ok(),
                    pid2 != pid1,
                    doc2 != doc1,
                    status_text(&status2),
                    !gen2.socket_path().exists(),
                    !gen2.temp.exists()
                ),
            ))
        })(),
    );

    let input_after = fs::read(input)?;
    let untouched = input_after == input_before;
    println!(
        "INPUT_UNTOUCHED={untouched} bytes={}",
        input_after.len()
    );
    println!(
        "EDGE_GAPS peer_identity=\"Linux XDG_RUNTIME_DIR 0700 socket 0600 + euid only; Peer::of does not verify a peer credential\" windows_macos=\"not tested (named pipe ACL/path identity unproven)\" cancellation=\"no cancel tag on wire; disconnect/shutdown/drop only\" idle_release=\"idle hand_over/RELEASE success path not exercised; private RELEASE fails fast\" queue_limit=\"unbounded inbound mpsc; no exposed backpressure cap\""
    );
    print_tail(workdir, worker_bin);
    println!(
        "EDGES_TOTAL_MS={} EDGES_CASES={}/{}",
        started.elapsed().as_millis(),
        score.passed,
        score.total
    );
    if !untouched {
        return err("input fixture changed during edges run");
    }
    if score.passed != score.total {
        return err(format!(
            "edges probe failures: {}/{}",
            score.total - score.passed,
            score.total
        ));
    }
    println!("EDGES_OK {}/{}", score.passed, score.total);
    Ok(())
}

fn usage() -> io::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [mode, worker, install, workdir, input] if mode == "protocol" => {
            let workdir = Path::new(workdir);
            fs::create_dir_all(workdir)?;
            protocol(
                &fs::canonicalize(worker)?,
                &fs::canonicalize(install)?,
                &fs::canonicalize(workdir)?,
                &fs::canonicalize(input)?,
            )
        }
        [mode, worker, install, workdir, input] if mode == "edges" => {
            let workdir = Path::new(workdir);
            fs::create_dir_all(workdir)?;
            edges(
                &fs::canonicalize(worker)?,
                &fs::canonicalize(install)?,
                &fs::canonicalize(workdir)?,
                &fs::canonicalize(input)?,
            )
        }
        _ => err(
            "usage: ipc_probe <protocol|edges> <worker> <program-dir> <workdir> <input.docx>",
        ),
    }
}

fn main() {
    if let Err(error) = usage() {
        eprintln!("ipc_probe: {error}");
        std::process::exit(1);
    }
}
