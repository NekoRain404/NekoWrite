// SO_PEERCRED, /proc identity, socket path validation and pidfd TOCTOU helpers
// for the Linux LOK worker peer-identity spike (std-only).
use std::ffi::{c_int, c_void};
use std::fs;
use std::io;
use std::mem::size_of;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

unsafe extern "C" {
    fn getsockopt(
        fd: c_int,
        level: c_int,
        optname: c_int,
        optval: *mut c_void,
        optlen: *mut u32,
    ) -> c_int;
    fn getuid() -> u32;
    fn getgid() -> u32;
    fn syscall(num: i64, ...) -> i64;
    fn close(fd: c_int) -> c_int;
}

const SOL_SOCKET: c_int = 1;
const SO_PEERCRED: c_int = 17;
const SYS_PIDFD_SEND_SIGNAL: i64 = 424;
const SYS_PIDFD_OPEN: i64 = 434;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeerCred {
    pub pid: i32,
    pub uid: u32,
    pub gid: u32,
}

pub fn current_uid() -> u32 {
    unsafe { getuid() }
}

pub fn current_gid() -> u32 {
    unsafe { getgid() }
}

pub fn peer_cred(stream: &UnixStream) -> io::Result<PeerCred> {
    let mut cred = PeerCred { pid: 0, uid: 0, gid: 0 };
    let mut len = size_of::<PeerCred>() as u32;
    let rc = unsafe {
        getsockopt(
            stream.as_raw_fd(),
            SOL_SOCKET,
            SO_PEERCRED,
            (&mut cred as *mut PeerCred).cast::<c_void>(),
            &mut len,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    if len != size_of::<PeerCred>() as u32 {
        return Err(io::Error::other(format!(
            "SO_PEERCRED returned unexpected length {len}"
        )));
    }
    Ok(cred)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcStat {
    pub pid: u32,
    pub comm: String,
    pub state: String,
    pub ppid: u32,
    pub pgrp: u32,
    pub session: u32,
    pub starttime_ticks: u64,
}

pub fn read_proc_stat(pid: u32) -> io::Result<ProcStat> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat"))?;
    let open = text.find('(').ok_or_else(|| io::Error::other("stat missing '('"))?;
    let close = text.rfind(')').ok_or_else(|| io::Error::other("stat missing ')'"))?;
    if close <= open {
        return Err(io::Error::other("stat malformed comm"));
    }
    let comm = text[open + 1..close].to_string();
    let fields: Vec<&str> = text[close + 1..].split_whitespace().collect();
    // /proc/<pid>/stat after comm: state(0), ppid(1), pgrp(2), session(3),
    // ... starttime is field 22 overall -> index 19 after comm.
    if fields.len() <= 19 {
        return Err(io::Error::other("stat too short"));
    }
    let parse_u32 = |s: &str| -> io::Result<u32> {
        s.parse::<u32>().map_err(|_| io::Error::other("bad stat field"))
    };
    let starttime_ticks = fields[19]
        .parse::<u64>()
        .map_err(|_| io::Error::other("bad starttime field"))?;
    Ok(ProcStat {
        pid,
        comm,
        state: fields[0].to_string(),
        ppid: parse_u32(fields[1])?,
        pgrp: parse_u32(fields[2])?,
        session: parse_u32(fields[3])?,
        starttime_ticks,
    })
}

fn proc_status_field(pid: u32, name: &str) -> io::Result<String> {
    let status = fs::read_to_string(format!("/proc/{pid}/status"))?;
    status
        .lines()
        .find_map(|line| line.strip_prefix(name))
        .map(|rest| rest.trim().to_string())
        .ok_or_else(|| io::Error::other(format!("missing {name}")))
}

pub fn proc_uid_gid(pid: u32) -> io::Result<(u32, u32)> {
    let uid_line = proc_status_field(pid, "Uid:")?;
    let gid_line = proc_status_field(pid, "Gid:")?;
    let uid = uid_line
        .split_whitespace()
        .next()
        .ok_or_else(|| io::Error::other("bad Uid"))?
        .parse::<u32>()
        .map_err(|_| io::Error::other("bad Uid number"))?;
    let gid = gid_line
        .split_whitespace()
        .next()
        .ok_or_else(|| io::Error::other("bad Gid"))?
        .parse::<u32>()
        .map_err(|_| io::Error::other("bad Gid number"))?;
    Ok((uid, gid))
}

pub fn proc_cmdline(pid: u32) -> io::Result<String> {
    let raw = fs::read(format!("/proc/{pid}/cmdline"))?;
    let parts: Vec<String> = raw
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect();
    Ok(parts.join(" "))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerIdentity {
    pub pid: u32,
    pub pgrp: u32,
    pub session: u32,
    pub ppid: u32,
    pub starttime_ticks: u64,
    pub uid: u32,
    pub gid: u32,
    pub comm: String,
    pub cmdline: String,
    pub endpoint_token: String,
    pub supervisor_pid: u32,
    pub supervisor_pgrp: u32,
    pub supervisor_starttime_ticks: u64,
    pub bwrap_child_pid: Option<u32>,
}

pub fn find_worker_pids(endpoint: &str) -> io::Result<Vec<u32>> {
    let mut pids = Vec::new();
    let own = std::process::id();
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        if pid == own {
            continue;
        }
        let comm = fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
        if comm.trim() != "ely-lok-worker" {
            continue;
        }
        let raw = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        if raw.split(|b| *b == 0).any(|a| a == endpoint.as_bytes()) {
            pids.push(pid);
        }
    }
    pids.sort_unstable();
    Ok(pids)
}

pub fn record_worker_identity(
    endpoint: &str,
    supervisor_pid: u32,
    bwrap_child_pid: Option<u32>,
) -> io::Result<WorkerIdentity> {
    let pids = find_worker_pids(endpoint)?;
    if pids.len() != 1 {
        return Err(io::Error::other(format!(
            "expected exactly one worker for token {endpoint}, found {pids:?}"
        )));
    }
    let pid = pids[0];
    let stat = read_proc_stat(pid)?;
    let (uid, gid) = proc_uid_gid(pid)?;
    let cmdline = proc_cmdline(pid)?;
    let sup = read_proc_stat(supervisor_pid)?;
    Ok(WorkerIdentity {
        pid,
        pgrp: stat.pgrp,
        session: stat.session,
        ppid: stat.ppid,
        starttime_ticks: stat.starttime_ticks,
        uid,
        gid,
        comm: stat.comm,
        cmdline,
        endpoint_token: endpoint.to_string(),
        supervisor_pid,
        supervisor_pgrp: sup.pgrp,
        supervisor_starttime_ticks: sup.starttime_ticks,
        bwrap_child_pid,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketPathError {
    DirMissing,
    DirSymlink,
    DirNotDirectory,
    DirMode { actual: u32 },
    DirOwner { expected_uid: u32, expected_gid: u32, actual_uid: u32, actual_gid: u32 },
    SubdirMissing,
    SubdirSymlink,
    SubdirNotDirectory,
    SubdirMode { actual: u32 },
    SubdirOwner { expected_uid: u32, expected_gid: u32, actual_uid: u32, actual_gid: u32 },
    SocketMissing,
    SocketSymlink,
    SocketNotSocket,
    SocketMode { actual: u32 },
    SocketOwner { expected_uid: u32, expected_gid: u32, actual_uid: u32, actual_gid: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocketIdentity {
    pub socket_path: PathBuf,
    pub dev: u64,
    pub ino: u64,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
}

fn check_dir(
    path: &Path,
    expected_uid: u32,
    expected_gid: u32,
    missing: SocketPathError,
    symlink: SocketPathError,
    not_dir: SocketPathError,
    bad_mode: fn(u32) -> SocketPathError,
    bad_owner: fn(u32, u32, u32, u32) -> SocketPathError,
) -> Result<fs::Metadata, SocketPathError> {
    let meta = fs::symlink_metadata(path).map_err(|_| missing)?;
    if meta.file_type().is_symlink() {
        return Err(symlink);
    }
    if !meta.file_type().is_dir() {
        return Err(not_dir);
    }
    let mode = meta.mode() & 0o7777;
    if mode != 0o700 {
        return Err(bad_mode(mode));
    }
    if meta.uid() != expected_uid || meta.gid() != expected_gid {
        return Err(bad_owner(expected_uid, expected_gid, meta.uid(), meta.gid()));
    }
    Ok(meta)
}

pub fn validate_socket_path(
    runtime_dir: &Path,
    endpoint: &str,
    expected_uid: u32,
    expected_gid: u32,
) -> Result<SocketIdentity, SocketPathError> {
    check_dir(
        runtime_dir,
        expected_uid,
        expected_gid,
        SocketPathError::DirMissing,
        SocketPathError::DirSymlink,
        SocketPathError::DirNotDirectory,
        |actual| SocketPathError::DirMode { actual },
        |expected_uid, expected_gid, actual_uid, actual_gid| SocketPathError::DirOwner {
            expected_uid,
            expected_gid,
            actual_uid,
            actual_gid,
        },
    )?;
    let subdir = runtime_dir.join("ely-office");
    check_dir(
        &subdir,
        expected_uid,
        expected_gid,
        SocketPathError::SubdirMissing,
        SocketPathError::SubdirSymlink,
        SocketPathError::SubdirNotDirectory,
        |actual| SocketPathError::SubdirMode { actual },
        |expected_uid, expected_gid, actual_uid, actual_gid| SocketPathError::SubdirOwner {
            expected_uid,
            expected_gid,
            actual_uid,
            actual_gid,
        },
    )?;
    let socket_path = subdir.join(format!("{endpoint}.sock"));
    let meta = fs::symlink_metadata(&socket_path).map_err(|_| SocketPathError::SocketMissing)?;
    if meta.file_type().is_symlink() {
        return Err(SocketPathError::SocketSymlink);
    }
    if !meta.file_type().is_socket() {
        return Err(SocketPathError::SocketNotSocket);
    }
    let mode = meta.mode() & 0o7777;
    if mode != 0o600 {
        return Err(SocketPathError::SocketMode { actual: mode });
    }
    if meta.uid() != expected_uid || meta.gid() != expected_gid {
        return Err(SocketPathError::SocketOwner {
            expected_uid,
            expected_gid,
            actual_uid: meta.uid(),
            actual_gid: meta.gid(),
        });
    }
    Ok(SocketIdentity {
        socket_path,
        dev: meta.dev(),
        ino: meta.ino(),
        mode,
        uid: meta.uid(),
        gid: meta.gid(),
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PeerReject {
    InvalidPeerPid,
    PidMismatch { expected: u32, actual: i32 },
    UidMismatch { expected: u32, actual: u32 },
    GidMismatch { expected: u32, actual: u32 },
    ProcMissing(String),
    ProcessZombie(String),
    StartTimeMismatch { expected: u64, actual: u64 },
    PgrpMismatch { expected: u32, actual: u32 },
    CommMismatch { expected: String, actual: String },
    CmdlineMissingToken(String),
    PidfdOpenFailed(String),
    PidfdSignalFailed(String),
}

pub fn verify_peer_cred(cred: &PeerCred, expected: &WorkerIdentity) -> Result<(), PeerReject> {
    if cred.pid <= 0 {
        return Err(PeerReject::InvalidPeerPid);
    }
    if cred.pid as u32 != expected.pid {
        return Err(PeerReject::PidMismatch { expected: expected.pid, actual: cred.pid });
    }
    if cred.uid != expected.uid {
        return Err(PeerReject::UidMismatch { expected: expected.uid, actual: cred.uid });
    }
    if cred.gid != expected.gid {
        return Err(PeerReject::GidMismatch { expected: expected.gid, actual: cred.gid });
    }
    let stat = read_proc_stat(expected.pid)
        .map_err(|e| PeerReject::ProcMissing(e.to_string()))?;
    if stat.state == "Z" || stat.state == "X" || stat.state == "x" {
        return Err(PeerReject::ProcessZombie(stat.state));
    }
    if stat.starttime_ticks != expected.starttime_ticks {
        return Err(PeerReject::StartTimeMismatch {
            expected: expected.starttime_ticks,
            actual: stat.starttime_ticks,
        });
    }
    if stat.pgrp != expected.pgrp {
        return Err(PeerReject::PgrpMismatch { expected: expected.pgrp, actual: stat.pgrp });
    }
    if stat.comm != expected.comm {
        return Err(PeerReject::CommMismatch {
            expected: expected.comm.clone(),
            actual: stat.comm,
        });
    }
    let cmdline = proc_cmdline(expected.pid)
        .map_err(|e| PeerReject::ProcMissing(e.to_string()))?;
    if !cmdline.split_whitespace().any(|a| a == expected.endpoint_token) {
        return Err(PeerReject::CmdlineMissingToken(cmdline));
    }
    Ok(())
}

pub fn pidfd_open(pid: u32) -> io::Result<i32> {
    let fd = unsafe { syscall(SYS_PIDFD_OPEN, pid as i64, 0i64) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(fd as i32)
}

pub fn pidfd_signal_zero(fd: i32) -> io::Result<()> {
    let rc = unsafe {
        syscall(
            SYS_PIDFD_SEND_SIGNAL,
            fd as i64,
            0i64,
            0usize,
            0i64,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn close_fd(fd: i32) {
    unsafe {
        close(fd);
    }
}

pub fn verify_with_pidfd(
    cred: &PeerCred,
    expected: &WorkerIdentity,
    pidfd: i32,
) -> Result<(), PeerReject> {
    verify_peer_cred(cred, expected)?;
    pidfd_signal_zero(pidfd).map_err(|e| PeerReject::PidfdSignalFailed(e.to_string()))
}

pub fn open_verified_pidfd(expected: &WorkerIdentity) -> Result<i32, PeerReject> {
    let stat = read_proc_stat(expected.pid)
        .map_err(|e| PeerReject::ProcMissing(e.to_string()))?;
    if stat.starttime_ticks != expected.starttime_ticks || stat.pgrp != expected.pgrp {
        return Err(PeerReject::StartTimeMismatch {
            expected: expected.starttime_ticks,
            actual: stat.starttime_ticks,
        });
    }
    let fd = pidfd_open(expected.pid)
        .map_err(|e| PeerReject::PidfdOpenFailed(e.to_string()))?;
    Ok(fd)
}

pub fn socket_mode_bits(mode: u32) -> u32 {
    mode & 0o777
}

pub fn set_mode_700(path: &Path) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

pub fn set_mode_600(path: &Path) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

pub fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}
