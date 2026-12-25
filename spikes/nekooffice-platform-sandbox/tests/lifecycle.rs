//! Grant, revocation, cancel/tree, timeout, stale identity and claim safety.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::command::FixtureCase;
use crate::profile::Profile;
use crate::supervision::read_pgrp;
use crate::{
    ClaimError, Grant, HostTools, Isolation, LaunchError, StopOutcome, StopReason, WaitOutcome,
};

use super::support::{
    Case, assert_group_gone, assert_no_case_processes, kill_group, launch, launch_with_tools,
    line_value, pgrp_members, read_output, spawn_dummy_group, wait_for_report,
};

fn cmdline_has(pid: u32, needle: &[u8]) -> bool {
    fs::read(format!("/proc/{pid}/cmdline"))
        .map(|bytes| bytes.split(|byte| *byte == 0).any(|arg| arg == needle))
        .unwrap_or(false)
}

fn proc_ppid(pid: u32) -> Option<u32> {
    let content = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let close = content.rfind(')')?;
    let mut fields = content[close + 1..].split_whitespace();
    let _state = fields.next()?;
    fields.next()?.parse().ok()
}

pub(crate) fn grant(profile: Profile) {
    let case = Case::new();
    let paths = case.paths(profile, 0);
    assert!(matches!(
        launch_with_tools(
            &case,
            &HostTools::system(),
            profile,
            FixtureCase::Probe,
            0,
            None
        ),
        Err(LaunchError::Unauthorized)
    ));
    let revoked = Grant::issue();
    revoked.revoke();
    assert!(matches!(
        launch_with_tools(
            &case,
            &HostTools::system(),
            profile,
            FixtureCase::Probe,
            0,
            Some(&revoked)
        ),
        Err(LaunchError::Unauthorized)
    ));
    let expired = Grant::issue_for(Duration::ZERO);
    std::thread::sleep(Duration::from_millis(2));
    assert!(matches!(
        launch_with_tools(
            &case,
            &HostTools::system(),
            profile,
            FixtureCase::Probe,
            0,
            Some(&expired)
        ),
        Err(LaunchError::Unauthorized)
    ));
    assert!(
        case.output_dir()
            .read_dir()
            .expect("output")
            .next()
            .is_none()
    );

    let grant = Grant::issue();
    for field in ["bwrap", "kill", "prlimit", "ldd"] {
        let mut tools = HostTools::system();
        let missing = case.root.join(format!("missing-{field}"));
        match field {
            "bwrap" => tools.bwrap = missing,
            "kill" => tools.kill = missing,
            "prlimit" => tools.prlimit = missing,
            _ => tools.ldd = missing,
        }
        let error = launch_with_tools(&case, &tools, profile, FixtureCase::Probe, 0, Some(&grant))
            .expect_err("missing host tool must fail");
        assert!(
            matches!(error, LaunchError::IsolationUnavailable(_)),
            "{error:?}"
        );
    }
    let noexec = case.root.join("bwrap-noexec");
    fs::write(&noexec, b"not executable").expect("write noexec");
    let mut permissions = fs::metadata(&noexec).expect("metadata").permissions();
    permissions.set_mode(0o644);
    fs::set_permissions(&noexec, permissions).expect("chmod");
    let mut tools = HostTools::system();
    tools.bwrap = noexec;
    assert!(matches!(
        launch_with_tools(&case, &tools, profile, FixtureCase::Probe, 0, Some(&grant)),
        Err(LaunchError::IsolationUnavailable(_))
    ));
    let mut tools = HostTools::system();
    tools.bwrap = PathBuf::from("/usr/bin/true");
    assert!(matches!(
        launch_with_tools(&case, &tools, profile, FixtureCase::Probe, 0, Some(&grant)),
        Err(LaunchError::IsolationUnavailable(_))
    ));
    assert!(matches!(
        crate::launch_fixture(
            &HostTools::system(),
            Isolation::None,
            profile,
            &paths,
            FixtureCase::Probe,
            Some(&grant)
        ),
        Err(LaunchError::IsolationUnavailable(_))
    ));
    assert!(
        case.output_dir()
            .read_dir()
            .expect("output")
            .next()
            .is_none()
    );

    let nonempty = Case::new();
    fs::write(nonempty.output_path(), b"preexisting").expect("preexisting result");
    assert!(matches!(
        launch_with_tools(
            &nonempty,
            &HostTools::system(),
            profile,
            FixtureCase::Probe,
            0,
            Some(&grant)
        ),
        Err(LaunchError::InvalidPaths(_))
    ));
    let symlink_case = Case::new();
    let link = symlink_case.root.join("input-link");
    std::os::unix::fs::symlink(symlink_case.root.join("input"), &link).expect("symlink");
    let mut paths = symlink_case.paths(profile, 0);
    paths.input_dir = link;
    assert!(matches!(
        crate::launch_fixture(
            &HostTools::system(),
            Isolation::Bubblewrap,
            profile,
            &paths,
            FixtureCase::Probe,
            Some(&grant)
        ),
        Err(LaunchError::InvalidPaths(_))
    ));
    let mut paths = symlink_case.paths(profile, 0);
    paths.input_dir = symlink_case.root.join("input/../input");
    assert!(matches!(
        crate::launch_fixture(
            &HostTools::system(),
            Isolation::Bubblewrap,
            profile,
            &paths,
            FixtureCase::Probe,
            Some(&grant)
        ),
        Err(LaunchError::InvalidPaths(_))
    ));
    let nested = Case::new();
    let nested_output = nested.root.join("input/child-output");
    fs::create_dir(&nested_output).expect("nested output");
    let mut paths = nested.paths(profile, 0);
    paths.output_dir = nested_output;
    assert!(matches!(
        crate::launch_fixture(
            &HostTools::system(),
            Isolation::Bubblewrap,
            profile,
            &paths,
            FixtureCase::Probe,
            Some(&grant)
        ),
        Err(LaunchError::InvalidPaths(_))
    ));
    let mut paths = case.paths(profile, 0);
    paths.fixture = PathBuf::from("/usr/bin/true");
    assert!(matches!(
        crate::launch_fixture(
            &HostTools::system(),
            Isolation::Bubblewrap,
            profile,
            &paths,
            FixtureCase::Probe,
            Some(&grant)
        ),
        Err(LaunchError::InvalidPaths(_))
    ));
    let mut paths = case.paths(profile, 0);
    paths.case_token = "bad token".to_owned();
    assert!(matches!(
        crate::launch_fixture(
            &HostTools::system(),
            Isolation::Bubblewrap,
            profile,
            &paths,
            FixtureCase::Probe,
            Some(&grant)
        ),
        Err(LaunchError::InvalidPaths(_))
    ));
    let mut paths = case.paths(profile, 0);
    paths.port = 1;
    assert!(matches!(
        crate::launch_fixture(
            &HostTools::system(),
            Isolation::Bubblewrap,
            profile,
            &paths,
            FixtureCase::Probe,
            Some(&grant)
        ),
        Err(LaunchError::InvalidPaths(_))
    ));
    let mut paths = case.paths(profile, 0);
    paths.port = 0;
    assert!(matches!(
        crate::launch_fixture(
            &HostTools::system(),
            Isolation::Bubblewrap,
            profile,
            &paths,
            FixtureCase::Network,
            Some(&grant)
        ),
        Err(LaunchError::InvalidPaths(_))
    ));
    if profile.bundle {
        case.prepare_bundle();
    }
    let input_secret = case.root.join("input/host-secret.txt");
    fs::write(&input_secret, b"overlap").expect("input secret");
    let mut paths = case.paths(profile, 0);
    paths.host_secret = input_secret;
    assert!(matches!(
        crate::launch_fixture(
            &HostTools::system(),
            Isolation::Bubblewrap,
            profile,
            &paths,
            FixtureCase::Probe,
            Some(&grant)
        ),
        Err(LaunchError::InvalidPaths(_))
    ));
    let mut paths = case.paths(profile, 0);
    paths.host_probe = case.root.join("input/input.txt");
    assert!(matches!(
        crate::launch_fixture(
            &HostTools::system(),
            Isolation::Bubblewrap,
            profile,
            &paths,
            FixtureCase::Probe,
            Some(&grant)
        ),
        Err(LaunchError::InvalidPaths(_))
    ));
    let mut paths = case.paths(profile, 0);
    paths.host_probe = paths.fixture.clone();
    assert!(matches!(
        crate::launch_fixture(
            &HostTools::system(),
            Isolation::Bubblewrap,
            profile,
            &paths,
            FixtureCase::Probe,
            Some(&grant)
        ),
        Err(LaunchError::InvalidPaths(_))
    ));
    if profile.bundle {
        let bundle_secret = case.root.join("bundle/host-secret.txt");
        fs::write(&bundle_secret, b"overlap").expect("bundle secret");
        let mut paths = case.paths(profile, 0);
        paths.host_secret = bundle_secret;
        assert!(matches!(
            crate::launch_fixture(
                &HostTools::system(),
                Isolation::Bubblewrap,
                profile,
                &paths,
                FixtureCase::Probe,
                Some(&grant)
            ),
            Err(LaunchError::InvalidPaths(_))
        ));
    }
}

pub(crate) fn revoke_ttl(profile: Profile) {
    let case = Case::new();
    let grant = Grant::issue();
    let mut job = launch(&case, profile, FixtureCase::Linger, 0, &grant);
    wait_for_report(&case.output_path(), "started=1", Duration::from_secs(3));
    let pgid = job.pgid().expect("pgid");
    match job.revoke(&grant, Duration::from_millis(400)) {
        StopOutcome::Confirmed {
            reason: StopReason::Revoked,
            ..
        } => {}
        other => panic!("unexpected revoke outcome: {other:?}"),
    }
    assert_group_gone(pgid);
    assert!(matches!(job.claim_result(), Err(ClaimError::Revoked)));
    assert_no_case_processes(&case.token);

    let success_case = Case::new();
    let success_grant = Grant::issue();
    let mut success_job = launch(
        &success_case,
        profile,
        FixtureCase::Probe,
        0,
        &success_grant,
    );
    let status = match success_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("probe did not exit: {other:?}"),
    };
    assert!(status.success());
    assert!(success_job.claim_result().is_ok());
    success_grant.revoke();
    assert!(matches!(
        success_job.claim_result(),
        Err(ClaimError::Revoked)
    ));

    let ttl_case = Case::new();
    let ttl_grant = Grant::issue_for(Duration::from_secs(2));
    let mut ttl_job = launch(&ttl_case, profile, FixtureCase::Probe, 0, &ttl_grant);
    let status = match ttl_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("probe did not exit: {other:?}"),
    };
    assert!(status.success());
    assert!(ttl_job.claim_result().is_ok());
    let deadline = Instant::now() + Duration::from_secs(4);
    while ttl_grant.is_active() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!ttl_grant.is_active(), "grant did not expire");
    assert!(matches!(ttl_job.claim_result(), Err(ClaimError::Expired)));
}

pub(crate) fn cancel_tree(profile: Profile) {
    let case = Case::new();
    let grant = Grant::issue();
    let mut job = launch(&case, profile, FixtureCase::Descendants, 0, &grant);
    wait_for_report(&case.output_path(), "started=1", Duration::from_secs(3));
    let tree_path = case.output_dir().join("escaped-tree");
    wait_for_report(&tree_path, "child=", Duration::from_secs(3));
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut pids = Vec::new();
    while pids.len() < 4 {
        pids = crate::scan_case_processes(&case.token).expect("scan case tree");
        assert!(
            Instant::now() < deadline,
            "three-level tree not visible: {pids:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let escaped_host = pids
        .iter()
        .copied()
        .find(|pid| cmdline_has(*pid, b"grandchild"))
        .expect("escaped child host pid");
    let grandchild_host = pids
        .iter()
        .copied()
        .find(|pid| cmdline_has(*pid, b"linger") && proc_ppid(*pid) == Some(escaped_host))
        .expect("grandchild host pid under escaped child");
    let pgid = job.pgid().expect("pgid");
    assert_ne!(escaped_host, pgid, "escaped child must use its own group");
    assert_eq!(read_pgrp(escaped_host), Some(escaped_host));
    assert_eq!(
        read_pgrp(grandchild_host),
        Some(escaped_host),
        "grandchild must stay in escaped child's group"
    );
    match job.cancel(Duration::from_millis(500)) {
        StopOutcome::Confirmed {
            reason: StopReason::Cancelled,
            ..
        } => {}
        other => panic!("unexpected cancel outcome: {other:?}"),
    }
    assert_group_gone(pgid);
    assert_group_gone(escaped_host);
    assert_no_case_processes(&case.token);
    assert!(matches!(
        job.claim_result(),
        Err(ClaimError::Stopped(StopReason::Cancelled))
    ));

    let linger_case = Case::new();
    let linger_grant = Grant::issue();
    let mut linger_job = launch(&linger_case, profile, FixtureCase::Linger, 0, &linger_grant);
    wait_for_report(
        &linger_case.output_path(),
        "started=1",
        Duration::from_secs(3),
    );
    let pgid = linger_job.pgid().expect("pgid");
    match linger_job.cancel(Duration::from_millis(400)) {
        StopOutcome::Confirmed {
            reason: StopReason::Cancelled,
            ..
        } => {}
        other => panic!("unexpected linger cancel: {other:?}"),
    }
    assert_group_gone(pgid);
    assert!(matches!(
        linger_job.claim_result(),
        Err(ClaimError::Stopped(StopReason::Cancelled))
    ));
    assert_no_case_processes(&linger_case.token);
}

pub(crate) fn timeout_exit(profile: Profile) {
    let case = Case::new();
    let grant = Grant::issue();
    let mut job = launch(&case, profile, FixtureCase::Linger, 0, &grant);
    wait_for_report(&case.output_path(), "started=1", Duration::from_secs(3));
    let pgid = job.pgid().expect("pgid");
    assert!(matches!(
        job.wait_for(Duration::from_millis(30)),
        WaitOutcome::TimedOut
    ));
    assert!(matches!(job.claim_result(), Err(ClaimError::Running)));
    match job.stop(StopReason::Timeout, Duration::from_millis(400)) {
        StopOutcome::Confirmed {
            reason: StopReason::Timeout,
            ..
        } => {}
        other => panic!("unexpected timeout stop: {other:?}"),
    }
    assert_group_gone(pgid);
    assert!(matches!(
        job.claim_result(),
        Err(ClaimError::Stopped(StopReason::Timeout))
    ));
    assert_no_case_processes(&case.token);

    let exit_case = Case::new();
    let exit_grant = Grant::issue();
    let mut exit_job = launch(&exit_case, profile, FixtureCase::Exit, 0, &exit_grant);
    let status = match exit_job.wait_for(Duration::from_secs(3)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("exit fixture did not exit: {other:?}"),
    };
    assert_eq!(status.code(), Some(7));
    assert!(matches!(exit_job.claim_result(), Err(ClaimError::Failed)));
}

pub(crate) fn stale_kill_failure(profile: Profile) {
    let case = Case::new();
    let grant = Grant::issue();
    let mut job = launch(&case, profile, FixtureCase::Linger, 0, &grant);
    wait_for_report(&case.output_path(), "started=1", Duration::from_secs(3));
    let pgid = job.pgid().expect("pgid");
    job.corrupt_starttime_for_test();
    assert!(matches!(
        job.stop(StopReason::Timeout, Duration::from_millis(120)),
        StopOutcome::Unconfirmed { .. }
    ));
    assert!(
        !pgrp_members(pgid).is_empty(),
        "stale starttime must not signal live group"
    );
    kill_group(pgid);
    let _ = job.wait_for(Duration::from_secs(2));
    assert_group_gone(pgid);
    assert!(matches!(job.claim_result(), Err(ClaimError::Unconfirmed)));

    let pgid_case = Case::new();
    let pgid_grant = Grant::issue();
    let mut pgid_job = launch(&pgid_case, profile, FixtureCase::Linger, 0, &pgid_grant);
    wait_for_report(
        &pgid_case.output_path(),
        "started=1",
        Duration::from_secs(3),
    );
    let pgid = pgid_job.pgid().expect("pgid");
    let mut dummy = spawn_dummy_group();
    let dummy_pid = dummy.id();
    let deadline = Instant::now() + Duration::from_secs(1);
    while crate::supervision::read_pgrp(dummy_pid) != Some(dummy_pid) {
        assert!(
            Instant::now() < deadline,
            "dummy did not become group leader"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    pgid_job.corrupt_pgid_for_test(dummy_pid);
    assert!(matches!(
        pgid_job.stop(StopReason::Timeout, Duration::from_millis(120)),
        StopOutcome::Unconfirmed { .. }
    ));
    let job_alive = !pgrp_members(pgid).is_empty();
    let dummy_alive = !pgrp_members(dummy_pid).is_empty();
    kill_group(pgid);
    kill_group(dummy_pid);
    let _ = dummy.wait();
    let _ = pgid_job.wait_for(Duration::from_secs(2));
    assert_group_gone(pgid);
    assert_group_gone(dummy_pid);
    assert!(job_alive && dummy_alive);
    assert!(matches!(
        pgid_job.claim_result(),
        Err(ClaimError::Unconfirmed)
    ));

    let kill_fail_case = Case::new();
    let mut tools = HostTools::system();
    tools.kill = PathBuf::from("/usr/bin/true");
    let kill_fail_grant = Grant::issue();
    let mut kill_fail_job = launch_with_tools(
        &kill_fail_case,
        &tools,
        profile,
        FixtureCase::Linger,
        0,
        Some(&kill_fail_grant),
    )
    .expect("launch with no-op kill");
    wait_for_report(
        &kill_fail_case.output_path(),
        "started=1",
        Duration::from_secs(3),
    );
    let pgid = kill_fail_job.pgid().expect("pgid");
    let started = Instant::now();
    let outcome = kill_fail_job.stop(StopReason::Timeout, Duration::from_millis(80));
    assert!(
        matches!(outcome, StopOutcome::Unconfirmed { .. }),
        "kill failure must not report Confirmed: {outcome:?}"
    );
    assert!(started.elapsed() >= Duration::from_millis(250));
    assert!(!pgrp_members(pgid).is_empty());
    kill_group(pgid);
    let _ = kill_fail_job.wait_for(Duration::from_secs(2));
    assert_group_gone(pgid);
    assert!(matches!(
        kill_fail_job.claim_result(),
        Err(ClaimError::Unconfirmed)
    ));

    let exited_case = Case::new();
    let (spy, log) = kill_spy(&exited_case);
    let mut tools = HostTools::system();
    tools.kill = spy;
    let exited_grant = Grant::issue();
    let mut exited_job = launch_with_tools(
        &exited_case,
        &tools,
        profile,
        FixtureCase::Linger,
        0,
        Some(&exited_grant),
    )
    .expect("launch with kill spy");
    wait_for_report(
        &exited_case.output_path(),
        "started=1",
        Duration::from_secs(3),
    );
    let pgid = exited_job.pgid().expect("pgid");
    kill_group(pgid);
    let _ = exited_job.wait_for(Duration::from_secs(2));
    match exited_job.stop(StopReason::Timeout, Duration::from_millis(50)) {
        StopOutcome::Confirmed { .. } => {}
        other => panic!("exited stop should confirm: {other:?}"),
    }
    assert!(
        !log.exists(),
        "exited process stop must not signal stale group"
    );
    assert!(matches!(
        exited_job.claim_result(),
        Err(ClaimError::Stopped(StopReason::Timeout))
    ));
}

fn kill_spy(case: &Case) -> (PathBuf, PathBuf) {
    let log = case.root.join("kill.log");
    let path = case.root.join("kill-spy.sh");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 0\n",
        log.display()
    );
    fs::write(&path, script).expect("write kill spy");
    let mut permissions = fs::metadata(&path).expect("metadata").permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&path, permissions).expect("chmod kill spy");
    (path, log)
}

pub(crate) fn parallel_late(profile: Profile) {
    let first_case = Case::new();
    let second_case = Case::new();
    let first_grant = Grant::issue();
    let second_grant = Grant::issue();
    let mut first_job = launch(&first_case, profile, FixtureCase::Linger, 0, &first_grant);
    let mut second_job = launch(&second_case, profile, FixtureCase::Probe, 0, &second_grant);
    wait_for_report(
        &first_case.output_path(),
        "started=1",
        Duration::from_secs(3),
    );
    let status = match second_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("second job did not exit: {other:?}"),
    };
    assert!(status.success());
    let second_path = second_job
        .claim_result()
        .expect("claim second")
        .to_path_buf();
    assert_eq!(second_path, second_case.output_path());
    assert_eq!(
        line_value(&read_output(&second_case), "token"),
        Some(second_case.token.as_str())
    );
    let first_pgid = first_job.pgid().expect("first pgid");
    match first_job.cancel(Duration::from_millis(400)) {
        StopOutcome::Confirmed {
            reason: StopReason::Cancelled,
            ..
        } => {}
        other => panic!("first cancel failed: {other:?}"),
    }
    assert_group_gone(first_pgid);
    assert_no_case_processes(&first_case.token);
    assert!(matches!(
        first_job.claim_result(),
        Err(ClaimError::Stopped(StopReason::Cancelled))
    ));
    assert_ne!(first_case.output_path(), second_path);
}
