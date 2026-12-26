// Syscall probe helper for the seccomp allowlist spike (std-only).
// Prints seccomp state and raw-syscall results so positive/negative controls
// are distinguishable (default-deny action ENOSYS vs normal kernel EPERM/ENOENT).
use std::env;
use std::fs;
use std::io::{self, Write};

unsafe extern "C" {
    fn syscall(num: i64, ...) -> i64;
    fn close(fd: i32) -> i32;
}

const SYS_SOCKET: i64 = 41;
const SYS_PTRACE: i64 = 101;
const SYS_VHANGUP: i64 = 153;
const SYS_PIVOT_ROOT: i64 = 155;
const SYS_CHROOT: i64 = 161;
const SYS_MOUNT: i64 = 165;
const SYS_QUOTACTL: i64 = 179;
const SYS_KEYCTL: i64 = 250;
const SYS_MIGRATE_PAGES: i64 = 256;
const SYS_UNSHARE: i64 = 272;
const SYS_SETNS: i64 = 308;
const SYS_BPF: i64 = 321;
const CLONE_NEWUSER: i64 = 0x1000_0000;
const AF_UNIX: i64 = 1;
const AF_INET: i64 = 2;
const SOCK_STREAM: i64 = 1;

fn kind(error: &io::Error) -> String {
    format!("{:?}", error.kind()).to_lowercase()
}

fn proc_status(name: &str) -> String {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|line| line.strip_prefix(name))
        .unwrap_or("")
        .trim()
        .to_string()
}

fn result(raw: i64) -> String {
    if raw >= 0 {
        format!("ok:{raw}")
    } else {
        let err = io::Error::last_os_error();
        format!("err:{}:{}", err.raw_os_error().unwrap_or(-1), kind(&err))
    }
}

fn call(num: i64, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> String {
    result(unsafe { syscall(num, a1, a2, a3, a4, a5) })
}

fn print_fds() {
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
    println!("FDS {}", entries.join(","));
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("raw-getpid") {
        println!("raw_getpid={}", call(39, 0, 0, 0, 0, 0));
        return;
    }
    println!("uid={}", proc_status("Uid:"));
    println!("caps_eff={}", proc_status("CapEff:"));
    println!("caps_prm={}", proc_status("CapPrm:"));
    println!("caps_bnd={}", proc_status("CapBnd:"));
    println!("no_new_privs={}", proc_status("NoNewPrivs:"));
    println!("seccomp={}", proc_status("Seccomp:"));
    println!("seccomp_filters={}", proc_status("Seccomp_filters:"));
    println!("fds_begin");
    print_fds();

    let af_unix = unsafe { syscall(SYS_SOCKET, AF_UNIX, SOCK_STREAM, 0) };
    let out_unix = result(af_unix);
    if af_unix >= 0 {
        unsafe {
            close(af_unix as i32);
        }
    }
    println!("sys_socket_unix={out_unix}");
    let af_inet = unsafe { syscall(SYS_SOCKET, AF_INET, SOCK_STREAM, 0) };
    let out_inet = result(af_inet);
    if af_inet >= 0 {
        unsafe {
            close(af_inet as i32);
        }
    }
    println!("sys_socket_inet={out_inet}");

    println!("sys_unshare_userns={}", call(SYS_UNSHARE, CLONE_NEWUSER as usize, 0, 0, 0, 0));
    let target = b"/nonexistent\0";
    println!(
        "sys_mount={}",
        call(
            SYS_MOUNT,
            0,
            target.as_ptr() as usize,
            0,
            0,
            0
        )
    );
    println!("sys_pivot_root={}", call(SYS_PIVOT_ROOT, 0, 0, 0, 0, 0));
    let root = b"/\0";
    println!("sys_chroot={}", call(SYS_CHROOT, root.as_ptr() as usize, 0, 0, 0, 0));
    let pid = unsafe { syscall(39) };
    println!(
        "sys_ptrace={}",
        call(SYS_PTRACE, 2 /* PTRACE_PEEKDATA */, pid.max(0) as usize, 0, 0, 0)
    );
    println!("sys_bpf={}", call(SYS_BPF, 0, 0, 0, 0, 0));
    println!("sys_setns={}", call(SYS_SETNS, usize::MAX, 0, 0, 0, 0));
    println!("sys_keyctl={}", call(SYS_KEYCTL, 0, 0, 0, 0, 0));
    println!("sys_vhangup={}", call(SYS_VHANGUP, 0, 0, 0, 0, 0));
    println!("sys_quotactl={}", call(SYS_QUOTACTL, 0, 0, 0, 0, 0));
    println!("sys_migrate_pages={}", call(SYS_MIGRATE_PAGES, 0, 0, 0, 0, 0));
    println!("sys_getpid={}", call(39, 0, 0, 0, 0, 0));
    // Safe clone probes: flags=CLONE_THREAD alone is rejected with EINVAL by
    // the kernel (missing CLONE_VM/SIGHAND) and never creates a child; a NULL
    // clone3 pointer returns EFAULT. Filters can turn these into EPERM/ENOSYS.
    println!("sys_clone_invalid={}", call(56, 0x1_0000, 0, 0, 0, 0));
    println!("sys_clone3_null={}", call(435, 0, 0, 0, 0, 0));
    let _ = io::stdout().flush();
    println!("DONE");
}
