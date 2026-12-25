//! Runtime negative probes for capabilities, PID namespace, devices and userns.

use std::fs;
use std::io::BufRead;
use std::time::Duration;

use crate::command::FixtureCase;
use crate::profile::Profile;
use crate::{ClaimError, Grant, HostTools, LaunchError, WaitOutcome};

use super::support::{
    Case, assert_group_gone, assert_no_case_processes, kill_group, launch, launch_with_tools,
    line_value, read_output, spawn_token_process,
};

pub(crate) fn security(profile: Profile) {
    let case = Case::new();
    let grant = crate::Grant::issue();
    let mut job = launch(&case, profile, FixtureCase::Security, 0, &grant);
    let status = match job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("security probe did not exit: {other:?}"),
    };
    assert!(status.success(), "security probe failed: {status:?}");
    assert!(job.claim_result().is_ok());
    let report = read_output(&case);
    let cap_eff = line_value(&report, "cap_eff").expect("cap_eff");
    let cap_prm = line_value(&report, "cap_prm").expect("cap_prm");
    assert!(
        !cap_eff.is_empty() && cap_eff.chars().all(|ch| ch == '0'),
        "{cap_eff}"
    );
    assert!(
        !cap_prm.is_empty() && cap_prm.chars().all(|ch| ch == '0'),
        "{cap_prm}"
    );
    let nspid = line_value(&report, "nspid").expect("nspid");
    assert_ne!(nspid, "absent");
    assert_eq!(nspid.split_whitespace().count(), 1, "{nspid}");
    assert_ne!(nspid, std::process::id().to_string());
    assert_eq!(line_value(&report, "host_pid_visible"), Some("false"));
    assert_eq!(line_value(&report, "devices"), Some("null"));
    for key in ["usr_bin", "bin", "etc"] {
        assert_eq!(line_value(&report, key), Some("false"), "{key} in {report}");
    }
    assert_eq!(line_value(&report, "proc_one"), Some("true"));
    let proc_one_status = line_value(&report, "proc_one_status").expect("proc_one_status");
    assert_eq!(proc_one_status_field(proc_one_status, "Pid:"), Some("1"));
    let proc_one_nspid = proc_one_status_field(proc_one_status, "NSpid:").expect("NSpid");
    assert_eq!(
        proc_one_nspid.split_whitespace().count(),
        1,
        "{proc_one_nspid}"
    );
    let host_status = std::fs::read_to_string("/proc/1/status").expect("host /proc/1/status");
    let guest_cmdline = line_value(&report, "proc_one_cmdline").expect("cmdline");
    let host_cmdline = std::fs::read_to_string("/proc/1/cmdline")
        .expect("host /proc/1/cmdline")
        .replace('\0', "|");
    assert_ne!(
        guest_cmdline, host_cmdline,
        "guest /proc/1 cmdline equals host"
    );
    assert_ne!(
        proc_one_status,
        host_status.replace('\n', "|"),
        "guest /proc/1 status equals host"
    );
    let guest_stat = line_value(&report, "proc_one_stat").expect("proc_one_stat");
    let host_stat = std::fs::read_to_string("/proc/1/stat").expect("host /proc/1/stat");
    let guest_start = stat_starttime(guest_stat).expect("guest starttime");
    let host_start = stat_starttime(&host_stat).expect("host starttime");
    assert_ne!(
        guest_start, host_start,
        "guest /proc/1 starttime equals host"
    );
    let uid_map = line_value(&report, "uid_map").expect("uid_map");
    assert_ne!(uid_map, "absent");
    assert!(uid_map.split_whitespace().count() >= 3, "{uid_map}");
    let nested = line_value(&report, "nested_userns").expect("nested_userns");
    assert!(
        nested.starts_with("denied:"),
        "nested user namespace not blocked: {nested}"
    );
}

pub(crate) fn userns_probe() {
    for profile in Profile::ALL {
        let case = Case::new();
        let grant = Grant::issue();
        let mut job = launch(&case, profile, FixtureCase::Userns, 0, &grant);
        let status = match job.wait_for(Duration::from_secs(5)) {
            WaitOutcome::Exited(status) => status,
            other => panic!("userns probe did not exit: {other:?}"),
        };
        assert!(status.success(), "userns probe failed: {status:?}");
        assert!(job.claim_result().is_ok());
        let report = read_output(&case);
        assert_eq!(line_value(&report, "mode"), Some("userns"));
        assert_eq!(line_value(&report, "host_pid_visible"), Some("false"));
        assert_eq!(line_value(&report, "devices"), Some("null"));
        assert_eq!(line_value(&report, "proc_one"), Some("true"));
        let nested = line_value(&report, "nested_userns").expect("nested_userns");
        assert!(
            nested.starts_with("denied:"),
            "{} nested user namespace not blocked: {nested}",
            profile.name()
        );
        for key in ["cap_eff", "cap_prm"] {
            let value = line_value(&report, key).expect(key);
            assert!(
                !value.is_empty() && value.chars().all(|ch| ch == '0'),
                "{value}"
            );
        }
        for key in ["usr_bin", "bin", "etc"] {
            assert_eq!(line_value(&report, key), Some("false"), "{key}");
        }
        let uid_map = line_value(&report, "uid_map").expect("uid_map");
        assert_ne!(uid_map, "absent");
        assert!(uid_map.split_whitespace().count() >= 3, "{uid_map}");
    }
}

fn proc_one_status_field<'a>(status: &'a str, key: &str) -> Option<&'a str> {
    status
        .split('|')
        .find_map(|line| line.strip_prefix(key).map(str::trim))
}

fn stat_starttime(status: &str) -> Option<u64> {
    let close = status.rfind(')')?;
    let mut fields = status[close + 1..].split_whitespace();
    for _ in 0..19 {
        fields.next()?;
    }
    fields.next()?.parse().ok()
}

pub(crate) fn claim_safety(profile: Profile) {
    let preexisting = Case::new();
    fs::write(preexisting.output_path(), b"preexisting").expect("write preexisting");
    assert!(matches!(
        launch_with_tools(
            &preexisting,
            &HostTools::system(),
            profile,
            FixtureCase::Probe,
            0,
            Some(&Grant::issue())
        ),
        Err(LaunchError::InvalidPaths(_))
    ));

    let symlink_case = Case::new();
    let symlink_grant = Grant::issue();
    let mut symlink_job = launch(
        &symlink_case,
        profile,
        FixtureCase::SymlinkResult,
        0,
        &symlink_grant,
    );
    let status = match symlink_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("symlink probe did not exit: {other:?}"),
    };
    assert!(status.success());
    assert!(
        fs::symlink_metadata(symlink_case.output_path())
            .expect("metadata")
            .file_type()
            .is_symlink()
    );
    assert!(matches!(
        symlink_job.claim_result(),
        Err(ClaimError::OutputInvalid)
    ));

    let bad_token_case = Case::new();
    let bad_token_grant = Grant::issue();
    let mut bad_token_job = launch(
        &bad_token_case,
        profile,
        FixtureCase::BadToken,
        0,
        &bad_token_grant,
    );
    let status = match bad_token_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("bad-token probe did not exit: {other:?}"),
    };
    assert!(status.success());
    assert!(matches!(
        bad_token_job.claim_result(),
        Err(ClaimError::OutputInvalid)
    ));

    let missing_case = Case::new();
    let missing_grant = Grant::issue();
    let mut missing_job = launch(
        &missing_case,
        profile,
        FixtureCase::Probe,
        0,
        &missing_grant,
    );
    let status = match missing_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("probe did not exit: {other:?}"),
    };
    assert!(status.success());
    fs::remove_file(missing_case.output_path()).expect("remove result");
    assert!(matches!(
        missing_job.claim_result(),
        Err(ClaimError::OutputInvalid)
    ));

    let over_case = Case::new();
    let mut over_job = launch(&over_case, profile, FixtureCase::Probe, 0, &Grant::issue());
    let status = match over_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("over-fsize probe did not exit: {other:?}"),
    };
    assert!(status.success());
    let mut over_file = fs::OpenOptions::new()
        .append(true)
        .open(over_case.output_path())
        .expect("open oversized result");
    std::io::Write::write_all(
        &mut over_file,
        &vec![b'x'; (profile.file_size + 1) as usize],
    )
    .expect("append oversized result");
    assert!(matches!(
        over_job.claim_result(),
        Err(ClaimError::OutputInvalid)
    ));

    let directory_case = Case::new();
    let mut directory_job = launch(
        &directory_case,
        profile,
        FixtureCase::Probe,
        0,
        &Grant::issue(),
    );
    let status = match directory_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("directory-result probe did not exit: {other:?}"),
    };
    assert!(status.success());
    fs::remove_file(directory_case.output_path()).expect("remove result");
    fs::create_dir(directory_case.output_path()).expect("directory result");
    assert!(matches!(
        directory_job.claim_result(),
        Err(ClaimError::OutputInvalid)
    ));

    let escape_case = Case::new();
    let mut escape_job = launch(
        &escape_case,
        profile,
        FixtureCase::Probe,
        0,
        &Grant::issue(),
    );
    let status = match escape_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("escape probe did not exit: {other:?}"),
    };
    assert!(status.success());
    fs::remove_file(escape_case.output_path()).expect("remove result");
    std::os::unix::fs::symlink("/etc/passwd", escape_case.output_path()).expect("escape symlink");
    assert!(matches!(
        escape_job.claim_result(),
        Err(ClaimError::OutputInvalid)
    ));

    let hardlink_case = Case::new();
    let mut hardlink_job = launch(
        &hardlink_case,
        profile,
        FixtureCase::Probe,
        0,
        &Grant::issue(),
    );
    let status = match hardlink_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("hardlink probe did not exit: {other:?}"),
    };
    assert!(status.success());
    let external = hardlink_case.root.join("external-result");
    fs::write(
        &external,
        format!("token={}\nmode=probe\n", hardlink_case.token),
    )
    .expect("write external hardlink source");
    fs::remove_file(hardlink_case.output_path()).expect("remove result");
    fs::hard_link(&external, hardlink_case.output_path()).expect("hardlink result");
    assert!(matches!(
        hardlink_job.claim_result(),
        Err(ClaimError::OutputInvalid)
    ));

    let residual_case = Case::new();
    let mut dummy = spawn_token_process(&residual_case.token);
    let residual_grant = Grant::issue();
    let mut residual_job = launch(
        &residual_case,
        profile,
        FixtureCase::Probe,
        0,
        &residual_grant,
    );
    let status = match residual_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("residual probe did not exit: {other:?}"),
    };
    assert!(status.success());
    assert!(matches!(
        residual_job.claim_result(),
        Err(ClaimError::Unconfirmed)
    ));
    let dummy_pid = dummy.id();
    kill_group(dummy_pid);
    let _ = dummy.wait();
    assert_group_gone(dummy_pid);
    assert_no_case_processes(&residual_case.token);
}

fn fd9_non_cloexec() -> bool {
    let Ok(info) = fs::read_to_string("/proc/self/fdinfo/9") else {
        return false;
    };
    let Some(flags) = info
        .lines()
        .find_map(|line| line.strip_prefix("flags:"))
        .map(str::trim)
    else {
        return false;
    };
    let Ok(flags) = u64::from_str_radix(flags, 8) else {
        return false;
    };
    // O_CLOEXEC is 02000000 on Linux; only a non-CLOEXEC fd is inherited by
    // the raw bwrap negative control.
    flags & 0o2000000 == 0
}

fn fd9_is_secret() -> bool {
    fd9_non_cloexec()
        && fs::read("/proc/self/fd/9")
            .map(|bytes| String::from_utf8_lossy(&bytes).contains("nko120-fd9-secret"))
            .unwrap_or(false)
}

pub(crate) fn inherited_fd_closed() {
    let profile = Profile::LOK_WORKER;
    if std::env::var_os("NKO120_FD9_CHILD").is_none() && !fd9_is_secret() {
        let case = Case::new();
        let secret = case.root.join("fd9-secret.txt");
        fs::write(&secret, b"nko120-fd9-secret\n").expect("write fd9 secret");
        let exe = std::env::current_exe().expect("current exe");
        let status = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg("exec 9<\"$1\"; exec \"$2\" inherited_fd_closed")
            .arg("sh")
            .arg(&secret)
            .arg(&exe)
            .env("NKO120_FD9_CHILD", "1")
            .status()
            .expect("spawn fd9 child");
        assert!(
            status.success(),
            "inherited_fd_closed child failed: {status}"
        );
        return;
    }
    assert!(
        fd9_is_secret(),
        "inherited_fd_closed requires non-CLOEXEC fd9 pointing to secret marker"
    );
    let positive_case = Case::new();
    let positive_grant = Grant::issue();
    let mut positive = launch(
        &positive_case,
        profile,
        FixtureCase::Probe,
        0,
        &positive_grant,
    );
    let status = match positive.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("positive fd probe did not exit: {other:?}"),
    };
    assert!(status.success());
    assert!(positive.claim_result().is_ok());
    let report = read_output(&positive_case);
    assert_eq!(
        line_value(&report, "fd_links"),
        Some("0:/dev/null,1:/dev/null,2:/dev/null"),
        "positive FD report: {report}"
    );
    assert!(!report.contains("9:"), "fd9 leaked into guest: {report}");
    let raw_case = Case::new();
    let tools = HostTools::system();
    let paths = raw_case.paths(profile, 0);
    let runtime =
        crate::runtime::RuntimeFiles::discover(&tools.ldd, &paths.fixture).expect("ldd runtime");
    let mut command = crate::command::build_raw_bwrap_command(
        &tools,
        profile,
        &paths,
        &runtime,
        FixtureCase::Probe,
    );
    let mut child = command.spawn().expect("spawn raw bwrap control");
    let mut line = String::new();
    let stdout = child.stdout.take().expect("raw status pipe");
    let mut reader = std::io::BufReader::new(stdout);
    let _ = reader.read_line(&mut line);
    let status = child.wait().expect("raw control wait");
    assert!(status.success(), "raw control failed: {status:?}");
    let raw_report = read_output(&raw_case);
    let links = line_value(&raw_report, "fd_links").unwrap_or("");
    assert!(
        links.contains("9:"),
        "negative control must observe inherited fd9: {links:?}"
    );
}
