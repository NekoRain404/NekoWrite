//! Deterministic prlimit/bwrap command construction and path validation.

use crate::profile::{Profile, checked_path, fixed_fixture_path, nested, validate_token};
use crate::runtime::RuntimeFiles;
use crate::{HostTools, LaunchError, LaunchPaths};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixtureCase {
    Probe,
    Security,
    Network,
    Limits,
    Alloc,
    Cpu,
    Fsize,
    Nofile,
    Descendants,
    Linger,
    Exit,
    SymlinkResult,
    BadToken,
    Userns,
    DecodeProbe,
}

impl FixtureCase {
    pub fn mode(self) -> &'static str {
        match self {
            Self::Probe => "probe",
            Self::Security => "security",
            Self::Network => "network",
            Self::Limits => "limits",
            Self::Alloc => "alloc",
            Self::Cpu => "cpu",
            Self::Fsize => "fsize",
            Self::Nofile => "nofile",
            Self::Descendants => "descendants",
            Self::Linger => "linger",
            Self::Exit => "exit",
            Self::SymlinkResult => "symlink-result",
            Self::BadToken => "bad-token",
            Self::Userns => "userns",
            Self::DecodeProbe => "decode-probe",
        }
    }

    pub fn uses_host_paths(self) -> bool {
        matches!(
            self,
            Self::Probe | Self::Security | Self::Userns | Self::DecodeProbe
        )
    }
}

// Only this FFI declaration and the fixture's `unshare` probe are unsafe in
// the spike. `close_range(..., CLOSE_RANGE_CLOEXEC)` runs after fork and before
// exec, marking every inherited fd >= 3 close-on-exec without closing Rust's
// own exec-error reporting pipe inside the pre_exec child.
unsafe extern "C" {
    fn close_range(first: u32, last: u32, flags: i32) -> i32;
}

const CLOSE_RANGE_CLOEXEC: i32 = 4;

pub(crate) fn validate_paths(
    profile: Profile,
    paths: &LaunchPaths,
    case: FixtureCase,
) -> Result<LaunchPaths, LaunchError> {
    validate_token(&paths.case_token)?;
    let expected_fixture = checked_path(&fixed_fixture_path()?, "expected_fixture")?;
    let fixture = checked_path(&paths.fixture, "fixture")?;
    if fixture != expected_fixture || !fixture.is_file() {
        return Err(LaunchError::InvalidPaths(
            "fixture must be the fixed fixture beside the test executable".into(),
        ));
    }
    let input_dir = checked_path(&paths.input_dir, "input_dir")?;
    if !input_dir.is_dir() || !input_dir.join("input.txt").is_file() {
        return Err(LaunchError::InvalidPaths(
            "input_dir must contain input.txt".into(),
        ));
    }
    let output_dir = checked_path(&paths.output_dir, "output_dir")?;
    if !output_dir.is_dir() {
        return Err(LaunchError::InvalidPaths(
            "output_dir must be a directory".into(),
        ));
    }
    let mut output_entries = fs::read_dir(&output_dir)
        .map_err(|error| LaunchError::InvalidPaths(format!("read output_dir: {error}")))?;
    if output_entries.next().is_some() {
        return Err(LaunchError::InvalidPaths(
            "output_dir must start empty".into(),
        ));
    }
    let bundle_dir = match (profile.bundle, &paths.bundle_dir) {
        (true, Some(path)) => {
            let bundle = checked_path(path, "bundle_dir")?;
            if !bundle.is_dir() || !bundle.join("manifest.txt").is_file() {
                return Err(LaunchError::InvalidPaths(
                    "bundle_dir must contain manifest.txt".into(),
                ));
            }
            Some(bundle)
        }
        (true, None) => {
            return Err(LaunchError::InvalidPaths(
                "TexWorker requires bundle_dir".into(),
            ));
        }
        (false, Some(_)) => {
            return Err(LaunchError::InvalidPaths(
                "only TexWorker may mount bundle_dir".into(),
            ));
        }
        (false, None) => None,
    };
    if nested(&input_dir, &output_dir) {
        return Err(LaunchError::InvalidPaths(
            "input_dir and output_dir must not be equal or nested".into(),
        ));
    }
    if let Some(bundle) = &bundle_dir
        && (nested(bundle, &input_dir) || nested(bundle, &output_dir))
    {
        return Err(LaunchError::InvalidPaths(
            "bundle_dir must not overlap input or output".into(),
        ));
    }
    if case.uses_host_paths() {
        let secret = checked_path(&paths.host_secret, "host_secret")?;
        let probe = checked_path(&paths.host_probe, "host_probe")?;
        if !secret.is_file() || !probe.is_file() {
            return Err(LaunchError::InvalidPaths(
                "host_secret and host_probe must be regular files".into(),
            ));
        }
        if nested(&secret, &output_dir) || nested(&probe, &output_dir) {
            return Err(LaunchError::InvalidPaths(
                "host secret/probe must not be inside output_dir".into(),
            ));
        }
        let forbidden = |path: &std::path::Path| nested(&secret, path) || nested(&probe, path);
        if forbidden(&input_dir)
            || forbidden(&output_dir)
            || forbidden(&fixture)
            || bundle_dir.as_ref().is_some_and(|bundle| forbidden(bundle))
        {
            return Err(LaunchError::InvalidPaths(
                "host secret/probe must not overlap input, output, bundle or fixture".into(),
            ));
        }
    }
    match (case, paths.port) {
        (FixtureCase::Network, 1..=u16::MAX) => {}
        (FixtureCase::Network, _) => {
            return Err(LaunchError::InvalidPaths(
                "network case requires a validated loopback port".into(),
            ));
        }
        (_, 0) => {}
        (_, _) => {
            return Err(LaunchError::InvalidPaths(
                "port must be 0 outside the network case".into(),
            ));
        }
    }
    if case == FixtureCase::Security && paths.host_pid == 0 {
        return Err(LaunchError::InvalidPaths(
            "security case requires a non-zero host PID".into(),
        ));
    }
    Ok(LaunchPaths {
        fixture,
        input_dir,
        output_dir,
        bundle_dir,
        case_token: paths.case_token.clone(),
        host_pid: paths.host_pid,
        host_secret: paths.host_secret.clone(),
        host_probe: paths.host_probe.clone(),
        port: paths.port,
    })
}

pub(crate) fn fixture_args(paths: &LaunchPaths, case: FixtureCase) -> Vec<String> {
    let (pid, secret, probe, port) = match case {
        FixtureCase::Probe | FixtureCase::DecodeProbe => (
            "-".to_owned(),
            paths.host_secret.display().to_string(),
            paths.host_probe.display().to_string(),
            "0".to_owned(),
        ),
        FixtureCase::Security | FixtureCase::Userns => (
            paths.host_pid.to_string(),
            paths.host_secret.display().to_string(),
            paths.host_probe.display().to_string(),
            "0".to_owned(),
        ),
        FixtureCase::Network => (
            "-".to_owned(),
            "-".to_owned(),
            "-".to_owned(),
            paths.port.to_string(),
        ),
        _ => (
            "-".to_owned(),
            "-".to_owned(),
            "-".to_owned(),
            "0".to_owned(),
        ),
    };
    vec![
        case.mode().to_owned(),
        paths.case_token.clone(),
        pid,
        secret,
        probe,
        port,
        "-".to_owned(),
    ]
}

pub(crate) fn bwrap_args(
    profile: Profile,
    paths: &LaunchPaths,
    runtime: &RuntimeFiles,
    case: FixtureCase,
) -> Vec<OsString> {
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
    for dir in runtime.guest_dirs() {
        args.push("--dir".into());
        args.push(dir.into_os_string());
    }
    for file in runtime.files() {
        args.push("--ro-bind".into());
        args.push(file.host.clone().into_os_string());
        args.push(file.guest.clone().into_os_string());
    }
    args.extend(
        ["--dir", "/app", "--ro-bind"]
            .into_iter()
            .map(OsString::from),
    );
    args.push(paths.fixture.clone().into_os_string());
    args.push(OsString::from("/app/fixture"));
    args.push("--ro-bind".into());
    args.push(paths.input_dir.clone().into_os_string());
    args.push("/in".into());
    if let Some(bundle) = &paths.bundle_dir {
        args.push("--ro-bind".into());
        args.push(bundle.clone().into_os_string());
        args.push("/bundle".into());
    }
    args.extend(["--bind"].into_iter().map(OsString::from));
    args.push(paths.output_dir.clone().into_os_string());
    args.push("/out".into());
    args.extend(
        [
            "--size",
            &profile.tmpfs_bytes.to_string(),
            "--tmpfs",
            "/tmp",
            "--proc",
            "/proc",
            "--remount-ro",
            "/proc",
            "--dir",
            "/dev",
            "--dev-bind",
            "/dev/null",
            "/dev/null",
            "--remount-ro",
            "/",
            "--chdir",
            "/out",
            "--json-status-fd",
            "1",
            "--setenv",
            "PWD",
            "/out",
            "--setenv",
            "HOME",
            "/out",
            "--setenv",
            "TMPDIR",
            "/tmp",
            "--setenv",
            "LANG",
            "C.UTF-8",
            "--",
        ]
        .into_iter()
        .map(OsString::from),
    );
    args.push("/app/fixture".into());
    args.extend(fixture_args(paths, case).into_iter().map(OsString::from));
    args
}

pub(crate) fn prlimit_args(
    tools: &HostTools,
    profile: Profile,
    paths: &LaunchPaths,
    runtime: &RuntimeFiles,
    case: FixtureCase,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = profile
        .prlimit_args()
        .into_iter()
        .map(OsString::from)
        .collect();
    args.push("--".into());
    args.push(tools.bwrap.clone().into_os_string());
    args.extend(bwrap_args(profile, paths, runtime, case));
    args
}

pub(crate) fn build_command(
    tools: &HostTools,
    profile: Profile,
    paths: &LaunchPaths,
    runtime: &RuntimeFiles,
    case: FixtureCase,
) -> Command {
    let args = prlimit_args(tools, profile, paths, runtime, case);
    let mut command = Command::new(&tools.prlimit);
    command.args(&args);
    command
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    unsafe {
        command.pre_exec(|| {
            let result = close_range(3, u32::MAX, CLOSE_RANGE_CLOEXEC);
            if result == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        });
    }
    command
}

/// Negative-control command used only by tests: identical fixed bwrap argv,
/// env/stdio/process group, but without the pre_exec close_range step.
#[cfg(test)]
pub(crate) fn build_raw_bwrap_command(
    tools: &HostTools,
    profile: Profile,
    paths: &LaunchPaths,
    runtime: &RuntimeFiles,
    case: FixtureCase,
) -> Command {
    let mut command = Command::new(&tools.bwrap);
    command.args(bwrap_args(profile, paths, runtime, case));
    command
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    command
}
