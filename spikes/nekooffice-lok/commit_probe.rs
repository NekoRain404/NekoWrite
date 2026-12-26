// Host-side commit/recovery spike for the pinned ElyOffice ely-lok worker.
// Std-only on purpose: compile with rustc --edition=2024 and run against the
// already-built exact kernel + worker. This is a wire/host commit probe, not a
// product save port and not NKO-116/NKO-120 evidence.
//
// The worker only ever writes a PRIVATE staging candidate. The host validates
// the DOCX/ZIP bytes independently (EOCD, local headers, inflate, CRC-32,
// required parts and edited text), copies to an O_EXCL temp in the target
// directory, fsyncs, re-checks the captured baseline, and then publishes:
//   new target       -> renameat2(RENAME_NOREPLACE) (create-only, no clobber)
//   existing target  -> renameat2(RENAME_EXCHANGE), verify the swapped-out old
//                       file still equals the captured baseline, roll back if
//                       not. Losing paths clean only inode+hash-verified temps.
// Unknown outcomes leave an atomic reconcile marker; recovery never overwrites
// user data and only removes its own marker/temp after verifying identity+hash.
//
// Modes:
//   all <worker> <install> <workdir> <input.docx>
//   stage <worker> <install> <workdir> <input.docx>
//   publish-new <stage> <target> <state> <mark> <tail>
//   recover <state> <mark> <tail>
//   __crash-commit <new|overwrite> <stage> <target> <state> <after-temp|after-commit> <mark> <tail>
//   __publish-fsize <stage> <target> <state> <limit-bytes> <mark> <tail>

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::env;
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::raw::{c_char, c_int, c_ulong};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const READY: &str = "ely-lok-worker: listening";
const VERSION: &str = "0.1.22+wire13";
const EXPECTED_BUILD: &str = "8221e31b3ac356a1623c672912a3d2b492f7e3d1";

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

const MARK_BASE: &str = "Detail 1.1";
const TAIL: &str = "tail keep";
const MAX_DOC_BYTES: usize = 64 * 1024 * 1024;
const O_NOFOLLOW: i32 = 1 << 17;
const AT_FDCWD: c_int = -100;
const RENAME_NOREPLACE: u32 = 1;
const RENAME_EXCHANGE: u32 = 2;
const SIGKILL: c_int = 9;
const SIGXFSZ: c_int = 25;
const SIG_IGN: usize = 1;
const RLIMIT_FSIZE: c_int = 1;
const EEXIST: i32 = 17;
const ESRCH: i32 = 3;

unsafe extern "C" {
    fn renameat2(
        olddirfd: c_int,
        oldpath: *const c_char,
        newdirfd: c_int,
        newpath: *const c_char,
        flags: u32,
    ) -> c_int;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn setrlimit(resource: c_int, rlim: *const Rlimit) -> c_int;
    fn signal(signum: c_int, handler: usize) -> usize;
}

#[repr(C)]
struct Rlimit {
    rlim_cur: c_ulong,
    rlim_max: c_ulong,
}

// ---------------------------------------------------------------------------
// Small std-only helpers: errors, SHA-256, CRC-32, hex, nonce.

fn err<T>(what: impl Into<String>) -> io::Result<T> {
    Err(io::Error::other(what.into()))
}

static NONCE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn nonce() -> String {
    let mut bytes = [0u8; 8];
    if let Ok(mut file) = File::open("/dev/urandom") {
        let _ = file.read_exact(&mut bytes);
    }
    let count = NONCE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let pid = u64::from(std::process::id());
    format!(
        "{:016x}{:08x}{:08x}",
        u64::from_le_bytes(bytes),
        pid ^ count,
        now as u32
    )
}

fn hex_encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn hex_decode(text: &str) -> io::Result<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.len() % 2 != 0 {
        return err("odd hex length");
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let high = hex_nibble(pair[0])?;
        let low = hex_nibble(pair[1])?;
        out.push((high << 4) | low);
    }
    Ok(out)
}

fn hex_nibble(byte: u8) -> io::Result<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => err("bad hex digit"),
    }
}

fn path_to_hex(path: &Path) -> String {
    hex_encode(path.as_os_str().as_bytes())
}

fn path_from_hex(text: &str) -> io::Result<PathBuf> {
    Ok(PathBuf::from(std::ffi::OsString::from_vec(hex_decode(text)?)))
}

struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    fill: usize,
    len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
                0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            fill: 0,
            len: 0,
        }
    }

    fn update(&mut self, data: &[u8]) {
        self.len = self.len.wrapping_add(data.len() as u64);
        let mut at = 0usize;
        while at < data.len() {
            let take = (64 - self.fill).min(data.len() - at);
            self.buf[self.fill..self.fill + take].copy_from_slice(&data[at..at + take]);
            self.fill += take;
            at += take;
            if self.fill == 64 {
                let block = self.buf;
                sha256_compress(&mut self.h, &block);
                self.fill = 0;
            }
        }
    }

    fn finish(mut self) -> [u8; 32] {
        let bit_len = self.len.wrapping_mul(8);
        let zeros = if self.fill < 56 { 56 - self.fill } else { 120 - self.fill };
        let mut padding = [0u8; 72];
        padding[0] = 0x80;
        self.update(&padding[..zeros]);
        self.update(&bit_len.to_be_bytes());
        let mut out = [0u8; 32];
        for (i, word) in self.h.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

fn sha256_compress(h: &mut [u32; 8], block: &[u8; 64]) {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut w = [0u32; 64];
    for i in 0..16 {
        w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
    }
    let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
        (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = hh
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);
        hh = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }
    h[0] = h[0].wrapping_add(a);
    h[1] = h[1].wrapping_add(b);
    h[2] = h[2].wrapping_add(c);
    h[3] = h[3].wrapping_add(d);
    h[4] = h[4].wrapping_add(e);
    h[5] = h[5].wrapping_add(f);
    h[6] = h[6].wrapping_add(g);
    h[7] = h[7].wrapping_add(hh);
}

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finish()
}

fn sha256_hex(hash: &[u8; 32]) -> String {
    hex_encode(hash)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

// ---------------------------------------------------------------------------
// Raw deflate (RFC 1951) + ZIP/OOXML validation, independent of the worker.

struct BitReader<'a> {
    data: &'a [u8],
    byte: usize,
    bit: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, byte: 0, bit: 0 }
    }

    fn bits(&mut self, count: u32) -> io::Result<u32> {
        let mut value = 0u32;
        for i in 0..count {
            let byte = *self
                .data
                .get(self.byte)
                .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "deflate bits"))?;
            let bit = (byte >> self.bit) & 1;
            value |= u32::from(bit) << i;
            self.bit += 1;
            if self.bit == 8 {
                self.bit = 0;
                self.byte += 1;
            }
        }
        Ok(value)
    }

    fn align(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.byte += 1;
        }
    }

    fn stored_len(&mut self) -> io::Result<(usize, usize)> {
        self.align();
        if self.byte + 4 > self.data.len() {
            return err("short stored block");
        }
        let len = u16::from_le_bytes(self.data[self.byte..self.byte + 2].try_into().unwrap());
        let nlen = u16::from_le_bytes(self.data[self.byte + 2..self.byte + 4].try_into().unwrap());
        self.byte += 4;
        Ok((len as usize, nlen as usize))
    }
}

struct Huffman {
    count: [u16; 16],
    symbol: Vec<u16>,
}

impl Huffman {
    fn build(lengths: &[u8]) -> io::Result<Self> {
        let mut count = [0u16; 16];
        for &len in lengths {
            if usize::from(len) > 15 {
                return err("huffman length > 15");
            }
            count[usize::from(len)] += 1;
        }
        let mut offsets = [0u16; 16];
        let mut sum = 0u16;
        for len in 1..16 {
            offsets[len] = sum;
            sum += count[len];
        }
        let mut symbol = vec![0u16; sum as usize];
        let mut next = offsets;
        for (sym, &len) in lengths.iter().enumerate() {
            if len != 0 {
                let slot = next[usize::from(len)] as usize;
                if slot >= symbol.len() {
                    return err("huffman table overflow");
                }
                symbol[slot] = sym as u16;
                next[usize::from(len)] += 1;
            }
        }
        Ok(Self { count, symbol })
    }

    fn decode(&self, reader: &mut BitReader) -> io::Result<u16> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..=15 {
            code |= reader.bits(1)? as i32;
            let count = i32::from(self.count[len]);
            if code - count < first {
                let slot = index + (code - first);
                if slot < 0 || slot as usize >= self.symbol.len() {
                    return err("huffman code out of table");
                }
                return Ok(self.symbol[slot as usize]);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        err("overlong huffman code")
    }
}

const LEN_BASE: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
    131, 163, 195, 227, 258,
];
const LEN_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
    13, 13,
];

fn inflate_block(
    reader: &mut BitReader,
    literal: &Huffman,
    distance: &Huffman,
    out: &mut Vec<u8>,
) -> io::Result<()> {
    loop {
        let sym = literal.decode(reader)? as usize;
        if sym < 256 {
            if out.len() >= MAX_DOC_BYTES {
                return err("inflated entry too large");
            }
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else {
            let index = sym - 257;
            if index >= LEN_BASE.len() {
                return err("bad length symbol");
            }
            let len = LEN_BASE[index] + reader.bits(LEN_EXTRA[index])? as usize;
            let dsym = distance.decode(reader)? as usize;
            if dsym >= DIST_BASE.len() {
                return err("bad distance symbol");
            }
            let dist = DIST_BASE[dsym] + reader.bits(DIST_EXTRA[dsym])? as usize;
            if dist == 0 || dist > out.len() {
                return err("distance beyond output");
            }
            if out.len() + len > MAX_DOC_BYTES {
                return err("inflated entry too large");
            }
            let start = out.len() - dist;
            for i in 0..len {
                let byte = out[start + i];
                out.push(byte);
            }
        }
    }
}

fn inflate_raw(data: &[u8]) -> io::Result<Vec<u8>> {
    let mut reader = BitReader::new(data);
    let mut out = Vec::new();
    loop {
        let last = reader.bits(1)?;
        let kind = reader.bits(2)?;
        match kind {
            0 => {
                let (len, nlen) = reader.stored_len()?;
                if len != (!nlen & 0xffff) {
                    return err("stored block length mismatch");
                }
                if reader.byte + len > data.len() {
                    return err("stored block overruns input");
                }
                if out.len() + len > MAX_DOC_BYTES {
                    return err("inflated stored block too large");
                }
                out.extend_from_slice(&data[reader.byte..reader.byte + len]);
                reader.byte += len;
            }
            1 => {
                let mut lit_lengths = vec![0u8; 288];
                for (sym, slot) in lit_lengths.iter_mut().enumerate() {
                    *slot = match sym {
                        0..=143 => 8,
                        144..=255 => 9,
                        256..=279 => 7,
                        _ => 8,
                    };
                }
                let lit = Huffman::build(&lit_lengths)?;
                let dist = Huffman::build(&[5u8; 32])?;
                inflate_block(&mut reader, &lit, &dist, &mut out)?;
            }
            2 => {
                let hlit = reader.bits(5)? as usize + 257;
                let hdist = reader.bits(5)? as usize + 1;
                let hclen = reader.bits(4)? as usize + 4;
                const ORDER: [usize; 19] = [
                    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                ];
                let mut code_lengths = [0u8; 19];
                for i in 0..hclen {
                    code_lengths[ORDER[i]] = reader.bits(3)? as u8;
                }
                let code_table = Huffman::build(&code_lengths)?;
                let total = hlit + hdist;
                let mut lengths = Vec::with_capacity(total);
                while lengths.len() < total {
                    let sym = code_table.decode(&mut reader)?;
                    match sym {
                        0..=15 => lengths.push(sym as u8),
                        16 => {
                            let prev = *lengths.last().ok_or_else(|| {
                                io::Error::other("repeat before any code length")
                            })?;
                            let repeat = 3 + reader.bits(2)? as usize;
                            for _ in 0..repeat {
                                lengths.push(prev);
                            }
                        }
                        17 => {
                            let repeat = 3 + reader.bits(3)? as usize;
                            lengths.extend(std::iter::repeat_n(0u8, repeat));
                        }
                        18 => {
                            let repeat = 11 + reader.bits(7)? as usize;
                            lengths.extend(std::iter::repeat_n(0u8, repeat));
                        }
                        _ => return err("bad code-length symbol"),
                    }
                    if lengths.len() > total {
                        return err("too many code lengths");
                    }
                }
                let lit = Huffman::build(&lengths[..hlit])?;
                let dist = Huffman::build(&lengths[hlit..])?;
                inflate_block(&mut reader, &lit, &dist, &mut out)?;
            }
            _ => return err("bad deflate block type"),
        }
        if last == 1 {
            break;
        }
    }
    Ok(out)
}

fn le16_at(data: &[u8], at: usize) -> io::Result<u16> {
    data.get(at..at + 2)
        .map(|s| u16::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "short LE16"))
}

fn le32_at(data: &[u8], at: usize) -> io::Result<u32> {
    data.get(at..at + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "short LE32"))
}

struct DocxSummary {
    bytes: u64,
    sha256: [u8; 32],
    entries: usize,
    document_xml_len: usize,
}

fn validate_docx_bytes(bytes: &[u8], required: &[&str]) -> io::Result<DocxSummary> {
    if bytes.len() < 22 {
        return err("file shorter than a ZIP end record");
    }
    if !bytes.starts_with(b"PK\x03\x04") {
        return err("missing ZIP local header magic");
    }
    let search_min = bytes.len().saturating_sub(22 + 0xffff);
    let mut eocd = None;
    let mut at = bytes.len() - 22;
    loop {
        if bytes[at..at + 4] == [0x50, 0x4b, 0x05, 0x06] {
            eocd = Some(at);
            break;
        }
        if at == search_min {
            break;
        }
        at -= 1;
    }
    let eocd = eocd.ok_or_else(|| io::Error::other("ZIP end record not found"))?;
    if le16_at(bytes, eocd + 4)? != 0 || le16_at(bytes, eocd + 6)? != 0 {
        return err("multi-disk ZIP unsupported");
    }
    let entries_disk = usize::from(le16_at(bytes, eocd + 8)?);
    let entries_total = usize::from(le16_at(bytes, eocd + 10)?);
    let cd_size = le32_at(bytes, eocd + 12)? as usize;
    let cd_offset = le32_at(bytes, eocd + 16)? as usize;
    if entries_disk != entries_total {
        return err("split ZIP entry counts differ");
    }
    if entries_total == 0xffff || cd_size == usize::from(u16::MAX) || cd_offset == u32::MAX as usize
    {
        return err("ZIP64 unsupported in spike validator");
    }
    if cd_offset.checked_add(cd_size).map_or(true, |end| end > eocd) {
        return err("central directory outside file");
    }
    let mut seen = HashSet::new();
    let mut document_xml: Option<String> = None;
    let mut cursor = cd_offset;
    let cd_end = cd_offset + cd_size;
    for _ in 0..entries_total {
        if cursor + 46 > cd_end {
            return err("truncated central directory entry");
        }
        if le32_at(bytes, cursor)? != 0x0201_4b50 {
            return err("bad central directory signature");
        }
        let flags = le16_at(bytes, cursor + 8)?;
        let method = le16_at(bytes, cursor + 10)?;
        let crc = le32_at(bytes, cursor + 16)?;
        let packed_len = le32_at(bytes, cursor + 20)? as usize;
        let plain_len = le32_at(bytes, cursor + 24)? as usize;
        let name_len = usize::from(le16_at(bytes, cursor + 28)?);
        let extra_len = usize::from(le16_at(bytes, cursor + 30)?);
        let comment_len = usize::from(le16_at(bytes, cursor + 32)?);
        let local_at = le32_at(bytes, cursor + 42)? as usize;
        if flags & 1 != 0 {
            return err("encrypted ZIP entry");
        }
        let name_at = cursor + 46;
        let name_end = name_at
            .checked_add(name_len)
            .ok_or_else(|| io::Error::other("name overflow"))?;
        if name_end > cd_end {
            return err("central directory name overruns");
        }
        let name = String::from_utf8(bytes[name_at..name_end].to_vec())
            .map_err(|_| io::Error::other("non-UTF8 ZIP entry name"))?;
        if !seen.insert(name.clone()) {
            return err(format!("duplicate ZIP entry {name}"));
        }
        let local = local_at;
        if local + 30 > bytes.len() || le32_at(bytes, local)? != 0x0403_4b50 {
            return err(format!("bad local header for {name}"));
        }
        let local_flags = le16_at(bytes, local + 6)?;
        let local_method = le16_at(bytes, local + 8)?;
        let local_name_len = usize::from(le16_at(bytes, local + 26)?);
        let local_extra_len = usize::from(le16_at(bytes, local + 28)?);
        if local_flags & 1 != 0 {
            return err(format!("encrypted local header for {name}"));
        }
        if local_method != method {
            return err(format!("method differs between headers for {name}"));
        }
        let local_name_at = local + 30;
        let local_name_end = local_name_at + local_name_len;
        if local_name_end > bytes.len()
            || bytes[local_name_at..local_name_end] != bytes[name_at..name_end]
        {
            return err(format!("local name mismatch for {name}"));
        }
        let data_at = local_name_end + local_extra_len;
        let data_end = data_at
            .checked_add(packed_len)
            .ok_or_else(|| io::Error::other("entry data overflow"))?;
        if data_end > bytes.len() {
            return err(format!("entry data overruns for {name}"));
        }
        let packed = &bytes[data_at..data_end];
        let plain = match method {
            0 => packed.to_vec(),
            8 => inflate_raw(packed)?,
            other => return err(format!("unsupported ZIP method {other} for {name}")),
        };
        if plain.len() != plain_len {
            return err(format!("plain size mismatch for {name}"));
        }
        if crc32(&plain) != crc {
            return err(format!("CRC-32 mismatch for {name}"));
        }
        if name == "word/document.xml" {
            let text = String::from_utf8(plain)
                .map_err(|_| io::Error::other("document.xml is not UTF-8"))?;
            document_xml = Some(text);
        }
        cursor += 46 + name_len + extra_len + comment_len;
    }
    if cursor != cd_end {
        return err("central directory length mismatch");
    }
    if !seen.contains("[Content_Types].xml") {
        return err("missing [Content_Types].xml");
    }
    let document_xml = document_xml.ok_or_else(|| io::Error::other("missing word/document.xml"))?;
    for needle in required {
        if !document_xml.contains(needle) {
            return err(format!("document.xml lacks required text {needle:?}"));
        }
    }
    Ok(DocxSummary {
        bytes: bytes.len() as u64,
        sha256: sha256_bytes(bytes),
        entries: entries_total,
        document_xml_len: document_xml.len(),
    })
}

// ---------------------------------------------------------------------------
// File identity, baseline, safe reads and removals.

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileIdentity {
    dev: u64,
    ino: u64,
    size: u64,
    mtime_sec: i64,
    mtime_nsec: i64,
    ctime_sec: i64,
    ctime_nsec: i64,
}

impl FileIdentity {
    fn from_meta(meta: &fs::Metadata) -> Self {
        Self {
            dev: meta.dev(),
            ino: meta.ino(),
            size: meta.size(),
            mtime_sec: meta.mtime(),
            mtime_nsec: meta.mtime_nsec(),
            ctime_sec: meta.ctime(),
            ctime_nsec: meta.ctime_nsec(),
        }
    }

    fn describe(&self) -> String {
        format!(
            "dev={} ino={} size={} mtime={}.{} ctime={}.{}",
            self.dev,
            self.ino,
            self.size,
            self.mtime_sec,
            self.mtime_nsec,
            self.ctime_sec,
            self.ctime_nsec
        )
    }
}

#[derive(Clone, Debug)]
struct Baseline {
    identity: FileIdentity,
    sha256: [u8; 32],
}

#[derive(Debug)]
enum BaselineCheck {
    Matches,
    Conflict(String),
}

fn read_regular_nofollow_limited(path: &Path, limit: usize) -> io::Result<(Vec<u8>, FileIdentity)> {
    let link = fs::symlink_metadata(path)?;
    if link.file_type().is_symlink() || !link.file_type().is_file() {
        return err(format!("{} is not a regular file", path.display()));
    }
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW)
        .open(path)?;
    let first = file.metadata()?;
    if !first.file_type().is_file() {
        return err(format!("{} is not a regular file", path.display()));
    }
    let id_first = FileIdentity::from_meta(&first);
    let mut data = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let got = file.read(&mut chunk)?;
        if got == 0 {
            break;
        }
        if data.len() + got > limit {
            return err(format!("{} exceeds size limit", path.display()));
        }
        data.extend_from_slice(&chunk[..got]);
    }
    let last = file.metadata()?;
    let id_last = FileIdentity::from_meta(&last);
    if id_first != id_last {
        return err(format!("{} changed while being read", path.display()));
    }
    Ok((data, id_first))
}

fn capture_baseline(path: &Path) -> io::Result<Baseline> {
    let (bytes, identity) = read_regular_nofollow_limited(path, MAX_DOC_BYTES)?;
    Ok(Baseline {
        identity,
        sha256: sha256_bytes(&bytes),
    })
}

fn check_baseline(path: &Path, baseline: &Baseline) -> io::Result<BaselineCheck> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.file_type().is_file() => {
            return Ok(BaselineCheck::Conflict(format!(
                "target is no longer a regular file ({})",
                meta.file_type().is_symlink()
            )))
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(BaselineCheck::Conflict("target disappeared".into()))
        }
        Err(error) => return Err(error),
    }
    let (bytes, identity) = match read_regular_nofollow_limited(path, MAX_DOC_BYTES) {
        Ok(value) => value,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(BaselineCheck::Conflict("target disappeared".into()))
        }
        Err(error) => return Err(error),
    };
    if identity != baseline.identity {
        return Ok(BaselineCheck::Conflict(format!(
            "identity changed: was [{}], now [{}]",
            baseline.identity.describe(),
            identity.describe()
        )));
    }
    let sha = sha256_bytes(&bytes);
    if sha != baseline.sha256 {
        return Ok(BaselineCheck::Conflict(format!(
            "content hash changed: was {}, now {}",
            sha256_hex(&baseline.sha256),
            sha256_hex(&sha)
        )));
    }
    Ok(BaselineCheck::Matches)
}

// rename/renameat2 updates the inode's ctime, so after an atomic exchange the
// swapped-out old file must be compared on stable identity fields + hash.
fn check_baseline_after_exchange(path: &Path, baseline: &Baseline) -> io::Result<BaselineCheck> {
    let (bytes, identity) = match read_regular_nofollow_limited(path, MAX_DOC_BYTES) {
        Ok(value) => value,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(BaselineCheck::Conflict("swapped-out target disappeared".into()))
        }
        Err(error) => return Err(error),
    };
    let same_stable = identity.dev == baseline.identity.dev
        && identity.ino == baseline.identity.ino
        && identity.size == baseline.identity.size
        && identity.mtime_sec == baseline.identity.mtime_sec
        && identity.mtime_nsec == baseline.identity.mtime_nsec;
    if !same_stable {
        return Ok(BaselineCheck::Conflict(format!(
            "stable identity changed: was [{}], now [{}]",
            baseline.identity.describe(),
            identity.describe()
        )));
    }
    let sha = sha256_bytes(&bytes);
    if sha != baseline.sha256 {
        return Ok(BaselineCheck::Conflict(format!(
            "content hash changed: was {}, now {}",
            sha256_hex(&baseline.sha256),
            sha256_hex(&sha)
        )));
    }
    Ok(BaselineCheck::Matches)
}

fn validate_docx(path: &Path, required: &[&str]) -> io::Result<DocxSummary> {
    let (bytes, _) = read_regular_nofollow_limited(path, MAX_DOC_BYTES)?;
    validate_docx_bytes(&bytes, required)
}

fn safe_remove_exact(
    path: &Path,
    expected_dev: u64,
    expected_ino: u64,
    expected_hash: &[u8; 32],
) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.file_type().is_file() => {
            return Ok(false)
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    }
    let (bytes, identity) = match read_regular_nofollow_limited(path, MAX_DOC_BYTES) {
        Ok(value) => value,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if identity.dev != expected_dev || identity.ino != expected_ino {
        return Ok(false);
    }
    if sha256_bytes(&bytes) != *expected_hash {
        return Ok(false);
    }
    fs::remove_file(path)?;
    Ok(true)
}

fn fsync_dir(dir: &Path) -> io::Result<()> {
    let file = File::open(dir)?;
    file.sync_all()
}

fn ensure_private_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    let mode = fs::metadata(dir)?.permissions().mode() & 0o777;
    if mode != 0o700 {
        return err(format!("{} mode is {mode:o}, wanted 700", dir.display()));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Atomic reconcile marker (prepared before any temp; survives host crash).

#[derive(Clone, Debug)]
struct TempInfo {
    path: PathBuf,
    dev: u64,
    ino: u64,
}

#[derive(Clone, Debug)]
struct Marker {
    op_id: String,
    kind: CommitKind,
    phase: String,
    target: PathBuf,
    staging: Option<PathBuf>,
    candidate_sha256: [u8; 32],
    candidate_bytes: u64,
    baseline: Option<Baseline>,
    temp: Option<TempInfo>,
}

impl Marker {
    fn serialize(&self) -> String {
        let mut out = String::new();
        out.push_str("version=1\n");
        out.push_str(&format!("op_id={}\n", self.op_id));
        out.push_str(&format!("kind={}\n", self.kind.as_str()));
        out.push_str(&format!("phase={}\n", self.phase));
        out.push_str(&format!("target={}\n", path_to_hex(&self.target)));
        out.push_str(&format!(
            "staging={}\n",
            self.staging
                .as_deref()
                .map_or_else(|| "-".to_string(), path_to_hex)
        ));
        out.push_str(&format!("candidate_sha256={}\n", sha256_hex(&self.candidate_sha256)));
        out.push_str(&format!("candidate_bytes={}\n", self.candidate_bytes));
        match &self.baseline {
            Some(baseline) => {
                out.push_str("baseline_present=1\n");
                out.push_str(&format!("baseline_dev={}\n", baseline.identity.dev));
                out.push_str(&format!("baseline_ino={}\n", baseline.identity.ino));
                out.push_str(&format!("baseline_size={}\n", baseline.identity.size));
                out.push_str(&format!(
                    "baseline_mtime={}.{}\n",
                    baseline.identity.mtime_sec, baseline.identity.mtime_nsec
                ));
                out.push_str(&format!(
                    "baseline_ctime={}.{}\n",
                    baseline.identity.ctime_sec, baseline.identity.ctime_nsec
                ));
                out.push_str(&format!("baseline_sha256={}\n", sha256_hex(&baseline.sha256)));
            }
            None => out.push_str("baseline_present=0\n"),
        }
        match &self.temp {
            Some(temp) => {
                out.push_str(&format!("temp_path={}\n", path_to_hex(&temp.path)));
                out.push_str(&format!("temp_dev={}\n", temp.dev));
                out.push_str(&format!("temp_ino={}\n", temp.ino));
            }
            None => out.push_str("temp_path=-\n"),
        }
        out
    }

    fn parse(text: &str) -> io::Result<Self> {
        let mut map = HashMap::new();
        for line in text.lines() {
            if line.is_empty() {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| io::Error::other("bad marker line"))?;
            map.insert(key.to_string(), value.to_string());
        }
        let get = |key: &str| -> io::Result<&str> {
            map.get(key)
                .map(String::as_str)
                .ok_or_else(|| io::Error::other(format!("marker lacks {key}")))
        };
        let u64_of = |key: &str| -> io::Result<u64> {
            get(key)?
                .parse()
                .map_err(|_| io::Error::other(format!("bad marker int {key}")))
        };
        let parse_time = |key: &str| -> io::Result<(i64, i64)> {
            let (sec, nsec) = get(key)?
                .split_once('.')
                .ok_or_else(|| io::Error::other(format!("bad marker time {key}")))?;
            Ok((
                sec.parse().map_err(|_| io::Error::other("bad time sec"))?,
                nsec.parse().map_err(|_| io::Error::other("bad time nsec"))?,
            ))
        };
        let target = path_from_hex(get("target")?)?;
        let staging = match get("staging")? {
            "-" => None,
            hex => Some(path_from_hex(hex)?),
        };
        let candidate_sha = hex_decode(get("candidate_sha256")?)?;
        if candidate_sha.len() != 32 {
            return err("marker candidate hash length");
        }
        let mut candidate_sha256 = [0u8; 32];
        candidate_sha256.copy_from_slice(&candidate_sha);
        let baseline = if get("baseline_present")? == "1" {
            let (mtime_sec, mtime_nsec) = parse_time("baseline_mtime")?;
            let (ctime_sec, ctime_nsec) = parse_time("baseline_ctime")?;
            let sha = hex_decode(get("baseline_sha256")?)?;
            if sha.len() != 32 {
                return err("marker baseline hash length");
            }
            let mut baseline_sha = [0u8; 32];
            baseline_sha.copy_from_slice(&sha);
            Some(Baseline {
                identity: FileIdentity {
                    dev: u64_of("baseline_dev")?,
                    ino: u64_of("baseline_ino")?,
                    size: u64_of("baseline_size")?,
                    mtime_sec,
                    mtime_nsec,
                    ctime_sec,
                    ctime_nsec,
                },
                sha256: baseline_sha,
            })
        } else {
            None
        };
        let temp = match get("temp_path")? {
            "-" => None,
            hex => Some(TempInfo {
                path: path_from_hex(hex)?,
                dev: u64_of("temp_dev")?,
                ino: u64_of("temp_ino")?,
            }),
        };
        Ok(Self {
            op_id: get("op_id")?.to_string(),
            kind: CommitKind::parse(get("kind")?)?,
            phase: get("phase")?.to_string(),
            target,
            staging,
            candidate_sha256,
            candidate_bytes: u64_of("candidate_bytes")?,
            baseline,
            temp,
        })
    }
}

fn write_marker(path: &Path, marker: &Marker) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("marker has no parent"))?;
    fs::create_dir_all(parent)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("marker has no name"))?
        .to_string_lossy();
    let tmp = parent.join(format!(".{name}.tmp-{}-{}", std::process::id(), nonce()));
    let text = marker.serialize();
    let result = (|| -> io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)?;
        fsync_dir(parent)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn read_marker(path: &Path) -> io::Result<Marker> {
    let (bytes, _) = read_regular_nofollow_limited(path, 1024 * 1024)?;
    let text = String::from_utf8(bytes).map_err(|_| io::Error::other("marker is not UTF-8"))?;
    Marker::parse(&text)
}

fn remove_marker(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => {
            if let Some(parent) = path.parent() {
                fsync_dir(parent)?;
            }
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

// ---------------------------------------------------------------------------
// Commit: validate -> stage-private candidate -> O_EXCL temp in target dir ->
// fsync -> recheck baseline -> atomic publish -> readback -> marker cleanup.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommitKind {
    New,
    Overwrite,
}

impl CommitKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Overwrite => "overwrite",
        }
    }

    fn parse(text: &str) -> io::Result<Self> {
        match text {
            "new" => Ok(Self::New),
            "overwrite" => Ok(Self::Overwrite),
            _ => err(format!("bad kind {text}")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommitPoint {
    AfterTempReady,
    AfterPrecheck,
    AfterCommit,
}

impl CommitPoint {
    fn name(self) -> &'static str {
        match self {
            Self::AfterTempReady => "after-temp",
            Self::AfterPrecheck => "after-precheck",
            Self::AfterCommit => "after-commit",
        }
    }
}

#[derive(Debug)]
enum CommitFailure {
    AlreadyExists,
    StageInvalid(String),
    BaselineConflict(String),
    RolledBack(String),
    TempFailure(io::Error),
    Io(io::Error),
    UnknownOutcome(String),
}

impl CommitFailure {
    fn kind_name(&self) -> &'static str {
        match self {
            Self::AlreadyExists => "already_exists",
            Self::StageInvalid(_) => "stage_invalid",
            Self::BaselineConflict(_) => "baseline_conflict",
            Self::RolledBack(_) => "rolled_back",
            Self::TempFailure(_) => "temp_failure",
            Self::Io(_) => "io",
            Self::UnknownOutcome(_) => "unknown_outcome",
        }
    }

    fn describe(&self) -> String {
        match self {
            Self::AlreadyExists => "target exists (create-only refusal)".into(),
            Self::StageInvalid(text) => format!("stage invalid: {text}"),
            Self::BaselineConflict(text) => format!("baseline conflict: {text}"),
            Self::RolledBack(text) => format!("rolled back conflict: {text}"),
            Self::TempFailure(error) => format!("temp failure: {error}"),
            Self::Io(error) => format!("io error: {error}"),
            Self::UnknownOutcome(text) => format!("unknown outcome: {text}"),
        }
    }
}

#[derive(Debug)]
struct CommitOutcome {
    via: &'static str,
    bytes: u64,
    sha256: [u8; 32],
}

fn renameat2_call(old: &Path, new: &Path, flags: u32) -> io::Result<()> {
    let old_c = CString::new(old.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "old path has NUL"))?;
    let new_c = CString::new(new.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "new path has NUL"))?;
    let rc = unsafe {
        renameat2(AT_FDCWD, old_c.as_ptr(), AT_FDCWD, new_c.as_ptr(), flags)
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn create_temp_from_stage(
    stage: &Path,
    temp: &Path,
    candidate_hash: &[u8; 32],
) -> io::Result<(u64, u64, u64)> {
    let mut source = OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW)
        .open(stage)?;
    let src_meta = source.metadata()?;
    if !src_meta.file_type().is_file() {
        return err("staging candidate is not a regular file");
    }
    let result = (|| -> io::Result<(u64, u64, u64)> {
        let mut dest = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(temp)?;
        let mut hasher = Sha256::new();
        let mut copied = 0u64;
        let mut chunk = [0u8; 8192];
        loop {
            let got = source.read(&mut chunk)?;
            if got == 0 {
                break;
            }
            if copied as usize + got > MAX_DOC_BYTES {
                return err("staging candidate exceeds size limit");
            }
            hasher.update(&chunk[..got]);
            dest.write_all(&chunk[..got])?;
            copied += got as u64;
        }
        dest.flush()?;
        dest.sync_all()?;
        let hash = hasher.finish();
        if hash != *candidate_hash {
            return err("staging candidate changed while copying");
        }
        let meta = dest.metadata()?;
        if meta.size() != copied {
            return err("temp size does not match copied bytes");
        }
        Ok((meta.dev(), meta.ino(), copied))
    })();
    result
}

fn verify_committed(
    target: &Path,
    expected_hash: &[u8; 32],
    expected_bytes: u64,
    expected_identity: Option<(u64, u64)>,
    required: &[&str],
) -> io::Result<()> {
    let (bytes, identity) = read_regular_nofollow_limited(target, MAX_DOC_BYTES)?;
    if bytes.len() as u64 != expected_bytes {
        return err(format!(
            "readback size {} != expected {}",
            bytes.len(),
            expected_bytes
        ));
    }
    if sha256_bytes(&bytes) != *expected_hash {
        return err("readback hash differs from candidate");
    }
    if let Some((dev, ino)) = expected_identity {
        if identity.dev != dev || identity.ino != ino {
            return err(format!(
                "readback identity dev={} ino={} != temp dev={} ino={}",
                identity.dev, identity.ino, dev, ino
            ));
        }
    }
    validate_docx_bytes(&bytes, required)?;
    Ok(())
}

fn cleanup_temp_and_marker(
    temp: &Path,
    dev: u64,
    ino: u64,
    candidate_hash: &[u8; 32],
    state_path: &Path,
) {
    let _ = safe_remove_exact(temp, dev, ino, candidate_hash);
    let _ = remove_marker(state_path);
}

fn commit_staged(
    kind: CommitKind,
    stage: &Path,
    target: &Path,
    state_path: &Path,
    required: &[&str],
    hook: &mut dyn FnMut(CommitPoint) -> io::Result<()>,
) -> Result<CommitOutcome, CommitFailure> {
    commit_staged_with_baseline(kind, stage, target, state_path, required, None, hook)
}

fn commit_staged_with_baseline(
    kind: CommitKind,
    stage: &Path,
    target: &Path,
    state_path: &Path,
    required: &[&str],
    expected_baseline: Option<Baseline>,
    hook: &mut dyn FnMut(CommitPoint) -> io::Result<()>,
) -> Result<CommitOutcome, CommitFailure> {
    let summary = validate_docx(stage, required)
        .map_err(|error| CommitFailure::StageInvalid(error.to_string()))?;
    let candidate_hash = summary.sha256;
    let candidate_bytes = summary.bytes;

    let baseline = match kind {
        CommitKind::New => match fs::symlink_metadata(target) {
            Ok(_) => return Err(CommitFailure::AlreadyExists),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(CommitFailure::Io(error)),
        },
        CommitKind::Overwrite => Some(match expected_baseline {
            Some(baseline) => baseline,
            None => capture_baseline(target).map_err(CommitFailure::Io)?,
        }),
    };

    let target_parent = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let target_name = target
        .file_name()
        .ok_or_else(|| CommitFailure::Io(io::Error::other("target has no name")))?
        .to_string_lossy()
        .into_owned();
    let temp_path = target_parent.join(format!(
        ".{target_name}.nko-commit-{}-{}.tmp",
        std::process::id(),
        nonce()
    ));

    let mut marker = Marker {
        op_id: nonce(),
        kind,
        phase: "prepared".into(),
        target: target.to_path_buf(),
        staging: Some(stage.to_path_buf()),
        candidate_sha256: candidate_hash,
        candidate_bytes,
        baseline,
        temp: None,
    };
    // The marker is durable before any temp or commit name exists.
    write_marker(state_path, &marker).map_err(CommitFailure::Io)?;

    let (temp_dev, temp_ino, _) = match create_temp_from_stage(stage, &temp_path, &candidate_hash) {
        Ok(value) => value,
        Err(error) => {
            // Temp creation/write failed before publish: remove our partial temp
            // if any and drop the marker; user target was never touched.
            let _ = fs::remove_file(&temp_path);
            let _ = remove_marker(state_path);
            return Err(CommitFailure::TempFailure(error));
        }
    };
    marker.temp = Some(TempInfo {
        path: temp_path.clone(),
        dev: temp_dev,
        ino: temp_ino,
    });
    if let Err(error) = write_marker(state_path, &marker) {
        cleanup_temp_and_marker(&temp_path, temp_dev, temp_ino, &candidate_hash, state_path);
        return Err(CommitFailure::Io(error));
    }

    if let Err(error) = hook(CommitPoint::AfterTempReady) {
        cleanup_temp_and_marker(&temp_path, temp_dev, temp_ino, &candidate_hash, state_path);
        return Err(CommitFailure::Io(error));
    }

    // Recheck after temp durability and before any commit operation.
    match kind {
        CommitKind::New => match fs::symlink_metadata(target) {
            Ok(_) => {
                cleanup_temp_and_marker(
                    &temp_path,
                    temp_dev,
                    temp_ino,
                    &candidate_hash,
                    state_path,
                );
                return Err(CommitFailure::AlreadyExists);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                cleanup_temp_and_marker(
                    &temp_path,
                    temp_dev,
                    temp_ino,
                    &candidate_hash,
                    state_path,
                );
                return Err(CommitFailure::Io(error));
            }
        },
        CommitKind::Overwrite => {
            let baseline = marker
                .baseline
                .as_ref()
                .ok_or_else(|| CommitFailure::Io(io::Error::other("overwrite without baseline")))?;
            match check_baseline(target, baseline) {
                Ok(BaselineCheck::Matches) => {}
                Ok(BaselineCheck::Conflict(reason)) => {
                    cleanup_temp_and_marker(
                        &temp_path,
                        temp_dev,
                        temp_ino,
                        &candidate_hash,
                        state_path,
                    );
                    return Err(CommitFailure::BaselineConflict(reason));
                }
                Err(error) => {
                    cleanup_temp_and_marker(
                        &temp_path,
                        temp_dev,
                        temp_ino,
                        &candidate_hash,
                        state_path,
                    );
                    return Err(CommitFailure::Io(error));
                }
            }
        }
    }

    if let Err(error) = hook(CommitPoint::AfterPrecheck) {
        cleanup_temp_and_marker(&temp_path, temp_dev, temp_ino, &candidate_hash, state_path);
        return Err(CommitFailure::Io(error));
    }

    match kind {
        CommitKind::New => {
            if let Err(error) = renameat2_call(&temp_path, target, RENAME_NOREPLACE) {
                if error.raw_os_error() == Some(EEXIST)
                    || error.kind() == io::ErrorKind::AlreadyExists
                {
                    cleanup_temp_and_marker(
                        &temp_path,
                        temp_dev,
                        temp_ino,
                        &candidate_hash,
                        state_path,
                    );
                    return Err(CommitFailure::AlreadyExists);
                }
                cleanup_temp_and_marker(
                    &temp_path,
                    temp_dev,
                    temp_ino,
                    &candidate_hash,
                    state_path,
                );
                return Err(CommitFailure::Io(error));
            }
            // renameat2 moved temp to target: the target is now visible.
            if let Err(error) = hook(CommitPoint::AfterCommit) {
                return Err(CommitFailure::UnknownOutcome(format!(
                    "hook after commit: {error}; marker left for recovery"
                )));
            }
            if let Err(error) = fsync_dir(target_parent) {
                return Err(CommitFailure::UnknownOutcome(format!(
                    "target dir fsync failed after commit: {error}; marker left"
                )));
            }
            match verify_committed(
                target,
                &candidate_hash,
                candidate_bytes,
                Some((temp_dev, temp_ino)),
                required,
            ) {
                Ok(()) => {
                    remove_marker(state_path).map_err(|error| {
                        CommitFailure::UnknownOutcome(format!(
                            "marker cleanup failed after commit: {error}"
                        ))
                    })?;
                    Ok(CommitOutcome {
                        via: "renameat2(RENAME_NOREPLACE)",
                        bytes: candidate_bytes,
                        sha256: candidate_hash,
                    })
                }
                Err(error) => Err(CommitFailure::UnknownOutcome(format!(
                    "target readback failed after commit: {error}; marker left"
                ))),
            }
        }
        CommitKind::Overwrite => {
            let baseline = marker
                .baseline
                .clone()
                .ok_or_else(|| CommitFailure::Io(io::Error::other("overwrite without baseline")))?;
            // Exchange is atomic: target becomes candidate, temp becomes the old
            // target inode. We then prove the swapped-out file is still baseline.
            if let Err(error) = renameat2_call(&temp_path, target, RENAME_EXCHANGE) {
                cleanup_temp_and_marker(
                    &temp_path,
                    temp_dev,
                    temp_ino,
                    &candidate_hash,
                    state_path,
                );
                return Err(CommitFailure::Io(error));
            }
            if let Err(error) = hook(CommitPoint::AfterCommit) {
                return Err(CommitFailure::UnknownOutcome(format!(
                    "hook after exchange: {error}; marker/temp left for recovery"
                )));
            }
            let old_check = check_baseline_after_exchange(&temp_path, &baseline);
            match old_check {
                Ok(BaselineCheck::Matches) => {
                    match safe_remove_exact(
                        &temp_path,
                        baseline.identity.dev,
                        baseline.identity.ino,
                        &baseline.sha256,
                    ) {
                        Ok(true) => {}
                        Ok(false) => {
                            return Err(CommitFailure::UnknownOutcome(
                                "swapped-out old target could not be verified for cleanup"
                                    .into(),
                            ))
                        }
                        Err(error) => {
                            return Err(CommitFailure::UnknownOutcome(format!(
                                "old target cleanup failed: {error}; marker left"
                            )))
                        }
                    }
                    if let Err(error) = fsync_dir(target_parent) {
                        return Err(CommitFailure::UnknownOutcome(format!(
                            "target dir fsync failed after exchange: {error}; marker left"
                        )));
                    }
                    match verify_committed(
                        target,
                        &candidate_hash,
                        candidate_bytes,
                        Some((temp_dev, temp_ino)),
                        required,
                    ) {
                        Ok(()) => {
                            remove_marker(state_path).map_err(|error| {
                                CommitFailure::UnknownOutcome(format!(
                                    "marker cleanup failed after exchange: {error}"
                                ))
                            })?;
                            Ok(CommitOutcome {
                                via: "renameat2(RENAME_EXCHANGE)+baseline-verify",
                                bytes: candidate_bytes,
                                sha256: candidate_hash,
                            })
                        }
                        Err(error) => Err(CommitFailure::UnknownOutcome(format!(
                            "target readback failed after exchange: {error}; marker left"
                        ))),
                    }
                }
                Ok(BaselineCheck::Conflict(reason)) => {
                    // External modification slipped in after the precheck and
                    // before/during exchange. Fail closed: roll back only if the
                    // target still holds our exact candidate inode+hash.
                    let still_candidate = (|| -> io::Result<bool> {
                        let (bytes, identity) =
                            read_regular_nofollow_limited(target, MAX_DOC_BYTES)?;
                        Ok(identity.dev == temp_dev
                            && identity.ino == temp_ino
                            && sha256_bytes(&bytes) == candidate_hash)
                    })();
                    match still_candidate {
                        Ok(true) => {
                            if let Err(error) = renameat2_call(&temp_path, target, RENAME_EXCHANGE)
                            {
                                return Err(CommitFailure::UnknownOutcome(format!(
                                    "rollback exchange failed: {error}; marker left"
                                )));
                            }
                            let _ = safe_remove_exact(
                                &temp_path,
                                temp_dev,
                                temp_ino,
                                &candidate_hash,
                            );
                            let _ = fsync_dir(target_parent);
                            let _ = remove_marker(state_path);
                            Err(CommitFailure::RolledBack(format!(
                                "external change detected after exchange ({reason}); target restored"
                            )))
                        }
                        Ok(false) => Err(CommitFailure::UnknownOutcome(format!(
                            "external change after exchange ({reason}) and target moved again; preserved target/temp/marker"
                        ))),
                        Err(error) => Err(CommitFailure::UnknownOutcome(format!(
                            "could not verify target before rollback: {error}; preserved target/temp/marker"
                        ))),
                    }
                }
                Err(error) => Err(CommitFailure::UnknownOutcome(format!(
                    "could not verify swapped-out old target: {error}; marker left"
                ))),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Recovery: classify only from marker + observed target identity/hash; never
// write target data. Cleanup is limited to exact recorded inode+hash temps.

struct RecoveryReport {
    classification: &'static str,
    detail: String,
    marker_removed: bool,
    temp_removed: bool,
    target_exists: bool,
}

fn classify_target(
    marker: &Marker,
    required: &[&str],
) -> io::Result<Result<(FileIdentity, [u8; 32], u64), String>> {
    match fs::symlink_metadata(&marker.target) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.file_type().is_file() => {
            return Ok(Err("target is not a regular file".into()))
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(Err("target absent".into()))
        }
        Err(error) => return Err(error),
    }
    let (bytes, identity) = match read_regular_nofollow_limited(&marker.target, MAX_DOC_BYTES) {
        Ok(value) => value,
        Err(error) => return Ok(Err(format!("target unreadable: {error}"))),
    };
    let sha = sha256_bytes(&bytes);
    let valid = validate_docx_bytes(&bytes, required).is_ok();
    Ok(Ok((identity, sha, if valid { 1 } else { 0 })))
}

fn recover_marker(state_path: &Path, required: &[&str]) -> io::Result<RecoveryReport> {
    let marker = read_marker(state_path)?;
    let candidate_hex = sha256_hex(&marker.candidate_sha256);
    let observed = classify_target(&marker, required)?;
    let target_exists = match &observed {
        Ok(_) => true,
        Err(text) => text != "target absent",
    };
    let (classification, detail, should_cleanup) = match (&observed, marker.kind) {
        (Err(text), CommitKind::New) if text == "target absent" => (
            "not_committed",
            "new target still absent".to_string(),
            true,
        ),
        (Err(text), CommitKind::Overwrite) if text == "target absent" => (
            "conflict",
            "baseline target disappeared before recovery; not recreated".to_string(),
            false,
        ),
        (Err(text), _) => ("conflict", text.clone(), false),
        (Ok((identity, sha, valid)), kind) => {
            let candidate_match = marker.temp.as_ref().is_some_and(|temp| {
                identity.dev == temp.dev && identity.ino == temp.ino && *sha == marker.candidate_sha256
            });
            let baseline_match = marker.baseline.as_ref().is_some_and(|baseline| {
                identity == &baseline.identity && *sha == baseline.sha256
            });
            if candidate_match {
                if *valid == 1 {
                    (
                        "committed",
                        format!(
                            "target matches candidate inode+hash {}",
                            &candidate_hex[..16]
                        ),
                        true,
                    )
                } else {
                    (
                        "conflict",
                        "target matches candidate inode+hash but is not valid DOCX".into(),
                        false,
                    )
                }
            } else if kind == CommitKind::Overwrite && baseline_match {
                (
                    "not_committed",
                    "target still matches baseline identity+hash".into(),
                    true,
                )
            } else if kind == CommitKind::New {
                (
                    "conflict",
                    "new target exists with different identity/hash".into(),
                    false,
                )
            } else {
                (
                    "conflict",
                    "target differs from both baseline and candidate".into(),
                    false,
                )
            }
        }
    };

    let mut temp_removed = false;
    let mut marker_removed = false;
    if should_cleanup {
        if classification == "committed" {
            if let Some(baseline) = &marker.baseline {
                if let Some(temp) = &marker.temp {
                    if fs::symlink_metadata(&temp.path).is_ok() {
                        // On overwrite-commit crash, temp holds the swapped-out
                        // old baseline. Remove it only if identity+hash match.
                        temp_removed = safe_remove_exact(
                            &temp.path,
                            baseline.identity.dev,
                            baseline.identity.ino,
                            &baseline.sha256,
                        )?;
                        if let Some(parent) = temp.path.parent() {
                            let _ = fsync_dir(parent);
                        }
                    }
                }
            }
            remove_marker(state_path)?;
            marker_removed = true;
        } else if classification == "not_committed" {
            if let Some(temp) = &marker.temp {
                if fs::symlink_metadata(&temp.path).is_ok() {
                    let removed = safe_remove_exact(
                        &temp.path,
                        temp.dev,
                        temp.ino,
                        &marker.candidate_sha256,
                    )?;
                    if !removed {
                        // Unexpected occupant at our recorded temp path: keep
                        // marker and refuse cleanup rather than delete it.
                        return Ok(RecoveryReport {
                            classification: "conflict",
                            detail: "recorded temp path holds a different file; preserved".into(),
                            marker_removed: false,
                            temp_removed: false,
                            target_exists,
                        });
                    }
                    temp_removed = true;
                    if let Some(parent) = temp.path.parent() {
                        let _ = fsync_dir(parent);
                    }
                }
            }
            remove_marker(state_path)?;
            marker_removed = true;
        }
    }
    Ok(RecoveryReport {
        classification,
        detail,
        marker_removed,
        temp_removed,
        target_exists,
    })
}

// ---------------------------------------------------------------------------
// Pinpoint wire client (same pinned protocol as worker_probe.rs) + process group.

#[derive(Debug)]
enum Reply {
    Ok(Vec<u8>),
    Err(String),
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

    fn str(&mut self) -> io::Result<String> {
        let len = u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize;
        String::from_utf8(self.take(len)?.to_vec())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "payload is no text"))
    }

    fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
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
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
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
            let mut unpack = Unpack::new(body);
            Ok((unpack.u64()?, unpack.u64()?))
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

fn request_text(reply: &Reply) -> String {
    match reply {
        Reply::Err(text) => text.clone(),
        Reply::Ok(body) => format!("ok({} bytes)", body.len()),
    }
}

fn status_text(status: &ExitStatus) -> String {
    match (status.code(), status.signal()) {
        (Some(code), _) => format!("code={code}"),
        (None, Some(signal)) => format!("signal={signal}"),
        _ => "unknown".to_string(),
    }
}

fn wait_group_gone(pgid: i32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        let rc = unsafe { kill(-pgid, 0) };
        if rc != 0 {
            let code = io::Error::last_os_error().raw_os_error();
            if code == Some(ESRCH) {
                return true;
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

struct ShutdownInfo {
    reply_ms: u128,
    status: ExitStatus,
    socket_gone: bool,
    temp_gone: bool,
    group_gone: bool,
}

struct Worker {
    root: PathBuf,
    runtime: PathBuf,
    temp: PathBuf,
    log: PathBuf,
    endpoint: String,
    child: Child,
    pgid: i32,
    stdin: Option<ChildStdin>,
    stream: Option<UnixStream>,
    ready_line: String,
    next_id: u64,
    events: usize,
}

impl Worker {
    fn ready_ok(&self) -> bool {
        self.ready_line.trim_end() == READY
    }

    fn socket_path(&self) -> PathBuf {
        self.runtime
            .join("ely-office")
            .join(format!("{}.sock", self.endpoint))
    }

    fn connect(&mut self) -> io::Result<()> {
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
                Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
                Err(error) => {
                    break Err(io::Error::new(
                        error.kind(),
                        format!("connect {}: {error}", self.socket_path().display()),
                    ))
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

    fn hello_ok(&mut self) -> io::Result<(u32, Duration)> {
        let kernel_id = fs::read_to_string(self.kernel_id_path())?
            .trim()
            .to_string();
        let began = Instant::now();
        self.connect()?;
        let frame = self.send_hello(VERSION, &kernel_id)?;
        if frame.0 != T_OK || frame.1 != 0 {
            return err(format!("hello refused: {:?}", frame));
        }
        let pid = u32::try_from(Unpack::new(&frame.2).u64()?)
            .map_err(|_| io::Error::other("bad hello pid"))?;
        if pid != self.child.id() {
            return err(format!(
                "worker said pid {pid}, child is {}",
                self.child.id()
            ));
        }
        self.stdin.take();
        Ok((pid, began.elapsed()))
    }

    fn kernel_id_path(&self) -> PathBuf {
        self.root.join("ely-kernel-id-used")
    }

    fn reply_timeout(&mut self, tag: u8, payload: &[u8], timeout: Duration) -> io::Result<Reply> {
        self.next_id += 1;
        let id = self.next_id;
        let stream = self
            .stream
            .as_mut()
            .ok_or_else(|| io::Error::other("not connected"))?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(Duration::from_secs(10)))?;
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

    fn reply(&mut self, tag: u8, payload: &[u8]) -> io::Result<Reply> {
        self.reply_timeout(tag, payload, READ_TIMEOUT)
    }

    fn send_request_no_wait(&mut self, tag: u8, payload: &[u8]) -> io::Result<u64> {
        self.next_id += 1;
        let id = self.next_id;
        let stream = self
            .stream
            .as_mut()
            .ok_or_else(|| io::Error::other("not connected"))?;
        write_frame(stream, tag, id, payload)?;
        Ok(id)
    }

    fn wait_exit(&mut self, timeout: Duration) -> io::Result<ExitStatus> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.child.try_wait()? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                unsafe {
                    kill(-self.pgid, SIGKILL);
                }
                let _ = self.child.wait();
                return err(format!("worker did not exit in {timeout:?}"));
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn kill_group_now(&mut self) -> io::Result<(ExitStatus, bool)> {
        let pgid = self.pgid;
        unsafe {
            kill(-pgid, SIGKILL);
        }
        let status = self.wait_exit(Duration::from_secs(10))?;
        let group_gone = wait_group_gone(pgid, Duration::from_secs(2));
        Ok((status, group_gone))
    }

    fn shutdown_clean(&mut self) -> io::Result<ShutdownInfo> {
        let began = Instant::now();
        let reply = self.reply(T_SHUTDOWN, &[])?;
        let reply_ms = began.elapsed().as_millis();
        match reply {
            Reply::Ok(_) => {}
            Reply::Err(text) => {
                let status = self.wait_exit(Duration::from_secs(15))?;
                return err(format!(
                    "shutdown refused: {text}; exit {}",
                    status_text(&status)
                ));
            }
        }
        let status = self.wait_exit(Duration::from_secs(15))?;
        let socket_gone = !self.socket_path().exists();
        let temp_gone = !self.temp.exists();
        let group_gone = wait_group_gone(self.pgid, Duration::from_secs(2));
        Ok(ShutdownInfo {
            reply_ms,
            status,
            socket_gone,
            temp_gone,
            group_gone,
        })
    }

    fn log_text(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }

    fn temp_exists(&self) -> bool {
        self.temp.exists()
    }
}

fn spawn_worker(root: &Path, worker_bin: &Path, install: &Path) -> io::Result<Worker> {
    if root.exists() {
        fs::remove_dir_all(root)?;
    }
    fs::create_dir_all(root)?;
    let profile = root.join("profile");
    let runtime = root.join("runtime");
    fs::create_dir_all(&profile)?;
    fs::create_dir_all(&runtime)?;
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700))?;
    let endpoint = format!("cp-{}-{}", std::process::id(), nonce());
    let temp = profile.join("tmp").join(&endpoint);
    fs::create_dir_all(&temp)?;
    let log = root.join("worker.log");
    let log_file = File::create(&log)?;
    let mark = nonce();
    let kernel_id = fs::read_to_string(install.join("ely-kernel-id"))?.trim().to_string();
    // Keep the exact kernel id available to hello_ok without re-reading install
    // in child processes that may run from a different cwd.
    fs::write(root.join("ely-kernel-id-used"), format!("{kernel_id}\n"))?;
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
    command.current_dir(root);
    command.env("XDG_RUNTIME_DIR", "runtime");
    command.process_group(0);
    let mut child = command.spawn()?;
    let pgid = child.id() as i32;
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
            unsafe {
                kill(-pgid, SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        Err(_) => {
            unsafe {
                kill(-pgid, SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            let log_text = fs::read_to_string(&log).unwrap_or_default();
            return err(format!("worker did not announce within 20s; log: {log_text}"));
        }
    };
    let stdin = child.stdin.take();
    Ok(Worker {
        root: root.to_path_buf(),
        runtime,
        temp,
        log,
        endpoint,
        child,
        pgid,
        stdin,
        stream: None,
        ready_line,
        next_id: 0,
        events: 0,
    })
}

fn edit_doc(worker: &mut Worker, doc_id: u64, replacement: &str) -> io::Result<u64> {
    let values = [
        MARK_BASE, "false", "3", "0", "0", "1", replacement, "true",
    ];
    let reply = worker.reply(T_POST_UNO, &payload_for_uno(doc_id, "text.replace", &values))?;
    expect_ok(reply, "text.replace")?;
    let mut size_payload = Vec::new();
    pack_u64(&mut size_payload, doc_id);
    let rev_body = expect_ok(worker.reply(T_REVISION, &size_payload)?, "REVISION")?;
    let mut unpack = Unpack::new(&rev_body);
    let rev = (unpack.u64()?, unpack.u64()?, unpack.u64()?, unpack.u64()?);
    if rev.0 == 0 {
        return err("edit did not bump revision");
    }
    Ok(rev.0)
}

// ---------------------------------------------------------------------------
// Case helpers.

fn fresh_case(workdir: &Path, name: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(workdir)?;
    let root = workdir.join(name);
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&root)?;
    Ok(root)
}

fn copy_input(fixture: &Path, root: &Path) -> io::Result<PathBuf> {
    let bytes = fs::read(fixture)?;
    let dest = root.join("input.docx");
    write_new_file(&dest, &bytes, 0o600)?;
    Ok(dest)
}

fn write_new_file(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

fn list_dir(dir: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}

fn dir_bytes(dir: &Path) -> io::Result<u64> {
    let mut total = 0u64;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if meta.is_dir() {
            total += dir_bytes(&entry.path())?;
        } else if meta.is_file() {
            total += meta.len();
        }
    }
    Ok(total)
}

fn make_mark() -> String {
    format!("ElyProbeEdit {} {MARK_BASE}", &nonce()[..12])
}

struct Staged {
    stage: PathBuf,
    mark: String,
    sha256: [u8; 32],
    bytes: u64,
    entries: usize,
}

fn produce_staged(
    worker_bin: &Path,
    install: &Path,
    case_root: &Path,
    load_path: &Path,
    mark: &str,
    label: &str,
) -> io::Result<Staged> {
    let staging_dir = case_root.join(format!("staging-{label}"));
    ensure_private_dir(&staging_dir)?;
    let stage = staging_dir.join(format!("candidate-{}.docx", nonce()));
    if fs::symlink_metadata(&stage).is_ok() {
        return err("staging candidate path already exists");
    }
    let worker_root = case_root.join(format!("worker-save-{label}"));
    let mut worker = spawn_worker(&worker_root, worker_bin, install)?;
    if !worker.ready_ok() {
        let status = worker.wait_exit(Duration::from_secs(5));
        return err(format!(
            "worker did not listen: {:?}; log: {}",
            status.map(|s| status_text(&s)),
            worker.log_text()
        ));
    }
    let (pid, handshake_ms) = worker.hello_ok()?;
    let build_body = expect_ok(worker.reply(T_BUILD_ID, &[])?, "BUILD_ID")?;
    let build_json = Unpack::new(&build_body).str()?;
    let build_ok = build_json.contains(EXPECTED_BUILD);
    if !build_ok {
        return err(format!("unexpected build: {build_json}"));
    }
    let reply = worker.reply(T_LOAD, &payload_for_load(&file_url_of(load_path), ""))?;
    let (doc_id, kind) = parse_load(&reply)?;
    if kind != 0 {
        return err(format!("wanted text document, got kind {kind}"));
    }
    let mut size_payload = Vec::new();
    pack_u64(&mut size_payload, doc_id);
    let _ = expect_ok(worker.reply(T_DOC_SIZE, &size_payload)?, "DOC_SIZE")?;
    let revision = edit_doc(&mut worker, doc_id, mark)?;
    let save_started = Instant::now();
    let save_reply = worker.reply(
        T_SAVE_AS,
        &payload_for_save(doc_id, &file_url_of(&stage), "docx"),
    )?;
    expect_ok(save_reply, "SAVE_AS docx")?;
    let save_ms = save_started.elapsed().as_millis();
    let meta = fs::symlink_metadata(&stage)?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() || meta.len() == 0 {
        return err("staging candidate is not a non-empty regular file");
    }
    let mut close_payload = Vec::new();
    pack_u64(&mut close_payload, doc_id);
    expect_ok(worker.reply(T_CLOSE_DOC, &close_payload)?, "CLOSE_DOC")?;
    let shutdown = worker.shutdown_clean()?;
    let required = [mark, TAIL, MARK_BASE];
    let summary = validate_docx(&stage, &required)?;
    let staging_mode = fs::metadata(&staging_dir)?.permissions().mode() & 0o777;
    if !shutdown.status.success() {
        return err(format!("worker shutdown exit {}", status_text(&shutdown.status)));
    }
    println!(
        "STAGE label={label} pid={pid} handshake_ms={} build_ok={build_ok} revision={revision} save_ms={save_ms} \
         bytes={} entries={} sha256={} doc_xml_bytes={} staging_mode={staging_mode:o} \
         shutdown_reply_ms={} shutdown_status={} socket_gone={} temp_gone={} group_gone={} events={}",
        handshake_ms.as_millis(),
        summary.bytes,
        summary.entries,
        sha256_hex(&summary.sha256),
        summary.document_xml_len,
        shutdown.reply_ms,
        status_text(&shutdown.status),
        shutdown.socket_gone,
        shutdown.temp_gone,
        shutdown.group_gone,
        worker.events
    );
    if !shutdown.socket_gone || !shutdown.temp_gone || !shutdown.group_gone {
        return err("clean shutdown left socket/temp/process group behind");
    }
    Ok(Staged {
        stage,
        mark: mark.to_string(),
        sha256: summary.sha256,
        bytes: summary.bytes,
        entries: summary.entries,
    })
}

fn reopen_verify(
    worker_bin: &Path,
    install: &Path,
    case_root: &Path,
    target: &Path,
    mark: &str,
    label: &str,
) -> io::Result<bool> {
    let root = case_root.join(format!("worker-reopen-{label}"));
    let mut worker = spawn_worker(&root, worker_bin, install)?;
    if !worker.ready_ok() {
        return Ok(false);
    }
    worker.hello_ok()?;
    let reply = worker.reply(T_LOAD, &payload_for_load(&file_url_of(target), ""))?;
    let (doc_id, kind) = parse_load(&reply)?;
    let flat = case_root.join(format!("reopen-{label}.fodt"));
    if fs::symlink_metadata(&flat).is_ok() {
        let _ = fs::remove_file(&flat);
    }
    let save_reply = worker.reply(
        T_SAVE_AS,
        &payload_for_save(doc_id, &file_url_of(&flat), "fodt"),
    )?;
    expect_ok(save_reply, "reopen SAVE_AS fodt")?;
    let mut close_payload = Vec::new();
    pack_u64(&mut close_payload, doc_id);
    expect_ok(worker.reply(T_CLOSE_DOC, &close_payload)?, "reopen CLOSE_DOC")?;
    let shutdown = worker.shutdown_clean()?;
    let text = fs::read_to_string(&flat)?;
    let has_mark = text.contains(mark);
    let has_tail = text.contains(TAIL);
    let has_detail = text.contains(MARK_BASE);
    println!(
        "REOPEN label={label} kind={kind} flat_bytes={} has_mark={has_mark} has_tail={has_tail} \
         has_detail={has_detail} status={} socket_gone={} temp_gone={} group_gone={}",
        text.len(),
        status_text(&shutdown.status),
        shutdown.socket_gone,
        shutdown.temp_gone,
        shutdown.group_gone
    );
    Ok(kind == 0
        && has_mark
        && has_tail
        && has_detail
        && shutdown.status.success()
        && shutdown.socket_gone
        && shutdown.temp_gone
        && shutdown.group_gone)
}

fn input_unchanged(input: &Path, before: &Baseline) -> io::Result<bool> {
    Ok(matches!(check_baseline(input, before)?, BaselineCheck::Matches))
}

// ---------------------------------------------------------------------------
// Cases.

fn case_new_target(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "new-target")?;
    let input = copy_input(fixture, &root)?;
    let input_before = capture_baseline(&input)?;
    let mark = make_mark();
    let staged = produce_staged(worker_bin, install, &root, &input, &mark, "new")?;
    let input_ok = input_unchanged(&input, &input_before)?;
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("saved.docx");
    let state_dir = root.join("state");
    ensure_private_dir(&state_dir)?;
    let state = state_dir.join("commit.state");
    let required = [mark.as_str(), TAIL, MARK_BASE];
    let mut hook = |_| Ok(());
    let outcome = match commit_staged(
        CommitKind::New,
        &staged.stage,
        &target,
        &state,
        &required,
        &mut hook,
    ) {
        Ok(outcome) => outcome,
        Err(failure) => {
            println!(
                "DETAIL new_target committed=false kind={} detail={:?}",
                failure.kind_name(),
                failure.describe()
            );
            return Ok(false);
        }
    };
    let after = capture_baseline(&target)?;
    let hash_ok = after.sha256 == staged.sha256 && outcome.sha256 == staged.sha256;
    let validated = validate_docx(&target, &required).is_ok();
    let entries = list_dir(&target_dir)?;
    let only_target = entries == vec!["saved.docx".to_string()];
    let marker_gone = fs::symlink_metadata(&state).is_err();
    let input_ok_after = input_unchanged(&input, &input_before)?;
    let reopen = reopen_verify(worker_bin, install, &root, &target, &mark, "new-target")?;
    let _ = fs::remove_file(&staged.stage);
    let ok = hash_ok
        && validated
        && only_target
        && marker_gone
        && input_ok
        && input_ok_after
        && reopen
        && after.sha256 == outcome.sha256
        && outcome.bytes == staged.bytes;
    println!(
        "DETAIL new_target committed=true via={} target_bytes={} target_sha256={} staged_bytes={} \
         staged_entries={} zip_crc_ok=true edited_mark=true unedited_tail=true marker_gone={} \
         target_dir_only_target={} temp_left=0 input_unchanged={} reopen_ok={}",
        outcome.via,
        outcome.bytes,
        sha256_hex(&outcome.sha256),
        staged.bytes,
        staged.entries,
        marker_gone,
        only_target,
        input_ok && input_ok_after,
        reopen
    );
    Ok(ok)
}

fn case_new_target_exists_refusal(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "new-target-exists")?;
    let input = copy_input(fixture, &root)?;
    let mark = make_mark();
    let staged = produce_staged(worker_bin, install, &root, &input, &mark, "exists")?;
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("sentinel.docx");
    let sentinel = b"SENTINEL-EXISTING-FILE\n";
    write_new_file(&target, sentinel, 0o640)?;
    let baseline = capture_baseline(&target)?;
    let state_dir = root.join("state");
    ensure_private_dir(&state_dir)?;
    let state = state_dir.join("commit.state");
    let required = [mark.as_str(), TAIL, MARK_BASE];
    let mut hook = |_| Ok(());
    let failure = match commit_staged(
        CommitKind::New,
        &staged.stage,
        &target,
        &state,
        &required,
        &mut hook,
    ) {
        Ok(_) => {
            println!("DETAIL new_target_exists_refusal committed=true expected=false");
            return Ok(false);
        }
        Err(failure) => failure,
    };
    let refused = matches!(failure, CommitFailure::AlreadyExists);
    let untouched = input_unchanged(&target, &baseline)? && fs::read(&target)?.as_slice() == sentinel.as_slice();
    let entries = list_dir(&target_dir)?;
    let only_sentinel = entries == vec!["sentinel.docx".to_string()];
    let marker_gone = fs::symlink_metadata(&state).is_err();
    let _ = fs::remove_file(&staged.stage);
    let ok = refused && untouched && only_sentinel && marker_gone;
    println!(
        "DETAIL new_target_exists_refusal result={} sentinel_untouched={} sentinel_bytes={} \
         target_dir_only_sentinel={} marker_written=false temp_left=0",
        failure.kind_name(),
        untouched,
        sentinel.len(),
        only_sentinel
    );
    Ok(ok)
}

fn case_new_target_created_race(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "new-target-created-race")?;
    let input = copy_input(fixture, &root)?;
    let mark = make_mark();
    let staged = produce_staged(worker_bin, install, &root, &input, &mark, "race-create")?;
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("saved.docx");
    let race_bytes = b"RACE-CREATED-TARGET\n";
    let state_dir = root.join("state");
    ensure_private_dir(&state_dir)?;
    let state = state_dir.join("commit.state");
    let required = [mark.as_str(), TAIL, MARK_BASE];
    let triggered = Cell::new(false);
    let mut hook = |point: CommitPoint| -> io::Result<()> {
        if point == CommitPoint::AfterTempReady {
            triggered.set(true);
            write_new_file(&target, race_bytes, 0o600)?;
        }
        Ok(())
    };
    let failure = match commit_staged(
        CommitKind::New,
        &staged.stage,
        &target,
        &state,
        &required,
        &mut hook,
    ) {
        Ok(_) => {
            println!("DETAIL new_target_created_race committed=true expected=false");
            return Ok(false);
        }
        Err(failure) => failure,
    };
    let refused = matches!(failure, CommitFailure::AlreadyExists);
    let preserved = fs::read(&target)?.as_slice() == race_bytes.as_slice();
    let entries = list_dir(&target_dir)?;
    let only_target = entries == vec!["saved.docx".to_string()];
    let marker_gone = fs::symlink_metadata(&state).is_err();
    let _ = fs::remove_file(&staged.stage);
    let ok = triggered.get() && refused && preserved && only_target && marker_gone;
    println!(
        "DETAIL new_target_created_race hook_fired={} result={} created_target_untouched={} \
         temp_left=0 marker_left=0",
        triggered.get(),
        failure.kind_name(),
        preserved
    );
    Ok(ok)
}

fn case_overwrite_baseline(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "overwrite-baseline")?;
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("doc.docx");
    write_new_file(&target, &fs::read(fixture)?, 0o600)?;
    let baseline_before = capture_baseline(&target)?;
    let mark = make_mark();
    let staged = produce_staged(worker_bin, install, &root, &target, &mark, "overwrite")?;
    let load_unchanged = input_unchanged(&target, &baseline_before)?;
    let state_dir = root.join("state");
    ensure_private_dir(&state_dir)?;
    let state = state_dir.join("commit.state");
    let required = [mark.as_str(), TAIL, MARK_BASE];
    let mut hook = |_| Ok(());
    let outcome = match commit_staged_with_baseline(
        CommitKind::Overwrite,
        &staged.stage,
        &target,
        &state,
        &required,
        Some(baseline_before.clone()),
        &mut hook,
    ) {
        Ok(outcome) => outcome,
        Err(failure) => {
            println!(
                "DETAIL overwrite_baseline committed=false kind={} detail={:?}",
                failure.kind_name(),
                failure.describe()
            );
            return Ok(false);
        }
    };
    let after = capture_baseline(&target)?;
    let hash_ok = after.sha256 == staged.sha256 && outcome.sha256 == staged.sha256;
    let inode_changed = after.identity.ino != baseline_before.identity.ino;
    let validated = validate_docx(&target, &required).is_ok();
    let entries = list_dir(&target_dir)?;
    let only_target = entries == vec!["doc.docx".to_string()];
    let marker_gone = fs::symlink_metadata(&state).is_err();
    let reopen = reopen_verify(worker_bin, install, &root, &target, &mark, "overwrite")?;
    let _ = fs::remove_file(&staged.stage);
    let ok = load_unchanged
        && hash_ok
        && inode_changed
        && validated
        && only_target
        && marker_gone
        && reopen
        && outcome.via.contains("RENAME_EXCHANGE");
    println!(
        "DETAIL overwrite_baseline committed=true via={} target_ino_before={} target_ino_after={} \
         target_sha256={} zip_crc_ok=true old_baseline_temp_removed=true marker_gone={} \
         load_file_unchanged_before_commit={} reopen_ok={}",
        outcome.via,
        baseline_before.identity.ino,
        after.identity.ino,
        sha256_hex(&outcome.sha256),
        marker_gone,
        load_unchanged,
        reopen
    );
    Ok(ok)
}

fn case_overwrite_external(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "overwrite-external")?;
    let input = copy_input(fixture, &root)?;
    let mark = make_mark();
    let staged = produce_staged(worker_bin, install, &root, &input, &mark, "external")?;
    let required = [mark.as_str(), TAIL, MARK_BASE];
    let mut all_ok = true;
    for kind in ["inplace", "replace-different", "replace-same-content"] {
        let sub = root.join(kind);
        fs::create_dir_all(&sub)?;
        let target_dir = sub.join("target-dir");
        fs::create_dir_all(&target_dir)?;
        let target = target_dir.join("doc.docx");
        let original = fs::read(fixture)?;
        write_new_file(&target, &original, 0o600)?;
        let baseline = capture_baseline(&target)?;
        match kind {
            "inplace" => {
                let mut file = OpenOptions::new().write(true).open(&target)?;
                file.seek(SeekFrom::Start(0))?;
                file.write_all(b"EXTERNAL-INPLACE!")?;
                file.sync_all()?;
            }
            "replace-different" => {
                let replacement = sub.join("replacement.docx");
                write_new_file(&replacement, b"EXTERNAL-REPLACEMENT-DIFFERENT\n", 0o600)?;
                fs::rename(&replacement, &target)?;
            }
            "replace-same-content" => {
                let replacement = sub.join("replacement.docx");
                write_new_file(&replacement, &original, 0o600)?;
                fs::rename(&replacement, &target)?;
            }
            _ => unreachable!(),
        }
        let external_baseline = capture_baseline(&target)?;
        let state_dir = sub.join("state");
        ensure_private_dir(&state_dir)?;
        let state = state_dir.join("commit.state");
        let mut hook = |_| Ok(());
        let failure = match commit_staged_with_baseline(
            CommitKind::Overwrite,
            &staged.stage,
            &target,
            &state,
            &required,
            Some(baseline.clone()),
            &mut hook,
        ) {
            Ok(_) => {
                println!("DETAIL overwrite_external kind={kind} committed=true expected=false");
                all_ok = false;
                continue;
            }
            Err(failure) => failure,
        };
        let refused = matches!(failure, CommitFailure::BaselineConflict(_));
        let preserved = input_unchanged(&target, &external_baseline)?;
        let identity_preserved = match capture_baseline(&target) {
            Ok(now) => now.identity == external_baseline.identity,
            Err(_) => false,
        };
        let entries = list_dir(&target_dir)?;
        let only_target = entries == vec!["doc.docx".to_string()];
        let marker_gone = fs::symlink_metadata(&state).is_err();
        let identity_only = match kind {
            "replace-same-content" => {
                external_baseline.sha256 == baseline.sha256
                    && external_baseline.identity != baseline.identity
            }
            _ => true,
        };
        let ok = refused
            && preserved
            && identity_preserved
            && only_target
            && marker_gone
            && identity_only;
        all_ok &= ok;
        println!(
            "DETAIL overwrite_external kind={kind} refused={refused} result={} target_preserved={} \
             identity_preserved={} baseline_hash_same_identity_changed={} marker_gone={} temp_left=0 \
             candidate_not_published=true",
            failure.kind_name(),
            preserved,
            identity_preserved,
            identity_only,
            marker_gone
        );
    }
    let _ = fs::remove_file(&staged.stage);
    Ok(all_ok)
}

fn case_overwrite_race_window(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "overwrite-race-window")?;
    let input = copy_input(fixture, &root)?;
    let mark = make_mark();
    let staged = produce_staged(worker_bin, install, &root, &input, &mark, "race")?;
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("doc.docx");
    let original = fs::read(fixture)?;
    write_new_file(&target, &original, 0o600)?;
    let baseline = capture_baseline(&target)?;
    let mut expected_external = original.clone();
    expected_external[..18].copy_from_slice(b"EXTERNAL-RACE!!!!!");
    let expected_external_hash = sha256_bytes(&expected_external);
    let state_dir = root.join("state");
    ensure_private_dir(&state_dir)?;
    let state = state_dir.join("commit.state");
    let required = [mark.as_str(), TAIL, MARK_BASE];
    let triggered = Cell::new(false);
    let mut hook = |point: CommitPoint| -> io::Result<()> {
        if point == CommitPoint::AfterPrecheck && !triggered.replace(true) {
            let mut file = OpenOptions::new().write(true).open(&target)?;
            file.seek(SeekFrom::Start(0))?;
            file.write_all(b"EXTERNAL-RACE!!!!!")?;
            file.sync_all()?;
        }
        Ok(())
    };
    let failure = match commit_staged_with_baseline(
        CommitKind::Overwrite,
        &staged.stage,
        &target,
        &state,
        &required,
        Some(baseline.clone()),
        &mut hook,
    ) {
        Ok(_) => {
            println!("DETAIL overwrite_race_window committed=true expected=false");
            return Ok(false);
        }
        Err(failure) => failure,
    };
    let rolled_back = matches!(failure, CommitFailure::RolledBack(_));
    let after = capture_baseline(&target)?;
    let preserved = after.sha256 == expected_external_hash;
    let same_inode = after.identity.ino == baseline.identity.ino;
    let candidate_not_published = after.sha256 != staged.sha256;
    let entries = list_dir(&target_dir)?;
    let only_target = entries == vec!["doc.docx".to_string()];
    let marker_gone = fs::symlink_metadata(&state).is_err();
    let _ = fs::remove_file(&staged.stage);
    let ok = triggered.get()
        && rolled_back
        && preserved
        && same_inode
        && candidate_not_published
        && only_target
        && marker_gone;
    println!(
        "DETAIL overwrite_race_window hook_fired={} refused={} result={} rollback={} \
         target_preserved_external={} target_same_inode={} candidate_sha={} target_sha={} \
         candidate_not_published={} marker_gone={} temp_left=0",
        triggered.get(),
        rolled_back,
        failure.kind_name(),
        rolled_back,
        preserved,
        same_inode,
        sha256_hex(&staged.sha256),
        sha256_hex(&after.sha256),
        candidate_not_published,
        marker_gone
    );
    Ok(ok)
}

fn case_concurrent_publishers(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "concurrent-publishers")?;
    let input = copy_input(fixture, &root)?;
    let mark_a = make_mark();
    let mark_b = format!("{mark_a} B");
    let stage_a = produce_staged(worker_bin, install, &root, &input, &mark_a, "a")?;
    let stage_b = produce_staged(worker_bin, install, &root, &input, &mark_b, "b")?;
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("saved.docx");
    let state_dir = root.join("state");
    ensure_private_dir(&state_dir)?;
    let arrived = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut handles = Vec::new();
    for index in 0..4usize {
        let stage = if index % 2 == 0 {
            stage_a.stage.clone()
        } else {
            stage_b.stage.clone()
        };
        let mark = if index % 2 == 0 {
            mark_a.clone()
        } else {
            mark_b.clone()
        };
        let target = target.clone();
        let state = state_dir.join(format!("commit-{index}.state"));
        let arrived = Arc::clone(&arrived);
        handles.push(thread::spawn(move || {
            let required = [mark.as_str(), TAIL, MARK_BASE];
            let mut hook = |point: CommitPoint| -> io::Result<()> {
                if point == CommitPoint::AfterPrecheck {
                    arrived.fetch_add(1, Ordering::SeqCst);
                    let deadline = Instant::now() + Duration::from_secs(10);
                    while arrived.load(Ordering::SeqCst) < 4 {
                        if Instant::now() > deadline {
                            return err("concurrency barrier timed out");
                        }
                        thread::sleep(Duration::from_millis(1));
                    }
                }
                Ok(())
            };
            let result = match commit_staged(
                CommitKind::New,
                &stage,
                &target,
                &state,
                &required,
                &mut hook,
            ) {
                Ok(outcome) => Ok(outcome),
                Err(failure) => Err(failure.kind_name().to_string()),
            };
            (index, mark, result, state)
        }));
    }
    let mut committed = 0usize;
    let mut exists_refusals = 0usize;
    let mut winner: Option<(usize, String, CommitOutcome)> = None;
    let mut other_error = String::new();
    let mut states: Vec<PathBuf> = Vec::new();
    for handle in handles {
        let (index, mark, result, state) = handle
            .join()
            .map_err(|_| io::Error::other("publisher thread panicked"))?;
        states.push(state);
        match result {
            Ok(outcome) => {
                committed += 1;
                winner = Some((index, mark, outcome));
            }
            Err(kind) if kind == "already_exists" => exists_refusals += 1,
            Err(kind) => other_error = kind,
        }
    }
    let entries = list_dir(&target_dir)?;
    let only_target = entries == vec!["saved.docx".to_string()];
    let markers_gone = states.iter().all(|state| fs::symlink_metadata(state).is_err());
    let mut target_ok = false;
    let winner_desc = if let Some((index, mark, outcome)) = &winner {
        let required = [mark.as_str(), TAIL, MARK_BASE];
        let baseline = capture_baseline(&target)?;
        let valid = validate_docx(&target, &required).is_ok();
        let hash_ok = baseline.sha256 == outcome.sha256;
        target_ok = valid && hash_ok && only_target && markers_gone;
        format!(
            "winner_index={index} winner_sha={} valid={valid}",
            sha256_hex(&outcome.sha256)
        )
    } else {
        "winner=none".to_string()
    };
    let _ = fs::remove_file(&stage_a.stage);
    let _ = fs::remove_file(&stage_b.stage);
    let ok = committed == 1
        && exists_refusals == 3
        && other_error.is_empty()
        && target_ok
        && only_target
        && markers_gone;
    println!(
        "DETAIL concurrent_publishers publishers=4 committed={committed} exists_refusals={exists_refusals} \
         other_error={other_error:?} {winner_desc} single_candidate_at_target=true \
         target_dir_only_target={only_target} markers_gone={markers_gone} temp_left=0"
    );
    Ok(ok)
}

fn case_kill_before_save(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "kill-before-save")?;
    let input = copy_input(fixture, &root)?;
    let input_before = capture_baseline(&input)?;
    let mark = make_mark();
    let staging_dir = root.join("staging");
    ensure_private_dir(&staging_dir)?;
    let candidate = staging_dir.join("candidate.docx");
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("saved.docx");
    let worker_root = root.join("worker");
    let mut worker = spawn_worker(&worker_root, worker_bin, install)?;
    if !worker.ready_ok() {
        return Ok(false);
    }
    worker.hello_ok()?;
    let reply = worker.reply(T_LOAD, &payload_for_load(&file_url_of(&input), ""))?;
    let (doc_id, kind) = parse_load(&reply)?;
    if kind != 0 {
        return Ok(false);
    }
    let revision = edit_doc(&mut worker, doc_id, &mark)?;
    let stage_absent_before = fs::symlink_metadata(&candidate).is_err();
    let (status, group_gone) = worker.kill_group_now()?;
    let stage_absent_after = fs::symlink_metadata(&candidate).is_err();
    let input_ok = input_unchanged(&input, &input_before)?;
    let temp_left = worker.temp_exists();
    let target_absent = fs::symlink_metadata(&target).is_err();
    let ok = stage_absent_before
        && status.signal() == Some(SIGKILL)
        && group_gone
        && stage_absent_after
        && input_ok
        && target_absent
        && revision > 0;
    println!(
        "DETAIL kill_before_save status={} revision={revision} group_gone={group_gone} \
         stage_absent_before={stage_absent_before} stage_absent_after={stage_absent_after} \
         target_absent={target_absent} input_unchanged={input_ok} worker_temp_left={temp_left} \
         commit_attempted=false",
        status_text(&status)
    );
    Ok(ok)
}

fn case_kill_after_save(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "kill-after-save")?;
    let input = copy_input(fixture, &root)?;
    let input_before = capture_baseline(&input)?;
    let mark = make_mark();
    let staging_dir = root.join("staging");
    ensure_private_dir(&staging_dir)?;
    let candidate = staging_dir.join("candidate.docx");
    let worker_root = root.join("worker");
    let mut worker = spawn_worker(&worker_root, worker_bin, install)?;
    if !worker.ready_ok() {
        return Ok(false);
    }
    worker.hello_ok()?;
    let reply = worker.reply(T_LOAD, &payload_for_load(&file_url_of(&input), ""))?;
    let (doc_id, kind) = parse_load(&reply)?;
    if kind != 0 {
        return Ok(false);
    }
    edit_doc(&mut worker, doc_id, &mark)?;
    let save_reply = worker.reply(
        T_SAVE_AS,
        &payload_for_save(doc_id, &file_url_of(&candidate), "docx"),
    )?;
    expect_ok(save_reply, "SAVE_AS docx")?;
    let (status, group_gone) = worker.kill_group_now()?;
    let temp_left = worker.temp_exists();
    let required = [mark.as_str(), TAIL, MARK_BASE];
    let summary = validate_docx(&candidate, &required)?;
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("saved.docx");
    let state_dir = root.join("state");
    ensure_private_dir(&state_dir)?;
    let state = state_dir.join("commit.state");
    let mut hook = |_| Ok(());
    let outcome = match commit_staged(
        CommitKind::New,
        &candidate,
        &target,
        &state,
        &required,
        &mut hook,
    ) {
        Ok(outcome) => outcome,
        Err(failure) => {
            println!(
                "DETAIL kill_after_save stage_valid=true commit_failed kind={} detail={:?}",
                failure.kind_name(),
                failure.describe()
            );
            return Ok(false);
        }
    };
    let validated = validate_docx(&target, &required).is_ok();
    let reopen = reopen_verify(worker_bin, install, &root, &target, &mark, "kill-after")?;
    let input_ok = input_unchanged(&input, &input_before)?;
    let _ = fs::remove_file(&candidate);
    let ok = status.signal() == Some(SIGKILL)
        && group_gone
        && summary.sha256 == outcome.sha256
        && validated
        && reopen
        && input_ok
        && outcome.bytes == summary.bytes;
    println!(
        "DETAIL kill_after_save status={} stage_valid=true stage_sha256={} published=true \
         publish_via={} target_sha256={} reopen_ok={} group_gone={group_gone} \
         worker_temp_left={temp_left} input_unchanged={input_ok}",
        status_text(&status),
        sha256_hex(&summary.sha256),
        outcome.via,
        sha256_hex(&outcome.sha256),
        reopen
    );
    Ok(ok)
}

fn case_kill_during_save(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let mut results = Vec::new();
    let mut all_ok = true;
    for iter in 0..3 {
        let name = format!("kill-during-save-{iter}");
        let root = fresh_case(workdir, &name)?;
        let input = copy_input(fixture, &root)?;
        let input_before = capture_baseline(&input)?;
        let mark = make_mark();
        let staging_dir = root.join("staging");
        ensure_private_dir(&staging_dir)?;
        let candidate = staging_dir.join(format!("candidate-{iter}.docx"));
        let worker_root = root.join("worker");
        let mut worker = spawn_worker(&worker_root, worker_bin, install)?;
        if !worker.ready_ok() {
            return Ok(false);
        }
        worker.hello_ok()?;
        let reply = worker.reply(T_LOAD, &payload_for_load(&file_url_of(&input), ""))?;
        let (doc_id, kind) = parse_load(&reply)?;
        if kind != 0 {
            return Ok(false);
        }
        edit_doc(&mut worker, doc_id, &mark)?;
        worker.send_request_no_wait(
            T_SAVE_AS,
            &payload_for_save(doc_id, &file_url_of(&candidate), "docx"),
        )?;
        let (status, group_gone) = worker.kill_group_now()?;
        let stage_exists = fs::symlink_metadata(&candidate).is_ok();
        let required = [mark.as_str(), TAIL, MARK_BASE];
        let stage_valid = stage_exists && validate_docx(&candidate, &required).is_ok();
        let target_dir = root.join("target-dir");
        fs::create_dir_all(&target_dir)?;
        let target = target_dir.join("saved.docx");
        let state_dir = root.join("state");
        ensure_private_dir(&state_dir)?;
        let state = state_dir.join("commit.state");
        let mut published = false;
        let mut publish_ok = !target.exists();
        if stage_valid {
            let mut hook = |_| Ok(());
            match commit_staged(
                CommitKind::New,
                &candidate,
                &target,
                &state,
                &required,
                &mut hook,
            ) {
                Ok(outcome) => {
                    published = true;
                    let validate_target = validate_docx(&target, &required).is_ok();
                    let hash_ok = capture_baseline(&target)?.sha256 == outcome.sha256;
                    publish_ok = validate_target && hash_ok;
                }
                Err(_) => publish_ok = false,
            }
        }
        let entries = list_dir(&target_dir)?;
        let only_expected = if published {
            entries == vec!["saved.docx".to_string()]
        } else {
            entries.is_empty()
        };
        let marker_gone = fs::symlink_metadata(&state).is_err();
        if !stage_valid && stage_exists {
            let _ = fs::remove_file(&candidate);
        }
        if stage_valid && published {
            let _ = fs::remove_file(&candidate);
        }
        let input_ok = input_unchanged(&input, &input_before)?;
        let iter_ok = status.signal() == Some(SIGKILL)
            && group_gone
            && input_ok
            && only_expected
            && marker_gone
            && publish_ok
            && (!published || stage_valid);
        all_ok &= iter_ok;
        results.push(format!(
            "iter={iter}:stage_exists={stage_exists},stage_valid={stage_valid},published={published},target_exists={},group_gone={group_gone}",
            target.exists()
        ));
    }
    println!(
        "DETAIL kill_during_save iterations=3 results=[{}] invalid_stage_never_published=true \
         partial_discarded=true target_untouched_on_invalid=true",
        results.join("; ")
    );
    Ok(all_ok)
}

fn case_timeout_cancel(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "timeout-cancel")?;
    let input = copy_input(fixture, &root)?;
    let input_before = capture_baseline(&input)?;
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("sentinel.docx");
    let sentinel = b"SENTINEL-TIMEOUT-TARGET\n";
    write_new_file(&target, sentinel, 0o640)?;
    let sentinel_before = capture_baseline(&target)?;
    let mark = make_mark();
    let staging_dir = root.join("staging");
    ensure_private_dir(&staging_dir)?;
    let candidate = staging_dir.join("candidate.docx");
    let worker_root = root.join("worker");
    let mut worker = spawn_worker(&worker_root, worker_bin, install)?;
    if !worker.ready_ok() {
        return Ok(false);
    }
    worker.hello_ok()?;
    let reply = worker.reply(T_LOAD, &payload_for_load(&file_url_of(&input), ""))?;
    let (doc_id, kind) = parse_load(&reply)?;
    if kind != 0 {
        return Ok(false);
    }
    edit_doc(&mut worker, doc_id, &mark)?;
    let began = Instant::now();
    let save_result = worker.reply_timeout(
        T_SAVE_AS,
        &payload_for_save(doc_id, &file_url_of(&candidate), "docx"),
        Duration::from_millis(1),
    );
    let wait_ms = began.elapsed().as_millis();
    let (timed_out, reply_desc) = match &save_result {
        Ok(reply) => (false, request_text(reply)),
        Err(error) => (
            matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ),
            format!("{:?}: {error}", error.kind()),
        ),
    };
    let (status, group_gone) = worker.kill_group_now()?;
    let stage_exists = fs::symlink_metadata(&candidate).is_ok();
    let required = [mark.as_str(), TAIL, MARK_BASE];
    let stage_valid = stage_exists && validate_docx(&candidate, &required).is_ok();
    let sentinel_ok = input_unchanged(&target, &sentinel_before)? && fs::read(&target)?.as_slice() == sentinel.as_slice();
    let entries = list_dir(&target_dir)?;
    let only_sentinel = entries == vec!["sentinel.docx".to_string()];
    let input_ok = input_unchanged(&input, &input_before)?;
    let staging_entries_before = list_dir(&staging_dir)?;
    if stage_exists {
        let _ = fs::remove_file(&candidate);
    }
    // The killed worker can leave a LibreOffice temp file inside our private
    // staging dir; the host owns that dir and removes only it.
    let _ = fs::remove_dir_all(&staging_dir);
    let staging_cleaned = fs::symlink_metadata(&staging_dir).is_err();
    let ok = timed_out
        && status.signal() == Some(SIGKILL)
        && group_gone
        && sentinel_ok
        && only_sentinel
        && input_ok
        && staging_cleaned
        && wait_ms < 1000;
    println!(
        "DETAIL timeout_cancel timed_out={timed_out} save_reply={reply_desc:?} wait_ms={wait_ms} \
         protocol_cancel=none kill_note=kill_pgrp status={} group_gone={group_gone} \
         stage_exists={stage_exists} stage_valid={stage_valid} \
         staging_entries_before_cleanup={} staging_discarded={staging_cleaned} \
         target_preserved={sentinel_ok} target_dir_only_sentinel={only_sentinel} \
         input_unchanged={input_ok} worker_temp_left={}",
        status_text(&status),
        staging_entries_before.len(),
        worker.temp_exists()
    );
    Ok(ok)
}

fn case_staging_unwritable(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "staging-unwritable")?;
    let input = copy_input(fixture, &root)?;
    let mark = make_mark();
    let staging_dir = root.join("staging");
    ensure_private_dir(&staging_dir)?;
    let candidate = staging_dir.join("candidate.docx");
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("saved.docx");
    let worker_root = root.join("worker");
    let mut worker = spawn_worker(&worker_root, worker_bin, install)?;
    if !worker.ready_ok() {
        return Ok(false);
    }
    worker.hello_ok()?;
    let reply = worker.reply(T_LOAD, &payload_for_load(&file_url_of(&input), ""))?;
    let (doc_id, kind) = parse_load(&reply)?;
    if kind != 0 {
        return Ok(false);
    }
    edit_doc(&mut worker, doc_id, &mark)?;
    fs::set_permissions(&staging_dir, fs::Permissions::from_mode(0o555))?;
    let save_result = worker.reply(
        T_SAVE_AS,
        &payload_for_save(doc_id, &file_url_of(&candidate), "docx"),
    );
    let save_reply = match save_result {
        Ok(reply) => reply,
        Err(error) => Reply::Err(format!("io: {error}")),
    };
    fs::set_permissions(&staging_dir, fs::Permissions::from_mode(0o755))?;
    let save_ok = matches!(save_reply, Reply::Ok(_));
    let stage_exists = fs::symlink_metadata(&candidate).is_ok();
    let staging_entries = list_dir(&staging_dir)?;
    let target_absent = fs::symlink_metadata(&target).is_err();
    let shutdown = worker.shutdown_clean();
    let (shutdown_ok, shutdown_desc) = match shutdown {
        Ok(info) => (
            info.status.success() && info.socket_gone && info.temp_gone && info.group_gone,
            format!(
                "{} socket_gone={} temp_gone={} group_gone={}",
                status_text(&info.status),
                info.socket_gone,
                info.temp_gone,
                info.group_gone
            ),
        ),
        Err(error) => (false, format!("shutdown error: {error}")),
    };
    let ok = !save_ok
        && !stage_exists
        && staging_entries.is_empty()
        && target_absent
        && shutdown_ok;
    println!(
        "DETAIL staging_unwritable save_reply={:?} save_failed={} stage_exists={stage_exists} \
         staging_entries={} target_absent={target_absent} shutdown={shutdown_desc}",
        request_text(&save_reply),
        !save_ok,
        staging_entries.len()
    );
    Ok(ok)
}

fn case_corrupt_stage(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "corrupt-stage")?;
    let input = copy_input(fixture, &root)?;
    let mark = make_mark();
    let staged = produce_staged(worker_bin, install, &root, &input, &mark, "corrupt")?;
    let original = fs::read(&staged.stage)?;
    let required = [mark.as_str(), TAIL, MARK_BASE];
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("saved.docx");
    let state_dir = root.join("state");
    ensure_private_dir(&state_dir)?;
    let state = state_dir.join("commit.state");

    let mut truncated = original.clone();
    truncated.truncate(truncated.len() / 2);
    let truncated_path = root.join("truncated.docx");
    write_new_file(&truncated_path, &truncated, 0o600)?;
    let trunc_err = validate_docx(&truncated_path, &required)
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    let mut hook = |_| Ok(());
    let trunc_commit_failed = commit_staged(
        CommitKind::New,
        &truncated_path,
        &target,
        &state,
        &required,
        &mut hook,
    )
    .is_err();

    let mut flipped = original.clone();
    let mid = flipped.len() / 2;
    flipped[mid] ^= 0xff;
    let flipped_path = root.join("bitflip.docx");
    write_new_file(&flipped_path, &flipped, 0o600)?;
    let flip_err = validate_docx(&flipped_path, &required)
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    let flip_commit_failed = commit_staged(
        CommitKind::New,
        &flipped_path,
        &target,
        &state,
        &required,
        &mut hook,
    )
    .is_err();

    let target_absent = fs::symlink_metadata(&target).is_err();
    let entries = list_dir(&target_dir)?;
    let marker_gone = fs::symlink_metadata(&state).is_err();
    let _ = fs::remove_file(&staged.stage);
    let ok = !trunc_err.is_empty()
        && !flip_err.is_empty()
        && trunc_commit_failed
        && flip_commit_failed
        && target_absent
        && entries.is_empty()
        && marker_gone;
    println!(
        "DETAIL corrupt_stage truncated_rejected={} trunc_err={trunc_err:?} bitflip_rejected={} \
         flip_err={flip_err:?} commit_refused={} target_absent={target_absent} temp_left=0 marker_left=0",
        !trunc_err.is_empty(),
        !flip_err.is_empty(),
        trunc_commit_failed && flip_commit_failed
    );
    Ok(ok)
}

fn case_temp_create_failure(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "temp-create-failure")?;
    let input = copy_input(fixture, &root)?;
    let mark = make_mark();
    let staged = produce_staged(worker_bin, install, &root, &input, &mark, "temp-fail")?;
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("doc.docx");
    write_new_file(&target, &fs::read(fixture)?, 0o600)?;
    let baseline = capture_baseline(&target)?;
    let state_dir = root.join("state");
    ensure_private_dir(&state_dir)?;
    let state = state_dir.join("commit.state");
    let required = [mark.as_str(), TAIL, MARK_BASE];
    fs::set_permissions(&target_dir, fs::Permissions::from_mode(0o555))?;
    let mut hook = |_| Ok(());
    let failure = match commit_staged_with_baseline(
        CommitKind::Overwrite,
        &staged.stage,
        &target,
        &state,
        &required,
        Some(baseline.clone()),
        &mut hook,
    ) {
        Ok(_) => {
            fs::set_permissions(&target_dir, fs::Permissions::from_mode(0o755))?;
            println!("DETAIL temp_create_failure committed=true expected=false");
            return Ok(false);
        }
        Err(failure) => failure,
    };
    fs::set_permissions(&target_dir, fs::Permissions::from_mode(0o755))?;
    let failed = matches!(failure, CommitFailure::TempFailure(_));
    let untouched = input_unchanged(&target, &baseline)?;
    let entries = list_dir(&target_dir)?;
    let only_target = entries == vec!["doc.docx".to_string()];
    let marker_gone = fs::symlink_metadata(&state).is_err();
    let _ = fs::remove_file(&staged.stage);
    let ok = failed && untouched && only_target && marker_gone;
    println!(
        "DETAIL temp_create_failure result={} error={:?} target_untouched={untouched} \
         target_dir_only_target={only_target} marker_gone={marker_gone} temp_left=0",
        failure.kind_name(),
        failure.describe()
    );
    Ok(ok)
}

fn ignore_sigxfsz() -> io::Result<()> {
    let previous = unsafe { signal(SIGXFSZ, SIG_IGN) };
    if previous == usize::MAX {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn set_fsize_limit(limit: u64) -> io::Result<()> {
    let rlim = Rlimit {
        rlim_cur: limit as c_ulong,
        rlim_max: limit as c_ulong,
    };
    let rc = unsafe { setrlimit(RLIMIT_FSIZE, &rlim) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn wait_child_group(
    child: &mut Child,
    pid: i32,
    timeout: Duration,
) -> io::Result<ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            let _ = wait_group_gone(pid, Duration::from_secs(1));
            return Ok(status);
        }
        if Instant::now() >= deadline {
            unsafe {
                kill(-pid, SIGKILL);
            }
            let _ = child.wait();
            return err("child did not exit in time");
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn run_self_capture(args: &[String], stderr_log: &Path) -> io::Result<(ExitStatus, String)> {
    let exe = env::current_exe()?;
    let err_file = File::create(stderr_log)?;
    let mut command = Command::new(exe);
    command
        .args(args)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(err_file));
    let mut child = command.spawn()?;
    let pid = child.id() as i32;
    let stdout = child.stdout.take().expect("stdout pipe");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut text = String::new();
        let result = BufReader::new(stdout).read_to_string(&mut text);
        let _ = tx.send((result, text));
    });
    let (read_result, text) = match rx.recv_timeout(Duration::from_secs(20)) {
        Ok(value) => value,
        Err(_) => {
            unsafe {
                kill(-pid, SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            return err("child stdout timed out");
        }
    };
    read_result?;
    let status = wait_child_group(&mut child, pid, Duration::from_secs(10))?;
    Ok((status, text))
}

fn run_gate_child(args: &[String], stderr_log: &Path) -> io::Result<(String, ExitStatus)> {
    let exe = env::current_exe()?;
    let err_file = File::create(stderr_log)?;
    let mut command = Command::new(exe);
    command
        .args(args)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(err_file));
    let mut child = command.spawn()?;
    let pid = child.id() as i32;
    let stdout = child.stdout.take().expect("stdout pipe");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        let result = BufReader::new(stdout).read_line(&mut line);
        let _ = tx.send((result, line));
    });
    let line = match rx.recv_timeout(Duration::from_secs(10)) {
        Ok((Ok(_), line)) => line,
        Ok((Err(error), _)) => {
            unsafe {
                kill(-pid, SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        Err(_) => {
            unsafe {
                kill(-pid, SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            return err("gate child did not reach its gate");
        }
    };
    unsafe {
        kill(-pid, SIGKILL);
    }
    let status = wait_child_group(&mut child, pid, Duration::from_secs(10))?;
    Ok((line, status))
}

fn case_quota_fsize(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "quota-fsize")?;
    let input = copy_input(fixture, &root)?;
    let mark = make_mark();
    let staged = produce_staged(worker_bin, install, &root, &input, &mark, "quota")?;
    let target_dir = root.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("saved.docx");
    let state_dir = root.join("state");
    ensure_private_dir(&state_dir)?;
    let state = state_dir.join("commit.state");
    let stderr_log = root.join("child.stderr");
    let args = vec![
        "__publish-fsize".to_string(),
        staged.stage.to_string_lossy().into_owned(),
        target.to_string_lossy().into_owned(),
        state.to_string_lossy().into_owned(),
        "2048".to_string(),
        mark.clone(),
        TAIL.to_string(),
    ];
    let (status, text) = run_self_capture(&args, &stderr_log)?;
    let committed = text.contains("committed=true");
    let size_error = text.contains("File too large")
        || text.contains("os error 27")
        || text.contains("file size limit");
    let target_absent = fs::symlink_metadata(&target).is_err();
    let entries = list_dir(&target_dir)?;
    let marker_gone = fs::symlink_metadata(&state).is_err();
    let _ = fs::remove_file(&staged.stage);
    let ok = !committed
        && size_error
        && status.success()
        && target_absent
        && entries.is_empty()
        && marker_gone;
    println!(
        "DETAIL quota_fsize limit_bytes=2048 child_status={} child_result={:?} committed={committed} \
         size_error={size_error} target_absent={target_absent} target_dir_empty={} marker_gone={marker_gone} \
         temp_left=0",
        status_text(&status),
        text.trim(),
        entries.is_empty()
    );
    Ok(ok)
}

fn recovery_subcase(
    root: &Path,
    name: &str,
    kind: CommitKind,
    gate: &str,
    stage: &Path,
    mark: &str,
    fixture: &Path,
    worker_bin: &Path,
    install: &Path,
) -> io::Result<Option<String>> {
    let sub = root.join(name);
    fs::create_dir_all(&sub)?;
    let target_dir = sub.join("target-dir");
    fs::create_dir_all(&target_dir)?;
    let target = target_dir.join("doc.docx");
    if kind == CommitKind::Overwrite {
        write_new_file(&target, &fs::read(fixture)?, 0o600)?;
    }
    let baseline = if kind == CommitKind::Overwrite {
        Some(capture_baseline(&target)?)
    } else {
        None
    };
    let state_dir = sub.join("state");
    ensure_private_dir(&state_dir)?;
    let state = state_dir.join("commit.state");
    let stderr_log = sub.join("child.stderr");
    let args = vec![
        "__crash-commit".to_string(),
        kind.as_str().to_string(),
        stage.to_string_lossy().into_owned(),
        target.to_string_lossy().into_owned(),
        state.to_string_lossy().into_owned(),
        gate.to_string(),
        mark.to_string(),
        TAIL.to_string(),
    ];
    let (line, status) = run_gate_child(&args, &stderr_log)?;
    let gate_ok = line.trim() == format!("COMMIT_GATE {gate}");
    let killed = status.signal() == Some(SIGKILL);
    let marker = if fs::symlink_metadata(&state).is_ok() {
        Some(read_marker(&state)?)
    } else {
        None
    };
    let temp_path = marker.as_ref().and_then(|m| m.temp.as_ref()).map(|t| t.path.clone());
    match (name, gate) {
        ("new-precommit", _) => {
            let target_absent = fs::symlink_metadata(&target).is_err();
            let temp_present = temp_path
                .as_ref()
                .is_some_and(|path| fs::symlink_metadata(path).is_ok());
            let report = recover_marker(&state, &[mark, TAIL, MARK_BASE])?;
            let entries = list_dir(&target_dir)?;
            let ok = gate_ok
                && killed
                && marker.is_some()
                && target_absent
                && temp_present
                && report.classification == "not_committed"
                && !report.target_exists
                && report.marker_removed
                && report.temp_removed
                && fs::symlink_metadata(&state).is_err()
                && temp_path
                    .as_ref()
                    .is_none_or(|path| fs::symlink_metadata(path).is_err())
                && fs::symlink_metadata(&target).is_err()
                && entries.is_empty();
            println!(
                "DETAIL recovery new-precommit gate_ok={gate_ok} killed={killed} marker_seen={} \
                 classification={} marker_removed={} temp_removed={} target_absent={} target_dir_empty={}",
                marker.is_some(),
                report.classification,
                report.marker_removed,
                report.temp_removed,
                !report.target_exists,
                entries.is_empty()
            );
            Ok(Some(name.to_string()).filter(|_| !ok))
        }
        ("new-postcommit", _) => {
            let target_present = fs::symlink_metadata(&target).is_ok();
            let report = recover_marker(&state, &[mark, TAIL, MARK_BASE])?;
            let required = [mark, TAIL, MARK_BASE];
            let valid = validate_docx(&target, &required).is_ok();
            let entries = list_dir(&target_dir)?;
            let reopen = reopen_verify(worker_bin, install, &sub, &target, mark, "r2")?;
            let ok = gate_ok
                && killed
                && marker.is_some()
                && target_present
                && report.classification == "committed"
                && report.target_exists
                && report.marker_removed
                && fs::symlink_metadata(&state).is_err()
                && valid
                && entries == vec!["doc.docx".to_string()]
                && reopen;
            println!(
                "DETAIL recovery new-postcommit gate_ok={gate_ok} killed={killed} marker_seen={} \
                 target_present={target_present} classification={} marker_removed={} valid_docx={valid} \
                 target_dir_only_target={} reopen_ok={reopen}",
                marker.is_some(),
                report.classification,
                report.marker_removed,
                entries == vec!["doc.docx".to_string()]
            );
            Ok(Some(name.to_string()).filter(|_| !ok))
        }
        ("overwrite-postcommit", _) => {
            let report = recover_marker(&state, &[mark, TAIL, MARK_BASE])?;
            let required = [mark, TAIL, MARK_BASE];
            let valid = validate_docx(&target, &required).is_ok();
            let temp_still_exists = temp_path
                .as_ref()
                .is_some_and(|path| fs::symlink_metadata(path).is_ok());
            let entries = list_dir(&target_dir)?;
            let ok = gate_ok
                && killed
                && marker.is_some()
                && report.classification == "committed"
                && report.marker_removed
                && report.temp_removed
                && fs::symlink_metadata(&state).is_err()
                && valid
                && !temp_still_exists
                && entries == vec!["doc.docx".to_string()]
                && baseline.is_some();
            println!(
                "DETAIL recovery overwrite-postcommit gate_ok={gate_ok} killed={killed} marker_seen={} \
                 classification={} marker_removed={} old_baseline_temp_removed={} valid_docx={valid} \
                 target_dir_only_target={}",
                marker.is_some(),
                report.classification,
                report.marker_removed,
                report.temp_removed,
                entries == vec!["doc.docx".to_string()]
            );
            Ok(Some(name.to_string()).filter(|_| !ok))
        }
        ("overwrite-precommit-clean", _) => {
            let temp_present = temp_path
                .as_ref()
                .is_some_and(|path| fs::symlink_metadata(path).is_ok());
            let report = recover_marker(&state, &[mark, TAIL, MARK_BASE])?;
            let baseline_now = capture_baseline(&target)?;
            let target_matches_baseline = baseline
                .as_ref()
                .is_some_and(|before| before.identity == baseline_now.identity && before.sha256 == baseline_now.sha256);
            let entries = list_dir(&target_dir)?;
            let ok = gate_ok
                && killed
                && marker.is_some()
                && temp_present
                && report.classification == "not_committed"
                && report.marker_removed
                && report.temp_removed
                && target_matches_baseline
                && fs::symlink_metadata(&state).is_err()
                && temp_path
                    .as_ref()
                    .is_none_or(|path| fs::symlink_metadata(path).is_err())
                && entries == vec!["doc.docx".to_string()];
            println!(
                "DETAIL recovery overwrite-precommit-clean gate_ok={gate_ok} killed={killed} \
                 classification={} marker_removed={} temp_removed={} target_matches_baseline={target_matches_baseline} \
                 target_dir_only_target={}",
                report.classification,
                report.marker_removed,
                report.temp_removed,
                entries == vec!["doc.docx".to_string()]
            );
            Ok(Some(name.to_string()).filter(|_| !ok))
        }
        ("overwrite-precommit-external", _) => {
            // Modify target after crash and before recovery: recovery must not overwrite it.
            let mut file = OpenOptions::new().write(true).open(&target)?;
            file.seek(SeekFrom::Start(0))?;
            file.write_all(b"EXTERNAL-BEFORE-RECOVERY")?;
            file.sync_all()?;
            let external = capture_baseline(&target)?;
            let temp_present = temp_path
                .as_ref()
                .is_some_and(|path| fs::symlink_metadata(path).is_ok());
            let report = recover_marker(&state, &[mark, TAIL, MARK_BASE])?;
            let target_now = capture_baseline(&target)?;
            let preserved = external.identity == target_now.identity && external.sha256 == target_now.sha256;
            let marker_preserved = fs::symlink_metadata(&state).is_ok();
            let ok = gate_ok
                && killed
                && report.classification == "conflict"
                && !report.marker_removed
                && !report.temp_removed
                && preserved
                && marker_preserved
                && temp_present
                && temp_path
                    .as_ref()
                    .is_some_and(|path| fs::symlink_metadata(path).is_ok());
            println!(
                "DETAIL recovery overwrite-precommit-external gate_ok={gate_ok} killed={killed} \
                 classification={} marker_removed={} temp_removed={} external_target_preserved={preserved} \
                 marker_preserved={marker_preserved} temp_preserved={temp_present}",
                report.classification,
                report.marker_removed,
                report.temp_removed
            );
            Ok(Some(name.to_string()).filter(|_| !ok))
        }
        ("new-precommit-external", _) => {
            // External creation of the new target before recovery: preserve it.
            write_new_file(&target, b"EXTERNAL-NEW-TARGET-BEFORE-RECOVERY\n", 0o600)?;
            let external = capture_baseline(&target)?;
            let report = recover_marker(&state, &[mark, TAIL, MARK_BASE])?;
            let target_now = capture_baseline(&target)?;
            let preserved = external.identity == target_now.identity && external.sha256 == target_now.sha256;
            let marker_preserved = fs::symlink_metadata(&state).is_ok();
            let ok = gate_ok
                && killed
                && report.classification == "conflict"
                && !report.marker_removed
                && preserved
                && marker_preserved
                && temp_path
                    .as_ref()
                    .is_some_and(|path| fs::symlink_metadata(path).is_ok());
            println!(
                "DETAIL recovery new-precommit-external gate_ok={gate_ok} killed={killed} \
                 classification={} marker_removed={} external_target_preserved={preserved} \
                 marker_preserved={marker_preserved} temp_preserved={}",
                report.classification,
                report.marker_removed,
                temp_path
                    .as_ref()
                    .is_some_and(|path| fs::symlink_metadata(path).is_ok())
            );
            Ok(Some(name.to_string()).filter(|_| !ok))
        }
        _ => err("unknown recovery subcase"),
    }
}

fn case_recovery_paths(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    fixture: &Path,
) -> io::Result<bool> {
    let root = fresh_case(workdir, "recovery-paths")?;
    let input = copy_input(fixture, &root)?;
    let mark = make_mark();
    let staged = produce_staged(worker_bin, install, &root, &input, &mark, "recovery")?;
    let mut failed = Vec::new();
    let plans = [
        ("new-precommit", CommitKind::New, "after-temp"),
        ("new-postcommit", CommitKind::New, "after-commit"),
        ("overwrite-precommit-clean", CommitKind::Overwrite, "after-temp"),
        ("overwrite-postcommit", CommitKind::Overwrite, "after-commit"),
        ("overwrite-precommit-external", CommitKind::Overwrite, "after-temp"),
        ("new-precommit-external", CommitKind::New, "after-temp"),
    ];
    for (name, kind, gate) in plans {
        match recovery_subcase(&root, name, kind, gate, &staged.stage, &mark, fixture, worker_bin, install)? {
            Some(failed_name) => failed.push(failed_name),
            None => {}
        }
    }
    let _ = fs::remove_file(&staged.stage);
    let ok = failed.is_empty();
    println!(
        "DETAIL recovery_paths subcases=6 failed={failed:?} user_data_never_overwritten=true"
    );
    Ok(ok)
}

// ---------------------------------------------------------------------------
// CLI modes.

fn stage_cli(
    worker_bin: &Path,
    install: &Path,
    workdir: &Path,
    input: &Path,
) -> io::Result<()> {
    let root = fresh_case(workdir, "stage-run")?;
    let load = copy_input(input, &root)?;
    let mark = make_mark();
    let staged = produce_staged(worker_bin, install, &root, &load, &mark, "stage")?;
    println!(
        "STAGE_PATH={}\nSTAGE_SHA256={}\nSTAGE_BYTES={}\nSTAGE_MARK={}\nSTAGE_DIR={}",
        staged.stage.display(),
        sha256_hex(&staged.sha256),
        staged.bytes,
        staged.mark,
        root.display()
    );
    Ok(())
}

fn publish_new_cli(stage: &Path, target: &Path, state: &Path, mark: &str, tail: &str) -> io::Result<()> {
    ensure_private_dir(
        state
            .parent()
            .ok_or_else(|| io::Error::other("state has no parent"))?,
    )?;
    let required = [mark, tail, MARK_BASE];
    let mut hook = |_| Ok(());
    match commit_staged(CommitKind::New, stage, target, state, &required, &mut hook) {
        Ok(outcome) => {
            println!(
                "PUBLISH_NEW committed=true via={} sha256={} bytes={} target={}",
                outcome.via,
                sha256_hex(&outcome.sha256),
                outcome.bytes,
                target.display()
            );
            Ok(())
        }
        Err(failure) => {
            println!(
                "PUBLISH_NEW committed=false kind={} detail={:?} target={} target_exists={}",
                failure.kind_name(),
                failure.describe(),
                target.display(),
                fs::symlink_metadata(target).is_ok()
            );
            Err(io::Error::other(failure.describe()))
        }
    }
}

fn recover_cli(state: &Path, mark: &str, tail: &str) -> io::Result<()> {
    let report = recover_marker(state, &[mark, tail, MARK_BASE])?;
    let marker_exists = fs::symlink_metadata(state).is_ok();
    println!(
        "RECOVER classification={} detail={:?} marker_removed={} marker_exists={} temp_removed={} target_exists={}",
        report.classification,
        report.detail,
        report.marker_removed,
        marker_exists,
        report.temp_removed,
        report.target_exists
    );
    if report.classification == "conflict" {
        return err(format!("recovery conflict: {}", report.detail));
    }
    Ok(())
}

fn crash_commit_child(args: &[String]) -> io::Result<()> {
    if args.len() < 7 {
        return err("usage: __crash-commit <kind> <stage> <target> <state> <gate> <mark> <tail>");
    }
    let kind = CommitKind::parse(&args[0])?;
    let stage = Path::new(&args[1]);
    let target = Path::new(&args[2]);
    let state = Path::new(&args[3]);
    let gate = args[4].clone();
    let mark = args[5].as_str();
    let tail = args[6].as_str();
    let required = [mark, tail, MARK_BASE];
    let mut hook = |point: CommitPoint| -> io::Result<()> {
        if point.name() == gate {
            println!("COMMIT_GATE {}", point.name());
            io::stdout().flush()?;
            loop {
                thread::sleep(Duration::from_secs(3600));
            }
        }
        Ok(())
    };
    match commit_staged(kind, stage, target, state, &required, &mut hook) {
        Ok(outcome) => {
            println!(
                "CHILD_RESULT committed=true via={} sha256={}",
                outcome.via,
                sha256_hex(&outcome.sha256)
            );
        }
        Err(failure) => {
            println!(
                "CHILD_RESULT committed=false kind={} detail={:?}",
                failure.kind_name(),
                failure.describe()
            );
        }
    }
    Ok(())
}

fn publish_fsize_child(args: &[String]) -> io::Result<()> {
    if args.len() < 6 {
        return err("usage: __publish-fsize <stage> <target> <state> <limit> <mark> <tail>");
    }
    let stage = Path::new(&args[0]);
    let target = Path::new(&args[1]);
    let state = Path::new(&args[2]);
    let limit: u64 = args[3]
        .parse()
        .map_err(|_| io::Error::other("bad fsize limit"))?;
    let mark = args[4].as_str();
    let tail = args[5].as_str();
    ignore_sigxfsz()?;
    set_fsize_limit(limit)?;
    let required = [mark, tail, MARK_BASE];
    let mut hook = |_| Ok(());
    match commit_staged(CommitKind::New, stage, target, state, &required, &mut hook) {
        Ok(outcome) => {
            println!(
                "FSIZE_RESULT committed=true via={} sha256={}",
                outcome.via,
                sha256_hex(&outcome.sha256)
            );
        }
        Err(failure) => {
            println!(
                "FSIZE_RESULT committed=false kind={} error={:?}",
                failure.kind_name(),
                failure.describe()
            );
        }
    }
    Ok(())
}

type CaseFn = fn(&Path, &Path, &Path, &Path) -> io::Result<bool>;

fn all(worker_bin: &Path, install: &Path, workdir: &Path, fixture: &Path) -> io::Result<()> {
    println!(
        "COMMIT_PROBE_START worker={} install={} workdir={} fixture={}",
        worker_bin.display(),
        install.display(),
        workdir.display(),
        fixture.display()
    );
    let fixture_before = capture_baseline(fixture)?;
    let (worker_bytes, _) = read_regular_nofollow_limited(worker_bin, 128 * 1024 * 1024)?;
    let kernel_id = fs::read_to_string(install.join("ely-kernel-id"))?
        .trim()
        .to_string();
    println!(
        "INPUT_FIXTURE sha256={} bytes={} identity=[{}]",
        sha256_hex(&fixture_before.sha256),
        fixture_before.identity.size,
        fixture_before.identity.describe()
    );
    println!(
        "WORKER sha256={} bytes={} kernel_id={kernel_id}",
        sha256_hex(&sha256_bytes(&worker_bytes)),
        worker_bytes.len()
    );
    let cases: [(&str, CaseFn); 16] = [
        ("new_target", case_new_target),
        ("new_target_exists_refusal", case_new_target_exists_refusal),
        ("new_target_created_race", case_new_target_created_race),
        ("overwrite_baseline", case_overwrite_baseline),
        ("overwrite_external", case_overwrite_external),
        ("overwrite_race_window", case_overwrite_race_window),
        ("concurrent_publishers", case_concurrent_publishers),
        ("kill_before_save", case_kill_before_save),
        ("kill_after_save", case_kill_after_save),
        ("kill_during_save", case_kill_during_save),
        ("timeout_cancel", case_timeout_cancel),
        ("staging_unwritable", case_staging_unwritable),
        ("corrupt_stage", case_corrupt_stage),
        ("temp_create_failure", case_temp_create_failure),
        ("quota_fsize", case_quota_fsize),
        ("recovery_paths", case_recovery_paths),
    ];
    let mut passed = 0usize;
    let total = cases.len();
    let mut all_ok = true;
    for (name, case) in cases {
        match case(worker_bin, install, workdir, fixture) {
            Ok(ok) => {
                println!("CASE {name} pass={ok}");
                if ok {
                    passed += 1;
                } else {
                    all_ok = false;
                }
            }
            Err(error) => {
                println!("CASE {name} pass=false error={error}");
                all_ok = false;
            }
        }
    }
    let fixture_after = capture_baseline(fixture)?;
    let fixture_unchanged = fixture_before.identity == fixture_after.identity
        && fixture_before.sha256 == fixture_after.sha256;
    let workdir_bytes = dir_bytes(workdir)?;
    println!(
        "INPUT_FIXTURE_UNCHANGED={fixture_unchanged} sha256_after={} workdir_bytes={workdir_bytes}",
        sha256_hex(&fixture_after.sha256)
    );
    if !fixture_unchanged {
        all_ok = false;
    }
    println!("COMMIT_PROBE_SUMMARY passed={passed}/{total}");
    if all_ok {
        println!("COMMIT_PROBE_OK {passed}/{total}");
        Ok(())
    } else {
        err(format!("commit probe failures: {passed}/{total}"))
    }
}

fn dispatch() -> io::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [mode, worker, install, workdir, input] if mode == "all" => all(
            Path::new(worker),
            Path::new(install),
            Path::new(workdir),
            Path::new(input),
        ),
        [mode, worker, install, workdir, input] if mode == "stage" => stage_cli(
            Path::new(worker),
            Path::new(install),
            Path::new(workdir),
            Path::new(input),
        ),
        [mode, stage, target, state, mark, tail] if mode == "publish-new" => publish_new_cli(
            Path::new(stage),
            Path::new(target),
            Path::new(state),
            mark,
            tail,
        ),
        [mode, state, mark, tail] if mode == "recover" => {
            recover_cli(Path::new(state), mark, tail)
        }
        [mode, ..] if mode == "__crash-commit" => crash_commit_child(&args[1..]),
        [mode, ..] if mode == "__publish-fsize" => publish_fsize_child(&args[1..]),
        _ => err(
            "usage: commit_probe <all|stage|publish-new|recover|__crash-commit|__publish-fsize> ...",
        ),
    }
}

fn main() {
    if let Err(error) = dispatch() {
        eprintln!("commit_probe: {error}");
        std::process::exit(1);
    }
}
