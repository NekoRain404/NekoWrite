// Real-worker view/input probe for the pinned ElyOffice ely-lok wire contract.
// Spike-only and std-only: compile with rustc --edition=2024.
//
// Modes:
//   view <worker> <program-dir> <workdir> <input.docx>
//   negatives <worker> <program-dir> <workdir> <input.docx>
//
// The view run spawns the real worker, handshakes, loads a small DOCX, asks
// VISIBLE_AREA and PAINT_TILE (and PAINT_PART) at two scales, hashes the raw
// BGRA pixels, tests repeated paint and an adjacent tile, then drives
// POST_MOUSE / POST_KEY / POST_TEXT (wire IME compose+commit) / SELECTION_TEXT,
// checks REVISION and EXPECT, and saves/reopens the edited DOCX.
//
// This is wire-level evidence only. It does NOT prove NKO-005, NKO-006,
// NKO-003 or NKO-120 complete, and native OS IME (GTK input methods / Wayland
// text-input) needs a separate input-method harness.

use std::collections::HashSet;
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
use std::time::{Duration, Instant};

const READY: &str = "ely-lok-worker: listening";
const VERSION: &str = "0.1.22+wire13";
const EXPECTED_BUILD: &str = "8221e31b3ac356a1623c672912a3d2b492f7e3d1";
const TILE_TWIPS: i32 = 3840;

// Request tags from snapshot-ff46e5a6/crates/ely-lok/src/ipc.rs.
const T_BUILD_ID: u8 = 1;
const T_LOAD: u8 = 2;
const T_DOC_SIZE: u8 = 3;
const T_SAVE_AS: u8 = 4;
const T_CLOSE_DOC: u8 = 5;
const T_SHUTDOWN: u8 = 6;
const T_POST_MOUSE: u8 = 8;
const T_POST_KEY: u8 = 11;
const T_PAINT_TILE: u8 = 12;
const T_EVENTS: u8 = 13;
const T_POST_TEXT: u8 = 15;
const T_VALUES: u8 = 19;
const T_PAGES: u8 = 20;
const T_VISIBLE_AREA: u8 = 25;
const T_SELECTION_TEXT: u8 = 26;
const T_PAINT_PART: u8 = 31;
const T_EXPECT: u8 = 33;
const T_REVISION: u8 = 34;
const T_HELLO: u8 = 38;
const T_OK: u8 = 100;
const T_ERR: u8 = 101;

const READ_TIMEOUT: Duration = Duration::from_secs(60);

// vcl key codes used by the probe (see ely-lok view/input.rs).
const KEY_A: i64 = 512;
const KEY_HOME: i64 = 1028;
const KEY_BACKSPACE: i64 = 1283;
const MOD1: i64 = 0x2000;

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

fn pack_i64(buf: &mut Vec<u8>, value: i64) {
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
    fn i64(&mut self) -> io::Result<i64> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn str(&mut self) -> io::Result<String> {
        let len = u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize;
        String::from_utf8(self.take(len)?.to_vec())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "payload is no text"))
    }
    fn rest(&self) -> &'a [u8] {
        self.bytes.get(self.at..).unwrap_or(&[])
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

// SHA-256, std-only, so tile and file hashes can be checked with sha256sum.
const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let at = i * 4;
            *word = u32::from_be_bytes(chunk[at..at + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K256[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut hex = String::new();
    for word in h {
        hex.push_str(&format!("{word:08x}"));
    }
    hex
}


#[derive(Debug, Clone)]
struct EventSeen {
    doc_id: u64,
    revision: u64,
    seq: u64,
    generation: u64,
    all: bool,
    rect_count: usize,
    cursor: Option<(i64, i64, i64, i64)>,
    cursor_visible: bool,
    pointer: String,
    selection_count: usize,
}

fn skip_rects(u: &mut Unpack) -> io::Result<usize> {
    let count = u.u64()? as usize;
    for _ in 0..count {
        u.i64()?;
        u.i64()?;
        u.i64()?;
        u.i64()?;
    }
    Ok(count)
}

// Parses only the prefix of pack_events that the probe needs (cursor and
// selection rectangles); the rest of the batch is left untouched.
fn parse_event(body: &[u8]) -> io::Result<EventSeen> {
    let mut u = Unpack::new(body);
    let doc_id = u.u64()?;
    let revision = u.u64()?;
    let seq = u.u64()?;
    let generation = u.u64()?;
    let all = u.u64()? != 0;
    let rect_count = skip_rects(&mut u)?;
    let cursor_count = u.u64()? as usize;
    let mut cursor = None;
    for index in 0..cursor_count {
        let rect = (u.i64()?, u.i64()?, u.i64()?, u.i64()?);
        if index == 0 {
            cursor = Some(rect);
        }
    }
    let cursor_visible = u.u64()? != 0;
    let pointer = u.str()?;
    let selection_count = skip_rects(&mut u)?;
    Ok(EventSeen {
        doc_id,
        revision,
        seq,
        generation,
        all,
        rect_count,
        cursor,
        cursor_visible,
        pointer,
        selection_count,
    })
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
    last_event: Option<EventSeen>,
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
        "lok-vi-{}-{}",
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
        last_event: None,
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
                Err(e) => {
                    break Err(io::Error::new(
                        e.kind(),
                        format!("connect {}: {e}", path.display()),
                    ));
                }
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
        let stream = self
            .stream
            .as_mut()
            .ok_or_else(|| io::Error::other("not connected"))?;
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
            return err(format!(
                "worker said pid {pid}, child is {}",
                self.child.id()
            ));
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
        let stream = self
            .stream
            .as_mut()
            .ok_or_else(|| io::Error::other("not connected"))?;
        write_frame(stream, tag, id, payload)?;
        loop {
            match read_frame(stream)? {
                Some((T_EVENTS, _, body)) => {
                    self.events += 1;
                    if let Ok(seen) = parse_event(&body) {
                        self.last_event = Some(seen);
                    }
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

fn expect_ok(reply: Reply, what: &str) -> io::Result<Vec<u8>> {
    match reply {
        Reply::Ok(body) => Ok(body),
        Reply::Err(text) => err(format!("{what} refused: {text}")),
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

fn payload_save(doc_id: u64, url: &str, format: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_str(&mut buf, url);
    pack_str(&mut buf, format);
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

fn payload_paint_part(
    doc_id: u64,
    part: u64,
    master: bool,
    pw: u64,
    ph: u64,
) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_u64(&mut buf, part);
    pack_u64(&mut buf, u64::from(master));
    pack_u64(&mut buf, pw);
    pack_u64(&mut buf, ph);
    buf
}

fn payload_visible_area(
    doc_id: u64,
    (x, y, w, h): (i64, i64, i64, i64),
    (pixels, twips): (i64, i64),
) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    for value in [x, y, w, h, pixels, twips] {
        pack_i64(&mut buf, value);
    }
    buf
}

fn payload_mouse(
    doc_id: u64,
    kind: i64,
    x: i64,
    y: i64,
    count: i64,
    buttons: i64,
    modifiers: i64,
) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    for value in [kind, x, y, count, buttons, modifiers] {
        pack_i64(&mut buf, value);
    }
    buf
}

fn payload_key(doc_id: u64, char_code: i64, key_code: i64) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_i64(&mut buf, char_code);
    pack_i64(&mut buf, key_code);
    buf
}

fn payload_text(doc_id: u64, kind: i64, text: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_i64(&mut buf, kind);
    pack_str(&mut buf, text);
    buf
}

fn payload_values(doc_id: u64, command: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_str(&mut buf, command);
    buf
}

fn payload_expect(doc_id: u64, revision: u64) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_u64(&mut buf, revision);
    buf
}

fn parse_load(reply: &Reply) -> io::Result<(u64, u64)> {
    match reply {
        Reply::Ok(body) => {
            let mut u = Unpack::new(body);
            Ok((u.u64()?, u.u64()?))
        }
        Reply::Err(text) => err(format!("load refused: {text}")),
    }
}

#[derive(Debug, Clone)]
struct TileView {
    generation: u64,
    rtl: bool,
    pixels: Vec<u8>,
}

fn parse_tile(reply: &Reply, pw: u64, ph: u64) -> io::Result<TileView> {
    let body = match reply {
        Reply::Ok(body) => body,
        Reply::Err(text) => return err(format!("paint refused: {text}")),
    };
    let mut u = Unpack::new(body);
    let generation = u.u64()?;
    let rtl = u.u64()? != 0;
    let pixels = u.rest().to_vec();
    let want = (pw as usize)
        .checked_mul(ph as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| io::Error::other("tile size overflow"))?;
    if pixels.len() != want {
        return err(format!(
            "tile pixel bytes {} != expected {want} ({pw}x{ph})",
            pixels.len()
        ));
    }
    Ok(TileView {
        generation,
        rtl,
        pixels,
    })
}

struct TileStats {
    nonwhite: usize,
    dark: usize,
    light: usize,
    unique: usize,
    alpha255: usize,
    mean: [u64; 3],
    sha256: String,
}

fn tile_stats(pixels: &[u8]) -> TileStats {
    let mut nonwhite = 0usize;
    let mut dark = 0usize;
    let mut light = 0usize;
    let mut alpha255 = 0usize;
    let mut sums = [0u64; 3];
    let mut unique = HashSet::new();
    let mut count = 0u64;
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
        sums[0] += u64::from(b);
        sums[1] += u64::from(g);
        sums[2] += u64::from(r);
        unique.insert(u32::from_le_bytes([b, g, r, a]));
        count += 1;
    }
    let mean = if count == 0 {
        [0; 3]
    } else {
        [sums[0] / count, sums[1] / count, sums[2] / count]
    };
    TileStats {
        nonwhite,
        dark,
        light,
        unique: unique.len(),
        alpha255,
        mean,
        sha256: sha256(pixels),
    }
}

fn print_tile(
    label: &str,
    twips: (i64, i64, i64, i64),
    pixels: (u64, u64),
    tile: &TileView,
    ms: u128,
) -> TileStats {
    let stats = tile_stats(&tile.pixels);
    println!(
        "PAINT_TILE label={label} twips={},{},{},{} pixels={}x{} bytes={} generation={} rtl={} stride={} format=BGRA8888 nonwhite={} dark={} light={} unique_colors={} alpha255={} mean_bgr={}x{}x{} sha256={} ms={ms}",
        twips.0,
        twips.1,
        twips.2,
        twips.3,
        pixels.0,
        pixels.1,
        tile.pixels.len(),
        tile.generation,
        tile.rtl,
        pixels.0 as usize * 4,
        stats.nonwhite,
        stats.dark,
        stats.light,
        stats.unique,
        stats.alpha255,
        stats.mean[0],
        stats.mean[1],
        stats.mean[2],
        stats.sha256
    );
    stats
}

fn revision(case: &mut Case, doc_id: u64) -> io::Result<(u64, u64, u64, u64)> {
    let body = expect_ok(case.reply(T_REVISION, &payload_doc(doc_id))?, "REVISION")?;
    let mut u = Unpack::new(&body);
    Ok((u.u64()?, u.u64()?, u.u64()?, u.u64()?))
}

fn print_revision(label: &str, rev: (u64, u64, u64, u64), delta: Option<i64>) {
    match delta {
        Some(delta) => println!(
            "REVISION label={label} rev={} generation={} blind={} heard={} delta={delta}",
            rev.0, rev.1, rev.2, rev.3
        ),
        None => println!(
            "REVISION label={label} rev={} generation={} blind={} heard={}",
            rev.0, rev.1, rev.2, rev.3
        ),
    }
}

fn selection_text(case: &mut Case, doc_id: u64) -> io::Result<String> {
    let body = expect_ok(case.reply(T_SELECTION_TEXT, &payload_doc(doc_id))?, "SELECTION_TEXT")?;
    Unpack::new(&body).str()
}

fn wait_selection(
    case: &mut Case,
    doc_id: u64,
    want: impl Fn(&str) -> bool,
    timeout: Duration,
) -> io::Result<String> {
    let deadline = Instant::now() + timeout;
    loop {
        let text = selection_text(case, doc_id)?;
        if want(&text) || Instant::now() >= deadline {
            return Ok(text);
        }
        thread::sleep(Duration::from_millis(60));
    }
}

fn settle(case: &mut Case, doc_id: u64) -> io::Result<()> {
    thread::sleep(Duration::from_millis(80));
    for _ in 0..2 {
        let _ = revision(case, doc_id)?;
        thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn pump_event(
    case: &mut Case,
    doc_id: u64,
    after_seq: u64,
    timeout: Duration,
    pred: impl Fn(&EventSeen) -> bool,
) -> io::Result<Option<EventSeen>> {
    let deadline = Instant::now() + timeout;
    loop {
        // A cheap request drains any pushed EVENTS frames before its reply.
        let _ = revision(case, doc_id)?;
        if let Some(event) = case.last_event.as_ref()
            && event.doc_id == doc_id
            && event.seq > after_seq
            && pred(event)
        {
            return Ok(Some(event.clone()));
        }
        if Instant::now() >= deadline {
            return Ok(case
                .last_event
                .clone()
                .filter(|event| event.doc_id == doc_id && event.seq > after_seq));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn event_summary(event: Option<&EventSeen>) -> String {
    match event {
        Some(event) => format!(
            "revision={} seq={} gen={} cursor={:?} cursor_visible={} selection_rects={} rects={} all={} pointer={:?}",
            event.revision,
            event.seq,
            event.generation,
            event.cursor,
            event.cursor_visible,
            event.selection_count,
            event.rect_count,
            event.all,
            event.pointer
        ),
        None => "none".to_string(),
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
            return err(format!(
                "shutdown refused: {text}; exit {}",
                status_text(&status)
            ));
        }
    }
    let status = case.wait_exit(Duration::from_secs(15))?;
    Ok((reply_at, status))
}

fn view(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    input: &Path,
) -> io::Result<()> {
    let output = workdir.join("saved-view-input.docx");
    let flat_out = workdir.join("reopen-view-input.fodt");
    for path in [&output, &flat_out] {
        if path.exists() {
            fs::remove_file(path)?;
        }
    }
    let input_before = fs::read(input)?;
    println!(
        "INPUT path={} bytes={} sha256={}",
        input.display(),
        input_before.len(),
        sha256(&input_before)
    );
    let kernel_id = fs::read_to_string(install.join("ely-kernel-id"))?
        .trim()
        .to_string();
    let started = Instant::now();

    let mut case = spawn_case(workdir, "view", worker_bin, install)?;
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
    let build_ok = build.contains(EXPECTED_BUILD)
        && build.contains("\"ProductVersion\": \"26.2\"")
        && build.contains("\"ElyLogMark\": \"1\"");
    println!(
        "BUILD_ID_MS={} build_ok={build_ok} BUILD_ID_JSON={build}",
        t.elapsed().as_millis()
    );
    if !build_ok {
        return err(format!("unexpected version info: {build}"));
    }

    let t = Instant::now();
    let url = file_url_of(input);
    let (doc_id, kind) = parse_load(&case.reply(T_LOAD, &payload_load(&url))?)?;
    println!(
        "LOAD doc_id={doc_id} kind={kind} load_ms={} url={url}",
        t.elapsed().as_millis()
    );
    if kind != 0 {
        return err(format!("wanted text document, got kind {kind}"));
    }

    let t = Instant::now();
    let size_body = expect_ok(case.reply(T_DOC_SIZE, &payload_doc(doc_id))?, "DOC_SIZE")?;
    let mut su = Unpack::new(&size_body);
    let (width, height, scale_px, scale_twips) = (su.i64()?, su.i64()?, su.i64()?, su.i64()?);
    println!(
        "DOC_SIZE page_twips={width}x{height} client_scale={scale_px}x{scale_twips} docsize_ms={}",
        t.elapsed().as_millis()
    );

    let t = Instant::now();
    let pages_body = expect_ok(case.reply(T_PAGES, &payload_doc(doc_id))?, "PAGES")?;
    let pages_text = Unpack::new(&pages_body).str()?;
    println!(
        "PAGES bytes={} text={} pages_ms={}",
        pages_text.len(),
        clip(&pages_text, 200),
        t.elapsed().as_millis()
    );
    let first_page = pages_text
        .split(';')
        .find(|part| !part.trim().is_empty())
        .and_then(|part| {
            let nums: Vec<i64> = part
                .split(',')
                .filter_map(|n| n.trim().parse().ok())
                .collect();
            (nums.len() == 4).then(|| (nums[0], nums[1], nums[2], nums[3]))
        });
    println!("PAGE_RECT first={first_page:?}");

    let rev0 = revision(&mut case, doc_id)?;
    print_revision("initial", rev0, None);

    settle(&mut case, doc_id)?;
    println!("SETTLE label=after_load events_so_far={}", case.events);
    print_revision("after_load_settle", revision(&mut case, doc_id)?, Some(0));

    // --- Painting at 100% and 200% scales ---
    let page = first_page.unwrap_or((0, 0, width, height));
    println!("VISIBLE_AREA zoom=100% area={},{},{},{} scale=256x{TILE_TWIPS}", page.0, page.1, page.2, page.3);
    let t = Instant::now();
    expect_ok(
        case.reply(
            T_VISIBLE_AREA,
            &payload_visible_area(doc_id, page, (256, TILE_TWIPS as i64)),
        )?,
        "VISIBLE_AREA 100%",
    )?;
    println!("VISIBLE_AREA_REPLY zoom=100% ms={}", t.elapsed().as_millis());

    let t = Instant::now();
    let size_body = expect_ok(case.reply(T_DOC_SIZE, &payload_doc(doc_id))?, "DOC_SIZE")?;
    let mut su = Unpack::new(&size_body);
    let (w2, h2, spx, stw) = (su.i64()?, su.i64()?, su.i64()?, su.i64()?);
    println!(
        "DOC_SIZE_AFTER_VISIBLE zoom=100% page_twips={w2}x{h2} client_scale={spx}x{stw} ms={}",
        t.elapsed().as_millis()
    );
    if (spx, stw) != (256, TILE_TWIPS as i64) {
        return err(format!("client scale after VISIBLE_AREA is {spx}x{stw}"));
    }

    let twips = (0, 0, TILE_TWIPS as i64, TILE_TWIPS as i64);
    let t = Instant::now();
    let tile100 = parse_tile(
        &case.reply(T_PAINT_TILE, &payload_paint_tile(doc_id, twips, (256, 256)))?,
        256,
        256,
    )?;
    let ms100 = t.elapsed().as_millis();
    let stats100 = print_tile("zoom100_0_0", twips, (256, 256), &tile100, ms100);
    if tile100.pixels.iter().all(|b| *b == 0) || stats100.nonwhite == 0 {
        return err("zoom100 tile is empty (no non-white pixels)");
    }
    if stats100.dark == 0 || stats100.light == 0 {
        return err(format!(
            "zoom100 tile lacks ink/paper contrast: dark={} light={}",
            stats100.dark, stats100.light
        ));
    }

    let t = Instant::now();
    let tile100_repeat = parse_tile(
        &case.reply(T_PAINT_TILE, &payload_paint_tile(doc_id, twips, (256, 256)))?,
        256,
        256,
    )?;
    let ms_repeat = t.elapsed().as_millis();
    let stats_repeat = print_tile("zoom100_0_0_repeat", twips, (256, 256), &tile100_repeat, ms_repeat);
    let repeat_same = tile100.pixels == tile100_repeat.pixels
        && tile100.generation == tile100_repeat.generation
        && tile100.rtl == tile100_repeat.rtl;
    println!(
        "PAINT_TILE_REPEAT same_pixels={} same_generation={} same_rtl={} sha256={}",
        tile100.pixels == tile100_repeat.pixels,
        tile100.generation == tile100_repeat.generation,
        tile100.rtl == tile100_repeat.rtl,
        stats_repeat.sha256
    );
    if !repeat_same {
        return err("repeated paint of the same tile was not deterministic");
    }

    let adjacent_twips = (TILE_TWIPS as i64, 0, TILE_TWIPS as i64, TILE_TWIPS as i64);
    let t = Instant::now();
    let tile_adj = parse_tile(
        &case.reply(T_PAINT_TILE, &payload_paint_tile(doc_id, adjacent_twips, (256, 256)))?,
        256,
        256,
    )?;
    let ms_adj = t.elapsed().as_millis();
    let stats_adj = print_tile("zoom100_adjacent_3840_0", adjacent_twips, (256, 256), &tile_adj, ms_adj);
    let adjacent_differs = stats_adj.sha256 != stats100.sha256;
    println!(
        "PAINT_TILE_ADJACENT differs_from_origin={adjacent_differs} nonwhite={} sha256={}",
        stats_adj.nonwhite, stats_adj.sha256
    );
    if !adjacent_differs {
        return err("adjacent tile has the same pixels as the origin tile");
    }

    println!("VISIBLE_AREA zoom=200% area={},{},{},{} scale=512x{TILE_TWIPS}", page.0, page.1, page.2, page.3);
    let t = Instant::now();
    expect_ok(
        case.reply(
            T_VISIBLE_AREA,
            &payload_visible_area(doc_id, page, (512, TILE_TWIPS as i64)),
        )?,
        "VISIBLE_AREA 200%",
    )?;
    println!("VISIBLE_AREA_REPLY zoom=200% ms={}", t.elapsed().as_millis());

    let t = Instant::now();
    let size_body = expect_ok(case.reply(T_DOC_SIZE, &payload_doc(doc_id))?, "DOC_SIZE")?;
    let mut su = Unpack::new(&size_body);
    let (w3, h3, spx2, stw2) = (su.i64()?, su.i64()?, su.i64()?, su.i64()?);
    println!(
        "DOC_SIZE_AFTER_VISIBLE zoom=200% page_twips={w3}x{h3} client_scale={spx2}x{stw2} ms={}",
        t.elapsed().as_millis()
    );
    if (spx2, stw2) != (512, TILE_TWIPS as i64) {
        return err(format!("client scale after 200% VISIBLE_AREA is {spx2}x{stw2}"));
    }

    let t = Instant::now();
    let tile200 = parse_tile(
        &case.reply(T_PAINT_TILE, &payload_paint_tile(doc_id, twips, (512, 512)))?,
        512,
        512,
    )?;
    let ms200 = t.elapsed().as_millis();
    let stats200 = print_tile("zoom200_0_0", twips, (512, 512), &tile200, ms200);
    if stats200.dark == 0 || stats200.light == 0 {
        return err(format!(
            "zoom200 tile lacks ink/paper contrast: dark={} light={}",
            stats200.dark, stats200.light
        ));
    }
    println!(
        "TILE_SCALE_DIFFERS zoom100_sha256={} zoom200_sha256={} bytes_100={} bytes_200={} differs={}",
        stats100.sha256,
        stats200.sha256,
        tile100.pixels.len(),
        tile200.pixels.len(),
        stats100.sha256 != stats200.sha256
    );
    if stats100.sha256 == stats200.sha256 {
        return err("200% tile pixels equal 100% tile pixels");
    }

    let t = Instant::now();
    let tile200_repeat = parse_tile(
        &case.reply(T_PAINT_TILE, &payload_paint_tile(doc_id, twips, (512, 512)))?,
        512,
        512,
    )?;
    let repeat200_same = tile200.pixels == tile200_repeat.pixels
        && tile200.generation == tile200_repeat.generation;
    let stats200_repeat = tile_stats(&tile200_repeat.pixels);
    println!(
        "PAINT_TILE_REPEAT zoom=200% same_pixels={} same_generation={} sha256={} ms={}",
        tile200.pixels == tile200_repeat.pixels,
        tile200.generation == tile200_repeat.generation,
        stats200_repeat.sha256,
        t.elapsed().as_millis()
    );
    if !repeat200_same {
        return err("repeated 200% paint was not deterministic");
    }

    // PAINT_PART is part/slide oriented; record what a Writer doc does with part 0.
    let t = Instant::now();
    let part_reply = case.reply(T_PAINT_PART, &payload_paint_part(doc_id, 0, false, 256, 256))?;
    let part_ms = t.elapsed().as_millis();
    match &part_reply {
        Reply::Ok(body) => {
            let stats = tile_stats(body);
            println!(
                "PAINT_PART label=docx_part0 part=0 master=false pixels=256x256 bytes={} expected_bytes={} format=BGRA8888 nonwhite={} dark={} light={} sha256={} ms={part_ms}",
                body.len(),
                256 * 256 * 4,
                stats.nonwhite,
                stats.dark,
                stats.light,
                stats.sha256
            );
            if body.len() != 256 * 256 * 4 {
                return err(format!("PAINT_PART docx part0 bytes {}", body.len()));
            }
        }
        Reply::Err(text) => {
            println!(
                "PAINT_PART label=docx_part0 part=0 master=false refused={:?} ms={part_ms}",
                clip(text, 200)
            );
        }
    }

    let rev_after_paint = revision(&mut case, doc_id)?;
    print_revision(
        "after_paint",
        rev_after_paint,
        Some(rev_after_paint.0 as i64 - rev0.0 as i64),
    );
    if rev_after_paint.0 != rev0.0 {
        return err("painting/visible-area changed the document revision");
    }

    // --- EXPECT / VALUES reads ---
    let t = Instant::now();
    let current_rev = rev_after_paint.0;
    expect_ok(
        case.reply(T_EXPECT, &payload_expect(doc_id, current_rev))?,
        "EXPECT current",
    )?;
    println!("EXPECT current_rev={current_rev} reply=ok ms={}", t.elapsed().as_millis());
    let t = Instant::now();
    let stale = case.reply(T_EXPECT, &payload_expect(doc_id, current_rev + 1))?;
    println!(
        "EXPECT stale_rev={} reply={} ms={}",
        current_rev + 1,
        request_text(&stale),
        t.elapsed().as_millis()
    );
    if !matches!(&stale, Reply::Err(text) if text.starts_with("stale: ") && text.contains("is at")) {
        return err(format!("EXPECT stale gave {stale:?}"));
    }

    let t = Instant::now();
    let wc_body = expect_ok(
        case.reply(T_VALUES, &payload_values(doc_id, ".uno:WordCount"))?,
        "VALUES WordCount",
    )?;
    let wc_before = Unpack::new(&wc_body).str()?;
    println!(
        "VALUES label=wordcount_before command=\".uno:WordCount\" ok={} ms={}",
        clip(&wc_before, 260),
        t.elapsed().as_millis()
    );

    let invalid_values = case.reply(T_VALUES, &payload_values(doc_id, "not.a.command"))?;
    println!(
        "VALUES label=invalid command=\"not.a.command\" reply={}",
        request_text(&invalid_values)
    );
    if !matches!(&invalid_values, Reply::Err(text) if text.contains("not a readable list")) {
        return err(format!("VALUES invalid gave {invalid_values:?}"));
    }

    // --- Input: mouse click, selection, keys, wire IME, editing ---
    let sel0 = selection_text(&mut case, doc_id)?;
    println!("SELECTION_TEXT label=initial bytes={} text={:?}", sel0.len(), sel0);

    let base_seq = case.last_event.as_ref().map_or(0, |event| event.seq);
    let rev_before = revision(&mut case, doc_id)?.0;
    let t = Instant::now();
    for kind in [0i64, 1i64] {
        expect_ok(
            case.reply(
                T_POST_MOUSE,
                &payload_mouse(doc_id, kind, 1600, 1560, 1, 1, 0),
            )?,
            "POST_MOUSE body click",
        )?;
    }
    let click_ms = t.elapsed().as_millis();
    settle(&mut case, doc_id)?;
    let rev_after_click = revision(&mut case, doc_id)?;
    println!(
        "INPUT label=mouse_body_click at=(1600,1560) kinds=0,1 rev_before={rev_before} rev_after={} delta={} ms={click_ms}",
        rev_after_click.0,
        rev_after_click.0 as i64 - rev_before as i64
    );
    if rev_after_click.0 <= rev_before {
        return err("POST_MOUSE click did not bump REVISION");
    }
    let click_event = pump_event(
        &mut case,
        doc_id,
        base_seq,
        Duration::from_secs(2),
        |event| event.cursor.is_some(),
    )?;
    println!(
        "EVENTS label=after_click events_skipped={} last={}",
        case.events,
        event_summary(click_event.as_ref())
    );
    let sel_click = selection_text(&mut case, doc_id)?;
    println!(
        "SELECTION_TEXT label=after_body_click bytes={} text={:?}",
        sel_click.len(),
        clip(&sel_click, 120)
    );

    // A click in the left margin selects the line under the caret. Derive y
    // from the cursor rectangle the kernel reported for the body click.
    let (margin_x, margin_y) = match click_event.as_ref().and_then(|event| event.cursor) {
        Some((_, y, _, h)) => (page.0 + 500, y + h / 2),
        None => (page.0 + 500, 1858),
    };
    let rev_before_margin = revision(&mut case, doc_id)?.0;
    let t = Instant::now();
    for kind in [0i64, 1i64] {
        expect_ok(
            case.reply(
                T_POST_MOUSE,
                &payload_mouse(doc_id, kind, margin_x, margin_y, 1, 1, 0),
            )?,
            "POST_MOUSE margin click",
        )?;
    }
    let margin_ms = t.elapsed().as_millis();
    let sel_margin = wait_selection(
        &mut case,
        doc_id,
        |text| text.contains("Detail 1.1"),
        Duration::from_secs(3),
    )?;
    let rev_after_margin = revision(&mut case, doc_id)?;
    println!(
        "INPUT label=mouse_margin_click at=({margin_x},{margin_y}) kinds=0,1 rev_before={rev_before_margin} rev_after={} delta={} ms={margin_ms}",
        rev_after_margin.0,
        rev_after_margin.0 as i64 - rev_before_margin as i64
    );
    println!(
        "SELECTION_TEXT label=after_margin_click bytes={} text={:?} contains_first_line={}",
        sel_margin.len(),
        clip(&sel_margin, 160),
        sel_margin.contains("Detail 1.1")
    );
    if !sel_margin.contains("Detail 1.1") {
        println!(
            "SELECTION_TEXT_NOTE margin click did not select the line; text={:?}",
            clip(&sel_margin, 160)
        );
    }

    // Ctrl+A selects the whole text document (KEY_A | MOD1).
    let rev_before_select = revision(&mut case, doc_id)?.0;
    let t = Instant::now();
    expect_ok(
        case.reply(T_POST_KEY, &payload_key(doc_id, 0, MOD1 | KEY_A))?,
        "POST_KEY Ctrl+A",
    )?;
    let select_ms = t.elapsed().as_millis();
    let sel_all = wait_selection(
        &mut case,
        doc_id,
        |text| text.contains("Detail 1.1") && text.contains("tail keep"),
        Duration::from_secs(3),
    )?;
    let rev_after_select = revision(&mut case, doc_id)?;
    let all_ok = sel_all.contains("Detail 1.1") && sel_all.contains("tail keep");
    println!(
        "INPUT label=key_ctrl_a char_code=0 key_code={} rev_before={rev_before_select} rev_after={} delta={} ms={select_ms}",
        MOD1 | KEY_A,
        rev_after_select.0,
        rev_after_select.0 as i64 - rev_before_select as i64
    );
    println!(
        "SELECTION_TEXT label=after_ctrl_a bytes={} text={:?} contains_first={} contains_tail={}",
        sel_all.len(),
        clip(&sel_all, 200),
        sel_all.contains("Detail 1.1"),
        sel_all.contains("tail keep")
    );
    if !all_ok {
        return err(format!("Ctrl+A SELECTION_TEXT did not contain both paragraphs: {sel_all:?}"));
    }

    // Collapse the selection and move the caret to the document start.
    let t = Instant::now();
    expect_ok(
        case.reply(T_POST_KEY, &payload_key(doc_id, 0, MOD1 | KEY_HOME))?,
        "POST_KEY Ctrl+Home",
    )?;
    let home_ms = t.elapsed().as_millis();
    let sel_home = wait_selection(&mut case, doc_id, |text| text.is_empty(), Duration::from_secs(3))?;
    let rev_after_home = revision(&mut case, doc_id)?;
    println!(
        "INPUT label=key_ctrl_home char_code=0 key_code={} rev_after={} ms={home_ms} selection_bytes_after={} selection_empty={}",
        MOD1 | KEY_HOME,
        rev_after_home.0,
        sel_home.len(),
        sel_home.is_empty()
    );

    // Wire-level IME composition: 0 = composing (update/cancel with empty),
    // 2 = commit (empty string ends the composition). This is the protocol
    // path, not an OS input-method test.
    let rev_before_ime = revision(&mut case, doc_id)?.0;
    let t = Instant::now();
    for (kind, text) in [(0i64, "ni"), (0, ""), (2, "")] {
        expect_ok(
            case.reply(T_POST_TEXT, &payload_text(doc_id, kind, text))?,
            "POST_TEXT cancel composition",
        )?;
    }
    let ime_cancel_ms = t.elapsed().as_millis();
    settle(&mut case, doc_id)?;
    let rev_after_cancel = revision(&mut case, doc_id)?;
    println!(
        "INPUT label=post_text_cancel sequence=compose(ni),compose(\"\"),commit(\"\") rev_before={rev_before_ime} rev_after={} delta={} ms={ime_cancel_ms}",
        rev_after_cancel.0,
        rev_after_cancel.0 as i64 - rev_before_ime as i64
    );

    let rev_before_compose = revision(&mut case, doc_id)?.0;
    let t = Instant::now();
    for (kind, text) in [(0i64, "n"), (0, "ni"), (0, "你"), (2, "")] {
        expect_ok(
            case.reply(T_POST_TEXT, &payload_text(doc_id, kind, text))?,
            "POST_TEXT compose/commit",
        )?;
    }
    let compose_ms = t.elapsed().as_millis();
    settle(&mut case, doc_id)?;
    let rev_after_compose = revision(&mut case, doc_id)?;
    println!(
        "INPUT label=post_text_compose_commit sequence=compose(n),compose(ni),compose(你),commit(\"\") rev_before={rev_before_compose} rev_after={} delta={} ms={compose_ms}",
        rev_after_compose.0,
        rev_after_compose.0 as i64 - rev_before_compose as i64
    );

    // POST_KEY types text via char_code; Backspace removes the last character.
    let rev_before_keys = revision(&mut case, doc_id)?.0;
    let t = Instant::now();
    for (char_code, key_code) in [('X' as i64, 0i64), ('Y' as i64, 0i64), (0, KEY_BACKSPACE)] {
        expect_ok(
            case.reply(T_POST_KEY, &payload_key(doc_id, char_code, key_code))?,
            "POST_KEY edit",
        )?;
    }
    let keys_ms = t.elapsed().as_millis();
    settle(&mut case, doc_id)?;
    let rev_after_keys = revision(&mut case, doc_id)?;
    println!(
        "INPUT label=post_key_type_X_Y_backspace chars=X,Y key_codes=0,0,{KEY_BACKSPACE} rev_before={rev_before_keys} rev_after={} delta={} ms={keys_ms}",
        rev_after_keys.0,
        rev_after_keys.0 as i64 - rev_before_keys as i64
    );
    if rev_after_keys.0 <= rev_after_compose.0 {
        return err("POST_KEY typing did not bump REVISION");
    }

    let sel_after_keys = selection_text(&mut case, doc_id)?;
    println!(
        "SELECTION_TEXT label=after_edits bytes={} text={:?}",
        sel_after_keys.len(),
        clip(&sel_after_keys, 120)
    );

    let wc_body = expect_ok(
        case.reply(T_VALUES, &payload_values(doc_id, ".uno:WordCount"))?,
        "VALUES WordCount after",
    )?;
    let wc_after = Unpack::new(&wc_body).str()?;
    println!(
        "VALUES label=wordcount_after command=\".uno:WordCount\" ok={} ms={}",
        clip(&wc_after, 260),
        t.elapsed().as_millis()
    );

    // --- Save, close, shutdown, reopen ---
    let t = Instant::now();
    let out_url = file_url_of(&output);
    expect_ok(
        case.reply(T_SAVE_AS, &payload_save(doc_id, &out_url, "docx"))?,
        "SAVE_AS docx",
    )?;
    let save_ms = t.elapsed().as_millis();
    let saved = fs::read(&output)?;
    println!(
        "SAVE path={} bytes={} magic_pk0304={} sha256={} save_ms={save_ms}",
        output.display(),
        saved.len(),
        saved.starts_with(b"PK\x03\x04"),
        sha256(&saved)
    );
    if saved.is_empty() || !saved.starts_with(b"PK\x03\x04") {
        return err("saved docx is not a non-empty ZIP package");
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
        return err("view worker did not shut down and clean up");
    }

    let input_after = fs::read(input)?;
    let untouched = input_after == input_before;
    println!(
        "INPUT_UNTOUCHED={untouched} bytes_before={} bytes_after={} sha256_after={}",
        input_before.len(),
        input_after.len(),
        sha256(&input_after)
    );
    if !untouched {
        return err("original fixture changed during the probe");
    }

    let mut verify = spawn_case(workdir, "view_reopen", worker_bin, install)?;
    if !verify.ready_ok() {
        return err("reopen worker did not listen");
    }
    let (_, _) = verify.hello_ok(&kernel_id)?;
    let (rid, rkind) = parse_load(&verify.reply(T_LOAD, &payload_load(&out_url))?)?;
    println!("REOPEN_LOAD doc_id={rid} kind={rkind}");
    if rkind != 0 {
        return err(format!("reopen kind {rkind}, wanted 0"));
    }
    let sel0 = selection_text(&mut verify, rid)?;
    println!(
        "REOPEN_SELECTION_INITIAL bytes={} text={:?}",
        sel0.len(),
        clip(&sel0, 80)
    );
    expect_ok(
        verify.reply(T_POST_KEY, &payload_key(rid, 0, MOD1 | KEY_A))?,
        "reopen Ctrl+A",
    )?;
    let reopened_sel = wait_selection(
        &mut verify,
        rid,
        |text| text.contains("Detail 1.1") && text.contains("tail keep"),
        Duration::from_secs(3),
    )?;
    let expect_composed = reopened_sel.contains("你XDetail 1.1");
    let expect_tail = reopened_sel.contains("tail keep");
    println!(
        "REOPEN_SELECTION_TEXT bytes={} text={:?} contains_yi_x={expect_composed} contains_tail={expect_tail} contains_deleted_y={}",
        reopened_sel.len(),
        clip(&reopened_sel, 200),
        reopened_sel.contains("你XY")
    );
    if !expect_composed || !expect_tail || reopened_sel.contains("你XY") {
        return err(format!(
            "reopened selection text lacks expected edit: {:?}",
            clip(&reopened_sel, 200)
        ));
    }

    let t = Instant::now();
    let flat_url = file_url_of(&flat_out);
    expect_ok(
        verify.reply(T_SAVE_AS, &payload_save(rid, &flat_url, "fodt"))?,
        "reopen SAVE_AS fodt",
    )?;
    let flat_text = fs::read_to_string(&flat_out)?;
    let flat_has_mark = flat_text.contains("你XDetail 1.1") && flat_text.contains("tail keep");
    println!(
        "REOPEN_FODT path={} bytes={} contains_expected={flat_has_mark} ms={}",
        flat_out.display(),
        flat_text.len(),
        t.elapsed().as_millis()
    );
    if !flat_has_mark {
        return err("reopened flat XML lacks expected edited text");
    }
    expect_ok(verify.reply(T_CLOSE_DOC, &payload_doc(rid))?, "reopen CLOSE_DOC")?;
    let (_, vstatus) = shutdown_case(&mut verify)?;
    let vsock = verify.socket_path().exists();
    let vtemp = verify.temp.exists();
    println!(
        "REOPEN_SHUTDOWN status={} socket_exists={vsock} temp_exists={vtemp}",
        status_text(&vstatus)
    );
    if !vstatus.success() || vsock || vtemp {
        return err("reopen worker did not shut down cleanly");
    }

    println!(
        "IME_BOUNDARY wire_preedit_commit_tested=true native_gtk_ime=false note=\"POST_TEXT kind=0 composing and kind=2 commit exercised on the wire; native OS IME (GTK input-method / Wayland text-input) needs a separate GTK/input-method harness and is not proven; no fake IME was synthesized\""
    );
    println!(
        "NOT_PROVEN NKO-005_tile_view_protocol_only=true NKO-006_input_ime_protocol_only=true NKO-003=false NKO-120=false"
    );
    println!(
        "REMAINING_BLOCKERS NKO-005=\"direct PAINT_TILE/PAINT_PART protocol only; no production tile view, scroll/hit-test lifecycle or per-platform Wayland/X11/Windows/macOS view matrix\" NKO-006=\"wire POST_MOUSE/POST_KEY/POST_TEXT only; native GTK/Wayland input-method preedit/commit/cancel and clipboard integration not proven; no fake IME\" NKO-116=\"production LOK/view wiring waits on NKO-120 worker isolation qualification plus NKO-005/006; not started\""
    );
    println!(
        "VIEW_INPUT_OK total_ms={} workdir={}",
        started.elapsed().as_millis(),
        workdir.display()
    );
    Ok(())
}

struct Negatives {
    passed: usize,
    total: usize,
}

impl Negatives {
    fn record(&mut self, ok: bool) {
        self.total += 1;
        if ok {
            self.passed += 1;
        }
    }
}

fn negative_case(
    label: &str,
    ok: bool,
    detail: String,
    out: &mut Negatives,
) {
    println!("CASE {label} pass={ok} {detail}");
    out.record(ok);
}

fn negatives(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    input: &Path,
) -> io::Result<()> {
    let input_before = fs::read(input)?;
    let input_hash = sha256(&input_before);
    println!(
        "NEGATIVES_INPUT path={} bytes={} sha256={input_hash}",
        input.display(),
        input_before.len()
    );
    let kernel_id = fs::read_to_string(install.join("ely-kernel-id"))?
        .trim()
        .to_string();
    let mut out = Negatives { passed: 0, total: 0 };

    // Session 1: paint before load, malformed inputs, bad geometry, pipelining.
    let started = Instant::now();
    let mut case = spawn_case(workdir, "negatives_s1", worker_bin, install)?;
    println!(
        "SPAWN session=1 ready_ok={} spawn_ms={}",
        case.ready_ok(),
        started.elapsed().as_millis()
    );
    if !case.ready_ok() {
        return err("negatives session 1 did not listen");
    }
    let (pid, hello_ms) = case.hello_ok(&kernel_id)?;
    println!("HANDSHAKE session=1 pid={pid} handshake_ms={}", hello_ms.as_millis());
    let build_ok = matches!(
        case.reply(T_BUILD_ID, &[])?,
        Reply::Ok(body) if Unpack::new(&body).str().is_ok_and(|s| s.contains(EXPECTED_BUILD))
    );
    negative_case(
        "build_id_session1",
        build_ok,
        format!("build_ok={build_ok}"),
        &mut out,
    );

    // Paint before any LOAD.
    let reply = case.reply(
        T_PAINT_TILE,
        &payload_paint_tile(1, (0, 0, TILE_TWIPS as i64, TILE_TWIPS as i64), (64, 64)),
    )?;
    let ok = matches!(&reply, Reply::Err(text) if text.contains("no such document"));
    negative_case(
        "paint_before_load",
        ok,
        format!("reply={:?}", request_text(&reply)),
        &mut out,
    );
    let reply = case.reply(
        T_VISIBLE_AREA,
        &payload_visible_area(1, (0, 0, 12000, 16000), (256, TILE_TWIPS as i64)),
    )?;
    let ok = matches!(&reply, Reply::Err(text) if text.contains("no such document"));
    negative_case(
        "visible_area_before_load",
        ok,
        format!("reply={:?}", request_text(&reply)),
        &mut out,
    );
    let reply = case.reply(T_PAINT_PART, &payload_paint_part(1, 0, false, 64, 64))?;
    let ok = matches!(&reply, Reply::Err(text) if text.contains("no such document"));
    negative_case(
        "paint_part_before_load",
        ok,
        format!("reply={:?}", request_text(&reply)),
        &mut out,
    );
    let alive = matches!(
        case.reply(T_BUILD_ID, &[])?,
        Reply::Ok(body) if Unpack::new(&body).str().is_ok_and(|s| s.contains(EXPECTED_BUILD))
    );
    negative_case(
        "build_id_after_before_load_errors",
        alive,
        format!("alive={alive}"),
        &mut out,
    );

    // Malformed request payloads before a document is loaded; worker must live.
    let reply = case.reply(T_POST_KEY, &[0u8; 4])?;
    let ok = matches!(&reply, Reply::Err(text) if text.contains("a short frame"));
    negative_case(
        "malformed_short_post_key",
        ok,
        format!("reply={:?}", request_text(&reply)),
        &mut out,
    );
    let reply = case.reply(T_PAINT_TILE, &[0u8; 3])?;
    let ok = matches!(&reply, Reply::Err(text) if text.contains("a short frame"));
    negative_case(
        "malformed_short_paint_tile",
        ok,
        format!("reply={:?}", request_text(&reply)),
        &mut out,
    );
    let alive = matches!(
        case.reply(T_BUILD_ID, &[])?,
        Reply::Ok(body) if Unpack::new(&body).str().is_ok_and(|s| s.contains(EXPECTED_BUILD))
    );
    negative_case(
        "build_id_after_malformed_frames",
        alive,
        format!("alive={alive}"),
        &mut out,
    );

    // Load a real document for the rest of the negative cases.
    let url = file_url_of(input);
    let (doc_id, kind) = parse_load(&case.reply(T_LOAD, &payload_load(&url))?)?;
    println!("LOAD session=1 doc_id={doc_id} kind={kind}");

    // Invalid geometry and oversize tile.
    let bad_geometries: [(&str, (i64, i64, i64, i64), (i64, i64)); 4] = [
        ("zero_width", (0, 0, 0, 960), (64, 64)),
        ("negative_width", (0, 0, -15, 960), (64, 64)),
        ("zero_pixels", (0, 0, 960, 960), (0, 64)),
        ("oversize_pixels", (0, 0, 960, 960), (4097, 4096)),
    ];
    for (label, rect, px) in bad_geometries {
        let reply = case.reply(T_PAINT_TILE, &payload_paint_tile(doc_id, rect, px))?;
        let ok = matches!(&reply, Reply::Err(text) if text.contains("bad tile geometry"));
        negative_case(
            &format!("paint_tile_{label}"),
            ok,
            format!("reply={:?}", request_text(&reply)),
            &mut out,
        );
    }
    let reply = case.reply(T_PAINT_PART, &payload_paint_part(doc_id, 99, false, 64, 64))?;
    let ok = matches!(&reply, Reply::Err(text) if text.contains("no such part"));
    negative_case(
        "paint_part_bad_part",
        ok,
        format!("reply={:?}", request_text(&reply)),
        &mut out,
    );

    // Invalid input shapes: observe REVISION before/after too (failed requests
    // are bumped by revision::bump before dispatch validation).
    let cases: [(&str, u8, Vec<u8>, &str); 5] = [
        (
            "bad_mouse_kind",
            T_POST_MOUSE,
            payload_mouse(doc_id, 9, 0, 0, 1, 1, 0),
            "bad mouse event",
        ),
        (
            "bad_text_kind",
            T_POST_TEXT,
            payload_text(doc_id, 1, "x"),
            "bad text event",
        ),
        (
            "bad_text_utf8",
            T_POST_TEXT,
            {
                let mut buf = Vec::new();
                pack_u64(&mut buf, doc_id);
                pack_i64(&mut buf, 2);
                buf.extend_from_slice(&2u32.to_le_bytes());
                buf.extend_from_slice(&[0xff, 0xfe]);
                buf
            },
            "payload is no text",
        ),
        (
            "closing_key_ctrl_w",
            T_POST_KEY,
            payload_key(doc_id, 0, MOD1 | 534),
            "closes the kernel's frame",
        ),
        (
            "malformed_short_mouse",
            T_POST_MOUSE,
            {
                let mut buf = Vec::new();
                pack_u64(&mut buf, doc_id);
                buf.extend_from_slice(&[0u8; 3]);
                buf
            },
            "a short frame",
        ),
    ];
    for (label, tag, payload, needle) in cases {
        let before = revision(&mut case, doc_id)?.0;
        let reply = case.reply(tag, &payload)?;
        let after = revision(&mut case, doc_id)?.0;
        let ok = matches!(&reply, Reply::Err(text) if text.contains(needle));
        negative_case(
            label,
            ok,
            format!(
                "reply={:?} rev_before={before} rev_after={after} rev_delta={}",
                request_text(&reply),
                after as i64 - before as i64
            ),
            &mut out,
        );
        if after < before {
            return err("revision moved backwards");
        }
    }
    let alive = matches!(
        case.reply(T_DOC_SIZE, &payload_doc(doc_id))?,
        Reply::Ok(body) if body.len() == 32
    );
    negative_case(
        "doc_size_after_bad_inputs",
        alive,
        format!("alive={alive}"),
        &mut out,
    );

    // A valid tile still paints after the rejected ones.
    let t = Instant::now();
    let tile = parse_tile(
        &case.reply(
            T_PAINT_TILE,
            &payload_paint_tile(doc_id, (0, 0, TILE_TWIPS as i64, TILE_TWIPS as i64), (64, 64)),
        )?,
        64,
        64,
    )?;
    let stats = tile_stats(&tile.pixels);
    let ok = stats.nonwhite > 0 && stats.dark > 0 && stats.light > 0;
    negative_case(
        "valid_tile_after_rejections",
        ok,
        format!(
            "bytes={} nonwhite={} dark={} light={} sha256={} ms={}",
            tile.pixels.len(),
            stats.nonwhite,
            stats.dark,
            stats.light,
            stats.sha256,
            t.elapsed().as_millis()
        ),
        &mut out,
    );

    // EXPECT current succeeds and stale refuses; worker survives.
    let cur = revision(&mut case, doc_id)?.0;
    let ok_reply = case.reply(T_EXPECT, &payload_expect(doc_id, cur))?;
    let ok = matches!(ok_reply, Reply::Ok(_));
    negative_case("expect_current_ok", ok, format!("reply={:?}", request_text(&ok_reply)), &mut out);
    let stale_reply = case.reply(T_EXPECT, &payload_expect(doc_id, cur + 1))?;
    let ok = matches!(&stale_reply, Reply::Err(text) if text.starts_with("stale: "));
    negative_case("expect_stale_refused", ok, format!("reply={:?}", request_text(&stale_reply)), &mut out);

    // Invalid VALUES command.
    let vals = case.reply(T_VALUES, &payload_values(doc_id, "not.a.command"))?;
    let ok = matches!(&vals, Reply::Err(text) if text.contains("not a readable list"));
    negative_case("values_invalid_refused", ok, format!("reply={:?}", request_text(&vals)), &mut out);

    // Pipelined reads: two requests in flight before reading answers.
    let id1 = case.next_id + 1;
    let id2 = case.next_id + 2;
    let p1 = payload_paint_tile(doc_id, (0, 0, TILE_TWIPS as i64, TILE_TWIPS as i64), (64, 64));
    let p2 = payload_doc(doc_id);
    let t = Instant::now();
    {
        let stream = case.stream.as_mut().ok_or_else(|| io::Error::other("not connected"))?;
        write_frame(stream, T_PAINT_TILE, id1, &p1)?;
        write_frame(stream, T_REVISION, id2, &p2)?;
    }
    let mut got: Vec<(u64, u8, Vec<u8>)> = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while got.len() < 2 && Instant::now() < deadline {
        match read_frame(case.stream.as_mut().expect("connected"))? {
            Some((T_EVENTS, _, body)) => {
                case.events += 1;
                if let Ok(seen) = parse_event(&body) {
                    case.last_event = Some(seen);
                }
            }
            Some((tag, id, body)) => got.push((id, tag, body)),
            None => return err("worker closed during pipelined reads"),
        }
    }
    case.next_id = id2;
    let first = got.iter().find(|(id, _, _)| *id == id1);
    let second = got.iter().find(|(id, _, _)| *id == id2);
    let first_ok = first.is_some_and(|(_, tag, body)| *tag == T_OK && body.len() == 16 + 64 * 64 * 4);
    let second_ok = second.is_some_and(|(_, tag, body)| {
        *tag == T_OK && Unpack::new(body).u64().is_ok()
    });
    negative_case(
        "pipelined_two_outstanding_requests",
        got.len() == 2 && first_ok && second_ok,
        format!(
            "replies={} ids={:?} first_ok={first_ok} second_ok={second_ok} ms={}",
            got.len(),
            got.iter().map(|(id, tag, _)| (*id, *tag)).collect::<Vec<_>>(),
            t.elapsed().as_millis()
        ),
        &mut out,
    );
    // Drain the revision reply content for the record.
    if let Some((_, _, body)) = second {
        let mut u = Unpack::new(body);
        if let (Ok(rev), Ok(generation), Ok(blind), Ok(heard)) =
            (u.u64(), u.u64(), u.u64(), u.u64())
        {
            println!(
                "PIPELINED_REVISION rev={rev} generation={generation} blind={blind} heard={heard}"
            );
        }
    }

    // Shutdown session 1 and verify cleanup.
    let (reply_at, status) = shutdown_case(&mut case)?;
    let s1_sock = case.socket_path().exists();
    let s1_temp = case.temp.exists();
    let s1_ok = status.success() && !s1_sock && !s1_temp;
    println!(
        "SHUTDOWN session=1 reply_ms={} status={} socket_exists={s1_sock} temp_exists={s1_temp} events_skipped={}",
        reply_at.as_millis(),
        status_text(&status),
        case.events
    );
    negative_case("session1_clean_shutdown", s1_ok, format!("status={}", status_text(&status)), &mut out);

    // Session 2: sequential fresh worker, load and paint again.
    let t = Instant::now();
    let mut case2 = spawn_case(workdir, "negatives_s2", worker_bin, install)?;
    let (pid2, _) = case2.hello_ok(&kernel_id)?;
    let (doc2, kind2) = parse_load(&case2.reply(T_LOAD, &payload_load(&url))?)?;
    let tile2 = parse_tile(
        &case2.reply(
            T_PAINT_TILE,
            &payload_paint_tile(doc2, (0, 0, TILE_TWIPS as i64, TILE_TWIPS as i64), (64, 64)),
        )?,
        64,
        64,
    )?;
    let stats2 = tile_stats(&tile2.pixels);
    let s2_ok = kind2 == 0 && stats2.nonwhite > 0 && stats2.dark > 0 && stats2.light > 0;
    println!(
        "SESSION2 pid={pid2} doc_id={doc2} kind={kind2} tile_bytes={} nonwhite={} dark={} light={} sha256={} ms={}",
        tile2.pixels.len(),
        stats2.nonwhite,
        stats2.dark,
        stats2.light,
        stats2.sha256,
        t.elapsed().as_millis()
    );
    negative_case("session2_load_and_paint", s2_ok, format!("kind={kind2}"), &mut out);
    expect_ok(case2.reply(T_CLOSE_DOC, &payload_doc(doc2))?, "session2 CLOSE_DOC")?;
    let (_, status2) = shutdown_case(&mut case2)?;
    let s2_sock = case2.socket_path().exists();
    let s2_temp = case2.temp.exists();
    let s2_shutdown_ok = status2.success() && !s2_sock && !s2_temp;
    println!(
        "SHUTDOWN session=2 status={} socket_exists={s2_sock} temp_exists={s2_temp}",
        status_text(&status2)
    );
    negative_case(
        "session2_clean_shutdown",
        s2_shutdown_ok,
        format!("status={}", status_text(&status2)),
        &mut out,
    );

    // Leftover socket/temp scan under the workdir sessions.
    let mut leftovers = Vec::new();
    for name in ["negatives_s1", "negatives_s2"] {
        let root = workdir.join(name);
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            if !dir.exists() {
                continue;
            }
            for entry in fs::read_dir(&dir)? {
                let entry = entry?;
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|ext| ext == "sock") {
                    leftovers.push(path);
                }
            }
        }
    }
    let sockets_clean = leftovers.is_empty();
    negative_case(
        "no_leftover_sockets",
        sockets_clean,
        format!("sockets={}", leftovers.len()),
        &mut out,
    );
    let temp_left = workdir.join("negatives_s1").join("profile/tmp").exists()
        && fs::read_dir(workdir.join("negatives_s1").join("profile/tmp"))?
            .next()
            .is_some();
    let temp_left2 = workdir.join("negatives_s2").join("profile/tmp").exists()
        && fs::read_dir(workdir.join("negatives_s2").join("profile/tmp"))?
            .next()
            .is_some();
    negative_case(
        "no_leftover_temp_dirs",
        !temp_left && !temp_left2,
        format!("temp_left_s1={temp_left} temp_left_s2={temp_left2}"),
        &mut out,
    );

    let input_after = fs::read(input)?;
    let untouched = input_after == input_before;
    println!(
        "INPUT_UNTOUCHED={untouched} sha256_before={input_hash} sha256_after={}",
        sha256(&input_after)
    );
    negative_case("original_fixture_unchanged", untouched, "sha256 compared".into(), &mut out);

    println!(
        "IME_BOUNDARY wire_preedit_commit_tested=false native_gtk_ime=false note=\"negatives do not exercise IME; native OS input-method integration requires a separate GTK/input-method harness and is not proven\""
    );
    println!(
        "REMAINING_BLOCKERS NKO-005=\"negative paint/geometry checks only; production tile view/scroll/hit-test and per-platform matrix remain open\" NKO-006=\"no native GTK/Wayland input-method or clipboard test here; wire-level input only\" NKO-116=\"production LOK/view wiring waits on NKO-120 worker isolation qualification; not started\""
    );
    println!("NEGATIVES_OK {}/{}", out.passed, out.total);
    if out.passed != out.total {
        return err(format!("negative probe failures: {}/{}", out.total - out.passed, out.total));
    }
    Ok(())
}

fn usage() -> io::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [mode, worker, install, workdir, input] if mode == "view" => {
            fs::create_dir_all(Path::new(workdir))?;
            view(
                Path::new(worker),
                Path::new(install),
                Path::new(workdir),
                Path::new(input),
            )
        }
        [mode, worker, install, workdir, input] if mode == "negatives" => {
            fs::create_dir_all(Path::new(workdir))?;
            negatives(
                Path::new(worker),
                Path::new(install),
                Path::new(workdir),
                Path::new(input),
            )
        }
        _ => err("usage: view_input_probe <view|negatives> <worker> <program-dir> <workdir> <input.docx>"),
    }
}

fn main() {
    if let Err(error) = usage() {
        eprintln!("view_input_probe: {error}");
        std::process::exit(1);
    }
}
