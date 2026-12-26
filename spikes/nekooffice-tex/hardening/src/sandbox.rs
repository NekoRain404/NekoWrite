// Bubblewrap + prlimit launcher and JSON status capture for the hardened
// Tectonic worker. Mirrors the NKO-120 LOK hardening probe plumbing.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

unsafe extern "C" {
    fn dup2(oldfd: i32, newfd: i32) -> i32;
    fn fcntl(fd: i32, cmd: i32, arg: i32) -> i32;
    fn close_range(first: u32, last: u32, flags: i32) -> i32;
}

const F_GETFD: i32 = 1;
const F_SETFD: i32 = 2;
const FD_CLOEXEC: i32 = 1;
const CLOSE_RANGE_CLOEXEC: i32 = 4;

pub struct Plan {
    pub ro_binds: Vec<(PathBuf, String)>,
    pub rw_binds: Vec<(PathBuf, String)>,
    pub exec: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub seccomp_bpf: Vec<u8>,
    pub seccomp_path: PathBuf,
    pub work_dir: PathBuf,
    pub stdout_path: PathBuf,
    pub stderr_path: PathBuf,
    pub command_log: PathBuf,
}

pub struct Launched {
    pub child: Child,
    pub status_rx: Receiver<Option<String>>,
    pub first_status_line: String,
    pub child_pid: Option<u32>,
}

fn push_dir(dirs: &mut BTreeSet<PathBuf>, path: &Path) {
    let mut current = Some(path);
    while let Some(dir) = current {
        if dir.as_os_str().is_empty() || dir == Path::new("/") {
            break;
        }
        dirs.insert(dir.to_path_buf());
        current = dir.parent();
    }
}

pub fn bwrap_args(plan: &Plan) -> Vec<OsString> {
    let mut dirs = BTreeSet::new();
    for point in [
        "/app",
        "/bundle",
        "/in",
        "/format-cache",
        "/out",
        "/profile",
        "/run",
        "/cache",
        "/tmp",
        "/dev",
    ] {
        push_dir(&mut dirs, Path::new(point));
    }

    let mut args: Vec<OsString> = [
        "--unshare-all",
        "--unshare-user",
        "--new-session",
        "--die-with-parent",
        "--cap-drop",
        "ALL",
        "--clearenv",
        "--disable-userns",
        "--assert-userns-disabled",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    for dir in &dirs {
        args.push("--dir".into());
        args.push(dir.clone().into_os_string());
    }
    for (host, guest) in &plan.ro_binds {
        args.push("--ro-bind".into());
        args.push(host.clone().into_os_string());
        args.push(guest.clone().into());
    }
    for (host, guest) in &plan.rw_binds {
        args.push("--bind".into());
        args.push(host.clone().into_os_string());
        args.push(guest.clone().into());
    }
    args.extend(
        [
            "--proc",
            "/proc",
            "--remount-ro",
            "/proc",
            "--dev-bind",
            "/dev/null",
            "/dev/null",
            "--remount-ro",
            "/",
            "--chdir",
            "/out",
            "--json-status-fd",
            "3",
        ]
        .into_iter()
        .map(OsString::from),
    );
    if !plan.seccomp_bpf.is_empty() {
        args.push("--seccomp".into());
        args.push("4".into());
    }
    let mut env = plan.env.clone();
    env.sort();
    for (key, value) in env {
        args.push("--setenv".into());
        args.push(key.into());
        args.push(value.into());
    }
    args.push("--".into());
    args.push(plan.exec.clone().into());
    args.extend(plan.args.iter().cloned().map(OsString::from));
    args
}

fn prlimit_args(fsize: u64) -> Vec<String> {
    vec![
        "--cpu=20:30".to_string(),
        "--as=1073741824:1073741824".to_string(),
        format!("--fsize={fsize}:{fsize}"),
        "--nofile=256:256".to_string(),
        "--core=0:0".to_string(),
    ]
}

fn parse_child_pid(line: &str) -> Option<u32> {
    let key = "\"child-pid\"";
    let after = &line[line.find(key)? + key.len()..];
    let after = &after[after.find(':')? + 1..];
    let digits: String = after
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    let pid = digits.parse::<u32>().ok()?;
    (pid > 0).then_some(pid)
}

pub fn parse_exit_code(lines: &[String]) -> Option<i32> {
    for line in lines.iter().rev() {
        let Some(pos) = line.find("\"exit-code\"") else {
            continue;
        };
        let after = &line[pos + "\"exit-code\"".len()..];
        let after = &after[after.find(':')? + 1..];
        let trimmed = after.trim_start();
        if trimmed.starts_with("null") {
            continue;
        }
        let mut digits = String::new();
        for (i, ch) in trimmed.chars().enumerate() {
            if i == 0 && ch == '-' {
                digits.push(ch);
            } else if ch.is_ascii_digit() {
                digits.push(ch);
            } else {
                break;
            }
        }
        if let Ok(code) = digits.parse::<i32>() {
            return Some(code);
        }
    }
    None
}

pub fn launch(plan: &Plan, fsize: u64) -> io::Result<Launched> {
    let mut full = prlimit_args(fsize);
    full.push("--".into());
    full.push("/usr/bin/bwrap".into());
    let bargs = bwrap_args(plan);
    let rendered: Vec<String> = bargs
        .iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    full.extend(rendered.iter().cloned());
    let _ = fs::write(&plan.command_log, format!("{}\n", full.join(" ")));

    let stdout = File::create(&plan.stdout_path)?;
    let stderr = File::create(&plan.stderr_path)?;
    let (status_reader, status_writer) = io::pipe()?;
    fs::write(&plan.seccomp_path, &plan.seccomp_bpf)?;
    let seccomp_file = if plan.seccomp_bpf.is_empty() {
        None
    } else {
        Some(File::open(&plan.seccomp_path)?)
    };
    let status_w = status_writer.as_raw_fd();
    let seccomp_present = seccomp_file.is_some();
    let seccomp_fd = seccomp_file.as_ref().map_or(-1, |f| f.as_raw_fd());

    let mut command = Command::new("/usr/bin/prlimit");
    command
        .args(&full)
        .env_clear()
        .current_dir(&plan.work_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .process_group(0);
    unsafe {
        command.pre_exec(move || {
            if dup2(status_w, 3) < 0 {
                return Err(io::Error::last_os_error());
            }
            let flags = fcntl(3, F_GETFD, 0);
            if flags < 0 {
                return Err(io::Error::last_os_error());
            }
            if fcntl(3, F_SETFD, flags & !FD_CLOEXEC) < 0 {
                return Err(io::Error::last_os_error());
            }
            if close_range(4, u32::MAX, CLOSE_RANGE_CLOEXEC) != 0 {
                return Err(io::Error::last_os_error());
            }
            if seccomp_present {
                if seccomp_fd != 4 && dup2(seccomp_fd, 4) < 0 {
                    return Err(io::Error::last_os_error());
                }
                let f4 = fcntl(4, F_GETFD, 0);
                if f4 < 0 {
                    return Err(io::Error::last_os_error());
                }
                if fcntl(4, F_SETFD, f4 & !FD_CLOEXEC) < 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    let child = command.spawn()?;
    drop(seccomp_file);
    drop(status_writer);

    let (tx, rx) = mpsc::channel::<Option<String>>();
    thread::spawn(move || {
        let mut reader = BufReader::new(status_reader);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if tx.send(Some(line.trim_end().to_string())).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = tx.send(None);
    });
    let first_status_line = match rx.recv_timeout(Duration::from_secs(15)) {
        Ok(Some(line)) => line,
        _ => String::new(),
    };
    let child_pid = parse_child_pid(&first_status_line);
    Ok(Launched {
        child,
        status_rx: rx,
        first_status_line,
        child_pid,
    })
}

impl Launched {
    pub fn collect_status_rest(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            match self.status_rx.recv_timeout(Duration::from_millis(300)) {
                Ok(Some(line)) => lines.push(line),
                Ok(None) => break,
                Err(_) => break,
            }
        }
        lines
    }
}

pub fn exit_status_code(status: &std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    match (status.code(), status.signal()) {
        (Some(code), _) => code.to_string(),
        (None, Some(signal)) => format!("signal:{signal}"),
        _ => "unknown".to_string(),
    }
}

pub fn ensure_dirs(case_root: &Path) -> io::Result<()> {
    for name in ["out", "profile", "runtime", "cache", "tmpfs-tmp"] {
        let dir = case_root.join(name);
        fs::create_dir_all(&dir)?;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}
