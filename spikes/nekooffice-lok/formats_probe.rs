// Real-worker DOCX/XLSX/PPTX format probe for the pinned ElyOffice ely-lok
// wire contract. Spike-only and std-only: compile with rustc --edition=2024.
//
// Modes:
//   docx <worker> <program-dir> <workdir> <input.docx> <output.docx>
//   xlsx <worker> <program-dir> <workdir> <input.xlsx> <output.xlsx>
//   pptx <worker> <program-dir> <workdir> <input.pptx> <output.pptx>
//   negatives <worker> <program-dir> <workdir> <input.docx> <input.xlsx> <input.pptx>
//
// The format run loads a fixture, inspects the wire surface, makes one small
// format-appropriate edit, checks the revision, saves to a new path, shuts
// down cleanly, then reopens the saved copy in a fresh worker and verifies
// the edited content via a flat-format export (and values queries).
// This does not claim NKO-003/004/005/006/116 complete.

use std::env;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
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
const MARK_DOCX: &str = "ElyFormatsProbeDocx";
const MARK_XLSX: &str = "ElyFormatsProbeXlsx";
const MARK_PPTX: &str = "ElyFormatsProbePptx";

// Request tags from snapshot-ff46e5a6/crates/ely-lok/src/ipc.rs.
const T_BUILD_ID: u8 = 1;
const T_LOAD: u8 = 2;
const T_DOC_SIZE: u8 = 3;
const T_SAVE_AS: u8 = 4;
const T_CLOSE_DOC: u8 = 5;
const T_SHUTDOWN: u8 = 6;
const T_EVENTS: u8 = 13;
const T_POST_UNO: u8 = 14;
const T_VALUES: u8 = 19;
const T_PAGES: u8 = 20;
const T_SHEETS: u8 = 23;
const T_SELECTION_TEXT: u8 = 26;
const T_EXPECT: u8 = 33;
const T_REVISION: u8 = 34;
const T_HELLO: u8 = 38;
const T_OK: u8 = 100;
const T_ERR: u8 = 101;
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const WIRE_TAGS: &str = "BUILD_ID=1 LOAD=2 DOC_SIZE=3 SAVE_AS=4 CLOSE_DOC=5 SHUTDOWN=6 VERIFY=7 POST_MOUSE=8 RUN_MACRO=10 POST_KEY=11 PAINT_TILE=12 EVENTS=13 POST_UNO=14 POST_TEXT=15 COPY=16 PASTE=17 CUT=18 VALUES=19 PAGES=20 GRAPHIC=21 EXPORT_PDF=22 SHEETS=23 SHOW_SHEET=24 VISIBLE_AREA=25 SELECTION_TEXT=26 SET_AUTHOR=27 COMPLETE_FUNCTION=28 IMPORT=29 EXPORT_TEXT=30 PAINT_PART=31 SLIDE_LAYERS=32 EXPECT=33 REVISION=34 SLIDE_LAYER=35 TURN=36 WAIT=37 HELLO=38 RELEASE=39 READ_ONLY=40 SLIDE_IDS=41 SHOWN=42 PAGE=43 DELETE_READ=44 TIMED_WAITS=45 SET_FONT_PICKS=46";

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

fn query_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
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

fn flat(text: &str) -> String {
    text.replace('\n', "\\n").replace('\r', "\\r")
}

fn clip(text: &str, max: usize) -> String {
    let flat = flat(text);
    if flat.chars().count() <= max {
        flat
    } else {
        let mut short: String = flat.chars().take(max).collect();
        short.push_str("...");
        short
    }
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
        "lok-fmt-{}-{}",
        std::process::id(),
        name.replace('_', "-")
    );
    let temp = profile.join("tmp").join(&endpoint);
    fs::create_dir_all(&temp)?;
    let log = root.join("worker.log");
    let log_file = File::create(&log)?;
    let mut command = Command::new(worker_bin);
    command
        .arg(install)
        .arg(&profile)
        .arg(&endpoint)
        .env("ELY_RECORD_MARK", random_mark())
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
    // Unix socket paths are capped at 108 bytes; use a relative runtime path.
    command.current_dir(&root);
    command.env("XDG_RUNTIME_DIR", "runtime");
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
        self.stdin.take();
        Ok((pid, began.elapsed()))
    }

    fn reply(&mut self, tag: u8, payload: &[u8]) -> io::Result<Reply> {
        self.next_id += 1;
        let id = self.next_id;
        let stream = self.stream.as_mut().ok_or_else(|| io::Error::other("not connected"))?;
        write_frame(stream, tag, id, payload)?;
        loop {
            match read_frame(stream)? {
                Some((T_EVENTS, _, _)) => self.events += 1,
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

fn payload_load(url: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_str(&mut buf, url);
    pack_str(&mut buf, "");
    buf
}

fn payload_save(doc_id: u64, url: &str, format: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_str(&mut buf, url);
    pack_str(&mut buf, format);
    pack_str(&mut buf, "");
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

fn payload_doc(doc_id: u64) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    buf
}

fn payload_values(doc_id: u64, command: &str) -> Vec<u8> {
    let mut buf = payload_doc(doc_id);
    pack_str(&mut buf, command);
    buf
}

fn payload_expect(doc_id: u64, revision: u64) -> Vec<u8> {
    let mut buf = payload_doc(doc_id);
    pack_u64(&mut buf, revision);
    buf
}

fn expect_ok(reply: Reply, what: &str) -> io::Result<Vec<u8>> {
    match reply {
        Reply::Ok(body) => Ok(body),
        Reply::Err(text) => err(format!("{what} refused: {text}")),
    }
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

fn parse_revision(reply: &Reply) -> io::Result<(u64, u64, u64, u64)> {
    match reply {
        Reply::Ok(body) => {
            let mut ul = Unpack::new(body);
            Ok((ul.u64()?, ul.u64()?, ul.u64()?, ul.u64()?))
        }
        Reply::Err(text) => err(format!("revision refused: {text}")),
    }
}

fn parse_sheets(reply: &Reply) -> io::Result<(u64, Vec<(String, String)>)> {
    match reply {
        Reply::Ok(body) => {
            let mut ul = Unpack::new(body);
            let current = ul.u64()?;
            let count = ul.u64()?;
            if count > 4096 {
                return err(format!("unreasonable sheet count {count}"));
            }
            let mut list = Vec::new();
            for _ in 0..count {
                list.push((ul.str()?, ul.str()?));
            }
            Ok((current, list))
        }
        Reply::Err(text) => err(format!("sheets refused: {text}")),
    }
}

fn revision(case: &mut Case, doc_id: u64) -> io::Result<(u64, u64, u64, u64)> {
    parse_revision(&case.reply(T_REVISION, &payload_doc(doc_id))?)
}

fn shutdown_case(case: &mut Case) -> io::Result<(Duration, std::process::ExitStatus)> {
    let began = Instant::now();
    let reply = case.reply(T_SHUTDOWN, &[])?;
    let reply_at = began.elapsed();
    match reply {
        Reply::Ok(_) => {}
        Reply::Err(text) => {
            let status = case.wait_exit(Duration::from_secs(15))?;
            return err(format!(
                "shutdown refused: {text}; exit {}",
                status_text(&status)
            ));
        }
    }
    let status = case.wait_exit(Duration::from_secs(15))?;
    Ok((reply_at, status))
}

fn inspect_values(
    case: &mut Case,
    doc_id: u64,
    label: &str,
    command: &str,
) -> io::Result<Option<String>> {
    match case.reply(T_VALUES, &payload_values(doc_id, command))? {
        Reply::Ok(body) => {
            let text = Unpack::new(&body).str()?;
            println!("VALUES {label} command={command:?} ok={}", clip(&text, 260));
            Ok(Some(text))
        }
        Reply::Err(error) => {
            println!("VALUES {label} command={command:?} refused={}", clip(&error, 200));
            Ok(None)
        }
    }
}

fn inspect_sheets(case: &mut Case, doc_id: u64) -> io::Result<Option<(u64, Vec<(String, String)>)>> {
    let reply = case.reply(T_SHEETS, &payload_doc(doc_id))?;
    match &reply {
        Reply::Ok(body) => {
            let parsed = parse_sheets(&reply)?;
            let names: Vec<&str> = parsed.1.iter().map(|(name, _)| name.as_str()).collect();
            println!(
                "SHEETS current={} count={} names={:?} bytes={}",
                parsed.0,
                parsed.1.len(),
                names,
                body.len()
            );
            Ok(Some(parsed))
        }
        Reply::Err(error) => {
            println!("SHEETS refused={}", clip(error, 200));
            Ok(None)
        }
    }
}

fn inspect_doc_size(case: &mut Case, doc_id: u64) -> io::Result<()> {
    match case.reply(T_DOC_SIZE, &payload_doc(doc_id))? {
        Reply::Ok(body) => {
            let mut ul = Unpack::new(&body);
            let page = (ul.i64()?, ul.i64()?, ul.i64()?, ul.i64()?);
            println!(
                "DOC_SIZE page_twips={}x{} client_scale={}x{}",
                page.0, page.1, page.2, page.3
            );
        }
        Reply::Err(error) => println!("DOC_SIZE refused={}", clip(&error, 160)),
    }
    Ok(())
}

fn inspect_pages(case: &mut Case, doc_id: u64) -> io::Result<()> {
    match case.reply(T_PAGES, &payload_doc(doc_id))? {
        Reply::Ok(body) => {
            let json = Unpack::new(&body).str()?;
            println!("PAGES bytes={} json={}", json.len(), clip(&json, 160));
        }
        Reply::Err(error) => println!("PAGES refused={}", clip(&error, 160)),
    }
    Ok(())
}

fn inspect_selection_text(case: &mut Case, doc_id: u64) -> io::Result<()> {
    match case.reply(T_SELECTION_TEXT, &payload_doc(doc_id))? {
        Reply::Ok(body) => {
            let text = Unpack::new(&body).str()?;
            println!("SELECTION_TEXT bytes={} text={}", text.len(), clip(&text, 120));
        }
        Reply::Err(error) => println!("SELECTION_TEXT refused={}", clip(&error, 160)),
    }
    Ok(())
}

fn quote_sheet(name: &str) -> String {
    if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') {
        name.to_string()
    } else {
        format!("'{}'", name.replace('\'', "''"))
    }
}

fn cell_address(sheet: &str, cell: &str) -> String {
    format!("{}!{}", quote_sheet(sheet), cell)
}

fn cell_query(address: &str) -> String {
    format!(".uno:CellAt?address={}", query_encode(address))
}

fn format_run(
    fmt: &str,
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    input: &Path,
    output: &Path,
) -> io::Result<()> {
    let (expected_kind, flat_ext, mark): (u64, &str, &str) = match fmt {
        "docx" => (0, "fodt", MARK_DOCX),
        "xlsx" => (1, "fods", MARK_XLSX),
        "pptx" => (2, "fodp", MARK_PPTX),
        other => return err(format!("unknown format {other}")),
    };
    if output.exists() {
        return err(format!("output already exists: {}", output.display()));
    }
    let flat_path = output.with_extension(flat_ext);
    if flat_path.exists() {
        return err(format!("reopen flat path already exists: {}", flat_path.display()));
    }
    let before = fs::read(input)?;
    let magic = before.starts_with(b"PK\x03\x04");
    println!(
        "INPUT path={} bytes={} magic_pk0304={magic} mark={mark}",
        input.display(),
        before.len()
    );
    if before.is_empty() || !magic {
        return err("fixture is not a non-empty ZIP/OOXML package");
    }
    let kernel_id = fs::read_to_string(install.join("ely-kernel-id"))?.trim().to_string();
    let started = Instant::now();

    let mut case = spawn_case(workdir, &format!("{fmt}_edit"), worker_bin, install)?;
    println!(
        "SPAWN ready_line={:?} ready_ok={} spawn_ms={}",
        case.ready_line.trim_end(),
        case.ready_ok(),
        started.elapsed().as_millis()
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
    let build = Unpack::new(&expect_ok(case.reply(T_BUILD_ID, &[])?, "BUILD_ID")?).str()?;
    println!("BUILD_ID_MS={} BUILD_ID_JSON={build}", t.elapsed().as_millis());
    if !build.contains(EXPECTED_BUILD)
        || !build.contains("\"ProductVersion\": \"26.2\"")
        || !build.contains("\"ElyLogMark\": \"1\"")
    {
        return err(format!("unexpected version info: {build}"));
    }
    println!("WIRE_TAGS_SUPPORTED={WIRE_TAGS}");

    let t = Instant::now();
    let url = file_url_of(input);
    let (doc_id, kind) = parse_load(&case.reply(T_LOAD, &payload_load(&url))?)?;
    println!(
        "LOAD doc_id={doc_id} kind={kind} expected_kind={expected_kind} load_ms={} url={url}",
        t.elapsed().as_millis()
    );
    if kind != expected_kind {
        return err(format!("wanted kind {expected_kind}, got kind {kind}"));
    }
    inspect_doc_size(&mut case, doc_id)?;
    inspect_pages(&mut case, doc_id)?;
    inspect_selection_text(&mut case, doc_id)?;
    let sheets = inspect_sheets(&mut case, doc_id)?;
    let rev0 = revision(&mut case, doc_id)?;
    println!(
        "REVISION_BEFORE rev={} generation={} blind={} heard={}",
        rev0.0, rev0.1, rev0.2, rev0.3
    );
    let xlsx_address = if fmt == "xlsx" {
        let name = sheets
            .as_ref()
            .and_then(|(_, list)| list.first())
            .map(|(name, _)| name.clone())
            .ok_or_else(|| io::Error::other("XLSX SHEETS returned no sheet name"))?;
        let address = cell_address(&name, "B1");
        println!("XLSX_SHEET name={name:?} edit_address={address}");
        let a1 = inspect_values(&mut case, doc_id, "xlsx_a1", &cell_query(&cell_address(&name, "A1")))?;
        if !a1.as_deref().is_some_and(|json| json.contains("Baseline cell")) {
            return err(format!("A1 baseline not found: {a1:?}"));
        }
        inspect_values(&mut case, doc_id, "xlsx_b1_before", &cell_query(&address))?;
        Some(address)
    } else {
        None
    };
    match fmt {
        "docx" => {
            inspect_values(&mut case, doc_id, "docx_wordcount_before", ".uno:WordCount")?;
        }
        "pptx" => {
            inspect_values(&mut case, doc_id, "pptx_slides_before", ".uno:ElySlides")?;
            inspect_values(&mut case, doc_id, "pptx_notes_before", ".uno:SlideNotes")?;
        }
        _ => {}
    }

    let t = Instant::now();
    match fmt {
        "docx" => {
            let values = ["Baseline", "false", "3", "0", "0", "1", mark, "true"];
            expect_ok(
                case.reply(T_POST_UNO, &payload_uno(doc_id, "text.replace", &values))?,
                "text.replace",
            )?;
            println!(
                "EDIT command=text.replace search=\"Baseline\" replace={mark} edit_ms={}",
                t.elapsed().as_millis()
            );
        }
        "xlsx" => {
            let address = xlsx_address.as_deref().expect("xlsx address");
            expect_ok(
                case.reply(T_POST_UNO, &payload_uno(doc_id, "cell.set", &[address, mark]))?,
                "cell.set",
            )?;
            println!(
                "EDIT command=cell.set address={address} value={mark} edit_ms={}",
                t.elapsed().as_millis()
            );
        }
        "pptx" => {
            let rev_now = revision(&mut case, doc_id)?;
            expect_ok(
                case.reply(T_EXPECT, &payload_expect(doc_id, rev_now.0))?,
                "EXPECT before notes.set",
            )?;
            expect_ok(
                case.reply(T_POST_UNO, &payload_uno(doc_id, "notes.set", &[mark, "0"]))?,
                "notes.set",
            )?;
            println!(
                "EDIT command=notes.set slide=0 text={mark} expected_rev={} edit_ms={}",
                rev_now.0,
                t.elapsed().as_millis()
            );
        }
        _ => unreachable!(),
    }
    let rev1 = revision(&mut case, doc_id)?;
    println!(
        "REVISION_AFTER rev={} generation={} blind={} heard={} delta={}",
        rev1.0,
        rev1.1,
        rev1.2,
        rev1.3,
        rev1.0.abs_diff(rev0.0)
    );
    if rev1.0 <= rev0.0 {
        return err("edit did not bump the revision");
    }
    match fmt {
        "xlsx" => {
            let address = xlsx_address.as_deref().expect("xlsx address");
            let after = inspect_values(&mut case, doc_id, "xlsx_b1_after", &cell_query(address))?;
            if !after.as_deref().is_some_and(|json| json.contains(mark)) {
                return err(format!("B1 edit not visible before save: {after:?}"));
            }
        }
        "pptx" => {
            let notes = inspect_values(&mut case, doc_id, "pptx_notes_after", ".uno:SlideNotes")?;
            if !notes.as_deref().is_some_and(|json| json.contains(mark)) {
                return err(format!("notes edit not visible before save: {notes:?}"));
            }
        }
        _ => {}
    }

    let t = Instant::now();
    let out_url = file_url_of(output);
    expect_ok(case.reply(T_SAVE_AS, &payload_save(doc_id, &out_url, fmt))?, "SAVE_AS")?;
    let save_ms = t.elapsed().as_millis();
    let saved = fs::read(output)?;
    println!(
        "SAVE path={} bytes={} save_ms={save_ms} magic_pk0304={}",
        output.display(),
        saved.len(),
        saved.starts_with(b"PK\x03\x04")
    );
    if saved.is_empty() || !saved.starts_with(b"PK\x03\x04") {
        return err("saved file is not a non-empty ZIP/OOXML package");
    }

    let t = Instant::now();
    expect_ok(case.reply(T_CLOSE_DOC, &payload_doc(doc_id))?, "CLOSE_DOC")?;
    println!("CLOSE close_ms={}", t.elapsed().as_millis());

    let t = Instant::now();
    let (reply_at, status) = shutdown_case(&mut case)?;
    let socket_exists = case.socket_path().exists();
    let temp_exists = case.temp.exists();
    println!(
        "SHUTDOWN reply_ms={} exit_ms={} status={} events_skipped={} socket_exists={socket_exists} temp_exists={temp_exists}",
        reply_at.as_millis(),
        t.elapsed().as_millis(),
        status_text(&status),
        case.events
    );
    if !status.success() || socket_exists || temp_exists {
        return err("edit worker did not shut down and clean up");
    }
    let after_input = fs::read(input)?;
    let untouched = after_input == before;
    println!(
        "INPUT_UNTOUCHED={untouched} bytes_before={} bytes_after={}",
        before.len(),
        after_input.len()
    );
    if !untouched {
        return err("original fixture changed during the probe");
    }

    let mut verify = spawn_case(workdir, &format!("{fmt}_reopen"), worker_bin, install)?;
    if !verify.ready_ok() {
        return err("reopen worker did not listen");
    }
    let (_, _) = verify.hello_ok(&kernel_id)?;
    let (rid, rkind) = parse_load(&verify.reply(T_LOAD, &payload_load(&out_url))?)?;
    println!("REOPEN_LOAD doc_id={rid} kind={rkind} expected_kind={expected_kind}");
    if rkind != expected_kind {
        return err(format!("reopen kind {rkind}, wanted {expected_kind}"));
    }
    inspect_doc_size(&mut verify, rid)?;
    inspect_selection_text(&mut verify, rid)?;
    match fmt {
        "docx" => {
            inspect_values(&mut verify, rid, "reopen_docx_wordcount", ".uno:WordCount")?;
        }
        "xlsx" => {
            let sheet = sheets
                .as_ref()
                .and_then(|(_, list)| list.first())
                .map(|(name, _)| name.clone())
                .expect("xlsx sheet name");
            let a1 = inspect_values(&mut verify, rid, "reopen_xlsx_a1", &cell_query(&cell_address(&sheet, "A1")))?;
            if !a1.as_deref().is_some_and(|json| json.contains("Baseline cell")) {
                return err(format!("reopened A1 baseline missing: {a1:?}"));
            }
            let b1 = inspect_values(&mut verify, rid, "reopen_xlsx_b1", &cell_query(&cell_address(&sheet, "B1")))?;
            if !b1.as_deref().is_some_and(|json| json.contains(mark)) {
                return err(format!("reopened B1 edit missing: {b1:?}"));
            }
        }
        "pptx" => {
            let slides = inspect_values(&mut verify, rid, "reopen_pptx_slides", ".uno:ElySlides")?;
            if !slides.as_deref().is_some_and(|json| json.contains(mark)) {
                return err(format!("reopened slide list lacks edit: {slides:?}"));
            }
            let notes = inspect_values(&mut verify, rid, "reopen_pptx_notes", ".uno:SlideNotes")?;
            if !notes.as_deref().is_some_and(|json| json.contains(mark)) {
                return err(format!("reopened notes lack edit: {notes:?}"));
            }
        }
        _ => {}
    }
    let flat_url = file_url_of(&flat_path);
    expect_ok(
        verify.reply(T_SAVE_AS, &payload_save(rid, &flat_url, flat_ext))?,
        "reopen SAVE_AS flat",
    )?;
    let flat_text = fs::read_to_string(&flat_path)?;
    let has_mark = flat_text.contains(mark);
    let has_baseline = if fmt == "docx" {
        flat_text.contains("paragraph for NekoWite format probe.")
    } else if fmt == "xlsx" {
        flat_text.contains("Baseline cell")
    } else {
        true
    };
    println!(
        "REOPEN_FLAT path={} format={flat_ext} bytes={} contains_mark={has_mark} contains_other_baseline={has_baseline}",
        flat_path.display(),
        flat_text.len()
    );
    if !has_mark || !has_baseline {
        return err("reopened flat export lacks the mark or preserved baseline");
    }
    expect_ok(verify.reply(T_CLOSE_DOC, &payload_doc(rid))?, "reopen CLOSE_DOC")?;
    let (_, vs) = shutdown_case(&mut verify)?;
    let vsocket = verify.socket_path().exists();
    let vtemp = verify.temp.exists();
    if !vs.success() || vsocket || vtemp {
        return err("reopen worker did not shut down and clean up");
    }
    println!(
        "REOPEN_SHUTDOWN status={} socket_exists={vsocket} temp_exists={vtemp}",
        status_text(&vs)
    );
    println!(
        "FORMAT_OK format={fmt} mark={mark} total_ms={}",
        started.elapsed().as_millis()
    );
    Ok(())
}

fn negative_one(
    fmt: &str,
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    kernel_id: &str,
    kind: &str,
    corrupt: Option<&[u8]>,
) -> io::Result<bool> {
    let name = format!("{fmt}_{kind}");
    let mut case = spawn_case(workdir, &name, worker_bin, install)?;
    if !case.ready_ok() {
        return err(format!("{name}: worker did not listen; log: {}", case.log_text()));
    }
    case.hello_ok(kernel_id)?;
    let path = case.root.join(format!("{kind}.{fmt}"));
    if let Some(bytes) = corrupt {
        fs::write(&path, bytes)?;
    }
    let url = file_url_of(&path);
    let load_reply = case.reply(T_LOAD, &payload_load(&url))?;
    let alive_body = expect_ok(case.reply(T_BUILD_ID, &[])?, "BUILD_ID after bad load")?;
    let alive = Unpack::new(&alive_body).str().map_or(false, |s| s.contains(EXPECTED_BUILD));
    let (_, status) = shutdown_case(&mut case)?;
    let socket_exists = case.socket_path().exists();
    let temp_exists = case.temp.exists();
    let ok = matches!(load_reply, Reply::Err(_))
        && alive
        && status.success()
        && !socket_exists
        && !temp_exists;
    println!(
        "CASE {fmt}_{kind} pass={ok} file_bytes={} reply={:?} survived={alive} status={} socket_exists={socket_exists} temp_exists={temp_exists}",
        corrupt.map_or(0, |b| b.len()),
        clip(&request_text(&load_reply), 220),
        status_text(&status)
    );
    Ok(ok)
}

fn negatives(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    inputs: &[(&str, &Path)],
) -> io::Result<()> {
    let kernel_id = fs::read_to_string(install.join("ely-kernel-id"))?.trim().to_string();
    let mut passed = 0usize;
    let mut total = 0usize;
    for (fmt, input) in inputs {
        let valid = fs::read(input)?;
        let mut truncated = valid.clone();
        truncated.truncate(valid.len().min(64));
        if truncated.is_empty() || !truncated.starts_with(b"PK\x03\x04") {
            // Keep a broken-package prefix even if the fixture was empty.
            truncated = b"PK\x03\x04broken-office-package".to_vec();
        }
        let missing = negative_one(fmt, worker_bin, install, workdir, &kernel_id, "missing", None)?;
        total += 1;
        if missing {
            passed += 1;
        }
        let corrupt = negative_one(fmt, worker_bin, install, workdir, &kernel_id, "corrupt", Some(&truncated))?;
        total += 1;
        if corrupt {
            passed += 1;
        }
    }
    println!("NEGATIVES_OK {passed}/{total}");
    if passed != total {
        return err(format!("negative probe failures: {}/{total}", total - passed));
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.as_slice() {
        [fmt, worker, install, workdir, input, output]
            if matches!(fmt.as_str(), "docx" | "xlsx" | "pptx") =>
        {
            format_run(
                fmt,
                Path::new(worker),
                Path::new(install),
                Path::new(workdir),
                Path::new(input),
                Path::new(output),
            )
        }
        [mode, worker, install, workdir, docx, xlsx, pptx] if mode == "negatives" => {
            let inputs = [
                ("docx", Path::new(docx)),
                ("xlsx", Path::new(xlsx)),
                ("pptx", Path::new(pptx)),
            ];
            negatives(
                Path::new(worker),
                Path::new(install),
                Path::new(workdir),
                &inputs,
            )
        }
        _ => err(
            "usage: formats_probe <docx|xlsx|pptx> <worker> <program-dir> <workdir> <input> <output>\n       formats_probe negatives <worker> <program-dir> <workdir> <docx> <xlsx> <pptx>",
        ),
    };
    if let Err(error) = result {
        eprintln!("formats_probe: {error}");
        std::process::exit(1);
    }
}
