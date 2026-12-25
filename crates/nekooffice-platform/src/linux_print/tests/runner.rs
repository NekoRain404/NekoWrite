use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use nekooffice_storage::selected_file::CancelFlag;

use super::*;
use crate::linux_print::args::lp_arguments;
use crate::print_service::{LP_SUBMIT_TIMEOUT, MAX_LP_OUTPUT_BYTES};

static SCRIPT_SERIAL: AtomicU64 = AtomicU64::new(0);

fn script(base: &Path, tag: &str, body: &str) -> PathBuf {
    let serial = SCRIPT_SERIAL.fetch_add(1, Ordering::SeqCst);
    let path = base.join(format!("{tag}-{serial}.sh"));
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn invoke(path: &Path, timeout: Duration) -> LpInvocation {
    LpInvocation::new(
        path.to_path_buf(),
        Some("job title".to_owned()),
        Some("Printer".to_owned()),
        timeout,
    )
}

fn sh_runner() -> SystemLpCommandRunner {
    SystemLpCommandRunner::with_program_for_test(PathBuf::from("/bin/sh"))
}

fn script_invocation(path: &Path, timeout: Duration) -> LpInvocation {
    LpInvocation::new(path.to_path_buf(), None, None, timeout)
}

fn run(runner: &SystemLpCommandRunner, invocation: &LpInvocation) -> LpRunOutcome {
    runner.run(invocation, &CancelFlag::new())
}

#[test]
fn lp_arguments_fixed_order_omission_and_leading_dashes() {
    let all = LpInvocation::new(
        PathBuf::from("/tmp/two words.pdf"),
        Some("--title value".to_owned()),
        Some("-dash-printer".to_owned()),
        LP_SUBMIT_TIMEOUT,
    );
    assert_eq!(
        lp_arguments(&all),
        vec![
            OsString::from("-d"),
            OsString::from("-dash-printer"),
            OsString::from("-t"),
            OsString::from("--title value"),
            OsString::from("/tmp/two words.pdf"),
        ]
    );
    let path_only = LpInvocation::new(
        PathBuf::from("/tmp/plain.pdf"),
        None,
        None,
        LP_SUBMIT_TIMEOUT,
    );
    assert_eq!(
        lp_arguments(&path_only),
        vec![OsString::from("/tmp/plain.pdf")]
    );
    assert_eq!(all.timeout(), LP_SUBMIT_TIMEOUT);
}

#[test]
fn system_runner_spawn_failure_exit_signal_and_environment() {
    let dir = TestDir::new("runner-basic");
    let base = dir.path();
    let missing = SystemLpCommandRunner::with_program_for_test(base.join("missing"));
    assert_eq!(
        run(
            &missing,
            &invoke(&base.join("x.pdf"), Duration::from_secs(1))
        ),
        LpRunOutcome::SpawnFailed { unavailable: true }
    );
    if crate::linux_print::temp_base::current_euid() != 0 {
        let no_exec = script(base, "no-exec", "exit 0");
        fs::set_permissions(&no_exec, fs::Permissions::from_mode(0o600)).unwrap();
        let runner = SystemLpCommandRunner::with_program_for_test(no_exec);
        assert_eq!(
            run(
                &runner,
                &invoke(&base.join("x.pdf"), Duration::from_secs(1))
            ),
            LpRunOutcome::SpawnFailed { unavailable: false }
        );
    }
    let ok = script(
        base,
        "ok",
        r#"printf '%s\n' "$LC_ALL|$LANG|${CUPS_SERVER-unset}" > "$0.side"
/usr/bin/readlink /proc/self/fd/0 > "$0.stdin" 2>/dev/null || true
printf 'request id is Job-7 (1 file(s))\n'
exit 0"#,
    );
    let outcome = run(
        &sh_runner(),
        &script_invocation(&ok, Duration::from_secs(1)),
    );
    match outcome {
        LpRunOutcome::Exited {
            status,
            stdout,
            stdout_truncated,
            stderr_truncated,
        } => {
            assert_eq!(status, LpExitStatus::Exited(0));
            assert_eq!(stdout, b"request id is Job-7 (1 file(s))\n");
            assert!(!stdout_truncated && !stderr_truncated);
        }
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(
        fs::read_to_string(ok.with_extension("sh.side")).unwrap(),
        "C|C|unset\n"
    );
    assert!(
        fs::read_to_string(ok.with_extension("sh.stdin"))
            .unwrap()
            .contains("/dev/null")
    );
    let nonzero = script(base, "nonzero", "exit 7");
    assert_eq!(
        run(
            &sh_runner(),
            &script_invocation(&nonzero, Duration::from_secs(1))
        ),
        LpRunOutcome::Exited {
            status: LpExitStatus::Exited(7),
            stdout: Vec::new(),
            stdout_truncated: false,
            stderr_truncated: false,
        }
    );
    let signaled = script(base, "signaled", "kill -TERM $$; exit 0");
    match run(
        &sh_runner(),
        &script_invocation(&signaled, Duration::from_secs(1)),
    ) {
        LpRunOutcome::Exited {
            status: LpExitStatus::Signaled(signal),
            ..
        } => assert_eq!(signal, 15),
        other => panic!("unexpected signal outcome {other:?}"),
    }
}

#[test]
fn system_runner_timeout_kills_and_reaps() {
    let dir = TestDir::new("runner-timeout");
    let base = dir.path();
    let sleeper = script(
        base,
        "sleeper",
        r#"printf '%s\n' "$$" > "$0.pid"
exec /usr/bin/sleep 30"#,
    );
    let started = Instant::now();
    let outcome = run(
        &sh_runner(),
        &script_invocation(&sleeper, Duration::from_millis(150)),
    );
    assert_eq!(outcome, LpRunOutcome::TimedOut);
    assert!(started.elapsed() < Duration::from_secs(3));
    let pid = fs::read_to_string(sleeper.with_extension("sh.pid")).unwrap();
    assert!(!Path::new(&format!("/proc/{}", pid.trim())).exists());
}

#[test]
fn system_runner_cancel_before_and_after_start() {
    let dir = TestDir::new("runner-cancel");
    let base = dir.path();
    let before = CancelFlag::new();
    before.cancel();
    let script_path = script(base, "cancel-before", "exit 0");
    assert_eq!(
        SystemLpCommandRunner::with_program_for_test(script_path.clone()).run(
            &invoke(&base.join("x.pdf"), Duration::from_secs(1)),
            &before
        ),
        LpRunOutcome::CancelledBeforeStart
    );
    assert!(!script_path.with_extension("sh.pid").exists());

    let sleeper = script(
        base,
        "cancel-after",
        r#"printf '%s\n' "$$" > "$0.pid"
exec /usr/bin/sleep 30"#,
    );
    let cancel = CancelFlag::new();
    let cancel_for_thread = cancel.clone();
    let runner = sh_runner();
    let invocation = script_invocation(&sleeper, Duration::from_secs(5));
    let handle = thread::spawn(move || runner.run(&invocation, &cancel_for_thread));
    let pid_file = sleeper.with_extension("sh.pid");
    let wait_until = Instant::now() + Duration::from_secs(3);
    while !pid_file.exists() && Instant::now() < wait_until {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(pid_file.exists());
    cancel.cancel();
    assert_eq!(handle.join().unwrap(), LpRunOutcome::CancelledAfterStart);
    let pid = fs::read_to_string(pid_file).unwrap();
    assert!(!Path::new(&format!("/proc/{}", pid.trim())).exists());
}

#[test]
fn system_runner_truncates_continuous_stdout_and_stderr() {
    let dir = TestDir::new("runner-drain");
    let base = dir.path();
    let writer = script(
        base,
        "writer",
        r#"/usr/bin/dd if=/dev/zero bs=1024 count=1024 2>/dev/null
/usr/bin/dd if=/dev/zero bs=1024 count=1024 >&2
exit 0"#,
    );
    let started = Instant::now();
    match run(
        &sh_runner(),
        &script_invocation(&writer, Duration::from_secs(3)),
    ) {
        LpRunOutcome::Exited {
            status,
            stdout,
            stdout_truncated,
            stderr_truncated,
        } => {
            assert_eq!(status, LpExitStatus::Exited(0));
            assert_eq!(stdout.len(), MAX_LP_OUTPUT_BYTES);
            assert!(stdout_truncated && stderr_truncated);
        }
        other => panic!("unexpected {other:?}"),
    }
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn system_runner_descendant_held_pipes_do_not_hang() {
    let dir = TestDir::new("runner-descendant");
    let base = dir.path();
    let script_path = script(
        base,
        "descendant",
        r#"(/usr/bin/sleep 30) &
printf '%s\n' "$!" > "$0.desc"
printf 'request id is X-1 (1 file(s))\n'
exit 0"#,
    );
    let started = Instant::now();
    let outcome = run(
        &sh_runner(),
        &script_invocation(&script_path, Duration::from_secs(2)),
    );
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(matches!(outcome, LpRunOutcome::Exited { .. }));
    let descendant = fs::read_to_string(script_path.with_extension("sh.desc")).unwrap();
    let descendant = descendant.trim().to_owned();
    let _ = std::process::Command::new("kill")
        .arg("-KILL")
        .arg(&descendant)
        .status();
}

#[test]
fn system_runner_timeout_with_descendant_pipes_does_not_hang() {
    let dir = TestDir::new("runner-timeout-descendant");
    let base = dir.path();
    let script_path = script(
        base,
        "timeout-descendant",
        r#"(/usr/bin/sleep 30) &
printf '%s\n' "$!" > "$0.desc"
/usr/bin/sleep 30"#,
    );
    let started = Instant::now();
    let outcome = run(
        &sh_runner(),
        &script_invocation(&script_path, Duration::from_millis(150)),
    );
    assert_eq!(outcome, LpRunOutcome::TimedOut);
    assert!(started.elapsed() < Duration::from_secs(2));
    let descendant = fs::read_to_string(script_path.with_extension("sh.desc")).unwrap();
    let _ = std::process::Command::new("kill")
        .arg("-KILL")
        .arg(descendant.trim())
        .status();
}

#[test]
fn system_runner_real_spawn_keeps_title_and_printer_as_separate_argv() {
    let dir = TestDir::new("runner-argv");
    let base = dir.path();
    let script_path = script(
        base,
        "argv",
        r#"for a in "$@"; do printf '%s\n' "$a" >> "$0.args"; done
exit 0"#,
    );
    let pdf = base.join("two words.pdf");
    let invocation = LpInvocation::new(
        pdf.clone(),
        Some("-leading  two  spaces".to_owned()),
        Some("two  spaced".to_owned()),
        Duration::from_secs(1),
    );
    let runner = SystemLpCommandRunner::with_program_for_test(script_path.clone());
    let sidecar = script_path.with_extension("sh.args");
    let mut outcome = LpRunOutcome::SpawnFailed { unavailable: false };
    for _ in 0..5 {
        let _ = fs::remove_file(&sidecar);
        outcome = run(&runner, &invocation);
        if !matches!(outcome, LpRunOutcome::SpawnFailed { unavailable: false }) {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(matches!(
        outcome,
        LpRunOutcome::Exited {
            status: LpExitStatus::Exited(0),
            ..
        }
    ));
    let lines: Vec<String> = fs::read_to_string(sidecar)
        .unwrap()
        .lines()
        .map(ToOwned::to_owned)
        .collect();
    assert_eq!(
        lines,
        vec![
            "-d".to_owned(),
            "two  spaced".to_owned(),
            "-t".to_owned(),
            "-leading  two  spaces".to_owned(),
            pdf.to_string_lossy().into_owned(),
        ]
    );
}

#[test]
fn system_runner_infinite_writer_timeout_does_not_hang() {
    let dir = TestDir::new("runner-infinite-timeout");
    let base = dir.path();
    let writer = script(base, "infinite", "exec /usr/bin/yes x");
    let started = Instant::now();
    let outcome = run(
        &sh_runner(),
        &script_invocation(&writer, Duration::from_millis(150)),
    );
    assert_eq!(outcome, LpRunOutcome::TimedOut);
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn system_runner_infinite_writer_cancel_does_not_hang() {
    let dir = TestDir::new("runner-infinite-cancel");
    let base = dir.path();
    let writer = script(
        base,
        "infinite-cancel",
        r#"printf '%s
' "$$" > "$0.pid"
exec /usr/bin/yes x"#,
    );
    let cancel = CancelFlag::new();
    let cancel_thread = cancel.clone();
    let invocation = script_invocation(&writer, Duration::from_secs(5));
    let handle = thread::spawn(move || sh_runner().run(&invocation, &cancel_thread));
    let pid_file = writer.with_extension("sh.pid");
    let wait_until = Instant::now() + Duration::from_secs(2);
    while !pid_file.exists() && Instant::now() < wait_until {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(pid_file.exists());
    let started = Instant::now();
    cancel.cancel();
    assert_eq!(handle.join().unwrap(), LpRunOutcome::CancelledAfterStart);
    assert!(started.elapsed() < Duration::from_secs(2));
    let pid = fs::read_to_string(pid_file).unwrap();
    assert!(!Path::new(&format!("/proc/{}", pid.trim())).exists());
}

#[test]
fn system_runner_descendant_continuous_writers_do_not_hang() {
    let dir = TestDir::new("runner-descendant-continuous");
    let base = dir.path();
    let writer = script(
        base,
        "descendant-continuous",
        r#"(/usr/bin/yes x) &
printf '%s
' "$!" > "$0.outpid"
(/usr/bin/yes x >&2) &
printf '%s
' "$!" > "$0.errpid"
exit 0"#,
    );
    let started = Instant::now();
    let outcome = run(
        &sh_runner(),
        &script_invocation(&writer, Duration::from_secs(2)),
    );
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(matches!(outcome, LpRunOutcome::Exited { .. }));
    for suffix in ["sh.outpid", "sh.errpid"] {
        let pid = fs::read_to_string(writer.with_extension(suffix)).unwrap();
        let _ = std::process::Command::new("kill")
            .arg("-KILL")
            .arg(pid.trim())
            .stderr(std::process::Stdio::null())
            .status();
    }
}
