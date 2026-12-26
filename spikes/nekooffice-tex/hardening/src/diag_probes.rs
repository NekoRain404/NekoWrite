// Low-level probes executed inside the sandbox for diag.rs: sockets, nested
// userns, mount flags, write/exec permission tests and inherited fds.

use crate::procfs::{self, MountEntry};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

unsafe extern "C" {
    fn socket(domain: i32, ty: i32, protocol: i32) -> i32;
    fn close(fd: i32) -> i32;
    fn unshare(flags: i32) -> i32;
}

const CLONE_NEWUSER: i32 = 0x1000_0000;
const AF_UNIX: i32 = 1;
const AF_INET: i32 = 2;
const AF_INET6: i32 = 10;
const SOCK_STREAM: i32 = 1;

fn kind(error: &io::Error) -> String {
    format!("{:?}", error.kind()).to_lowercase()
}

pub fn limit(name: &str) -> String {
    let text = fs::read_to_string("/proc/self/limits").unwrap_or_default();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(name) {
            let fields: Vec<&str> = rest.split_whitespace().collect();
            if fields.len() >= 2 {
                return format!("{}:{}", fields[0], fields[1]);
            }
        }
    }
    "unreadable".to_string()
}

pub fn socket_test(domain: i32) -> String {
    let fd = unsafe { socket(domain, SOCK_STREAM, 0) };
    if fd >= 0 {
        unsafe { close(fd) };
        "ok".to_string()
    } else {
        let err = io::Error::last_os_error();
        format!("err:{}:{}", err.raw_os_error().unwrap_or(-1), kind(&err))
    }
}

pub fn socket_suite() -> (String, String, String) {
    (
        socket_test(AF_UNIX),
        socket_test(AF_INET),
        socket_test(AF_INET6),
    )
}

pub fn nested_userns_test() -> String {
    let nested = unsafe { unshare(CLONE_NEWUSER) };
    if nested == 0 {
        "ok".to_string()
    } else {
        let err = io::Error::last_os_error();
        format!("err:{}:{}", err.raw_os_error().unwrap_or(-1), kind(&err))
    }
}

pub fn exec_test(dir: &str) -> String {
    let path = format!("{dir}/.hardening-exec-test");
    let bytes = match fs::read("/app/hardening-helper") {
        Ok(bytes) => bytes,
        Err(e) => return format!("copy-src-err:{}:{}", e.raw_os_error().unwrap_or(-1), kind(&e)),
    };
    if let Err(e) = fs::write(&path, bytes) {
        return format!("write-err:{}:{}", e.raw_os_error().unwrap_or(-1), kind(&e));
    }
    let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o755));
    let result = match Command::new(&path).arg("exec-child").output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            format!("ok:status={}:stdout={}", out.status, stdout)
        }
        Err(e) => format!("err:{}:{}", e.raw_os_error().unwrap_or(-1), kind(&e)),
    };
    let _ = fs::remove_file(&path);
    result
}

pub fn write_test(dir: &str) -> String {
    let path = format!("{dir}/.hardening-write-test");
    match OpenOptions::new().write(true).create(true).truncate(true).open(&path) {
        Ok(mut file) => match file.write_all(b"hardening-probe") {
            Ok(()) => {
                drop(file);
                let _ = fs::remove_file(&path);
                "ok".to_string()
            }
            Err(e) => format!("err:{}:{}", e.raw_os_error().unwrap_or(-1), kind(&e)),
        },
        Err(e) => format!("err:{}:{}", e.raw_os_error().unwrap_or(-1), kind(&e)),
    }
}

pub fn ro_write_test(path: &str) -> String {
    match OpenOptions::new().write(true).create(true).truncate(true).open(path) {
        Ok(mut file) => {
            let _ = file.write_all(b"x");
            drop(file);
            let _ = fs::remove_file(path);
            "ok".to_string()
        }
        Err(e) => format!("err:{}:{}", e.raw_os_error().unwrap_or(-1), kind(&e)),
    }
}

pub fn fds() -> Vec<String> {
    let mut entries: Vec<String> = fs::read_dir("/proc/self/fd")
        .map(|it| {
            it.flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let target = fs::read_link(entry.path())
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|_| "?".to_string());
                    if target.starts_with("/proc/") && target.ends_with("/fd") {
                        return None;
                    }
                    Some(format!("{name}->{target}"))
                })
                .collect()
        })
        .unwrap_or_default();
    entries.sort();
    entries
}

pub fn print_mounts() -> Vec<MountEntry> {
    let text = fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    let mounts = procfs::parse_mountinfo_text(&text);
    for m in &mounts {
        println!(
            "DIAG mount {} options={} fstype={} source={} super={}",
            m.mount_point, m.options, m.fstype, m.source, m.super_options
        );
    }
    mounts
}

pub fn has_opt(options: &str, needle: &str) -> bool {
    options.split(',').any(|p| p == needle)
}
