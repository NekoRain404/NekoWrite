// Minimal ely-lok frame codec for the sandbox probe (std only).
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

pub const VERSION: &str = "0.1.22+wire13";
pub const T_BUILD_ID: u8 = 1;
pub const T_LOAD: u8 = 2;
pub const T_DOC_SIZE: u8 = 3;
pub const T_SAVE_AS: u8 = 4;
pub const T_CLOSE_DOC: u8 = 5;
pub const T_SHUTDOWN: u8 = 6;
pub const T_POST_MOUSE: u8 = 8;
pub const T_POST_KEY: u8 = 11;
pub const T_PAINT_TILE: u8 = 12;
pub const T_EVENTS: u8 = 13;
pub const T_POST_UNO: u8 = 14;
pub const T_POST_TEXT: u8 = 15;
pub const T_VALUES: u8 = 19;
pub const T_PAGES: u8 = 20;
pub const T_EXPORT_PDF: u8 = 22;
pub const T_VISIBLE_AREA: u8 = 25;
pub const T_SELECTION_TEXT: u8 = 26;
pub const T_PAINT_PART: u8 = 31;
pub const T_EXPECT: u8 = 33;
pub const T_REVISION: u8 = 34;
pub const T_HELLO: u8 = 38;
pub const T_OK: u8 = 100;
pub const T_ERR: u8 = 101;
pub const READ_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub enum Reply {
    Ok(Vec<u8>),
    Err(String),
}

pub fn pack_u64(buf: &mut Vec<u8>, value: u64) {
    buf.extend_from_slice(&value.to_le_bytes());
}

pub fn pack_i64(buf: &mut Vec<u8>, value: i64) {
    buf.extend_from_slice(&value.to_le_bytes());
}

pub fn pack_str(buf: &mut Vec<u8>, text: &str) {
    buf.extend_from_slice(&(text.len() as u32).to_le_bytes());
    buf.extend_from_slice(text.as_bytes());
}

pub struct Unpack<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Unpack<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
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
    pub fn str(&mut self) -> io::Result<String> {
        let len = u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize;
        String::from_utf8(self.take(len)?.to_vec())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "payload is no text"))
    }
    pub fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn i64(&mut self) -> io::Result<i64> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn rest(&self) -> &'a [u8] {
        self.bytes.get(self.at..).unwrap_or(&[])
    }
}

pub fn write_frame(out: &mut impl Write, tag: u8, id: u64, payload: &[u8]) -> io::Result<()> {
    out.write_all(&(payload.len() as u32).to_le_bytes())?;
    out.write_all(&[tag])?;
    out.write_all(&id.to_le_bytes())?;
    out.write_all(payload)?;
    out.flush()
}

pub fn read_frame(input: &mut impl Read) -> io::Result<Option<(u8, u64, Vec<u8>)>> {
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
        return Err(io::Error::other(format!("oversized frame {len}")));
    }
    let mut tag = [0u8; 1];
    input.read_exact(&mut tag)?;
    let mut id = [0u8; 8];
    input.read_exact(&mut id)?;
    let mut payload = vec![0u8; len];
    input.read_exact(&mut payload)?;
    Ok(Some((tag[0], u64::from_le_bytes(id), payload)))
}

pub fn file_url_of(path: &Path) -> String {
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

pub fn payload_for_load(url: &str, password: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_str(&mut buf, url);
    pack_str(&mut buf, password);
    buf
}

pub fn payload_for_save(doc_id: u64, url: &str, format: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_str(&mut buf, url);
    pack_str(&mut buf, format);
    pack_str(&mut buf, "");
    buf
}

pub fn payload_for_uno(doc_id: u64, name: &str, values: &[&str]) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_str(&mut buf, name);
    pack_u64(&mut buf, values.len() as u64);
    for value in values {
        pack_str(&mut buf, value);
    }
    buf
}

pub fn payload_doc(doc_id: u64) -> Vec<u8> {
    doc_id.to_le_bytes().to_vec()
}

pub fn payload_paint_tile(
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

pub fn payload_paint_part(doc_id: u64, part: u64, master: bool, pw: u64, ph: u64) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_u64(&mut buf, part);
    pack_u64(&mut buf, u64::from(master));
    pack_u64(&mut buf, pw);
    pack_u64(&mut buf, ph);
    buf
}

pub fn payload_visible_area(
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

pub fn payload_mouse(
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

pub fn payload_key(doc_id: u64, char_code: i64, key_code: i64) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_i64(&mut buf, char_code);
    pack_i64(&mut buf, key_code);
    buf
}

pub fn payload_text(doc_id: u64, kind: i64, text: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_i64(&mut buf, kind);
    pack_str(&mut buf, text);
    buf
}

pub fn payload_for_export_pdf(doc_id: u64, url: &str) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_str(&mut buf, url);
    for _ in 0..6 {
        pack_u64(&mut buf, 0);
    }
    pack_str(&mut buf, "");
    buf
}

pub fn payload_expect(doc_id: u64, revision: u64) -> Vec<u8> {
    let mut buf = Vec::new();
    pack_u64(&mut buf, doc_id);
    pack_u64(&mut buf, revision);
    buf
}

pub struct Conn {
    pub stream: UnixStream,
    pub next_id: u64,
    pub events: usize,
}

impl Conn {
    pub fn new(stream: UnixStream) -> io::Result<Self> {
        stream.set_read_timeout(Some(READ_TIMEOUT))?;
        stream.set_write_timeout(Some(READ_TIMEOUT))?;
        Ok(Self {
            stream,
            next_id: 0,
            events: 0,
        })
    }

    pub fn hello(&mut self, version: &str, kernel_id: &str) -> io::Result<(u8, u64, Vec<u8>)> {
        let mut payload = Vec::new();
        pack_str(&mut payload, version);
        pack_str(&mut payload, kernel_id);
        let token = std::env::var("PROBE_CLIENT_TOKEN")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                std::env::var("PROBE_EXPECT_TOKEN")
                    .ok()
                    .filter(|s| !s.is_empty())
            });
        if let Some(token) = token {
            pack_str(&mut payload, &token);
        }
        write_frame(&mut self.stream, T_HELLO, 0, &payload)?;
        match read_frame(&mut self.stream)? {
            Some(frame) => Ok(frame),
            None => Err(io::Error::other("closed before hello answer")),
        }
    }

    pub fn reply(&mut self, tag: u8, payload: &[u8]) -> io::Result<Reply> {
        self.next_id += 1;
        let id = self.next_id;
        write_frame(&mut self.stream, tag, id, payload)?;
        loop {
            match read_frame(&mut self.stream)? {
                Some((T_EVENTS, _, _)) => self.events += 1,
                Some((rtag, rid, body)) => {
                    if rid != id {
                        return Err(io::Error::other(format!("answer id {rid}, asked {id}")));
                    }
                    return match rtag {
                        T_OK => Ok(Reply::Ok(body)),
                        T_ERR => Ok(Reply::Err(
                            Unpack::new(&body).str().unwrap_or_else(|_| {
                                format!("<unreadable error {} bytes>", body.len())
                            }),
                        )),
                        other => Err(io::Error::other(format!("unknown reply tag {other}"))),
                    };
                }
                None => return Err(io::Error::other("worker closed its output")),
            }
        }
    }
}

pub fn expect_ok(reply: Reply, what: &str) -> io::Result<Vec<u8>> {
    match reply {
        Reply::Ok(body) => Ok(body),
        Reply::Err(text) => Err(io::Error::other(format!("{what} refused: {text}"))),
    }
}

pub fn parse_load(reply: Reply) -> io::Result<(u64, u64)> {
    match reply {
        Reply::Ok(body) => {
            let mut ul = Unpack::new(&body);
            Ok((ul.u64()?, ul.u64()?))
        }
        Reply::Err(text) => Err(io::Error::other(format!("load refused: {text}"))),
    }
}
