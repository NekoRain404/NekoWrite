// Unprivileged supervisor namespace, mount-flag hardening and process-group
// helpers reused from the NKO-120 LOK hardening probe pattern.

use std::ffi::{CString, c_char, c_int, c_ulong, c_void};
use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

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
    fn umount2(target: *const c_char, flags: c_int) -> c_int;
    fn kill(pid: c_int, sig: i32) -> c_int;
}

pub const CLONE_NEWNS: i32 = 0x0002_0000;
pub const CLONE_NEWUSER: i32 = 0x1000_0000;
pub const MS_NOSUID: c_ulong = 2;
pub const MS_NODEV: c_ulong = 4;
pub const MS_NOEXEC: c_ulong = 8;
pub const MS_REMOUNT: c_ulong = 32;
pub const MS_BIND: c_ulong = 4096;
pub const MS_REC: c_ulong = 16384;
pub const MS_PRIVATE: c_ulong = 1 << 18;
pub const MNT_DETACH: c_int = 2;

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

// Trusted parent supervisor: enter a private user+mount namespace and map the
// current uid/gid to itself; make propagation private so mounts never reach
// the host mount namespace.
pub fn enter_supervisor_ns() -> io::Result<()> {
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

/// Bind each writable private directory onto itself and remount it with
/// noexec/nosuid/nodev in the supervisor mount namespace.
pub fn harden_writable_dirs(dirs: &[&Path]) -> io::Result<()> {
    for dir in dirs {
        mount_raw(Some(dir), dir, None, MS_BIND, None)?;
        mount_raw(
            None,
            dir,
            None,
            MS_BIND | MS_REMOUNT | MS_NOSUID | MS_NODEV | MS_NOEXEC,
            None,
        )?;
    }
    Ok(())
}

/// Mount the private 16 MiB /tmp tmpfs that bwrap will bind over /tmp.
pub fn mount_private_tmpfs(target: &Path) -> io::Result<()> {
    mount_raw(
        Some(Path::new("tmpfs")),
        target,
        Some("tmpfs"),
        MS_NOSUID | MS_NODEV | MS_NOEXEC,
        Some("size=16777216,mode=1777"),
    )
}

pub fn unmount_private_tmpfs(target: &Path) -> io::Result<()> {
    let dst = cpath(target)?;
    let rc = unsafe { umount2(dst.as_ptr(), MNT_DETACH) };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn read_pgrp(pid: u32) -> Option<u32> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let close = text.rfind(')')?;
    let mut fields = text[close + 1..].split_whitespace();
    let _state = fields.next()?;
    let _ppid = fields.next()?;
    fields.next()?.parse::<u32>().ok()
}

pub fn pgrp_alive(pgrp: u32) -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        if read_pgrp(pid) == Some(pgrp) {
            return true;
        }
    }
    false
}

pub fn signal_pgrp(pgrp: u32, signal: i32) -> bool {
    let Ok(target) = i32::try_from(pgrp) else {
        return false;
    };
    if target <= 0 {
        return false;
    }
    unsafe { kill(-target, signal) == 0 }
}

pub fn signal_pid(pid: u32, signal: i32) -> bool {
    let Ok(target) = i32::try_from(pid) else {
        return false;
    };
    if target <= 0 {
        return false;
    }
    unsafe { kill(target, signal) == 0 }
}

/// Find processes whose argv[0] equals `arg` (e.g. /app/tectonic inside the
/// sandbox). argv[0] avoids matching bwrap's own --ro-bind arguments.
pub fn scan_cmdline_first(arg: &str) -> Vec<u32> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return found;
    };
    let own = std::process::id();
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        if pid == own {
            continue;
        }
        if let Ok(cmdline) = fs::read(entry.path().join("cmdline")) {
            let first = cmdline.split(|b| *b == 0).next().unwrap_or(&[]);
            if first == arg.as_bytes() {
                found.push(pid);
            }
        }
    }
    found.sort_unstable();
    found
}

pub fn wait_pgrp_gone(pgrp: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if !pgrp_alive(pgrp) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub fn wait_arg_gone(arg: &str, timeout: Duration) -> Vec<u32> {
    let deadline = Instant::now() + timeout;
    loop {
        let left = scan_cmdline_first(arg);
        if left.is_empty() || Instant::now() >= deadline {
            return left;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub fn list_dir_names(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(path)
        .map(|it| {
            it.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}
