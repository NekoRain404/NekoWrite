// bwrap/prlimit launcher and real-LOK runtime discovery for the sandbox probe.
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const ALLOWED_BASENAMES: &[&str] = &[
    "ld-linux-x86-64.so.2",
    "libc.so.6",
    "libm.so.6",
    "libgcc_s.so.1",
    "libstdc++.so.6",
    "libz.so.1",
    "libcom_err.so.2",
    "libgssapi_krb5.so.2",
    "libk5crypto.so.3",
    "libkeyutils.so.1",
    "libkrb5.so.3",
    "libkrb5support.so.0",
    "libresolv.so.2",
    // strace-only runtime libraries for the syscall-tracing pass of this spike.
    "libncursesw.so.6",
    "libunwind-ptrace.so.0",
    "libunwind-x86_64.so.8",
    "libunwind.so.8",
    "liblzma.so.5",
];

unsafe extern "C" {
    fn dup2(oldfd: i32, newfd: i32) -> i32;
    fn fcntl(fd: i32, cmd: i32, arg: i32) -> i32;
    fn close_range(first: u32, last: u32, flags: i32) -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
}

const F_GETFD: i32 = 1;
const F_SETFD: i32 = 2;
const FD_CLOEXEC: i32 = 1;
const CLOSE_RANGE_CLOEXEC: i32 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeFile {
    pub host: PathBuf,
    pub guest: PathBuf,
}

fn is_elf(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic).is_ok() && magic == *b"\x7fELF"
}

fn collect_elfs(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.is_dir() {
            collect_elfs(&path, out)?;
        } else if metadata.is_file() && is_elf(&path) {
            out.push(path);
        }
    }
    Ok(())
}

fn allowed_basename(name: &str) -> bool {
    ALLOWED_BASENAMES.contains(&name)
}

fn parse_ldd_line(line: &str) -> io::Result<Option<PathBuf>> {
    let line = line.trim();
    if line.is_empty() || line.starts_with("linux-vdso.so.1") {
        return Ok(None);
    }
    if line.contains("not a dynamic executable") || line.contains("statically linked") {
        return Ok(None);
    }
    if let Some((_left, right)) = line.split_once("=>") {
        let target = right.split_whitespace().next().unwrap_or("");
        if target == "not" || target.is_empty() || target.starts_with('(') {
            return Err(io::Error::other(format!("unresolved ldd dependency: {line}")));
        }
        return Ok(Some(PathBuf::from(target)));
    }
    if line.starts_with('/') {
        let token = line.split_whitespace().next().unwrap_or("");
        return Ok(Some(PathBuf::from(token)));
    }
    Err(io::Error::other(format!("unrecognized ldd line: {line}")))
}

pub fn discover_runtime(
    ldd: &Path,
    worker: &Path,
    instdir: &Path,
) -> io::Result<Vec<RuntimeFile>> {
    discover_runtime_with_extra(ldd, worker, instdir, &[])
}

pub fn discover_runtime_with_extra(
    ldd: &Path,
    worker: &Path,
    instdir: &Path,
    extra_elfs: &[PathBuf],
) -> io::Result<Vec<RuntimeFile>> {
    let instdir_canon = fs::canonicalize(instdir)?;
    let program = instdir_canon.join("program");
    let mut elfs = Vec::new();
    collect_elfs(&program, &mut elfs)?;
    elfs.push(worker.to_path_buf());
    elfs.extend(extra_elfs.iter().cloned());
    elfs.sort();
    let mut found: BTreeMap<PathBuf, RuntimeFile> = BTreeMap::new();
    for elf in &elfs {
        let output = Command::new(ldd).arg(elf).output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            if stdout.contains("not a dynamic executable") || stdout.contains("statically linked") {
                continue;
            }
            return Err(io::Error::other(format!(
                "ldd failed for {}: {}{}",
                elf.display(),
                stdout.trim(),
                stderr.trim()
            )));
        }
        let stdout = String::from_utf8(output.stdout)
            .map_err(|_| io::Error::other("ldd output is not UTF-8"))?;
        for line in stdout.lines() {
            let Some(reported) = parse_ldd_line(line)? else {
                continue;
            };
            let canonical = fs::canonicalize(&reported)
                .map_err(|e| io::Error::other(format!("canonicalize {}: {e}", reported.display())))?;
            if canonical.starts_with(&instdir_canon) {
                continue;
            }
            let name = reported
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or_else(|| io::Error::other("non-UTF8 runtime name"))?;
            if !allowed_basename(name) {
                return Err(io::Error::other(format!(
                    "unexpected runtime dependency {name} from {} (reported {}, canonical {})",
                    line.trim(),
                    reported.display(),
                    canonical.display()
                )));
            }
            let metadata = fs::symlink_metadata(&canonical)?;
            if !metadata.file_type().is_file() || metadata.file_type().is_symlink() {
                return Err(io::Error::other(format!(
                    "runtime dependency is not a regular non-symlink file: {}",
                    canonical.display()
                )));
            }
            let guest = if name.starts_with("ld-linux-") {
                PathBuf::from("/lib64").join(name)
            } else {
                reported.clone()
            };
            found.entry(guest.clone()).or_insert(RuntimeFile {
                host: canonical,
                guest,
            });
        }
    }
    let has_libc = found.keys().any(|p| p.ends_with("libc.so.6"));
    let has_loader = found.keys().any(|p| {
        p.starts_with("/lib64")
            && p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("ld-linux-"))
    });
    if !has_libc || !has_loader {
        return Err(io::Error::other("runtime discovery missed libc or loader"));
    }
    Ok(found.into_values().collect())
}

pub fn prlimit_args(preset: &str) -> io::Result<Vec<String>> {
    // Probe-only extension: hard4096 with an explicit FSIZE byte cap for the
    // FSIZE-overrun cases (e.g. hard4096-fsize=2048). Keep the other limits
    // identical to hard4096 so only FSIZE differs.
    if let Some(raw) = preset.strip_prefix("hard4096-fsize=") {
        let bytes: u64 = raw
            .parse()
            .map_err(|_| io::Error::other(format!("bad fsize preset {preset}")))?;
        return Ok(vec![
            "--cpu=2:3".to_string(),
            "--as=4294967296:4294967296".to_string(),
            format!("--fsize={bytes}:{bytes}"),
            "--nofile=128:128".to_string(),
            "--core=0:0".to_string(),
        ]);
    }
    let list: Vec<&str> = match preset {
        "none" => vec!["--core=0:0"],
        "lok" => vec![
            "--cpu=2:3",
            "--as=402653184:402653184",
            "--fsize=262144:262144",
            "--nofile=128:128",
            "--core=0:0",
        ],
        "cpu" => vec!["--cpu=2:3", "--core=0:0"],
        "as" => vec!["--as=402653184:402653184", "--core=0:0"],
        "fsize" => vec!["--fsize=262144:262144", "--core=0:0"],
        "nofile" => vec!["--nofile=128:128", "--core=0:0"],
        "as512" => vec!["--as=536870912:536870912", "--core=0:0"],
        "as768" => vec!["--as=805306368:805306368", "--core=0:0"],
        "as1024" => vec!["--as=1073741824:1073741824", "--core=0:0"],
        "as1536" => vec!["--as=1610612736:1610612736", "--core=0:0"],
        "as2048" => vec!["--as=2147483648:2147483648", "--core=0:0"],
        "as4096" => vec!["--as=4294967296:4294967296", "--core=0:0"],
        "lok512" => vec![
            "--cpu=2:3",
            "--as=536870912:536870912",
            "--fsize=262144:262144",
            "--nofile=128:128",
            "--core=0:0",
        ],
        "lok1024" => vec![
            "--cpu=2:3",
            "--as=1073741824:1073741824",
            "--fsize=262144:262144",
            "--nofile=128:128",
            "--core=0:0",
        ],
        "lok1536" => vec![
            "--cpu=2:3",
            "--as=1610612736:1610612736",
            "--fsize=262144:262144",
            "--nofile=128:128",
            "--core=0:0",
        ],
        "lok2048" => vec![
            "--cpu=2:3",
            "--as=2147483648:2147483648",
            "--fsize=262144:262144",
            "--nofile=128:128",
            "--core=0:0",
        ],
        "lok4096" => vec![
            "--cpu=2:3",
            "--as=4294967296:4294967296",
            "--fsize=262144:262144",
            "--nofile=128:128",
            "--core=0:0",
        ],
        // Hardening candidate from the budget-final evidence: 4096 MiB AS is the
        // measured minimum with headroom for XLSX save; 8 MiB FSIZE covers the
        // ~346 KiB fontconfig cache and multi-hundred-KiB outputs.
        "hard4096" => vec![
            "--cpu=2:3",
            "--as=4294967296:4294967296",
            "--fsize=8388608:8388608",
            "--nofile=128:128",
            "--core=0:0",
        ],
        "hard4096nproc64" => vec![
            "--cpu=2:3",
            "--as=4294967296:4294967296",
            "--fsize=8388608:8388608",
            "--nofile=128:128",
            "--nproc=64:64",
            "--core=0:0",
        ],
        // Above the host uid's current task count; used to confirm the outer
        // prlimit failure above is the uid-wide RLIMIT_NPROC accounting.
        "hard4096nproc8192" => vec![
            "--cpu=2:3",
            "--as=4294967296:4294967296",
            "--fsize=8388608:8388608",
            "--nofile=128:128",
            "--nproc=8192:8192",
            "--core=0:0",
        ],
        other => return Err(io::Error::other(format!("unknown limits preset {other}"))),
    };
    Ok(list.into_iter().map(str::to_owned).collect())
}

pub struct Plan {
    pub runtime: Vec<RuntimeFile>,
    pub instdir: Option<PathBuf>,
    pub extra_programs: Vec<(PathBuf, PathBuf)>,
    pub exec: String,
    pub args: Vec<String>,
    pub input_dir: PathBuf,
    pub out_dir: PathBuf,
    pub profile_dir: PathBuf,
    pub runtime_dir: PathBuf,
    pub cache_dir: Option<PathBuf>, // canonical /cache bind; None => /profile/cache
    pub endpoint: String,
    pub mark: String,
    pub omit_guest: Option<String>,
    // Raw x86_64 classic-BPF seccomp program passed through `--seccomp 4`.
    pub seccomp_bpf: Option<Vec<u8>>,
    // When set, /tmp is a bind mount of a supervisor-prepared tmpfs instead of
    // bwrap's own `--tmpfs` (whose mount flags bwrap 0.13.1 does not expose).
    pub tmpfs_bind: Option<PathBuf>,
    // Redirect HOME/XDG cache dirs into /profile so fontconfig writes
    // /profile/cache instead of /out/.cache.
    pub home_in_profile: bool,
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
    for file in &plan.runtime {
        if let Some(parent) = file.guest.parent() {
            push_dir(&mut dirs, parent);
        }
    }
    for (_, guest) in &plan.extra_programs {
        if let Some(parent) = guest.parent() {
            push_dir(&mut dirs, parent);
        }
    }
    for path in ["/app", "/in", "/out", "/profile", "/run", "/dev"] {
        push_dir(&mut dirs, Path::new(path));
    }
    if plan.cache_dir.is_some() {
        push_dir(&mut dirs, Path::new("/cache"));
    }
    dirs.insert(PathBuf::from("/opt"));
    dirs.insert(PathBuf::from("/opt/lo"));
    if plan.instdir.is_none() {
        dirs.insert(PathBuf::from("/opt/lo/program"));
    }
    if plan.instdir.is_some() {
        dirs.insert(PathBuf::from("/opt/lo/program"));
        dirs.insert(PathBuf::from("/opt/lo/share"));
        dirs.insert(PathBuf::from("/opt/lo/presets"));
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
    for file in &plan.runtime {
        if plan.omit_guest.as_deref() == file.guest.to_str() {
            continue;
        }
        args.push("--ro-bind".into());
        args.push(file.host.clone().into_os_string());
        args.push(file.guest.clone().into_os_string());
    }
    if let Some(instdir) = &plan.instdir {
        for (name, guest) in [
            ("program", "/opt/lo/program"),
            ("share", "/opt/lo/share"),
            ("presets", "/opt/lo/presets"),
        ] {
            args.push("--ro-bind".into());
            args.push(instdir.join(name).into_os_string());
            args.push(guest.into());
        }
    }
    for (host, guest) in &plan.extra_programs {
        args.push("--ro-bind".into());
        args.push(host.clone().into_os_string());
        args.push(guest.clone().into_os_string());
    }
    args.push("--ro-bind".into());
    args.push(plan.input_dir.clone().into_os_string());
    args.push("/in".into());
    args.push("--bind".into());
    args.push(plan.out_dir.clone().into_os_string());
    args.push("/out".into());
    args.push("--bind".into());
    args.push(plan.profile_dir.clone().into_os_string());
    args.push("/profile".into());
    args.push("--bind".into());
    args.push(plan.runtime_dir.clone().into_os_string());
    args.push("/run".into());
    if let Some(cache) = &plan.cache_dir {
        args.push("--bind".into());
        args.push(cache.clone().into_os_string());
        args.push("/cache".into());
    }
    let tmp = format!("/profile/tmp/{}", plan.endpoint);
    let home = if plan.home_in_profile {
        "/profile/home"
    } else {
        "/out"
    };
    let mut env = vec![
        ("PWD".to_string(), "/out".to_string()),
        ("HOME".to_string(), home.to_string()),
        ("TMPDIR".to_string(), tmp.clone()),
        ("TMP".to_string(), tmp.clone()),
        ("TEMP".to_string(), tmp.clone()),
        ("XDG_RUNTIME_DIR".to_string(), "/run".to_string()),
        ("LANG".to_string(), "C.UTF-8".to_string()),
        ("ELY_RECORD_MARK".to_string(), plan.mark.clone()),
        ("SAL_FORCE_HIDPI_SCALING".to_string(), "1".to_string()),
        ("SAL_NOLOCK_PROFILE".to_string(), "1".to_string()),
        ("SAL_DISABLE_OPENCL".to_string(), "1".to_string()),
        ("SAL_DISABLESKIA".to_string(), "1".to_string()),
        ("SAL_DISABLE_WATCHDOG".to_string(), "1".to_string()),
        (
            "SAL_LOK_OPTIONS".to_string(),
            "unipoll:sc_print_twips_msgs".to_string(),
        ),
        ("SAL_DISABLE_PRINTERLIST".to_string(), "1".to_string()),
        ("SAL_DISABLE_DEFAULTPRINTER".to_string(), "1".to_string()),
        ("LOK_ALLOWLIST_LANGUAGES".to_string(), "en".to_string()),
    ];
    if plan.home_in_profile {
        let cache = if plan.cache_dir.is_some() { "/cache" } else { "/profile/cache" };
        env.push(("XDG_CACHE_HOME".to_string(), cache.to_string()));
        env.push(("XDG_CONFIG_HOME".to_string(), "/profile/config".to_string()));
        env.push(("XDG_DATA_HOME".to_string(), "/profile/data".to_string()));
    }
    env.sort();
    if let Some(tmpfs_bind) = &plan.tmpfs_bind {
        args.push("--bind".into());
        args.push(tmpfs_bind.clone().into_os_string());
        args.push("/tmp".into());
    } else {
        args.extend(
            ["--size", "16777216", "--tmpfs", "/tmp"]
                .into_iter()
                .map(OsString::from),
        );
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
            "--dev-bind",
            "/dev/urandom",
            "/dev/urandom",
            "--dev-bind",
            "/dev/random",
            "/dev/random",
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
    if plan.seccomp_bpf.is_some() {
        args.push("--seccomp".into());
        args.push("4".into());
    }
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

pub struct Launched {
    pub child: Child,
    pub stdin: Option<ChildStdin>,
    pub stdout_rx: mpsc::Receiver<String>,
    pub status_line: String,
    pub child_pid: Option<u32>,
    pub log_path: PathBuf,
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

pub fn launch(plan: &Plan, limits_preset: &str, log_path: &Path) -> io::Result<Launched> {
    let mut full = prlimit_args(limits_preset)?;
    full.push("--".into());
    full.push("/usr/bin/bwrap".into());
    let bargs = bwrap_args(plan);
    full.extend(bargs.iter().map(|s| s.to_string_lossy().into_owned()));
    let log = File::create(log_path)?;
    let (status_reader, status_writer) = io::pipe()?;
    let status_w = status_writer.as_raw_fd();
    let seccomp_file = match &plan.seccomp_bpf {
        Some(bytes) => {
            let path = log_path.with_extension("seccomp.bpf");
            fs::write(&path, bytes)?;
            Some(File::open(&path)?)
        }
        None => None,
    };
    let seccomp_present = seccomp_file.is_some();
    let seccomp_fd = seccomp_file.as_ref().map_or(-1, |f| f.as_raw_fd());
    let mut command = Command::new("/usr/bin/prlimit");
    command
        .args(&full)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log))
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
                // prlimit and bwrap both exec, so the filter fd must survive
                // both execs; bwrap closes it after loading the BPF program.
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
    let mut child = command.spawn()?;
    drop(seccomp_file);
    drop(status_writer);
    let stdin = child.stdin.take();
    let stdout = child.stdout.take().expect("stdout pipe");
    let (stx, srx) = mpsc::channel::<Option<String>>();
    thread::spawn(move || {
        let mut reader = BufReader::new(status_reader);
        let mut line = String::new();
        let mut sent = false;
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if !sent {
                        sent = true;
                        let _ = stx.send(Some(line.trim_end().to_string()));
                    }
                }
                Err(_) => break,
            }
        }
        if !sent {
            let _ = stx.send(None);
        }
    });
    let (otx, orx) = mpsc::channel::<String>();
    thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if otx.send(line.trim_end().to_string()).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    let status_line = match srx.recv_timeout(Duration::from_secs(15)) {
        Ok(Some(line)) => line,
        Ok(None) | Err(_) => String::new(),
    };
    let child_pid = parse_child_pid(&status_line);
    Ok(Launched {
        child,
        stdin,
        stdout_rx: orx,
        status_line,
        child_pid,
        log_path: log_path.to_path_buf(),
    })
}

impl Launched {
    pub fn wait_ready(&mut self, timeout: Duration) -> String {
        match self.stdout_rx.recv_timeout(timeout) {
            Ok(line) => line,
            Err(_) => String::new(),
        }
    }

    pub fn drain_stdout(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        while let Ok(line) = self.stdout_rx.try_recv() {
            lines.push(line);
        }
        while let Ok(line) = self.stdout_rx.recv() {
            lines.push(line);
        }
        lines
    }

    pub fn log_text(&self) -> String {
        fs::read_to_string(&self.log_path).unwrap_or_default()
    }

    pub fn wait_exit(&mut self, timeout: Duration) -> io::Result<std::process::ExitStatus> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.child.try_wait()? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return Err(io::Error::other(format!("outer child did not exit in {timeout:?}")));
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

pub fn status_text(status: &std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    match (status.code(), status.signal()) {
        (Some(code), _) => format!("code={code}"),
        (None, Some(signal)) => format!("signal={signal}"),
        _ => "unknown".to_string(),
    }
}

pub fn scan_token(token: &str) -> Vec<u32> {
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
            if cmdline.split(|b| *b == 0).any(|arg| arg == token.as_bytes()) {
                found.push(pid);
            }
        }
    }
    found.sort_unstable();
    found
}

pub fn read_pgrp(pid: u32) -> Option<u32> {
    let content = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let close = content.rfind(')')?;
    let mut fields = content[close + 1..].split_whitespace();
    let _state = fields.next()?;
    let _ppid = fields.next()?;
    fields.next()?.parse::<u32>().ok()
}

pub fn signal_pgrp(pgid: u32, signal: i32) -> bool {
    let Ok(target) = i32::try_from(pgid) else {
        return false;
    };
    if target == 0 {
        return false;
    }
    unsafe { kill(-target, signal) == 0 }
}

pub fn wait_token_gone(token: &str, timeout: Duration) -> Vec<u32> {
    let deadline = Instant::now() + timeout;
    loop {
        let left = scan_token(token);
        if left.is_empty() || Instant::now() >= deadline {
            return left;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

pub fn make_private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

pub fn proc_vm(pid: u32) -> Option<(String, String)> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let mut vm_size = None;
    let mut vm_rss = None;
    for line in status.lines() {
        if let Some(value) = line.strip_prefix("VmSize:") {
            vm_size = Some(value.trim().to_string());
        } else if let Some(value) = line.strip_prefix("VmRSS:") {
            vm_rss = Some(value.trim().to_string());
        }
    }
    Some((vm_size.unwrap_or_default(), vm_rss.unwrap_or_default()))
}
