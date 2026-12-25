//! Probe/security tests for all fixed profiles.

use std::fs;
use std::time::Duration;

use crate::WaitOutcome;
use crate::command::FixtureCase;
use crate::profile::Profile;

use super::support::{Case, launch, line_value, read_output};

pub(crate) fn probe(profile: Profile) {
    let case = Case::new();
    let grant = crate::Grant::issue();
    let mut job = launch(&case, profile, FixtureCase::Probe, 0, &grant);
    let status = match job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("probe did not exit: {other:?}"),
    };
    assert!(status.success(), "probe failed: {status:?}");
    let result = job
        .claim_result()
        .expect("claim probe output")
        .to_path_buf();
    assert_eq!(result, case.output_path());
    let report = read_output(&case);
    assert_eq!(line_value(&report, "token"), Some(case.token.as_str()));
    assert_eq!(line_value(&report, "input"), Some("input-fixture"));
    assert_eq!(line_value(&report, "cwd"), Some("/out"));
    assert_eq!(line_value(&report, "env_count"), Some("4"));
    assert_eq!(
        line_value(&report, "env"),
        Some("HOME=/out;LANG=C.UTF-8;PWD=/out;TMPDIR=/tmp")
    );
    assert_eq!(
        line_value(&report, "fd_links"),
        Some("0:/dev/null,1:/dev/null,2:/dev/null"),
        "FD report: {report}"
    );
    assert_eq!(line_value(&report, "write_in"), Some("denied"));
    assert_eq!(line_value(&report, "write_root"), Some("denied"));
    assert_eq!(line_value(&report, "write_app"), Some("denied"));
    assert_eq!(line_value(&report, "write_bundle"), Some("denied"));
    assert_eq!(line_value(&report, "write_proc"), Some("denied"));
    assert_eq!(line_value(&report, "write_tmp"), Some("allowed"));
    assert_eq!(line_value(&report, "host_secret_visible"), Some("false"));
    assert_eq!(line_value(&report, "host_probe_visible"), Some("false"));
    assert_eq!(line_value(&report, "usr_bin_env"), Some("false"));
    assert_eq!(line_value(&report, "usr_lib_os_release"), Some("false"));
    assert_eq!(line_value(&report, "usr_lib_libz"), Some("false"));
    assert_eq!(line_value(&report, "proc_status"), Some("true"));
    assert_eq!(line_value(&report, "proc_limits"), Some("true"));
    let runtime = crate::runtime::RuntimeFiles::discover(
        std::path::Path::new("/usr/bin/ldd"),
        &super::support::fixture_binary(),
    )
    .expect("ldd runtime discovery");
    let expected_usr_lib = runtime
        .guest_basenames()
        .into_iter()
        .filter(|name| !name.starts_with("ld-linux-"))
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(
        line_value(&report, "usr_lib"),
        Some(expected_usr_lib.as_str())
    );
    assert_eq!(line_value(&report, "lib64"), Some("ld-linux-x86-64.so.2"));
    if profile.bundle {
        assert_eq!(line_value(&report, "bundle_exists"), Some("true"));
        assert_eq!(
            line_value(&report, "bundle_manifest"),
            Some("synthetic-bundle")
        );
    } else {
        assert_eq!(line_value(&report, "bundle_exists"), Some("false"));
        assert_eq!(line_value(&report, "bundle_manifest"), Some("absent"));
    }
    let entries: Vec<_> = fs::read_dir(case.output_dir())
        .expect("output dir")
        .map(|entry| entry.expect("entry").file_name())
        .collect();
    assert_eq!(entries, vec![std::ffi::OsString::from("result.txt")]);
    assert_eq!(
        fs::read(case.root.join("input/input.txt")).expect("host input"),
        b"input-fixture\n"
    );
    assert_eq!(
        fs::read(case.root.join("secret/host-secret.txt")).expect("host secret"),
        b"NKO120_HOST_SECRET\n"
    );
    assert!(!case.root.join("bundle/try-write").exists());
}

pub(crate) fn argv_contract() {
    use crate::command::{FixtureCase, bwrap_args, fixture_args, prlimit_args};
    use crate::profile::Profile;
    use crate::runtime::{RuntimeFile, RuntimeFiles};
    use crate::{HostTools, LaunchPaths};
    let runtime = RuntimeFiles::from_files_for_test(vec![
        RuntimeFile {
            host: "/usr/lib64/ld-linux-x86-64.so.2".into(),
            guest: "/lib64/ld-linux-x86-64.so.2".into(),
        },
        RuntimeFile {
            host: "/usr/lib/libc.so.6".into(),
            guest: "/usr/lib/libc.so.6".into(),
        },
        RuntimeFile {
            host: "/usr/lib/libgcc_s.so.1".into(),
            guest: "/usr/lib/libgcc_s.so.1".into(),
        },
    ]);
    for profile in Profile::ALL {
        let paths = LaunchPaths {
            fixture: "/tmp/fixture".into(),
            input_dir: "/tmp/in".into(),
            output_dir: "/tmp/out".into(),
            bundle_dir: profile.bundle.then(|| "/tmp/bundle".into()),
            case_token: "nko120-test".into(),
            host_pid: 4242,
            host_secret: "/tmp/secret".into(),
            host_probe: "/tmp/probe".into(),
            port: 0,
        };
        let actual: Vec<String> = bwrap_args(profile, &paths, &runtime, FixtureCase::Probe)
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let mut expected: Vec<String> = vec![
            "--unshare-all",
            "--unshare-user",
            "--new-session",
            "--die-with-parent",
            "--cap-drop",
            "ALL",
            "--clearenv",
            "--disable-userns",
            "--assert-userns-disabled",
            "--dir",
            "/lib64",
            "--dir",
            "/usr",
            "--dir",
            "/usr/lib",
            "--ro-bind",
            "/usr/lib64/ld-linux-x86-64.so.2",
            "/lib64/ld-linux-x86-64.so.2",
            "--ro-bind",
            "/usr/lib/libc.so.6",
            "/usr/lib/libc.so.6",
            "--ro-bind",
            "/usr/lib/libgcc_s.so.1",
            "/usr/lib/libgcc_s.so.1",
            "--dir",
            "/app",
            "--ro-bind",
            "/tmp/fixture",
            "/app/fixture",
            "--ro-bind",
            "/tmp/in",
            "/in",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        if profile.bundle {
            expected.extend(
                ["--ro-bind", "/tmp/bundle", "/bundle"]
                    .into_iter()
                    .map(str::to_owned),
            );
        }
        expected.extend(
            [
                "--bind",
                "/tmp/out",
                "/out",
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
                "/app/fixture",
                "probe",
                "nko120-test",
                "-",
                "/tmp/secret",
                "/tmp/probe",
                "0",
                "-",
            ]
            .into_iter()
            .map(str::to_owned),
        );
        assert_eq!(actual, expected, "{}", profile.name());
        for forbidden in ["--share-net", "--cap-add", "--not-a-security-boundary"] {
            assert!(!actual.iter().any(|arg| arg == forbidden), "{forbidden}");
        }
        assert!(
            !actual
                .windows(3)
                .any(|w| w[0] == "--ro-bind" && w[1] == "/usr/lib" && w[2] == "/usr/lib")
        );
        let prlimit = prlimit_args(
            &HostTools::system(),
            profile,
            &paths,
            &runtime,
            FixtureCase::Probe,
        );
        let actual_prlimit: Vec<String> = prlimit
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let mut expected_prlimit = profile.prlimit_args();
        expected_prlimit.push("--".to_owned());
        expected_prlimit.push("/usr/bin/bwrap".to_owned());
        expected_prlimit.extend(expected);
        assert_eq!(actual_prlimit, expected_prlimit, "{}", profile.name());
        for case in [
            FixtureCase::Probe,
            FixtureCase::Security,
            FixtureCase::Network,
            FixtureCase::Limits,
            FixtureCase::Alloc,
            FixtureCase::Cpu,
            FixtureCase::Fsize,
            FixtureCase::Nofile,
            FixtureCase::Descendants,
            FixtureCase::Linger,
            FixtureCase::Exit,
            FixtureCase::SymlinkResult,
            FixtureCase::BadToken,
            FixtureCase::Userns,
            FixtureCase::DecodeProbe,
        ] {
            let args = fixture_args(&paths, case);
            assert_eq!(args.len(), 7, "{case:?}: {args:?}");
            assert_eq!(args[0], case.mode());
            assert_eq!(args[1], "nko120-test");
            assert_eq!(args[6], "-");
            let expected = match case {
                FixtureCase::Probe | FixtureCase::DecodeProbe => {
                    vec![
                        case.mode(),
                        "nko120-test",
                        "-",
                        "/tmp/secret",
                        "/tmp/probe",
                        "0",
                        "-",
                    ]
                }
                FixtureCase::Security | FixtureCase::Userns => {
                    vec![
                        case.mode(),
                        "nko120-test",
                        "4242",
                        "/tmp/secret",
                        "/tmp/probe",
                        "0",
                        "-",
                    ]
                }
                FixtureCase::Network => {
                    vec![case.mode(), "nko120-test", "-", "-", "-", "0", "-"]
                }
                _ => vec![case.mode(), "nko120-test", "-", "-", "-", "0", "-"],
            };
            assert_eq!(
                args.iter().map(String::as_str).collect::<Vec<_>>(),
                expected,
                "{case:?} {}",
                profile.name()
            );
        }
    }
}

pub(crate) fn decode_probe(profile: Profile) {
    let case = Case::new();
    let grant = crate::Grant::issue();
    let mut job = launch(&case, profile, FixtureCase::DecodeProbe, 0, &grant);
    let status = match job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("decode probe did not exit: {other:?}"),
    };
    assert!(status.success());
    assert!(job.claim_result().is_ok());
    let report = read_output(&case);
    assert_eq!(line_value(&report, "mode"), Some("decode-probe"));
    assert_eq!(line_value(&report, "write_in"), Some("denied"));
    assert_eq!(line_value(&report, "host_secret_visible"), Some("false"));
    assert_eq!(
        line_value(&report, "fd_links"),
        Some("0:/dev/null,1:/dev/null,2:/dev/null")
    );
}
