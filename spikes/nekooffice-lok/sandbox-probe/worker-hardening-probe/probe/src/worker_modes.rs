// Hardening regression modes for the isolated worker patches (spike-only):
// teardown (EPIPE self-clean), listener-close (inode/owner unlink guard),
// and bounded inbound-queue backpressure.

use super::*;
use super::bwrap::{read_pgrp, signal_pgrp};
use std::collections::BTreeSet;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixListener;

fn launch_hardened(
    workdir: &Path,
    name: &str,
    worker: &Path,
    instdir: &Path,
    fixture_dir: &Path,
    runtime: &[RuntimeFile],
    limits: &str,
    filter_spec: FilterSpec,
) -> io::Result<Case> {
    let endpoint = format!("lok-sec-{}-{}", std::process::id(), name);
    launch_case(
        workdir,
        name,
        worker,
        instdir,
        fixture_dir,
        runtime,
        limits,
        Variant { supervisor: true },
        filter_spec,
        LaunchSpec {
            exec: "/app/ely-lok-worker",
            args: vec!["/opt/lo/program".into(), "/profile".into(), endpoint],
            extra_programs_setup: false,
            extra_elfs: &[],
            additional_programs: &[],
            cache: false,
        },
    )
}

fn wait_path(path: &Path, timeout: Duration) -> io::Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        if fs::symlink_metadata(path).is_ok() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return err(format!("path {} did not appear", path.display()));
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn wait_path_gone(path: &Path, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if fs::symlink_metadata(path).is_err() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn wait_log_contains(path: &Path, needle: &str, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        let text = fs::read_to_string(path).unwrap_or_default();
        if text.contains(needle) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn log_tail(text: &str, lines: usize) -> String {
    let tail: Vec<&str> = text.lines().rev().take(lines).collect();
    tail.into_iter().rev().collect::<Vec<_>>().join(" | ")
}

struct Id {
    dev: u64,
    ino: u64,
    uid: u32,
}

fn path_id(path: &Path) -> Option<Id> {
    let meta = fs::symlink_metadata(path).ok()?;
    Some(Id {
        dev: meta.dev(),
        ino: meta.ino(),
        uid: meta.uid(),
    })
}

fn same_id(path: &Path, id: &Id) -> bool {
    path_id(path).is_some_and(|now| now.dev == id.dev && now.ino == id.ino && now.uid == id.uid)
}

fn with_cwd<T>(dir: &Path, f: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let old = std::env::current_dir()?;
    std::env::set_current_dir(dir)?;
    let result = f();
    std::env::set_current_dir(old)?;
    result
}

fn relative_socket(case: &Case) -> PathBuf {
    PathBuf::from("runtime")
        .join("ely-office")
        .join(format!("{}.sock", case.dirs.endpoint))
}

fn connect_relative(case: &Case) -> io::Result<UnixStream> {
    let relative = relative_socket(case);
    with_cwd(&case.dirs.root, || UnixStream::connect(&relative))
}

fn bind_relative(case: &Case) -> io::Result<UnixListener> {
    let relative = relative_socket(case);
    with_cwd(&case.dirs.root, || UnixListener::bind(&relative))
}

pub(super) fn teardown_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, limits, name, expectation, filter_text] = args else {
        return err(
            "usage: teardown <worker> <instdir> <fixture-dir> <workdir> <limits> <name> <legacy|patched> <filter>",
        );
    };
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    let legacy = match expectation.as_str() {
        "legacy" => true,
        "patched" => false,
        other => return err(format!("unknown teardown expectation {other}")),
    };
    let variant = Variant { supervisor: true };
    let filter_spec = parse_filter(filter_text)?;
    enter_supervisor_if(variant)?;
    let runtime = runtime_mounts(workdir, worker, instdir, &[])?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let mut failures: Vec<String> = Vec::new();

    // 1. Abrupt hangup after LOAD: EPIPE must tear down and self-clean.
    {
        let case_name = format!("{name}-hangup");
        let mut case = launch_hardened(
            workdir,
            &case_name,
            worker,
            instdir,
            fixture_dir,
            &runtime,
            limits,
            filter_spec,
        )?;
        if !case.ready_ok() {
            let status = case.launched.wait_exit(Duration::from_secs(10));
            case.log_tail(&case_name, 6);
            case.cleanup(&case_name);
            return err(format!(
                "hangup case did not listen; exit={:?}",
                status.map(|s| status_text(&s))
            ));
        }
        let outcome = (|| -> io::Result<()> {
            case.hello(&kernel_id)?;
            sample_worker(&case, &format!("teardown {case_name} phase=HELLO"));
            case.build_id()?;
            let _ = case.load("/in/input.docx")?;
            let began = Instant::now();
            let conn = case.conn.take().expect("connected");
            let _ = conn.stream.shutdown(std::net::Shutdown::Both);
            drop(conn);
            let status = case.launched.wait_exit(Duration::from_secs(30))?;
            let left = wait_token_gone(&case.dirs.endpoint, Duration::from_secs(5));
            let socket_pre = case.socket_host().exists();
            let temp_pre = case.temp_host().exists();
            let log = case.launched.log_text();
            let event_failed = log.contains("event write failed");
            let torn_down = log.contains("torn down");
            let worker_self_clean =
                status.success() && left.is_empty() && !socket_pre && !temp_pre && torn_down;
            // Supervisor cleanup, as production must do after any non-zero exit.
            let _ = fs::remove_file(case.socket_host());
            if temp_pre {
                let _ = fs::remove_dir_all(case.temp_host());
            }
            let supervisor_clean =
                left.is_empty() && !case.socket_host().exists() && !case.temp_host().exists();
            let pass = if legacy {
                !worker_self_clean
                    && status.code() == Some(1)
                    && event_failed
                    && temp_pre
                    && supervisor_clean
            } else {
                worker_self_clean && supervisor_clean
            };
            println!(
                "TEARDOWN_HARDENED hangup pass={pass} elapsed_ms={} worker_exit={} worker_self_clean={worker_self_clean} pre_socket={socket_pre} pre_temp={temp_pre} supervisor_clean={supervisor_clean} token_left={left:?} event_failed={event_failed} torn_down={torn_down}",
                began.elapsed().as_millis(),
                status_text(&status)
            );
            println!("LOG hangup tail={}", log_tail(&log, 6));
            if !pass {
                return err(format!(
                    "hangup expectation failed (legacy={legacy}): exit={} self_clean={worker_self_clean} event_failed={event_failed} temp_pre={temp_pre}",
                    status_text(&status)
                ));
            }
            Ok(())
        })();
        if let Err(error) = outcome {
            case.fail_cleanup(&case_name, &error);
            failures.push("hangup".to_string());
        }
    }

    // 2. SIGKILL all live process groups; worker cannot self-clean, supervisor must.
    {
        let case_name = format!("{name}-kill");
        let mut case = launch_hardened(
            workdir,
            &case_name,
            worker,
            instdir,
            fixture_dir,
            &runtime,
            limits,
            filter_spec,
        )?;
        if !case.ready_ok() {
            let status = case.launched.wait_exit(Duration::from_secs(10));
            case.log_tail(&case_name, 6);
            case.cleanup(&case_name);
            return err(format!(
                "kill case did not listen; exit={:?}",
                status.map(|s| status_text(&s))
            ));
        }
        let outcome = (|| -> io::Result<()> {
            case.hello(&kernel_id)?;
            case.build_id()?;
            let (doc, _) = case.load("/in/input.docx")?;
            let _ = case.edit("docx", doc)?;
            sample_worker(&case, &format!("teardown {case_name} phase=KILL"));
            let pids = scan_token(&case.dirs.endpoint);
            let mut pgrps = BTreeSet::new();
            for pid in &pids {
                if let Some(pgrp) = read_pgrp(*pid) {
                    pgrps.insert(pgrp);
                }
            }
            let mut signalled = Vec::new();
            for pgid in &pgrps {
                signalled.push((*pgid, signal_pgrp(*pgid, 9)));
            }
            let status = case.launched.wait_exit(Duration::from_secs(15))?;
            let left = wait_token_gone(&case.dirs.endpoint, Duration::from_secs(5));
            let socket_pre = case.socket_host().exists();
            let temp_pre = case.temp_host().exists();
            let worker_self_clean = status.success() && !socket_pre && !temp_pre && left.is_empty();
            let _ = fs::remove_file(case.socket_host());
            if temp_pre {
                let _ = fs::remove_dir_all(case.temp_host());
            }
            let supervisor_clean =
                left.is_empty() && !case.socket_host().exists() && !case.temp_host().exists();
            let pass = !pids.is_empty()
                && !signalled.is_empty()
                && signalled.iter().all(|(_, ok)| *ok)
                && !worker_self_clean
                && supervisor_clean;
            println!(
                "TEARDOWN_HARDENED kill pass={pass} pids={pids:?} pgrps={pgrps:?} signalled={signalled:?} status={} token_left={left:?} pre_socket={socket_pre} pre_temp={temp_pre} worker_self_clean={worker_self_clean} supervisor_clean={supervisor_clean}",
                status_text(&status)
            );
            if !pass {
                return err(format!(
                    "kill expectation failed: pids={pids:?} signalled={signalled:?} supervisor_clean={supervisor_clean}"
                ));
            }
            Ok(())
        })();
        if let Err(error) = outcome {
            case.fail_cleanup(&case_name, &error);
            failures.push("kill".to_string());
        }
    }

    // 3. Normal SHUTDOWN: exit 0 and full self-clean.
    {
        let case_name = format!("{name}-shutdown");
        let mut case = launch_hardened(
            workdir,
            &case_name,
            worker,
            instdir,
            fixture_dir,
            &runtime,
            limits,
            filter_spec,
        )?;
        if !case.ready_ok() {
            let status = case.launched.wait_exit(Duration::from_secs(10));
            case.log_tail(&case_name, 6);
            case.cleanup(&case_name);
            return err(format!(
                "shutdown case did not listen; exit={:?}",
                status.map(|s| status_text(&s))
            ));
        }
        let outcome = (|| -> io::Result<()> {
            case.hello(&kernel_id)?;
            case.build_id()?;
            let (doc, _) = case.load("/in/input.docx")?;
            let _ = case.edit("docx", doc)?;
            let status = case.shutdown()?;
            let left = wait_token_gone(&case.dirs.endpoint, Duration::from_secs(5));
            let (left2, socket, temp) = case.cleanup(&case_name);
            let worker_self_clean =
                status.success() && left.is_empty() && left2.is_empty() && !socket && !temp;
            let pass = worker_self_clean;
            println!(
                "TEARDOWN_HARDENED shutdown pass={pass} status={} worker_self_clean={worker_self_clean} token_left={left:?} token_left_after={left2:?} socket={socket} temp={temp}",
                status_text(&status)
            );
            if !pass {
                return err(format!(
                    "shutdown expectation failed: exit={} left={left:?} socket={socket} temp={temp}",
                    status_text(&status)
                ));
            }
            Ok(())
        })();
        if let Err(error) = outcome {
            case.fail_cleanup(&case_name, &error);
            failures.push("shutdown".to_string());
        }
    }

    println!("TEARDOWN_RESULT failures={failures:?}");
    if failures.is_empty() {
        println!("TEARDOWN_OK expectation={expectation}");
        Ok(())
    } else {
        err(format!("teardown failures: {failures:?}"))
    }
}

pub(super) fn listener_close_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, limits, name, expectation, filter_text] = args else {
        return err(
            "usage: listener-close <worker> <instdir> <fixture-dir> <workdir> <limits> <name> <legacy|patched> <filter>",
        );
    };
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    let legacy = match expectation.as_str() {
        "legacy" => true,
        "patched" => false,
        other => return err(format!("unknown listener-close expectation {other}")),
    };
    let variant = Variant { supervisor: true };
    let filter_spec = parse_filter(filter_text)?;
    enter_supervisor_if(variant)?;
    let runtime = runtime_mounts(workdir, worker, instdir, &[])?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let mut failures: Vec<String> = Vec::new();

    for scenario in ["normal", "replace-socket", "replace-file", "replace-symlink"] {
        let case_name = format!("{name}-{scenario}");
        let mut case = launch_hardened(
            workdir,
            &case_name,
            worker,
            instdir,
            fixture_dir,
            &runtime,
            limits,
            filter_spec,
        )?;
        if !case.ready_ok() {
            let status = case.launched.wait_exit(Duration::from_secs(10));
            case.log_tail(&case_name, 6);
            case.cleanup(&case_name);
            return err(format!(
                "listener-close case did not listen; exit={:?}",
                status.map(|s| status_text(&s))
            ));
        }
        let socket = case.socket_host();
        let backup = case
            .dirs
            .runtime_dir
            .join("ely-office")
            .join(format!("{}.sock.bak", case.dirs.endpoint));
        let outcome = (|| -> io::Result<()> {
            wait_path(&socket, Duration::from_secs(5))?;
            let raw = connect_relative(&case)?;
            let mut conn = Conn::new(raw)?;
            let mut fake_listener: Option<UnixListener> = None;
            let mut replacement_id: Option<Id> = None;
            if scenario != "normal" {
                // The worker has accepted but is blocked reading HELLO, so the
                // replacement below deterministically wins the Listener::close race.
                thread::sleep(Duration::from_millis(30));
                let _ = fs::remove_file(&backup);
                fs::rename(&socket, &backup)?;
                match scenario {
                    "replace-socket" => {
                        let listener = bind_relative(&case)?;
                        fake_listener = Some(listener);
                    }
                    "replace-file" => {
                        fs::write(&socket, b"replacement file, not a socket")?;
                    }
                    "replace-symlink" => {
                        std::os::unix::fs::symlink(&backup, &socket)?;
                    }
                    _ => unreachable!(),
                }
                replacement_id = path_id(&socket);
            }
            let hello = conn.hello(VERSION, &kernel_id)?;
            if hello.0 != T_OK || hello.1 != 0 {
                let text = Unpack::new(&hello.2).str().unwrap_or_default();
                return err(format!(
                    "hello refused tag={} id={} text={text:?}",
                    hello.0, hello.1
                ));
            }
            let worker_pid = Unpack::new(&hello.2).u64()?;
            case.launched.stdin.take();
            let build_body = expect_ok(conn.reply(T_BUILD_ID, &[])?, "BUILD_ID")?;
            let build_ok = Unpack::new(&build_body)
                .str()?
                .contains(EXPECTED_BUILD);
            case.conn = Some(conn);
            let socket_after_build = fs::symlink_metadata(&socket).is_ok();
            let preserved = replacement_id
                .as_ref()
                .is_some_and(|id| same_id(&socket, id));
            let log_not_unlinked = wait_log_contains(
                &case.launched.log_path,
                "not unlinking",
                Duration::from_millis(300),
            );
            let replacement_connect_ok = if scenario == "replace-socket" {
                connect_relative(&case).is_ok()
            } else {
                false
            };
            let status = case.shutdown()?;
            let left = wait_token_gone(&case.dirs.endpoint, Duration::from_secs(5));
            let temp_clean = !case.temp_host().exists();
            let worker_self_clean =
                status.success() && left.is_empty() && temp_clean;
            let socket_still_replacement = replacement_id
                .as_ref()
                .is_some_and(|id| same_id(&socket, id));
            drop(fake_listener);
            let _ = fs::remove_file(&socket);
            let _ = fs::remove_file(&backup);
            let socket_post = socket.exists();
            let temp_post = case.temp_host().exists();
            let supervisor_clean =
                left.is_empty() && !socket_post && !temp_post;
            let pass = if scenario == "normal" {
                !socket_after_build
                    && wait_path_gone(&socket, Duration::from_millis(50))
                    && build_ok
                    && worker_self_clean
            } else if legacy {
                // Old Listener::close() blindly unlinked the replacement path.
                !preserved
                    && !socket_still_replacement
                    && build_ok
                    && worker_self_clean
                    && supervisor_clean
            } else {
                preserved
                    && socket_still_replacement
                    && log_not_unlinked
                    && build_ok
                    && worker_self_clean
                    && supervisor_clean
                    && (scenario != "replace-socket" || replacement_connect_ok)
            };
            let socket_gone = !socket_after_build;
            println!(
                "LISTENER_CLOSE scenario={scenario} pass={pass} expectation={expectation} worker_pid={worker_pid} build_ok={build_ok} socket_gone={socket_gone} replacement_preserved={preserved} socket_still_replacement={socket_still_replacement} log_not_unlinked={log_not_unlinked} replacement_connect_ok={replacement_connect_ok} status={} worker_self_clean={worker_self_clean} temp_clean={temp_clean} token_left={left:?} socket_post={socket_post} temp_post={temp_post} supervisor_clean={supervisor_clean}",
                status_text(&status)
            );
            println!("LOG {scenario} tail={}", log_tail(&case.launched.log_text(), 4));
            if !pass {
                return err(format!(
                    "listener-close scenario {scenario} failed (legacy={legacy}): preserved={preserved} log_not_unlinked={log_not_unlinked} build_ok={build_ok} status={}",
                    status_text(&status)
                ));
            }
            Ok(())
        })();
        let _ = fs::remove_file(&backup);
        if let Err(error) = outcome {
            case.fail_cleanup(&case_name, &error);
            failures.push(scenario.to_string());
        }
    }

    println!("LISTENER_CLOSE_RESULT failures={failures:?}");
    if failures.is_empty() {
        println!("LISTENER_CLOSE_OK expectation={expectation}");
        Ok(())
    } else {
        err(format!("listener-close failures: {failures:?}"))
    }
}

pub(super) fn backpressure_bounded_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, limits, name, filter_text] = args else {
        return err(
            "usage: backpressure-bounded <worker> <instdir> <fixture-dir> <workdir> <limits> <name> <filter>",
        );
    };
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    let variant = Variant { supervisor: true };
    let filter_spec = parse_filter(filter_text)?;
    enter_supervisor_if(variant)?;
    let runtime = runtime_mounts(workdir, worker, instdir, &[])?;
    let kernel_id = fs::read_to_string(instdir.join("program/ely-kernel-id"))?
        .trim()
        .to_string();
    let case_name = format!("{name}-bounded");
    let mut case = launch_hardened(
        workdir,
        &case_name,
        worker,
        instdir,
        fixture_dir,
        &runtime,
        limits,
        filter_spec,
    )?;
    if !case.ready_ok() {
        let status = case.launched.wait_exit(Duration::from_secs(10));
        case.log_tail(&case_name, 6);
        case.cleanup(&case_name);
        return err(format!(
            "queue case did not listen; exit={:?}",
            status.map(|s| status_text(&s))
        ));
    }
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id)?;
        verify_worker(&case, filter_spec, &format!("queue case={case_name}"))?;
        case.build_id()?;
        let pid = find_worker_pid(&case).ok_or_else(|| io::Error::other("worker pid missing"))?;
        let rss_before = rss_kb(pid).unwrap_or(0);
        let mut rss_peak = rss_before;
        let payload = payload_text(0, 0, &"B".repeat(4096));
        let count = 2048usize;
        let mut sent = 0usize;
        let mut send_error = None;
        let began = Instant::now();
        {
            let conn = case.conn.as_mut().expect("connected");
            conn.stream.set_write_timeout(Some(Duration::from_secs(10)))?;
            for i in 1..=count {
                match write_frame(&mut conn.stream, T_POST_TEXT, i as u64, &payload) {
                    Ok(()) => {
                        sent += 1;
                        if i % 32 == 0
                            && let Some(rss) = rss_kb(pid)
                        {
                            rss_peak = rss_peak.max(rss);
                        }
                    }
                    Err(error) => {
                        send_error = Some(format!("{:?}:{error}", error.kind()));
                        break;
                    }
                }
            }
        }
        let send_ms = began.elapsed().as_millis();
        if let Some(rss) = rss_kb(pid) {
            rss_peak = rss_peak.max(rss);
        }
        let _ = case.conn.take();
        let status = case.launched.wait_exit(Duration::from_secs(20))?;
        let log = case.launched.log_text();
        let overflow_line = log
            .lines()
            .find(|line| line.contains("inbound queue over limit"))
            .unwrap_or("")
            .to_string();
        let overflow_log = !overflow_line.is_empty();
        let (left, socket, temp) = case.cleanup(&case_name);
        let rss_delta_peak_kb = rss_peak as i64 - rss_before as i64;
        let worker_clean = left.is_empty() && !socket && !temp;
        let pass = sent < count
            && send_error.is_some()
            && overflow_log
            && status.code() == Some(1)
            && worker_clean;
        println!(
            "BACKPRESSURE_BOUNDED count={count} sent={sent} bytes_payload={} elapsed_ms={send_ms} send_error={send_error:?} overflow_log={overflow_log} overflow_line={overflow_line:?} status={} token_left={left:?} socket={socket} temp={temp} rss_before_kb={rss_before} rss_peak_kb={rss_peak} rss_delta_peak_kb={rss_delta_peak_kb}",
            payload.len(),
            status_text(&status)
        );
        println!("LOG queue tail={}", log_tail(&log, 8));
        if !pass {
            return err(format!(
                "bounded queue expectation failed: sent={sent}/{count} send_error={send_error:?} overflow_log={overflow_log} status={} clean={worker_clean}",
                status_text(&status)
            ));
        }
        println!("QUEUE_BOUNDED_OK case={case_name}");
        Ok(())
    })();
    if let Err(error) = outcome {
        case.fail_cleanup(&case_name, &error);
        return Err(error);
    }
    Ok(())
}
