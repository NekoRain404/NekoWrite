// Helper run inside the hardened sandbox to observe mount flags, exec policy,
// seccomp state, limits and bounded process/thread creation directly.
// Std-only; never reads or prints host secrets.
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

unsafe extern "C" {
    fn socket(domain: i32, ty: i32, protocol: i32) -> i32;
    fn close(fd: i32) -> i32;
    fn unshare(flags: i32) -> i32;
    fn getrlimit(resource: i32, rlim: *mut Rlimit) -> i32;
    fn setrlimit(resource: i32, rlim: *const Rlimit) -> i32;
    fn signal(sig: i32, handler: usize) -> usize;
}

#[repr(C)]
struct Rlimit {
    rlim_cur: u64,
    rlim_max: u64,
}

const CLONE_NEWUSER: i32 = 0x1000_0000;
const RLIMIT_NPROC: i32 = 6;
const AF_UNIX: i32 = 1;
const AF_INET: i32 = 2;
const AF_INET6: i32 = 10;
const SOCK_STREAM: i32 = 1;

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

fn limit(name: &str) -> String {
    let text = fs::read_to_string("/proc/self/limits").unwrap_or_default();
    for line in text.lines() {
        if line.starts_with(name) {
            let rest = &line[name.len()..];
            let fields: Vec<&str> = rest.split_whitespace().collect();
            if fields.len() >= 2 {
                return format!("{}:{}", fields[0], fields[1]);
            }
        }
    }
    "unreadable".to_string()
}

fn print_mounts() {
    let wanted = ["/", "/out", "/tmp", "/profile", "/run", "/in", "/opt", "/app", "/dev", "/proc"];
    let text = fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 7 {
            continue;
        }
        let mount_point = fields[4];
        if !wanted.contains(&mount_point) {
            continue;
        }
        let options = fields[5];
        let Some(dash) = fields.iter().position(|f| *f == "-") else {
            continue;
        };
        let fstype = fields.get(dash + 1).copied().unwrap_or("?");
        let source = fields.get(dash + 2).copied().unwrap_or("?");
        let super_options = fields.get(dash + 3).copied().unwrap_or("?");
        println!(
            "MOUNT {mount_point} options={options} fstype={fstype} source={source} super={super_options}"
        );
    }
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
                    // The directory handle opened by read_dir itself is not an
                    // inherited fd; hide it so only real inherited fds remain.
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

fn socket_test(domain: i32) -> String {
    let fd = unsafe { socket(domain, SOCK_STREAM, 0) };
    if fd >= 0 {
        unsafe {
            close(fd);
        }
        "ok".to_string()
    } else {
        let err = io::Error::last_os_error();
        format!("err:{}:{}", err.raw_os_error().unwrap_or(-1), kind(&err))
    }
}

fn exec_test(dir: &str) -> String {
    let path = format!("{dir}/.hardening-exec-test");
    let bytes = match fs::read("/app/hardening_check") {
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

fn exec_existing(path: &str) -> String {
    match Command::new(path).arg("exec-child").output() {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            format!("ok:status={}:stdout={}", out.status, stdout)
        }
        Err(e) => format!("err:{}:{}", e.raw_os_error().unwrap_or(-1), kind(&e)),
    }
}

fn netcheck(port: u16) -> String {
    match std::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)) {
        Ok(mut stream) => match stream.write_all(&[b'N']) {
            Ok(()) => "ok".to_string(),
            Err(e) => format!("err:{}:{}", e.raw_os_error().unwrap_or(-1), kind(&e)),
        },
        Err(e) => format!("err:{}:{}", e.raw_os_error().unwrap_or(-1), kind(&e)),
    }
}

fn read_write_test(dir: &str) -> String {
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

fn spawn_test(max: usize) {
    // Concurrent child processes, spawned one at a time and held briefly.
    let self_exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("/app/hardening_check"));
    let mut children = Vec::new();
    let mut spawn_fail = None;
    for i in 0..max {
        match Command::new(&self_exe).arg("nproc-child").spawn() {
            Ok(child) => children.push(child),
            Err(e) => {
                spawn_fail = Some((i, e.raw_os_error().unwrap_or(-1), kind(&e)));
                break;
            }
        }
    }
    println!(
        "NPROC children_spawned={} first_failure={spawn_fail:?}",
        children.len()
    );
    for mut child in children {
        let _ = child.wait();
    }

    // Threads share the same RLIMIT_NPROC / cgroup task accounting.
    let stop = Arc::new(AtomicBool::new(false));
    let mut handles = Vec::new();
    let mut thread_fail = None;
    for i in 0..max {
        let flag = Arc::clone(&stop);
        match thread::Builder::new().spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(5));
            }
        }) {
            Ok(handle) => handles.push(handle),
            Err(e) => {
                thread_fail = Some((i, e.raw_os_error().unwrap_or(-1), kind(&e)));
                break;
            }
        }
    }
    println!(
        "NPROC threads_spawned={} first_failure={thread_fail:?}",
        handles.len()
    );
    stop.store(true, Ordering::Relaxed);
    for handle in handles {
        let _ = handle.join();
    }
}

fn nproc_test(max: usize) -> io::Result<()> {
    let mut limits = Rlimit { rlim_cur: 0, rlim_max: 0 };
    if unsafe { getrlimit(RLIMIT_NPROC, &mut limits) } != 0 {
        return Err(io::Error::last_os_error());
    }
    println!("NPROC inherited cur={} max={}", limits.rlim_cur, limits.rlim_max);

    // Bound the run: the limit is lowered to a small value and we stop at the
    // first refusal, so the host never sees more than `limit + 1` children.
    let target = limits.rlim_cur.min(max as u64);
    let lowered = Rlimit { rlim_cur: target, rlim_max: target };
    if unsafe { setrlimit(RLIMIT_NPROC, &lowered) } != 0 {
        return Err(io::Error::last_os_error());
    }
    println!("NPROC lowered cur={} max={}", target, target);
    let after = limit("Max processes");
    println!("NPROC limits_line={after}");
    spawn_test(max);
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("exec-child") {
        println!("CHILD_EXEC_OK");
        return;
    }
    if args.first().map(String::as_str) == Some("nproc-child") {
        thread::sleep(Duration::from_millis(150));
        return;
    }
    if args.first().map(String::as_str) == Some("tree-child") {
        loop {
            thread::sleep(Duration::from_secs(60));
        }
    }
    if args.first().map(String::as_str) == Some("tree-hold") {
        // Ignore SIGTERM so the supervisor must escalate to SIGKILL for the
        // whole descendant tree.
        unsafe {
            signal(15, 1);
        }
        let count = args
            .get(1)
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(3);
        let self_exe =
            env::current_exe().unwrap_or_else(|_| PathBuf::from("/app/hardening_check"));
        let mut children = Vec::new();
        for _ in 0..count {
            match Command::new(&self_exe).arg("tree-child").spawn() {
                Ok(child) => children.push(child.id()),
                Err(e) => {
                    println!("TREE_HOLD spawn_error={e}");
                    break;
                }
            }
        }
        println!(
            "TREE_HOLD parent={} children={:?} children_len={}",
            std::process::id(),
            children,
            children.len()
        );
        let _ = io::stdout().flush();
        loop {
            thread::sleep(Duration::from_secs(60));
        }
    }
    if args.first().map(String::as_str) == Some("netcheck") {
        let port = args
            .get(1)
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(0);
        println!("NETCHECK socket_inet={} connect={}", socket_test(AF_INET), netcheck(port));
        return;
    }
    if args.first().map(String::as_str) == Some("nproc-test") {
        let max = args
            .get(1)
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(32);
        if let Err(e) = nproc_test(max) {
            eprintln!("nproc-test error: {e}");
            std::process::exit(1);
        }
        println!("NPROC_DONE");
        return;
    }
    if args.first().map(String::as_str) == Some("spawn-test") {
        let max = args
            .get(1)
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(32);
        let limits = limit("Max processes");
        println!("SPAWN limits_nproc={limits}");
        spawn_test(max);
        println!("SPAWN_DONE");
        return;
    }
    let mode = args.first().map(String::as_str).unwrap_or("diag");
    println!("env_home={}", env::var("HOME").unwrap_or_default());
    println!(
        "env_xdg_cache={}",
        env::var("XDG_CACHE_HOME").unwrap_or_default()
    );
    println!("uid={}", proc_status("Uid:"));
    println!("gid={}", proc_status("Gid:"));
    println!("nspid={}", proc_status("NSpid:"));
    println!("caps_eff={}", proc_status("CapEff:"));
    println!("caps_prm={}", proc_status("CapPrm:"));
    println!("caps_bnd={}", proc_status("CapBnd:"));
    println!("no_new_privs={}", proc_status("NoNewPrivs:"));
    println!("seccomp={}", proc_status("Seccomp:"));
    println!("seccomp_filters={}", proc_status("Seccomp_filters:"));
    println!("limits_cpu={}", limit("Max cpu time"));
    println!("limits_as={}", limit("Max address space"));
    println!("limits_fsize={}", limit("Max file size"));
    println!("limits_nofile={}", limit("Max open files"));
    println!("limits_core={}", limit("Max core file size"));
    println!("limits_nproc={}", limit("Max processes"));
    println!("socket_unix={}", socket_test(AF_UNIX));
    println!("socket_inet={}", socket_test(AF_INET));
    println!("socket_inet6={}", socket_test(AF_INET6));
    let nested = unsafe { unshare(CLONE_NEWUSER) };
    if nested == 0 {
        println!("nested_userns=ok");
    } else {
        let err = io::Error::last_os_error();
        println!(
            "nested_userns=err:{}:{}",
            err.raw_os_error().unwrap_or(-1),
            kind(&err)
        );
    }
    print_fds();
    print_mounts();
    for dir in ["/out", "/tmp", "/profile", "/run"] {
        println!("write_{}={}", dir.trim_start_matches('/'), read_write_test(dir));
        if mode == "diag-full" {
            println!("exec_{}={}", dir.trim_start_matches('/'), exec_test(dir));
        }
    }
    if mode == "diag-full" {
        println!("write_in={}", read_write_test("/in"));
        println!("exec_in={}", exec_existing("/in/.hardening-exec-probe"));
    }
    println!("DONE");
}
