//! Network isolation and resource-limit cases.

use std::fs;
use std::io;
use std::net::{TcpListener, UdpSocket};
use std::time::{Duration, Instant};

use crate::command::FixtureCase;
use crate::profile::Profile;
use crate::{ClaimError, WaitOutcome};

use super::support::{Case, launch, line_value, read_output};

struct HostListeners {
    tcp: TcpListener,
    udp: UdpSocket,
    port: u16,
}

impl HostListeners {
    fn bind() -> Self {
        for _ in 0..32 {
            let Ok(tcp) = TcpListener::bind(("127.0.0.1", 0)) else {
                continue;
            };
            let Ok(addr) = tcp.local_addr() else {
                continue;
            };
            if let Ok(udp) = UdpSocket::bind(("127.0.0.1", addr.port())) {
                tcp.set_nonblocking(true).expect("tcp nonblocking");
                udp.set_nonblocking(true).expect("udp nonblocking");
                return Self {
                    tcp,
                    udp,
                    port: addr.port(),
                };
            }
        }
        panic!("could not bind TCP/UDP loopback listener pair");
    }

    fn assert_no_connections(&self) {
        assert!(
            matches!(self.tcp.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock),
            "host TCP listener accepted a guest connection"
        );
        let mut buffer = [0u8; 64];
        assert!(
            matches!(self.udp.recv_from(&mut buffer), Err(error) if error.kind() == io::ErrorKind::WouldBlock),
            "host UDP listener received a guest datagram"
        );
    }
}

pub(crate) fn network(profile: Profile) {
    let listeners = HostListeners::bind();
    let case = Case::new();
    let grant = crate::Grant::issue();
    let mut job = launch(&case, profile, FixtureCase::Network, listeners.port, &grant);
    let status = match job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("network probe did not exit: {other:?}"),
    };
    assert!(status.success(), "network probe failed: {status:?}");
    assert!(job.claim_result().is_ok());
    let report = read_output(&case);
    let tcp = line_value(&report, "tcp").expect("tcp");
    let udp = line_value(&report, "udp").expect("udp");
    let external = line_value(&report, "external").expect("external");
    assert!(
        tcp.starts_with("error:"),
        "guest TCP unexpectedly worked: {tcp}"
    );
    assert!(
        udp.starts_with("error:") || udp == "no-response",
        "guest UDP unexpectedly exchanged data: {udp}"
    );
    assert!(
        external.starts_with("error:"),
        "external unexpectedly worked: {external}"
    );
    assert_eq!(line_value(&report, "resolv_conf"), Some("false"));
    assert_eq!(line_value(&report, "etc_hosts"), Some("false"));
    assert_eq!(line_value(&report, "interfaces"), Some("lo"), "{report}");
    listeners.assert_no_connections();
}

fn limit_pair(report: &str, label: &str) -> (String, String) {
    let line = report
        .lines()
        .find(|line| line.starts_with(label))
        .unwrap_or_else(|| panic!("missing {label} in {report}"));
    let fields: Vec<&str> = line.split_whitespace().collect();
    assert!(fields.len() >= 3, "bad limits line: {line}");
    (
        fields[fields.len() - 3].to_owned(),
        fields[fields.len() - 2].to_owned(),
    )
}

pub(crate) fn limits(profile: Profile) {
    let case = Case::new();
    let grant = crate::Grant::issue();
    let mut job = launch(&case, profile, FixtureCase::Limits, 0, &grant);
    let status = match job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("limits probe did not exit: {other:?}"),
    };
    assert!(status.success());
    assert!(job.claim_result().is_ok());
    let report = read_output(&case);
    assert_eq!(
        limit_pair(&report, "Max cpu time"),
        (profile.cpu_soft.to_string(), profile.cpu_hard.to_string())
    );
    assert_eq!(
        limit_pair(&report, "Max address space"),
        (
            profile.address_space.to_string(),
            profile.address_space.to_string()
        )
    );
    assert_eq!(
        limit_pair(&report, "Max file size"),
        (profile.file_size.to_string(), profile.file_size.to_string())
    );
    assert_eq!(
        limit_pair(&report, "Max open files"),
        (profile.nofile.to_string(), profile.nofile.to_string())
    );
    assert_eq!(
        limit_pair(&report, "Max core file size"),
        ("0".into(), "0".into())
    );

    let alloc_case = Case::new();
    let mut alloc_job = launch(
        &alloc_case,
        profile,
        FixtureCase::Alloc,
        0,
        &crate::Grant::issue(),
    );
    let alloc_status = match alloc_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("alloc probe did not exit: {other:?}"),
    };
    assert!(alloc_status.success());
    assert!(alloc_job.claim_result().is_ok());
    assert_eq!(
        line_value(&read_output(&alloc_case), "alloc"),
        Some("denied")
    );

    let cpu_case = Case::new();
    let mut cpu_job = launch(
        &cpu_case,
        profile,
        FixtureCase::Cpu,
        0,
        &crate::Grant::issue(),
    );
    let cpu_started = Instant::now();
    let cpu_status = match cpu_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("CPU case was not bounded: {other:?}"),
    };
    assert!(cpu_started.elapsed() < Duration::from_secs(5));
    assert!(
        !cpu_status.success(),
        "CPU limit did not terminate the fixture"
    );
    assert!(matches!(cpu_job.claim_result(), Err(ClaimError::Failed)));
    assert!(!cpu_case.output_path().exists());

    let fsize_case = Case::new();
    let mut fsize_job = launch(
        &fsize_case,
        profile,
        FixtureCase::Fsize,
        0,
        &crate::Grant::issue(),
    );
    let fsize_status = match fsize_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("fsize probe did not exit: {other:?}"),
    };
    assert!(
        !fsize_status.success(),
        "fsize limit did not fail the fixture"
    );
    assert!(matches!(fsize_job.claim_result(), Err(ClaimError::Failed)));
    assert!(!fsize_case.output_path().exists());
    let oversize = fsize_case.output_dir().join("oversize.bin");
    if let Ok(metadata) = fs::metadata(&oversize) {
        assert!(
            metadata.len() <= profile.file_size,
            "oversize file {} exceeds {}",
            metadata.len(),
            profile.file_size
        );
    }

    let nofile_case = Case::new();
    let mut nofile_job = launch(
        &nofile_case,
        profile,
        FixtureCase::Nofile,
        0,
        &crate::Grant::issue(),
    );
    let nofile_status = match nofile_job.wait_for(Duration::from_secs(5)) {
        WaitOutcome::Exited(status) => status,
        other => panic!("nofile probe did not exit: {other:?}"),
    };
    assert!(
        nofile_status.success(),
        "nofile probe failed: {nofile_status:?}"
    );
    assert!(nofile_job.claim_result().is_ok());
    let report = read_output(&nofile_case);
    assert_eq!(
        line_value(&report, "error"),
        Some("TooManyOpenFiles"),
        "{report}"
    );
    let opened: u64 = line_value(&report, "opened")
        .and_then(|value| value.parse().ok())
        .expect("opened count");
    assert!(
        opened < profile.nofile,
        "opened {opened} not below {}",
        profile.nofile
    );
}
