//! Shared case harness for the NKO-120 fixed-fixture tests.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::command::FixtureCase;
use crate::profile::Profile;
use crate::supervision::read_pgrp;
use crate::{Grant, HostTools, Isolation, LaunchError, LaunchPaths, Supervised, launch_fixture};

static CASE_SEQ: AtomicU64 = AtomicU64::new(0);

pub struct Case {
    pub root: PathBuf,
    pub token: String,
}

impl Case {
    pub fn new() -> Self {
        let base = std::env::current_exe()
            .expect("current test executable")
            .parent()
            .expect("test executable directory")
            .to_path_buf();
        let root = loop {
            let seq = CASE_SEQ.fetch_add(1, Ordering::Relaxed);
            let candidate = base.join(format!("nko120-case-{}-{seq}", std::process::id()));
            match fs::create_dir(&candidate) {
                Ok(()) => break candidate,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create case dir {}: {error}", candidate.display()),
            }
        };
        let token = format!(
            "nko120-{}-{}",
            std::process::id(),
            CASE_SEQ.fetch_add(1, Ordering::Relaxed)
        );
        for dir in ["input", "output", "secret"] {
            fs::create_dir_all(root.join(dir)).expect("create case dir");
        }
        fs::write(root.join("input/input.txt"), b"input-fixture\n").expect("write input");
        fs::write(root.join("secret/host-secret.txt"), b"NKO120_HOST_SECRET\n")
            .expect("write secret");
        fs::write(root.join("secret/host-probe.txt"), b"NKO120_HOST_PROBE\n").expect("write probe");
        Self { root, token }
    }

    pub fn prepare_bundle(&self) {
        fs::create_dir_all(self.root.join("bundle")).expect("create bundle dir");
        fs::write(self.root.join("bundle/manifest.txt"), b"synthetic-bundle\n")
            .expect("write bundle manifest");
    }

    pub fn paths(&self, profile: Profile, port: u16) -> LaunchPaths {
        LaunchPaths {
            fixture: fixture_binary(),
            input_dir: self.root.join("input"),
            output_dir: self.root.join("output"),
            bundle_dir: profile.bundle.then(|| self.root.join("bundle")),
            case_token: self.token.clone(),
            host_pid: std::process::id(),
            host_secret: self.root.join("secret/host-secret.txt"),
            host_probe: self.root.join("secret/host-probe.txt"),
            port,
        }
    }

    pub fn output_path(&self) -> PathBuf {
        self.root.join("output/result.txt")
    }

    pub fn output_dir(&self) -> PathBuf {
        self.root.join("output")
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn fixture_binary() -> PathBuf {
    let path = std::env::current_exe()
        .expect("current test executable")
        .parent()
        .expect("test executable directory")
        .join("fixture");
    assert!(
        path.is_file(),
        "missing fixture binary at {}; compile fixture.rs beside the test binary",
        path.display()
    );
    path
}

pub fn launch(
    case: &Case,
    profile: Profile,
    fixture_case: FixtureCase,
    port: u16,
    grant: &Grant,
) -> Supervised {
    launch_with_tools(
        case,
        &HostTools::system(),
        profile,
        fixture_case,
        port,
        Some(grant),
    )
    .expect("launch fixture")
}

pub fn launch_with_tools(
    case: &Case,
    tools: &HostTools,
    profile: Profile,
    fixture_case: FixtureCase,
    port: u16,
    grant: Option<&Grant>,
) -> Result<Supervised, LaunchError> {
    if profile.bundle && !case.root.join("bundle/manifest.txt").is_file() {
        case.prepare_bundle();
    }
    let paths = case.paths(profile, port);
    launch_fixture(
        tools,
        Isolation::Bubblewrap,
        profile,
        &paths,
        fixture_case,
        grant,
    )
}

pub fn wait_for_report(path: &Path, needle: &str, timeout: Duration) -> String {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(text) = fs::read_to_string(path)
            && text.contains(needle)
        {
            return text;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {needle:?} in {}",
            path.display()
        );
        thread::sleep(Duration::from_millis(5));
    }
}

pub fn line_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("{key}=");
    text.lines().find_map(|line| line.strip_prefix(&prefix))
}

pub fn read_output(case: &Case) -> String {
    fs::read_to_string(case.output_path()).expect("read output")
}

pub fn pgrp_members(pgid: u32) -> Vec<u32> {
    let mut members = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return members;
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        if read_pgrp(pid) == Some(pgid) {
            members.push(pid);
        }
    }
    members.sort_unstable();
    members
}

pub fn assert_group_gone(pgid: u32) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let members = pgrp_members(pgid);
        if members.is_empty() {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "process group {pgid} still has members {members:?}"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

pub fn assert_no_case_processes(token: &str) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let found = crate::scan_case_processes(token).expect("scan /proc");
        if found.is_empty() {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "case token {token} still present in processes {found:?}"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

pub fn spawn_dummy_group() -> std::process::Child {
    let mut command = std::process::Command::new(fixture_binary());
    command
        .args(["cpu", "dummy-token", "-", "-", "-", "0", "-"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    use std::os::unix::process::CommandExt;
    command.process_group(0);
    command.spawn().expect("spawn dummy fixture group")
}

pub fn spawn_token_process(token: &str) -> std::process::Child {
    let mut command = std::process::Command::new(fixture_binary());
    command
        .args(["cpu", token, "-", "-", "-", "0", "-"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    use std::os::unix::process::CommandExt;
    command.process_group(0);
    command.spawn().expect("spawn token holder")
}

pub fn kill_group(pid: u32) {
    let _ = crate::signal_group(Path::new(crate::KILL), "-KILL", pid);
}
