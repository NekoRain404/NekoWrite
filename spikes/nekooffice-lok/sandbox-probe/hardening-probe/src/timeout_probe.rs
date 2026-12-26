// Supervisor timeout / unresponsive worker handling: terminate the whole
// process tree, clean socket/temp/token/profile, and verify old generations
// and in-flight results do not survive.
use crate::bwrap::{
    Launched, Plan, launch, read_pgrp, scan_token, signal_pgrp, status_text, wait_token_gone,
};
use crate::proc_monitor;
use crate::wire::{
    Reply, T_DOC_SIZE, T_SAVE_AS, T_WAIT, file_url_of, pack_u64, payload_for_save, write_frame,
};
use crate::{
    Case, build_bpf, enter_supervisor_ns, launch_case, new_dirs, parse_variant,
    prepare_hardened_mounts, runtime_mounts, stage_input_dir,
};
use std::collections::BTreeSet;
use std::ffi::{CString, c_char, c_int};
use std::fs;
use std::io::{self, Read};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

const SIGTERM: i32 = 15;
const SIGKILL: i32 = 9;
const SIGSTOP: i32 = 19;

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
    fn umount2(target: *const c_char, flags: c_int) -> c_int;
}

fn err<T>(what: impl Into<String>) -> io::Result<T> {
    Err(io::Error::other(what.into()))
}

fn signal_pid(pid: u32, sig: i32) -> bool {
    let Ok(pid) = i32::try_from(pid) else {
        return false;
    };
    unsafe { kill(pid, sig) == 0 }
}

fn dir_entries(path: &Path) -> usize {
    fs::read_dir(path)
        .map(|it| it.flatten().count())
        .unwrap_or(0)
}

fn dir_bytes(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let mut total = 0;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            total += dir_bytes(&entry.path());
        }
    }
    total
}

fn umount_detach(path: &Path) -> io::Result<()> {
    let c = CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| io::Error::other("path NUL"))?;
    let rc = unsafe { umount2(c.as_ptr(), 2 /* MNT_DETACH */) };
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn roots_for(endpoint: &str, launched: &Launched) -> BTreeSet<u32> {
    let mut roots: BTreeSet<u32> = scan_token(endpoint).into_iter().collect();
    if let Some(pid) = launched.child_pid {
        roots.insert(pid);
    }
    roots
}

struct TreeCleanup {
    before: Vec<(u32, String, u32)>,
    term_sent: Vec<u32>,
    alive_after_term: usize,
    kill_sent: Vec<u32>,
    exit_status: String,
    token_left: Vec<u32>,
    socket_pre: bool,
    temp_pre: bool,
    profile_pre_entries: usize,
    profile_pre_bytes: u64,
    stale_pre: Vec<(String, bool)>,
    umount_error: Option<String>,
    profile_remove_error: Option<String>,
    socket_post: bool,
    temp_post: bool,
    profile_post_entries: usize,
    profile_post_bytes: u64,
    stale_post: Vec<(String, bool)>,
    token_left_post: Vec<u32>,
}

fn terminate_and_cleanup(
    launched: &mut Launched,
    dirs: &crate::CaseDirs,
    endpoint: &str,
    stale: &[PathBuf],
    remove_profile: bool,
) -> TreeCleanup {
    let roots = roots_for(endpoint, launched);
    let before = proc_monitor::descendants(&roots);
    let before_line: Vec<(u32, String, u32)> = before
        .iter()
        .map(|p| (p.pid, p.comm.clone(), p.pgrp))
        .collect();
    let mut pgrps = BTreeSet::new();
    for info in &before {
        pgrps.insert(info.pgrp);
    }
    for pid in scan_token(endpoint) {
        if let Some(pgrp) = read_pgrp(pid) {
            pgrps.insert(pgrp);
        }
    }
    let mut term_sent = Vec::new();
    for pgid in &pgrps {
        if signal_pgrp(*pgid, SIGTERM) {
            term_sent.push(*pgid);
        }
    }
    for info in &before {
        signal_pid(info.pid, SIGTERM);
    }
    let grace_deadline = Instant::now() + Duration::from_millis(200);
    while Instant::now() < grace_deadline {
        if proc_monitor::descendants(&roots_for(endpoint, launched)).is_empty()
            && scan_token(endpoint).is_empty()
        {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let alive_after_term = proc_monitor::descendants(&roots_for(endpoint, launched)).len();
    let mut kill_sent = Vec::new();
    let remaining_roots = roots_for(endpoint, launched);
    let remaining = proc_monitor::descendants(&remaining_roots);
    let mut kill_pgrps = BTreeSet::new();
    for info in &remaining {
        kill_pgrps.insert(info.pgrp);
    }
    for pid in scan_token(endpoint) {
        if let Some(pgrp) = read_pgrp(pid) {
            kill_pgrps.insert(pgrp);
        }
    }
    for pgid in &kill_pgrps {
        if signal_pgrp(*pgid, SIGKILL) {
            kill_sent.push(*pgid);
        }
    }
    for info in &remaining {
        signal_pid(info.pid, SIGKILL);
    }
    let token_left = wait_token_gone(endpoint, Duration::from_secs(3));
    let exit_status = match launched.wait_exit(Duration::from_secs(5)) {
        Ok(status) => status_text(&status),
        Err(error) => format!("wait_error:{error}"),
    };

    let socket = dirs
        .runtime_dir
        .join("ely-office")
        .join(format!("{}.sock", endpoint));
    let temp = dirs.profile_dir.join("tmp").join(endpoint);
    let socket_pre = socket.exists();
    let temp_pre = temp.exists();
    let profile_pre_entries = dir_entries(&dirs.profile_dir);
    let profile_pre_bytes = dir_bytes(&dirs.profile_dir);
    let stale_pre: Vec<(String, bool)> = stale
        .iter()
        .map(|p| (p.display().to_string(), p.exists()))
        .collect();
    let mut umount_error = None;
    let mut profile_remove_error = None;
    let _ = fs::remove_file(&socket);
    if temp_pre {
        let _ = fs::remove_dir_all(&temp);
    }
    for path in stale {
        if path.exists() {
            let _ = fs::remove_file(path);
        }
    }
    if remove_profile {
        match umount_detach(&dirs.profile_dir) {
            Ok(()) => {}
            Err(error) => umount_error = Some(format!("{error}")),
        }
        if dirs.profile_dir.exists() {
            if let Err(error) = fs::remove_dir_all(&dirs.profile_dir) {
                profile_remove_error = Some(format!("{error}"));
            }
        }
    }
    let token_left_post = wait_token_gone(endpoint, Duration::from_secs(3));
    TreeCleanup {
        before: before_line,
        term_sent,
        alive_after_term,
        kill_sent,
        exit_status,
        token_left,
        socket_pre,
        temp_pre,
        profile_pre_entries,
        profile_pre_bytes,
        stale_pre,
        umount_error,
        profile_remove_error,
        socket_post: socket.exists(),
        temp_post: temp.exists(),
        profile_post_entries: dir_entries(&dirs.profile_dir),
        profile_post_bytes: dir_bytes(&dirs.profile_dir),
        stale_post: stale
            .iter()
            .map(|p| (p.display().to_string(), p.exists()))
            .collect(),
        token_left_post,
    }
}

fn print_cleanup(label: &str, report: &TreeCleanup) {
    println!(
        "TREE_TERM {label} before={:?} term_pgrps={:?} alive_after_term={} kill_pgrps={:?} exit={} token_left={:?}",
        report.before,
        report.term_sent,
        report.alive_after_term,
        report.kill_sent,
        report.exit_status,
        report.token_left
    );
    println!(
        "CLEANUP {label} pre_socket={} pre_temp={} pre_profile_entries={} pre_profile_bytes={} pre_stale={:?} umount_error={:?} profile_remove_error={:?} post_socket={} post_temp={} post_profile_entries={} post_profile_bytes={} post_stale={:?} token_left={:?}",
        report.socket_pre,
        report.temp_pre,
        report.profile_pre_entries,
        report.profile_pre_bytes,
        report.stale_pre,
        report.umount_error,
        report.profile_remove_error,
        report.socket_post,
        report.temp_post,
        report.profile_post_entries,
        report.profile_post_bytes,
        report.stale_post,
        report.token_left_post
    );
}

fn cleanup_pass(report: &TreeCleanup) -> bool {
    report.token_left_post.is_empty()
        && !report.socket_post
        && !report.temp_post
        && report.profile_post_entries == 0
        && report.stale_post.iter().all(|(_, exists)| !exists)
}

fn read_until_deadline(
    conn: &mut crate::wire::Conn,
    timeout: Duration,
) -> io::Result<(bool, u128)> {
    let began = Instant::now();
    let deadline = began + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok((true, began.elapsed().as_millis()));
        }
        conn.stream.set_read_timeout(Some(remaining))?;
        match crate::wire::read_frame(&mut conn.stream) {
            Ok(Some((crate::wire::T_EVENTS, _, _))) => continue,
            Ok(Some(_)) => return Ok((false, began.elapsed().as_millis())),
            Ok(None) => {
                conn.stream.set_read_timeout(Some(crate::wire::READ_TIMEOUT))?;
                return err("worker closed while waiting for timeout");
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                conn.stream.set_read_timeout(Some(crate::wire::READ_TIMEOUT))?;
                return Ok((true, began.elapsed().as_millis()));
            }
            Err(error) => {
                conn.stream.set_read_timeout(Some(crate::wire::READ_TIMEOUT))?;
                return Err(error);
            }
        }
    }
}

fn conn_send_wait_timeout(
    case: &mut Case,
    payload: &[u8],
    timeout: Duration,
) -> io::Result<(bool, u128)> {
    let conn = case
        .conn
        .as_mut()
        .ok_or_else(|| io::Error::other("not connected"))?;
    conn.next_id += 1;
    let id = conn.next_id;
    write_frame(&mut conn.stream, T_WAIT, id, payload)?;
    read_until_deadline(conn, timeout)
}

fn conn_send_save_and_timeout(
    case: &mut Case,
    doc_id: u64,
    guest: &str,
    timeout: Duration,
) -> io::Result<(bool, u128)> {
    let conn = case
        .conn
        .as_mut()
        .ok_or_else(|| io::Error::other("not connected"))?;
    conn.next_id += 1;
    let id = conn.next_id;
    let url = file_url_of(Path::new(guest));
    let payload = payload_for_save(doc_id, &url, "docx");
    write_frame(&mut conn.stream, T_SAVE_AS, id, &payload)?;
    read_until_deadline(conn, timeout)
}

fn read_after_kill(case: &mut Case) -> String {
    let Some(conn) = case.conn.take() else {
        return "no_connection".to_string();
    };
    let _ = conn.stream.set_read_timeout(Some(Duration::from_millis(300)));
    let mut reader = conn.stream;
    let mut buf = [0u8; 16];
    match reader.read(&mut buf) {
        Ok(0) => "eof".to_string(),
        Ok(n) => format!("unexpected_{n}_bytes"),
        Err(error) => format!("err:{:?}", error.kind()),
    }
}

fn old_socket_connect(dirs: &crate::CaseDirs) -> String {
    let relative = PathBuf::from("runtime")
        .join("ely-office")
        .join(format!("{}.sock", dirs.endpoint));
    let old = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    let result = match std::env::set_current_dir(&dirs.root) {
        Ok(()) => match UnixStream::connect(&relative) {
            Ok(_) => "connected".to_string(),
            Err(error) => format!("{:?}:{}", error.kind(), error.raw_os_error().unwrap_or(-1)),
        },
        Err(error) => format!("chdir:{error}"),
    };
    let _ = std::env::set_current_dir(old);
    result
}

fn stopped_state(pid: u32) -> char {
    proc_monitor::read_stat(pid)
        .map(|info| info.state)
        .unwrap_or('?')
}

fn scenario_wait_timeout(
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    workdir: &Path,
    runtime: &[crate::bwrap::RuntimeFile],
    kernel_id: &str,
    limits: &str,
    variant: crate::Variant,
    variant_text: &str,
) -> io::Result<bool> {
    let mut case = launch_case(
        workdir,
        "hard-timeout-wait",
        worker,
        instdir,
        fixture_dir,
        runtime,
        limits,
        variant,
    )?;
    if !case.ready_ok() {
        return err("timeout-wait worker did not listen");
    }
    case.hello(kernel_id)?;
    case.build_id()?;
    let (doc_id, _) = case.load("/in/input.docx")?;
    let workers = proc_monitor::worker_pids(&case.dirs.endpoint);
    let (timed_out, elapsed_ms) = conn_send_wait_timeout(&mut case, &1u64.to_le_bytes(), Duration::from_millis(300))?;
    let alive_before = !proc_monitor::worker_pids(&case.dirs.endpoint).is_empty();
    println!(
        "TIMEOUT_WAIT pending=wait reply_timed_out={timed_out} elapsed_ms={elapsed_ms} worker_alive={alive_before} workers={workers:?} doc_id={doc_id}"
    );
    let report = terminate_and_cleanup(
        &mut case.launched,
        &case.dirs,
        &case.dirs.endpoint,
        &[],
        true,
    );
    print_cleanup("wait-timeout", &report);
    let late = read_after_kill(&mut case);
    let old_connect = old_socket_connect(&case.dirs);
    println!(
        "STALE_GEN label=wait-timeout old_connection_after_kill={late} old_socket_connect={old_connect} old_worker_pids={:?}",
        proc_monitor::worker_pids(&case.dirs.endpoint)
    );
    let ok = timed_out && alive_before && cleanup_pass(&report) && late != "unexpected" && old_connect.starts_with("NotFound");
    println!("TIMEOUT_CASE wait-timeout pass={ok}");

    // New generation must work with fresh pid/doc id; old doc id is refused.
    let mut gen2 = launch_case(
        workdir,
        "hard-timeout-gen2",
        worker,
        instdir,
        fixture_dir,
        runtime,
        limits,
        variant,
    )?;
    let gen2_ok = (|| -> io::Result<bool> {
        if !gen2.ready_ok() {
            return err("gen2 did not listen");
        }
        gen2.hello(kernel_id)?;
        gen2.build_id()?;
        let new_workers = proc_monitor::worker_pids(&gen2.dirs.endpoint);
        let new_pid = new_workers.first().copied().unwrap_or(0);
        let mut payload = Vec::new();
        pack_u64(&mut payload, doc_id);
        let old_reply = gen2.reply(T_DOC_SIZE, &payload)?;
        let old_rejected = matches!(old_reply, Reply::Err(ref text) if text.contains("no such document"));
        let old_text = match &old_reply {
            Reply::Err(text) => text.clone(),
            Reply::Ok(_) => "ok".to_string(),
        };
        let (new_doc_id, _) = gen2.load("/in/input.docx")?;
        let mut payload2 = Vec::new();
        pack_u64(&mut payload2, new_doc_id);
        let new_reply = gen2.reply(T_DOC_SIZE, &payload2)?;
        let new_ok = matches!(new_reply, Reply::Ok(_));
        let (saved, _) = gen2.save("docx", new_doc_id, "/out/gen2.docx")?;
        let status = gen2.shutdown()?;
        let (left, socket, temp) = gen2.cleanup("hard-timeout-gen2");
        let pass = old_rejected
            && new_ok
            && new_doc_id != doc_id
            && new_pid != workers.first().copied().unwrap_or(0)
            && saved.exists()
            && status.success()
            && left.is_empty()
            && !socket
            && !temp;
        println!(
            "STALE_GEN new_generation pass={pass} old_doc_id={doc_id} old_reply={old_text:?} old_rejected={old_rejected} new_doc_id={new_doc_id} new_doc_ok={new_ok} old_worker_pids={workers:?} new_worker_pids={new_workers:?} saved={} status={} token_left={left:?} socket={socket} temp={temp}",
            saved.display(),
            status_text(&status)
        );
        Ok(pass)
    })();
    if gen2_ok.as_ref().is_err() {
        let error = gen2_ok.unwrap_err();
        gen2.fail_cleanup("hard-timeout-gen2", &error);
        return Err(error);
    }
    let gen2_pass = gen2_ok.unwrap_or(false);
    println!(
        "TIMEOUT_SUMMARY variant={variant_text} wait_timeout={ok} stale_gen={gen2_pass}"
    );
    Ok(ok && gen2_pass)
}

fn scenario_stopped_save(
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    workdir: &Path,
    runtime: &[crate::bwrap::RuntimeFile],
    kernel_id: &str,
    limits: &str,
    variant: crate::Variant,
) -> io::Result<bool> {
    let mut case = launch_case(
        workdir,
        "hard-timeout-stop",
        worker,
        instdir,
        fixture_dir,
        runtime,
        limits,
        variant,
    )?;
    if !case.ready_ok() {
        return err("timeout-stop worker did not listen");
    }
    case.hello(kernel_id)?;
    case.build_id()?;
    let (doc_id, _) = case.load("/in/input.docx")?;
    let (old_result, _) = case.save("docx", doc_id, "/out/old-result.docx")?;
    println!(
        "TIMEOUT_STOP_OLD_RESULT path={} exists_before_timeout={} bytes={}",
        old_result.display(),
        old_result.exists(),
        fs::metadata(&old_result).map(|m| m.len()).unwrap_or(0)
    );
    let workers = proc_monitor::worker_pids(&case.dirs.endpoint);
    for pid in &workers {
        signal_pid(*pid, SIGSTOP);
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut all_stopped;
    loop {
        all_stopped = !workers.is_empty()
            && workers.iter().all(|pid| stopped_state(*pid) == 'T');
        if all_stopped || Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    println!(
        "TIMEOUT_STOP stopped={all_stopped} workers={workers:?} states={:?}",
        workers.iter().map(|pid| stopped_state(*pid)).collect::<Vec<_>>()
    );
    let stale_guest = "/out/stale.docx";
    let stale_host = case.dirs.out_dir.join("stale.docx");
    let (timed_out, elapsed_ms) =
        conn_send_save_and_timeout(&mut case, doc_id, stale_guest, Duration::from_millis(300))?;
    let alive_while_stopped = workers.iter().all(|pid| proc_monitor::read_stat(*pid).is_some());
    println!(
        "TIMEOUT_STOP_SAVE stale_target={} reply_timed_out={timed_out} elapsed_ms={elapsed_ms} alive_while_stopped={alive_while_stopped} stale_exists_before_kill={}",
        stale_host.display(),
        stale_host.exists()
    );
    let stale_list = vec![old_result.clone(), stale_host.clone()];
    let report = terminate_and_cleanup(
        &mut case.launched,
        &case.dirs,
        &case.dirs.endpoint,
        &stale_list,
        true,
    );
    print_cleanup("stopped-save", &report);
    let late = read_after_kill(&mut case);
    let old_connect = old_socket_connect(&case.dirs);
    let ok = all_stopped
        && timed_out
        && alive_while_stopped
        && cleanup_pass(&report)
        && !old_result.exists()
        && !stale_host.exists()
        && old_connect.starts_with("NotFound");
    println!(
        "TIMEOUT_CASE stopped-save pass={ok} late={late} old_socket_connect={old_connect} old_result_post={} stale_post={} out_entries={:?}",
        old_result.exists(),
        stale_host.exists(),
        fs::read_dir(&case.dirs.out_dir)
            .map(|it| it.flatten().map(|e| e.file_name()).collect::<Vec<_>>())
            .unwrap_or_default()
    );
    Ok(ok)
}

fn scenario_tree_stop(
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    helper_bin: &Path,
    workdir: &Path,
    limits: &str,
    variant_text: &str,
) -> io::Result<bool> {
    let variant = parse_variant("hardened")?;
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let dirs = new_dirs(workdir, "hard-timeout-tree")?;
    let input_dir = stage_input_dir(&dirs.root, fixture_dir, Some(helper_bin))?;
    let tmpfs_bind = Some(prepare_hardened_mounts(&dirs, &input_dir)?);
    let plan = Plan {
        runtime,
        instdir: Some(instdir.to_path_buf()),
        extra_programs: vec![(
            helper_bin.to_path_buf(),
            PathBuf::from("/app/hardening_check"),
        )],
        exec: "/app/hardening_check".into(),
        args: vec!["tree-hold".into(), "4".into()],
        input_dir,
        out_dir: dirs.out_dir.clone(),
        profile_dir: dirs.profile_dir.clone(),
        runtime_dir: dirs.runtime_dir.clone(),
        endpoint: dirs.endpoint.clone(),
        mark: dirs.mark.clone(),
        omit_guest: None,
        seccomp_bpf: variant.seccomp.then(|| build_bpf(variant.deny_sockets)),
        tmpfs_bind,
        home_in_profile: variant.supervisor,
    };
    let mut launched = launch(&plan, limits, &dirs.log_path)?;
    let ready = launched.wait_ready(Duration::from_secs(15));
    println!("TREE_HOLD_LINE variant={variant_text} line={ready:?}");
    let roots = roots_for(&dirs.endpoint, &launched);
    thread::sleep(Duration::from_millis(100));
    let pre = proc_monitor::descendants(&roots);
    let pre_children: Vec<(u32, String, u32)> = pre
        .iter()
        .map(|p| (p.pid, p.comm.clone(), p.pgrp))
        .collect();
    let child_pids: Vec<u32> = pre
        .iter()
        .filter(|p| p.comm == "hardening_check")
        .map(|p| p.pid)
        .collect();
    println!(
        "TREE_HOLD_PRE roots={roots:?} descendants={pre_children:?} helper_like={}",
        child_pids.len()
    );
    let report = terminate_and_cleanup(&mut launched, &dirs, &dirs.endpoint, &[], true);
    print_cleanup("tree-stop", &report);
    let remaining_pids: Vec<u32> = pre
        .iter()
        .map(|p| p.pid)
        .filter(|pid| proc_monitor::read_stat(*pid).is_some())
        .collect();
    let ok = pre.len() >= 6
        && remaining_pids.is_empty()
        && report.token_left_post.is_empty()
        && !report.socket_post
        && !report.temp_post
        && report.profile_post_entries == 0;
    println!(
        "TREE_STOP pass={ok} pre_descendants={} remaining_pids={remaining_pids:?}",
        pre.len()
    );
    Ok(ok)
}

fn scenario_socket_timeout(
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    workdir: &Path,
    runtime: &[crate::bwrap::RuntimeFile],
    limits: &str,
    variant: crate::Variant,
) -> io::Result<bool> {
    let mut case = launch_case(
        workdir,
        "hard-timeout-socket",
        worker,
        instdir,
        fixture_dir,
        runtime,
        limits,
        variant,
    )?;
    if !case.ready_ok() {
        return err("timeout-socket worker did not listen");
    }
    let socket_before = case.socket_host().exists();
    let temp_before = case.temp_host().exists();
    let workers = proc_monitor::worker_pids(&case.dirs.endpoint);
    println!(
        "TIMEOUT_SOCKET listening socket_exists={socket_before} temp_exists={temp_before} socket_path={} workers={workers:?}",
        case.socket_host().display()
    );
    thread::sleep(Duration::from_millis(150));
    let report = terminate_and_cleanup(
        &mut case.launched,
        &case.dirs,
        &case.dirs.endpoint,
        &[],
        true,
    );
    print_cleanup("socket-timeout", &report);
    let old_connect = old_socket_connect(&case.dirs);
    let ok = socket_before
        && report.socket_pre
        && !report.socket_post
        && report.token_left_post.is_empty()
        && report.profile_post_entries == 0
        && old_connect.starts_with("NotFound");
    println!(
        "TIMEOUT_CASE socket-timeout pass={ok} old_socket_connect={old_connect} workers_before={workers:?} workers_after={:?}",
        proc_monitor::worker_pids(&case.dirs.endpoint)
    );
    Ok(ok)
}

pub fn timeout_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, helper_bin, workdir, limits, variant_text] = args else {
        return err("usage: timeout <worker> <instdir> <fixture-dir> <helper-bin> <workdir> <limits> <variant>");
    };
    let (worker, instdir, fixture_dir, helper_bin, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(helper_bin),
        Path::new(workdir),
    );
    let variant = parse_variant(variant_text)?;
    if variant.supervisor {
        enter_supervisor_ns()?;
    }
    fs::create_dir_all(workdir)?;
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let wait_ok = scenario_wait_timeout(
        worker,
        instdir,
        fixture_dir,
        workdir,
        &runtime,
        &kernel_id,
        limits,
        variant,
        variant_text,
    )?;
    let socket_ok = scenario_socket_timeout(
        worker,
        instdir,
        fixture_dir,
        workdir,
        &runtime,
        limits,
        variant,
    )?;
    let stop_ok = scenario_stopped_save(
        worker,
        instdir,
        fixture_dir,
        workdir,
        &runtime,
        &kernel_id,
        limits,
        variant,
    )?;
    let tree_ok = scenario_tree_stop(
        worker,
        instdir,
        fixture_dir,
        helper_bin,
        workdir,
        limits,
        variant_text,
    )?;
    let all = wait_ok && socket_ok && stop_ok && tree_ok;
    println!(
        "TIMEOUT_RESULT wait={wait_ok} socket_timeout={socket_ok} stopped_save={stop_ok} tree_stop={tree_ok} all={all}"
    );
    if all {
        println!("TIMEOUT_OK");
        Ok(())
    } else {
        err("timeout scenarios failed")
    }
}
