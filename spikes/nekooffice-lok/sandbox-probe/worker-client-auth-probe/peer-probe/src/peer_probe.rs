// Peer-identity spike for the real hardened ely-lok-worker (std-only, spike-only).
// Modes: positive | client-check | negatives | fake-server | raw-client
#[allow(dead_code)]
#[path = "bwrap.rs"]
mod bwrap;
#[allow(dead_code)]
#[path = "wire.rs"]
mod wire;
#[allow(dead_code)]
#[path = "bpf.rs"]
mod bpf;
#[allow(dead_code)]
#[path = "allowlist.rs"]
mod allowlist;
#[allow(dead_code)]
#[path = "identity.rs"]
mod identity;

use bwrap::{
    Launched, Plan, RuntimeFile, launch, make_private_dir, read_pgrp, scan_token, signal_pgrp,
    status_text, wait_token_gone,
};
use identity::{
    PeerCred, PeerReject, SocketPathError, WorkerIdentity, close_fd, current_gid, current_uid,
    open_verified_pidfd, peer_cred, pidfd_open, pidfd_signal_zero, read_proc_stat,
    record_worker_identity, set_mode, validate_socket_path, verify_peer_cred, verify_with_pidfd,
};
use std::env;
use std::ffi::{CString, c_char, c_int, c_ulong, c_void};
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use wire::{
    Conn, Reply, Unpack, VERSION, T_BUILD_ID, T_CLOSE_DOC, T_LOAD, T_OK, T_SHUTDOWN, expect_ok,
    file_url_of, pack_u64, parse_load, payload_for_load,
};

const READY: &str = "ely-lok-worker: listening";
const EXPECTED_BUILD: &str = "8221e31b3ac356a1623c672912a3d2b492f7e3d1";

unsafe extern "C" {
    fn unshare(flags: i32) -> i32;
    fn mount(
        source: *const c_char,
        target: *const c_char,
        fstype: *const c_char,
        flags: c_ulong,
        data: *const c_void,
    ) -> c_int;
}

const CLONE_NEWNS: i32 = 0x0002_0000;
const CLONE_NEWUSER: i32 = 0x1000_0000;
const MS_NOSUID: c_ulong = 2;
const MS_NODEV: c_ulong = 4;
const MS_NOEXEC: c_ulong = 8;
const MS_REMOUNT: c_ulong = 32;
const MS_BIND: c_ulong = 4096;
const MS_REC: c_ulong = 16384;
const MS_PRIVATE: c_ulong = 1 << 18;

fn err<T>(what: impl Into<String>) -> io::Result<T> {
    Err(io::Error::other(what.into()))
}

fn random_mark() -> String {
    let mut bytes = [0u8; 16];
    if let Ok(mut file) = fs::File::open("/dev/urandom") {
        let _ = file.read_exact(&mut bytes);
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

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
    let fs_type = fstype
        .map(|s| CString::new(s).map_err(|_| io::Error::other("fstype NUL")))
        .transpose()?;
    let dat = data
        .map(|s| CString::new(s).map_err(|_| io::Error::other("data NUL")))
        .transpose()?;
    let rc = unsafe {
        mount(
            src.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            dst.as_ptr(),
            fs_type.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            flags,
            dat.as_ref().map_or(std::ptr::null(), |s| s.as_ptr().cast()),
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn enter_supervisor_ns() -> io::Result<()> {
    let uid = current_uid();
    let gid = current_gid();
    let rc = unsafe { unshare(CLONE_NEWUSER | CLONE_NEWNS) };
    if rc != 0 {
        let e = io::Error::last_os_error();
        return Err(io::Error::new(e.kind(), format!("unshare NEWUSER|NEWNS: {e}")));
    }
    fs::write("/proc/self/setgroups", "deny\n")?;
    fs::write("/proc/self/uid_map", format!("{uid} {uid} 1\n"))?;
    fs::write("/proc/self/gid_map", format!("{gid} {gid} 1\n"))?;
    mount_raw(None, Path::new("/"), None, MS_REC | MS_PRIVATE, None)?;
    println!("SUPERVISOR uid={uid} gid={gid} userns_map={uid}->{uid} propagation=private");
    Ok(())
}

struct CaseDirs {
    root: PathBuf,
    out_dir: PathBuf,
    profile_dir: PathBuf,
    runtime_dir: PathBuf,
    endpoint: String,
    mark: String,
    log_path: PathBuf,
}

fn new_dirs(workdir: &Path, name: &str) -> io::Result<CaseDirs> {
    let root = workdir.join(name);
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&root)?;
    let out_dir = root.join("out");
    let profile_dir = root.join("profile");
    let runtime_dir = root.join("runtime");
    fs::create_dir_all(&out_dir)?;
    fs::create_dir_all(&profile_dir)?;
    make_private_dir(&runtime_dir)?;
    let endpoint = format!("lok-peer-{}-{}", std::process::id(), name);
    fs::create_dir_all(profile_dir.join("tmp").join(&endpoint))?;
    Ok(CaseDirs {
        root: root.clone(),
        out_dir,
        profile_dir,
        runtime_dir,
        endpoint,
        mark: random_mark(),
        log_path: root.join("worker.log"),
    })
}

fn prepare_hardened_mounts(dirs: &CaseDirs) -> io::Result<PathBuf> {
    for dir in [&dirs.out_dir, &dirs.profile_dir, &dirs.runtime_dir] {
        mount_raw(Some(dir), dir, None, MS_BIND, None)?;
        mount_raw(
            None,
            dir,
            None,
            MS_BIND | MS_REMOUNT | MS_NOSUID | MS_NODEV | MS_NOEXEC,
            None,
        )?;
    }
    let tmpfs = dirs.root.join("tmpfs-tmp");
    fs::create_dir_all(&tmpfs)?;
    mount_raw(
        Some(Path::new("tmpfs")),
        &tmpfs,
        Some("tmpfs"),
        MS_NOSUID | MS_NODEV | MS_NOEXEC,
        Some("size=16777216,mode=1777"),
    )?;
    Ok(tmpfs)
}

fn runtime_mounts(workdir: &Path, worker: &Path, instdir: &Path) -> io::Result<Vec<RuntimeFile>> {
    fs::create_dir_all(workdir)?;
    let cache = workdir.join("runtime-mounts.tsv");
    let header = format!(
        "# {} {}",
        fs::canonicalize(worker)?.display(),
        fs::canonicalize(instdir)?.display()
    );
    if let Ok(text) = fs::read_to_string(&cache) {
        let mut lines = text.lines();
        if lines.next() == Some(header.as_str()) {
            let mut files = Vec::new();
            for line in lines {
                if line.is_empty() {
                    continue;
                }
                let (host, guest) = line
                    .split_once('\t')
                    .ok_or_else(|| io::Error::other("bad runtime cache line"))?;
                files.push(RuntimeFile {
                    host: PathBuf::from(host),
                    guest: PathBuf::from(guest),
                });
            }
            if !files.is_empty() {
                return Ok(files);
            }
        }
    }
    let files = bwrap::discover_runtime(Path::new("/usr/bin/ldd"), worker, instdir)?;
    let mut text = header;
    text.push('\n');
    for file in &files {
        text.push_str(&format!("{}\t{}\n", file.host.display(), file.guest.display()));
    }
    fs::write(&cache, text)?;
    println!("RUNTIME discovered={}", files.len());
    Ok(files)
}

fn allow_clone_bpf() -> Vec<u8> {
    let mut nums: Vec<u32> = allowlist::ALLOWED
        .iter()
        .map(|(nr, _)| *nr)
        .filter(|nr| *nr != 435 /* clone3 */ && *nr != 56 /* clone */)
        .collect();
    nums.push(56);
    bpf::build_allowlist_inner(&nums, 38, true, true)
}

struct Case {
    dirs: CaseDirs,
    launched: Launched,
}

fn expected_peer_env() -> Vec<(String, String)> {
    let uid = env::var("PROBE_EXPECT_UID")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| current_uid().to_string());
    let gid = env::var("PROBE_EXPECT_GID")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| current_gid().to_string());
    let mut out = vec![
        ("ELY_LOK_PEER_UID".to_string(), uid),
        ("ELY_LOK_PEER_GID".to_string(), gid),
    ];
    if let Ok(pid) = env::var("PROBE_EXPECT_PID") {
        match pid.as_str() {
            "" | "none" => {}
            "auto" => out.push((
                "ELY_LOK_PEER_PID".to_string(),
                std::process::id().to_string(),
            )),
            other => out.push(("ELY_LOK_PEER_PID".to_string(), other.to_string())),
        }
    }
    if let Ok(token) = env::var("PROBE_EXPECT_TOKEN") {
        if !token.is_empty() {
            out.push(("ELY_LOK_PEER_TOKEN".to_string(), token));
        }
    }
    out
}

fn launch_case(
    workdir: &Path,
    name: &str,
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    runtime: &[RuntimeFile],
    limits: &str,
) -> io::Result<Case> {
    let dirs = new_dirs(workdir, name)?;
    let tmpfs_bind = Some(prepare_hardened_mounts(&dirs)?);
    let filter = allow_clone_bpf();
    println!(
        "FILTER spec=AllowClone bytes={} insns={}",
        filter.len(),
        filter.len() / 8
    );
    let plan = Plan {
        runtime: runtime.to_vec(),
        instdir: Some(instdir.to_path_buf()),
        extra_programs: vec![(worker.to_path_buf(), PathBuf::from("/app/ely-lok-worker"))],
        exec: "/app/ely-lok-worker".into(),
        args: vec![
            "/opt/lo/program".into(),
            "/profile".into(),
            dirs.endpoint.clone(),
        ],
        input_dir: fixture_dir.to_path_buf(),
        out_dir: dirs.out_dir.clone(),
        profile_dir: dirs.profile_dir.clone(),
        runtime_dir: dirs.runtime_dir.clone(),
        endpoint: dirs.endpoint.clone(),
        mark: dirs.mark.clone(),
        omit_guest: None,
        seccomp_bpf: Some(filter),
        tmpfs_bind,
        home_in_profile: true,
        extra_env: expected_peer_env(),
    };
    let mut launched = launch(&plan, limits, &dirs.log_path)?;
    let ready_line = launched.wait_ready(Duration::from_secs(20));
    println!(
        "LAUNCH case={name} limits={limits} ready={:?} ready_ok={} bwrap_child_pid={:?} status_line={:?}",
        ready_line.trim(),
        ready_line.trim() == READY,
        launched.child_pid,
        launched.status_line
    );
    if ready_line.trim() != READY {
        let status = launched.wait_exit(Duration::from_secs(10));
        let log = launched.log_text();
        println!(
            "LAUNCH_FAIL status={:?} log_tail={}",
            status.map(|s| status_text(&s)),
            log.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ")
        );
        return err("worker did not listen");
    }
    Ok(Case { dirs, launched })
}

impl Case {
    fn socket_host(&self) -> PathBuf {
        self.dirs
            .runtime_dir
            .join("ely-office")
            .join(format!("{}.sock", self.dirs.endpoint))
    }
    fn temp_host(&self) -> PathBuf {
        self.dirs.profile_dir.join("tmp").join(&self.dirs.endpoint)
    }
    fn cleanup(&self, label: &str) -> (Vec<u32>, bool, bool) {
        let left = scan_token(&self.dirs.endpoint);
        let socket = self.socket_host().exists();
        let temp = self.temp_host().exists();
        println!("CLEANUP {label} token_pids={left:?} socket_exists={socket} temp_exists={temp}");
        (left, socket, temp)
    }
    fn supervisor_cleanup(&self, label: &str) -> (Vec<u32>, bool, bool) {
        let _ = fs::remove_file(self.socket_host());
        if self.temp_host().exists() {
            let _ = fs::remove_dir_all(self.temp_host());
        }
        self.cleanup(label)
    }
    fn kill_tree(&self, label: &str) {
        let pids = scan_token(&self.dirs.endpoint);
        let mut pgrps = std::collections::BTreeSet::new();
        for pid in &pids {
            if let Some(pgrp) = read_pgrp(*pid) {
                pgrps.insert(pgrp);
            }
        }
        let mut signalled = Vec::new();
        for pgid in &pgrps {
            signalled.push((*pgid, signal_pgrp(*pgid, 9)));
        }
        let left = wait_token_gone(&self.dirs.endpoint, Duration::from_secs(5));
        println!(
            "FORCE_STOP {label} pids={pids:?} pgrps={pgrps:?} signalled={signalled:?} left={left:?}"
        );
    }
}

fn wait_validated_socket(
    case: &Case,
    timeout: Duration,
) -> io::Result<identity::SocketIdentity> {
    let deadline = Instant::now() + timeout;
    loop {
        match validate_socket_path(
            &case.dirs.runtime_dir,
            &case.dirs.endpoint,
            current_uid(),
            current_gid(),
        ) {
            Ok(id) => return Ok(id),
            Err(SocketPathError::SocketMissing) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(15));
            }
            Err(e) => return err(format!("socket path validation failed: {e:?}")),
        }
    }
}

fn wait_worker_identity(case: &Case) -> io::Result<WorkerIdentity> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match record_worker_identity(
            &case.dirs.endpoint,
            std::process::id(),
            case.launched.child_pid,
        ) {
            Ok(id) => return Ok(id),
            Err(e) if Instant::now() < deadline => {
                let _ = e;
                thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e),
        }
    }
}

fn print_identity(label: &str, id: &WorkerIdentity) {
    println!(
        "WORKER_IDENTITY {label} worker_pid={} worker_pgrp={} worker_session={} worker_ppid={} worker_starttime_ticks={} uid={} gid={} comm={:?} endpoint={} supervisor_pid={} supervisor_pgrp={} supervisor_starttime_ticks={} bwrap_child_pid={:?} cmdline={:?}",
        id.pid,
        id.pgrp,
        id.session,
        id.ppid,
        id.starttime_ticks,
        id.uid,
        id.gid,
        id.comm,
        id.endpoint_token,
        id.supervisor_pid,
        id.supervisor_pgrp,
        id.supervisor_starttime_ticks,
        id.bwrap_child_pid,
        id.cmdline
    );
}

fn print_peer_log(case: &Case, label: &str) {
    for line in case.launched.log_text().lines() {
        if line.contains("peer cred") || line.contains("rejected client") {
            println!("WORKER_LOG {label} {}", line.trim());
        }
    }
}

fn print_peer(label: &str, cred: &PeerCred) {
    println!(
        "PEER_CRED {label} pid={} uid={} gid={}",
        cred.pid, cred.uid, cred.gid
    );
}

fn cleanup_and_exit(case: &mut Case, label: &str) -> io::Result<()> {
    let _ = case.launched.wait_exit(Duration::from_secs(5));
    let (left, socket, temp) = case.supervisor_cleanup(label);
    if !left.is_empty() || socket || temp {
        case.kill_tree(label);
        let (left, socket, temp) = case.supervisor_cleanup(label);
        if !left.is_empty() || socket || temp {
            return err(format!(
                "cleanup failed for {label}: left={left:?} socket={socket} temp={temp}"
            ));
        }
    }
    Ok(())
}

fn run_positive(
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    workdir: &Path,
    limits: &str,
    name: &str,
) -> io::Result<()> {
    enter_supervisor_ns()?;
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let mut case = launch_case(workdir, name, worker, instdir, fixture_dir, &runtime, limits)?;
    let expected = wait_worker_identity(&case)?;
    print_identity("positive", &expected);
    let validated = wait_validated_socket(&case, Duration::from_secs(5))?;
    println!(
        "SOCKET_PATH_OK path={} mode={:o} uid={} gid={} dev={} ino={}",
        validated.socket_path.display(),
        validated.mode,
        validated.uid,
        validated.gid,
        validated.dev,
        validated.ino
    );
    let pidfd = open_verified_pidfd(&expected).map_err(|e| io::Error::other(format!("{e:?}")))?;
    println!(
        "PIDFD_OPEN worker_pid={} starttime_ticks={} pgrp={} open_ok=true",
        expected.pid, expected.starttime_ticks, expected.pgrp
    );
    let stream = connect_socket(&validated.socket_path)?;
    let cred = peer_cred(&stream)?;
    print_peer("positive", &cred);
    let verify = verify_with_pidfd(&cred, &expected, pidfd);
    println!(
        "PEER_VERIFY positive pass={} result={:?}",
        verify.is_ok(),
        verify
    );
    let post = read_proc_stat(expected.pid).ok();
    print!(
        "TOCTOU post_connect worker_pid={} starttime_match={} ",
        expected.pid,
        post.as_ref().is_some_and(|s| s.starttime_ticks == expected.starttime_ticks)
    );
    if let Some(st) = &post {
        println!(
            "pgrp_match={} state={}",
            st.pgrp == expected.pgrp,
            st.state
        );
    } else {
        println!("proc_missing=true");
    }
    if let Err(e) = verify {
        close_fd(pidfd);
        cleanup_and_exit(&mut case, name)?;
        return err(format!("positive peer verification failed: {e:?}"));
    }
    let mut conn = Conn::new(stream)?;
    let hello = conn.hello(VERSION, &kernel_id)?;
    let hello_pid = Unpack::new(&hello.2).u64()?;
    println!(
        "HELLO ok={} peer_pid={} worker_guest_pid={hello_pid}",
        hello.0 == T_OK && hello.1 == 0,
        cred.pid
    );
    let build = expect_ok(conn.reply(T_BUILD_ID, &[])?, "BUILD_ID")?;
    let build_json = Unpack::new(&build).str()?;
    println!(
        "BUILD_ID ok={} json={build_json}",
        build_json.contains(EXPECTED_BUILD)
    );
    let load = parse_load(conn.reply(
        T_LOAD,
        &payload_for_load(&file_url_of(Path::new("/in/input.docx")), ""),
    )?)?;
    println!("LOAD doc_id={} kind={}", load.0, load.1);
    let mut close_payload = Vec::new();
    pack_u64(&mut close_payload, load.0);
    expect_ok(conn.reply(T_CLOSE_DOC, &close_payload)?, "CLOSE_DOC")?;
    let shutdown = conn.reply(T_SHUTDOWN, &[])?;
    let status = case.launched.wait_exit(Duration::from_secs(20))?;
    close_fd(pidfd);
    let (left, socket_exists, temp_exists) = case.supervisor_cleanup(name);
    println!(
        "RESULT positive status={} shutdown_reply_ok={} token_left={left:?} socket={socket_exists} temp={temp_exists}",
        status_text(&status),
        matches!(shutdown, Reply::Ok(_))
    );
    print_peer_log(&case, "positive");
    if !status.success() || !left.is_empty() || socket_exists || temp_exists {
        return err("positive cleanup failed");
    }
    println!("POSITIVE_OK");
    Ok(())
}

fn run_client_check(
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    workdir: &Path,
    limits: &str,
    name: &str,
) -> io::Result<()> {
    enter_supervisor_ns()?;
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let mut case = launch_case(workdir, name, worker, instdir, fixture_dir, &runtime, limits)?;
    let expected = wait_worker_identity(&case)?;
    print_identity("client-check", &expected);
    let validated = wait_validated_socket(&case, Duration::from_secs(5))?;
    let exe = env::current_exe()?;
    let child = Command::new(&exe)
        .arg("raw-client")
        .arg(&validated.socket_path)
        .arg(&kernel_id)
        .arg("shutdown")
        .env_remove("PROBE_CLIENT_TOKEN")
        .env_remove("PROBE_EXPECT_TOKEN")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let client_pid = child.id();
    let output = child.wait_with_output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    println!(
        "RAW_CLIENT_EXIT pid={client_pid} code={:?} stdout={} stderr={}",
        output.status.code(),
        stdout.trim().replace('\n', " | "),
        stderr.trim().replace('\n', " | ")
    );
    let client_ok = output.status.success() && stdout.contains("RAW_CLIENT_OK");
    let status = case.launched.wait_exit(Duration::from_secs(20))?;
    let (left, socket_exists, temp_exists) = case.supervisor_cleanup(name);
    println!(
        "CLIENT_CHECK worker_validates_client={} raw_client_ok={client_ok} worker_pid={} external_client_pid={client_pid} status={} token_left={left:?} socket={socket_exists} temp={temp_exists}",
        !client_ok,
        expected.pid,
        status_text(&status)
    );
    print_peer_log(&case, "client-check");
    if !client_ok || !status.success() || !left.is_empty() || socket_exists || temp_exists {
        cleanup_and_exit(&mut case, name)?;
        return err("client-check failed or cleanup not clean");
    }
    println!("CLIENT_CHECK_OK");
    Ok(())
}

fn with_cwd<T>(dir: &Path, f: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let old = env::current_dir()?;
    env::set_current_dir(dir)?;
    let result = f();
    let _ = env::set_current_dir(old);
    result
}

fn bind_socket(path: &Path) -> io::Result<UnixListener> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("socket path has no parent"))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| io::Error::other("socket path has no name"))?;
    fs::create_dir_all(parent)?;
    with_cwd(parent, || UnixListener::bind(name))
}

fn connect_socket(path: &Path) -> io::Result<UnixStream> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("socket path has no parent"))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| io::Error::other("socket path has no name"))?;
    with_cwd(parent, || UnixStream::connect(name))
}

fn wait_path(path: &Path, timeout: Duration) -> io::Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        if path.exists() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return err(format!("timed out waiting for {}", path.display()));
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn kill_child(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn path_negative_tests(workdir: &Path) -> io::Result<Vec<String>> {
    let base = workdir.join("neg-path");
    if base.exists() {
        fs::remove_dir_all(&base)?;
    }
    fs::create_dir_all(&base)?;
    let uid = current_uid();
    let gid = current_gid();
    let mut failures = Vec::new();
    let mut check = |name: &str, ok: bool, detail: String| {
        println!("NEG_PATH {name} pass={ok} {detail}");
        if !ok {
            failures.push(format!("{name}: {detail}"));
        }
    };
    let mk_rt = |name: &str| -> io::Result<PathBuf> {
        let rt = base.join(name);
        fs::create_dir_all(rt.join("ely-office"))?;
        set_mode(&rt, 0o700)?;
        set_mode(&rt.join("ely-office"), 0o700)?;
        Ok(rt)
    };

    // good baseline
    {
        let rt = mk_rt("good")?;
        let sock = rt.join("ely-office/lok.sock");
        let listener = bind_socket(&sock)?;
        set_mode(&sock, 0o600)?;
        let res = validate_socket_path(&rt, "lok", uid, gid);
        check("good", res.is_ok(), format!("{res:?}"));
        drop(listener);
    }
    // missing socket
    {
        let rt = mk_rt("missing")?;
        let res = validate_socket_path(&rt, "lok", uid, gid);
        check("missing", res == Err(SocketPathError::SocketMissing), format!("{res:?}"));
    }
    // runtime dir wrong mode
    {
        let rt = mk_rt("dir_mode")?;
        let sock = rt.join("ely-office/lok.sock");
        let listener = bind_socket(&sock)?;
        set_mode(&sock, 0o600)?;
        set_mode(&rt, 0o755)?;
        let res = validate_socket_path(&rt, "lok", uid, gid);
        check(
            "dir_mode",
            res == Err(SocketPathError::DirMode { actual: 0o755 }),
            format!("{res:?}"),
        );
        drop(listener);
    }
    // subdir wrong mode
    {
        let rt = mk_rt("subdir_mode")?;
        let sock = rt.join("ely-office/lok.sock");
        let listener = bind_socket(&sock)?;
        set_mode(&sock, 0o600)?;
        set_mode(&rt.join("ely-office"), 0o755)?;
        let res = validate_socket_path(&rt, "lok", uid, gid);
        check(
            "subdir_mode",
            res == Err(SocketPathError::SubdirMode { actual: 0o755 }),
            format!("{res:?}"),
        );
        drop(listener);
    }
    // socket wrong mode
    {
        let rt = mk_rt("socket_mode")?;
        let sock = rt.join("ely-office/lok.sock");
        let listener = bind_socket(&sock)?;
        set_mode(&sock, 0o666)?;
        let res = validate_socket_path(&rt, "lok", uid, gid);
        check(
            "socket_mode",
            res == Err(SocketPathError::SocketMode { actual: 0o666 }),
            format!("{res:?}"),
        );
        drop(listener);
    }
    // socket symlink
    {
        let rt = mk_rt("socket_symlink")?;
        let real = rt.join("ely-office/real.sock");
        let link = rt.join("ely-office/lok.sock");
        let listener = bind_socket(&real)?;
        set_mode(&real, 0o600)?;
        std::os::unix::fs::symlink(&real, &link)?;
        let res = validate_socket_path(&rt, "lok", uid, gid);
        check("socket_symlink", res == Err(SocketPathError::SocketSymlink), format!("{res:?}"));
        drop(listener);
    }
    // socket not socket (regular file)
    {
        let rt = mk_rt("not_socket")?;
        fs::write(rt.join("ely-office/lok.sock"), b"not a socket")?;
        set_mode(&rt.join("ely-office/lok.sock"), 0o600)?;
        let res = validate_socket_path(&rt, "lok", uid, gid);
        check("not_socket", res == Err(SocketPathError::SocketNotSocket), format!("{res:?}"));
    }
    // runtime dir symlink
    {
        let rt = mk_rt("dir_symlink_target")?;
        let sock = rt.join("ely-office/lok.sock");
        let listener = bind_socket(&sock)?;
        set_mode(&sock, 0o600)?;
        let link = base.join("dir_symlink");
        std::os::unix::fs::symlink(&rt, &link)?;
        let res = validate_socket_path(&link, "lok", uid, gid);
        check("dir_symlink", res == Err(SocketPathError::DirSymlink), format!("{res:?}"));
        drop(listener);
    }
    // owner mismatch (synthetic expected uid)
    {
        let rt = mk_rt("owner_mismatch")?;
        let sock = rt.join("ely-office/lok.sock");
        let listener = bind_socket(&sock)?;
        set_mode(&sock, 0o600)?;
        let res = validate_socket_path(&rt, "lok", uid.wrapping_add(1), gid);
        check(
            "owner_mismatch",
            matches!(res, Err(SocketPathError::DirOwner { .. })),
            format!("{res:?}"),
        );
        drop(listener);
    }
    Ok(failures)
}

fn run_negatives(
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    workdir: &Path,
    limits: &str,
    name: &str,
) -> io::Result<()> {
    enter_supervisor_ns()?;
    let failures = path_negative_tests(workdir)?;
    println!("NEG_PATH_SUMMARY failures={failures:?}");
    let mut neg_failures = failures;
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let mut case = launch_case(workdir, name, worker, instdir, fixture_dir, &runtime, limits)?;
    let expected = wait_worker_identity(&case)?;
    print_identity("negative", &expected);
    let validated = wait_validated_socket(&case, Duration::from_secs(5))?;
    let pidfd = open_verified_pidfd(&expected).map_err(|e| io::Error::other(format!("{e:?}")))?;
    let exe = env::current_exe()?;

    // Pre-connect socket replacement: another process listens on the exact expected path.
    let backup = case
        .dirs
        .runtime_dir
        .join("ely-office")
        .join(format!("{}.sock.bak", case.dirs.endpoint));
    let _ = fs::remove_file(&backup);
    fs::rename(&validated.socket_path, &backup)?;
    let mut same_name_fake = Command::new(&exe)
        .arg("fake-server")
        .arg(&validated.socket_path)
        .arg("30000")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    wait_path(&validated.socket_path, Duration::from_secs(5))?;
    let same_name_stream = connect_socket(&validated.socket_path)?;
    let same_name_cred = peer_cred(&same_name_stream)?;
    let same_name_res = verify_peer_cred(&same_name_cred, &expected);
    println!(
        "PRE_CONNECT_REPLACEMENT expected_worker_pid={} fake_peer_pid={} rejected={} result={same_name_res:?}",
        expected.pid,
        same_name_cred.pid,
        same_name_res.is_err()
    );
    if !matches!(same_name_res, Err(PeerReject::PidMismatch { .. })) {
        neg_failures.push("pre_connect_replacement".to_string());
    }
    drop(same_name_stream);
    kill_child(&mut same_name_fake);
    let _ = fs::remove_file(&validated.socket_path);
    fs::rename(&backup, &validated.socket_path)?;
    println!(
        "PRE_CONNECT_REPLACEMENT_RESTORE restored={} validates={}",
        validated.socket_path.exists(),
        validate_socket_path(
            &case.dirs.runtime_dir,
            &case.dirs.endpoint,
            current_uid(),
            current_gid()
        )
        .is_ok()
    );

    let stream = connect_socket(&validated.socket_path)?;
    let cred = peer_cred(&stream)?;
    print_peer("negative-real", &cred);
    let real_ok = verify_with_pidfd(&cred, &expected, pidfd).is_ok();
    println!("NEG_REAL_PEER pass={real_ok} result={:?}", verify_with_pidfd(&cred, &expected, pidfd));
    if !real_ok {
        neg_failures.push("real_peer".to_string());
    }
    // synthetic mismatches against real peer cred
    let mut wrong_uid = expected.clone();
    wrong_uid.uid = expected.uid.wrapping_add(1);
    let res = verify_peer_cred(&cred, &wrong_uid);
    println!("NEG_SYNTHETIC uid_mismatch result={res:?}");
    if !matches!(res, Err(PeerReject::UidMismatch { .. })) {
        neg_failures.push("uid_mismatch".to_string());
    }
    let mut wrong_gid = expected.clone();
    wrong_gid.gid = expected.gid.wrapping_add(1);
    let res = verify_peer_cred(&cred, &wrong_gid);
    println!("NEG_SYNTHETIC gid_mismatch result={res:?}");
    if !matches!(res, Err(PeerReject::GidMismatch { .. })) {
        neg_failures.push("gid_mismatch".to_string());
    }
    let mut wrong_start = expected.clone();
    wrong_start.starttime_ticks = expected.starttime_ticks.wrapping_add(1);
    let res = verify_peer_cred(&cred, &wrong_start);
    println!("NEG_SYNTHETIC starttime_mismatch result={res:?}");
    if !matches!(res, Err(PeerReject::StartTimeMismatch { .. })) {
        neg_failures.push("starttime_mismatch".to_string());
    }
    let pidfd_wrong = open_verified_pidfd(&wrong_start);
    println!("NEG_PIDFD starttime_mismatch result={pidfd_wrong:?}");
    if !matches!(pidfd_wrong, Err(PeerReject::StartTimeMismatch { .. })) {
        neg_failures.push("pidfd_starttime_mismatch".to_string());
    }
    let mut wrong_pgrp = expected.clone();
    wrong_pgrp.pgrp = expected.pgrp.wrapping_add(1);
    let res = verify_peer_cred(&cred, &wrong_pgrp);
    println!("NEG_SYNTHETIC pgrp_mismatch result={res:?}");
    if !matches!(res, Err(PeerReject::PgrpMismatch { .. })) {
        neg_failures.push("pgrp_mismatch".to_string());
    }
    let mut wrong_pid_expected = expected.clone();
    wrong_pid_expected.pid = expected.pid.wrapping_add(1);
    let res = verify_peer_cred(&cred, &wrong_pid_expected);
    println!("NEG_SYNTHETIC pid_mismatch result={res:?}");
    if !matches!(res, Err(PeerReject::PidMismatch { .. })) {
        neg_failures.push("pid_mismatch".to_string());
    }

    // fake server in another process (pid mismatch)
    let fake_dir = workdir.join("neg-fake");
    fs::create_dir_all(&fake_dir)?;
    let fake_sock = fake_dir.join("fake.sock");
    let _ = fs::remove_file(&fake_sock);
    let mut fake = Command::new(&exe)
        .arg("fake-server")
        .arg(&fake_sock)
        .arg("30000")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    wait_path(&fake_sock, Duration::from_secs(5))?;
    let fake_stream = connect_socket(&fake_sock)?;
    let fake_cred = peer_cred(&fake_stream)?;
    println!(
        "FAKE_SERVER pid={} expected_worker_pid={} peer_cred_pid={}",
        fake.id(),
        expected.pid,
        fake_cred.pid
    );
    let fake_res = verify_peer_cred(&fake_cred, &expected);
    println!("NEG_FAKE_SERVER pid_mismatch result={fake_res:?}");
    if !matches!(fake_res, Err(PeerReject::PidMismatch { .. })) {
        neg_failures.push("fake_server_pid_mismatch".to_string());
    }
    // synthetic uid mismatch with actual fake server pid (same uid server; expectation wrong)
    let mut fake_expected = expected.clone();
    fake_expected.pid = fake_cred.pid as u32;
    fake_expected.uid = fake_cred.uid.wrapping_add(1);
    let res = verify_peer_cred(&fake_cred, &fake_expected);
    println!("NEG_SYNTHETIC fake_uid_mismatch result={res:?}");
    if !matches!(res, Err(PeerReject::UidMismatch { .. })) {
        neg_failures.push("fake_uid_mismatch".to_string());
    }
    drop(fake_stream);
    kill_child(&mut fake);
    let _ = fs::remove_file(&fake_sock);

    // post-connect socket replacement (existing connection must remain bound to worker)
    let backup = case.dirs.runtime_dir.join("ely-office").join(format!("{}.sock.bak", case.dirs.endpoint));
    let _ = fs::remove_file(&backup);
    fs::rename(&validated.socket_path, &backup)?;
    let mut replacement = Command::new(&exe)
        .arg("fake-server")
        .arg(&validated.socket_path)
        .arg("30000")
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()?;
    wait_path(&validated.socket_path, Duration::from_secs(5))?;
    let existing_cred = peer_cred(&stream)?;
    let existing_verify = verify_peer_cred(&existing_cred, &expected);
    println!(
        "POST_CONNECT_REPLACEMENT existing_peer_pid={} existing_verify_ok={} result={existing_verify:?}",
        existing_cred.pid,
        existing_verify.is_ok()
    );
    if existing_verify.is_err() || existing_cred.pid as u32 != expected.pid {
        neg_failures.push("post_connect_existing_verify".to_string());
    }
    let mut conn = Conn::new(stream)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let hello = conn.hello(VERSION, &kernel_id)?;
    let build = expect_ok(conn.reply(T_BUILD_ID, &[])?, "BUILD_ID")?;
    let build_json = Unpack::new(&build).str()?;
    println!(
        "POST_CONNECT_REPLACEMENT existing_handshake hello_ok={} build_ok={}",
        hello.0 == T_OK && hello.1 == 0,
        build_json.contains(EXPECTED_BUILD)
    );
    if !(hello.0 == T_OK && hello.1 == 0) || !build_json.contains(EXPECTED_BUILD) {
        neg_failures.push("post_connect_existing_handshake".to_string());
    }
    // The worker calls Listener::close() immediately after accept+greet, which
    // unlinks the expected path (now the fake listener's path). New connects
    // must therefore be denied (NotFound) or, if still present, must fail
    // SO_PEERCRED verification.
    let path_after_greet = validated.socket_path.exists();
    let new_connect = connect_socket(&validated.socket_path);
    let new_connect_result = match &new_connect {
        Ok(_) => "connected".to_string(),
        Err(e) => format!("error:{:?}", e.kind()),
    };
    let mut replacement_ok = new_connect.is_err();
    if let Ok(replacement_stream) = new_connect {
        let replacement_cred = peer_cred(&replacement_stream)?;
        let replacement_res = verify_peer_cred(&replacement_cred, &expected);
        println!(
            "POST_CONNECT_REPLACEMENT new_peer_pid={} new_rejected={} result={replacement_res:?}",
            replacement_cred.pid,
            replacement_res.is_err(),
        );
        replacement_ok = replacement_res.is_err();
    }
    println!(
        "POST_CONNECT_REPLACEMENT path_after_greet={path_after_greet} new_connect={new_connect_result} new_connect_denied={replacement_ok}"
    );
    if !replacement_ok {
        neg_failures.push("post_connect_replacement_not_rejected".to_string());
    }
    kill_child(&mut replacement);
    let _ = fs::remove_file(&validated.socket_path);

    // shutdown real worker over the pre-replacement connection
    let shutdown = conn.reply(T_SHUTDOWN, &[])?;
    let status = case.launched.wait_exit(Duration::from_secs(20))?;
    close_fd(pidfd);
    let (left, socket_exists, temp_exists) = case.supervisor_cleanup(name);
    let _ = fs::remove_file(&backup);
    println!(
        "NEG_WORKER_SHUTDOWN status={} shutdown_ok={} token_left={left:?} socket={socket_exists} temp={temp_exists}",
        status_text(&status),
        matches!(shutdown, Reply::Ok(_))
    );
    if !status.success() || !left.is_empty() || socket_exists || temp_exists {
        neg_failures.push("worker_shutdown_cleanup".to_string());
    }

    // TOCTOU: pid-only SO_PEERCRED + stale process identity after exit
    let after_cred = cred;
    let after_res = verify_peer_cred(&after_cred, &expected);
    println!("TOCTOU after_worker_exit verify_result={after_res:?}");
    let pidfd_after = pidfd_open(expected.pid);
    println!("TOCTOU pidfd_after_exit={:?}", pidfd_after);
    let pidfd_probe = pidfd_open(std::process::id());
    println!("TOCTOU pidfd_self_open={:?}", pidfd_probe);
    if let Ok(fd) = pidfd_probe {
        println!("TOCTOU pidfd_self_signal_zero={:?}", pidfd_signal_zero(fd));
        close_fd(fd);
    }
    if after_res.is_ok() || pidfd_after.is_ok() {
        neg_failures.push("after_exit_identity".to_string());
    }
    println!("NEGATIVES failures={neg_failures:?}");
    if neg_failures.is_empty() {
        println!("NEGATIVES_OK");
        Ok(())
    } else {
        err(format!("negatives failed: {neg_failures:?}"))
    }
}

fn fake_server_mode(args: &[String]) -> io::Result<()> {
    let [path_arg, hold_arg] = args else {
        return err("usage: fake-server <socket-path> <hold-ms>");
    };
    let path = PathBuf::from(path_arg);
    let hold_ms: u64 = hold_arg.parse().map_err(|_| io::Error::other("bad hold ms"))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let _ = fs::remove_file(&path);
    let listener = bind_socket(&path)?;
    set_mode(&path, 0o600)?;
    listener.set_nonblocking(true)?;
    println!("FAKE_SERVER_READY pid={} path={}", std::process::id(), path.display());
    io::stdout().flush()?;
    let deadline = Instant::now() + Duration::from_millis(hold_ms);
    let mut held = Vec::new();
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((stream, _)) => held.push(stream),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            Err(_) => break,
        }
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

fn run_client_reject(
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    workdir: &Path,
    limits: &str,
    name: &str,
) -> io::Result<()> {
    enter_supervisor_ns()?;
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let mut case = launch_case(workdir, name, worker, instdir, fixture_dir, &runtime, limits)?;
    let expected = wait_worker_identity(&case)?;
    print_identity("reject", &expected);
    let validated = wait_validated_socket(&case, Duration::from_secs(5))?;
    let exe = env::current_exe()?;
    let output = Command::new(&exe)
        .arg("raw-client")
        .arg(&validated.socket_path)
        .arg(&kernel_id)
        .arg("shutdown")
        .env_remove("PROBE_CLIENT_TOKEN")
        .env_remove("PROBE_EXPECT_TOKEN")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let raw_ok = output.status.success() && stdout.contains("RAW_CLIENT_OK");
    println!(
        "CLIENT_REJECT_RAW code={:?} raw_client_ok={raw_ok} stdout={} stderr={}",
        output.status.code(),
        stdout.trim().replace('\n', " | "),
        stderr.trim().replace('\n', " | ")
    );
    thread::sleep(Duration::from_millis(150));
    let log = case.launched.log_text();
    let rejected = log.contains("rejected client");
    let alive_pids = scan_token(&case.dirs.endpoint);
    println!(
        "CLIENT_REJECT raw_client_ok={raw_ok} rejected_log={rejected} alive_pids={alive_pids:?}"
    );
    for line in log.lines() {
        if line.contains("peer cred") || line.contains("rejected client") {
            println!("WORKER_LOG reject {}", line.trim());
        }
    }
    // With a token configured, the same worker must still accept the real
    // client after rejecting the unauthenticated raw client.
    let mut valid_ok = None;
    if let Ok(token) = env::var("PROBE_EXPECT_TOKEN") {
        if !token.is_empty() {
            let out = Command::new(&exe)
                .arg("raw-client")
                .arg(&validated.socket_path)
                .arg(&kernel_id)
                .arg("shutdown")
                .env_remove("PROBE_EXPECT_TOKEN")
                .env("PROBE_CLIENT_TOKEN", &token)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()?;
            let out_stdout = String::from_utf8_lossy(&out.stdout);
            let out_stderr = String::from_utf8_lossy(&out.stderr);
            let ok = out.status.success() && out_stdout.contains("RAW_CLIENT_OK");
            println!(
                "CLIENT_REJECT_VALID code={:?} accepted={ok} stdout={} stderr={}",
                out.status.code(),
                out_stdout.trim().replace('\n', " | "),
                out_stderr.trim().replace('\n', " | ")
            );
            valid_ok = Some(ok);
        }
    }
    if valid_ok == Some(true) {
        let _ = case.launched.wait_exit(Duration::from_secs(10));
    } else if !alive_pids.is_empty() {
        case.kill_tree(name);
        let _ = case.launched.wait_exit(Duration::from_secs(5));
    }
    let (left, socket, temp) = case.supervisor_cleanup(name);
    println!(
        "CLIENT_REJECT_RESULT rejected_log={rejected} raw_client_ok={raw_ok} valid_accepted={valid_ok:?} token_left={left:?} socket={socket} temp={temp}"
    );
    if raw_ok || !rejected || valid_ok == Some(false) || !left.is_empty() || socket || temp {
        return err("client rejection check failed or cleanup not clean");
    }
    println!("CLIENT_REJECT_OK");
    Ok(())
}

fn raw_client_mode(args: &[String]) -> io::Result<()> {
    let [socket_arg, kernel_id, shutdown_arg] = args else {
        return err("usage: raw-client <socket-path> <kernel-id> <shutdown|noshutdown>");
    };
    let stream = connect_socket(Path::new(socket_arg))?;
    let cred = peer_cred(&stream)?;
    println!(
        "RAW_CLIENT pid={} peer_pid={} peer_uid={} peer_gid={}",
        std::process::id(),
        cred.pid,
        cred.uid,
        cred.gid
    );
    let mut conn = Conn::new(stream)?;
    let hello = conn.hello(VERSION, kernel_id)?;
    let hello_pid = Unpack::new(&hello.2).u64()?;
    let hello_ok = hello.0 == T_OK && hello.1 == 0;
    let build = expect_ok(conn.reply(T_BUILD_ID, &[])?, "BUILD_ID")?;
    let build_json = Unpack::new(&build).str()?;
    let build_ok = build_json.contains(EXPECTED_BUILD);
    println!(
        "RAW_CLIENT hello_ok={hello_ok} worker_guest_pid={hello_pid} build_ok={build_ok}"
    );
    let shutdown_ok = if shutdown_arg == "shutdown" {
        matches!(conn.reply(T_SHUTDOWN, &[])?, Reply::Ok(_))
    } else {
        false
    };
    println!("RAW_CLIENT shutdown_ok={shutdown_ok}");
    if !hello_ok || !build_ok || (shutdown_arg == "shutdown" && !shutdown_ok) {
        return err("raw-client handshake failed");
    }
    println!("RAW_CLIENT_OK");
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("positive") => match args.get(1..) {
            Some([worker, instdir, fixture, workdir, limits, name]) => run_positive(
                Path::new(worker),
                Path::new(instdir),
                Path::new(fixture),
                Path::new(workdir),
                limits,
                name,
            ),
            _ => err("usage: positive <worker> <instdir> <fixture-dir> <workdir> <limits> <name>"),
        },
        Some("client-check") => match args.get(1..) {
            Some([worker, instdir, fixture, workdir, limits, name]) => run_client_check(
                Path::new(worker),
                Path::new(instdir),
                Path::new(fixture),
                Path::new(workdir),
                limits,
                name,
            ),
            _ => err("usage: client-check <worker> <instdir> <fixture-dir> <workdir> <limits> <name>"),
        },
        Some("client-reject") => match args.get(1..) {
            Some([worker, instdir, fixture, workdir, limits, name]) => run_client_reject(
                Path::new(worker),
                Path::new(instdir),
                Path::new(fixture),
                Path::new(workdir),
                limits,
                name,
            ),
            _ => err("usage: client-reject <worker> <instdir> <fixture-dir> <workdir> <limits> <name>"),
        },
        Some("negatives") => match args.get(1..) {
            Some([worker, instdir, fixture, workdir, limits, name]) => run_negatives(
                Path::new(worker),
                Path::new(instdir),
                Path::new(fixture),
                Path::new(workdir),
                limits,
                name,
            ),
            _ => err("usage: negatives <worker> <instdir> <fixture-dir> <workdir> <limits> <name>"),
        },
        Some("fake-server") => fake_server_mode(&args[1..]),
        Some("raw-client") => raw_client_mode(&args[1..]),
        _ => err("usage: peer_probe <positive|client-check|client-reject|negatives|fake-server|raw-client> ..."),
    };
    if let Err(error) = result {
        eprintln!("peer_probe: {error}");
        std::process::exit(1);
    }
}
