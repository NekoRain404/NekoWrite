// In-sandbox diagnostic helper. Runs inside the same supervisor/bwrap/seccomp
// layout as Tectonic and reports policy state without touching host secrets.

use crate::diag_probes;
use crate::procfs::{self, MountEntry};
use std::env;
use std::io;
use std::path::Path;

fn status_value(status: &std::collections::BTreeMap<String, String>, key: &str) -> String {
    status.get(key).cloned().unwrap_or_default()
}

fn check(name: &str, ok: bool, detail: String, failures: &mut Vec<String>) {
    println!("CHECK {name} pass={ok} {detail}");
    if !ok {
        failures.push(format!("{name}: {detail}"));
    }
}

fn mount_ok<'a>(mounts: &'a [MountEntry], point: &str) -> Option<&'a MountEntry> {
    mounts.iter().find(|m| m.mount_point == point)
}

pub fn diag(args: &[String]) -> io::Result<()> {
    let fsize = args.first().cloned().unwrap_or_default();
    let cache_dir = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "/format-cache".into());
    let mut failures: Vec<String> = Vec::new();

    let status = procfs::read_status_map(std::process::id());
    let uid = status_value(&status, "Uid");
    let caps_eff = status_value(&status, "CapEff");
    let caps_prm = status_value(&status, "CapPrm");
    let caps_bnd = status_value(&status, "CapBnd");
    let nnp = status_value(&status, "NoNewPrivs");
    let seccomp = status_value(&status, "Seccomp");
    let filters = status_value(&status, "Seccomp_filters");

    println!("DIAG uid={uid}");
    println!("DIAG nspid={}", status_value(&status, "NSpid"));
    println!("DIAG caps_eff={caps_eff}");
    println!("DIAG caps_prm={caps_prm}");
    println!("DIAG caps_bnd={caps_bnd}");
    println!("DIAG no_new_privs={nnp}");
    println!("DIAG seccomp={seccomp}");
    println!("DIAG seccomp_filters={filters}");
    let limits = [
        ("cpu", diag_probes::limit("Max cpu time")),
        ("as", diag_probes::limit("Max address space")),
        ("fsize", diag_probes::limit("Max file size")),
        ("nofile", diag_probes::limit("Max open files")),
        ("core", diag_probes::limit("Max core file size")),
    ];
    for (name, value) in &limits {
        println!("DIAG limits_{name}={value}");
    }

    check(
        "caps_zero",
        caps_eff == "0000000000000000"
            && caps_prm == "0000000000000000"
            && caps_bnd == "0000000000000000",
        format!("eff={caps_eff} prm={caps_prm} bnd={caps_bnd}"),
        &mut failures,
    );
    check("no_new_privs", nnp == "1", nnp.clone(), &mut failures);
    check(
        "seccomp_active",
        seccomp == "2" && filters == "1",
        format!("seccomp={seccomp} filters={filters}"),
        &mut failures,
    );
    check(
        "limits_as",
        limits[1].1 == "1073741824:1073741824",
        limits[1].1.clone(),
        &mut failures,
    );
    check(
        "limits_cpu",
        limits[0].1 == "20:30",
        limits[0].1.clone(),
        &mut failures,
    );
    check(
        "limits_nofile",
        limits[3].1 == "256:256",
        limits[3].1.clone(),
        &mut failures,
    );
    check(
        "limits_core",
        limits[4].1 == "0:0",
        limits[4].1.clone(),
        &mut failures,
    );
    if !fsize.is_empty() {
        check(
            "limits_fsize",
            limits[2].1 == format!("{fsize}:{fsize}"),
            limits[2].1.clone(),
            &mut failures,
        );
    }

    let (unix, inet, inet6) = diag_probes::socket_suite();
    println!("DIAG socket_unix={unix}");
    println!("DIAG socket_inet={inet}");
    println!("DIAG socket_inet6={inet6}");
    check("socket_unix_allowed", unix == "ok", unix.clone(), &mut failures);
    check(
        "socket_inet_denied",
        inet.starts_with("err:1:"),
        inet.clone(),
        &mut failures,
    );
    check(
        "socket_inet6_denied",
        inet6.starts_with("err:1:"),
        inet6.clone(),
        &mut failures,
    );
    let nested = diag_probes::nested_userns_test();
    println!("DIAG nested_userns={nested}");
    check(
        "nested_userns_denied",
        nested.starts_with("err:1:"),
        nested.clone(),
        &mut failures,
    );

    let fds = diag_probes::fds();
    println!("DIAG fds={}", fds.join(","));
    let only_stdio = fds.iter().all(|entry| {
        let name = entry.split("->").next().unwrap_or("");
        name == "0" || name == "1" || name == "2"
    });
    check("fds_only_stdio", only_stdio, fds.join(","), &mut failures);

    let env_map: std::collections::BTreeMap<String, String> = env::vars().collect();
    println!(
        "DIAG env_keys={}",
        env_map.keys().cloned().collect::<Vec<_>>().join(",")
    );
    let allowed = ["HOME", "LANG", "PWD", "TECTONIC_CACHE_DIR", "TMPDIR"];
    let env_keys_ok = env_map.len() == allowed.len()
        && env_map.keys().all(|k| allowed.contains(&k.as_str()));
    check(
        "env_fixed_set",
        env_keys_ok,
        format!("keys={:?}", env_map.keys().collect::<Vec<_>>()),
        &mut failures,
    );
    let env_values_ok = env_map.get("PWD").map(String::as_str) == Some("/out")
        && env_map.get("HOME").map(String::as_str) == Some("/profile")
        && env_map.get("TMPDIR").map(String::as_str) == Some("/tmp")
        && env_map.get("LANG").map(String::as_str) == Some("C.UTF-8")
        && env_map.get("TECTONIC_CACHE_DIR").map(String::as_str) == Some(cache_dir.as_str());
    check(
        "env_values_fixed",
        env_values_ok,
        format!(
            "TECTONIC_CACHE_DIR={:?} HOME={:?}",
            env_map.get("TECTONIC_CACHE_DIR"),
            env_map.get("HOME")
        ),
        &mut failures,
    );
    check(
        "no_host_paths_visible",
        !Path::new("/etc/hostname").exists()
            && !Path::new("/usr/bin/env").exists()
            && !Path::new("/ca.pem").exists(),
        "etc/usrbin/ca absent".to_string(),
        &mut failures,
    );

    let mounts = diag_probes::print_mounts();
    for point in ["/out", "/profile", "/run", "/cache", "/tmp"] {
        let ok = match mount_ok(&mounts, point) {
            Some(m) => {
                diag_probes::has_opt(&m.options, "rw")
                    && diag_probes::has_opt(&m.options, "nosuid")
                    && diag_probes::has_opt(&m.options, "nodev")
                    && diag_probes::has_opt(&m.options, "noexec")
            }
            None => false,
        };
        let detail = mount_ok(&mounts, point)
            .map(|m| m.options.clone())
            .unwrap_or_else(|| "missing".into());
        check(
            &format!("mount_flags_{}", point.trim_start_matches('/')),
            ok,
            detail,
            &mut failures,
        );
    }
    let tmpfs_ok = mount_ok(&mounts, "/tmp")
        .is_some_and(|m| m.fstype == "tmpfs" && m.super_options.contains("size=16384k"));
    check(
        "tmpfs_16MiB",
        tmpfs_ok,
        mount_ok(&mounts, "/tmp")
            .map(|m| format!("{} {}", m.fstype, m.super_options))
            .unwrap_or_default(),
        &mut failures,
    );
    for point in [
        "/in",
        "/format-cache",
        "/app/tectonic",
        "/app/hardening-helper",
        "/bundle/bundle.ttb",
        "/",
    ] {
        let ok = mount_ok(&mounts, point).is_some_and(|m| diag_probes::has_opt(&m.options, "ro"));
        let detail = mount_ok(&mounts, point)
            .map(|m| m.options.clone())
            .unwrap_or_else(|| "missing".into());
        check(
            &format!(
                "ro_mount_{}",
                point.trim_start_matches('/').replace('/', "_")
            ),
            ok,
            detail,
            &mut failures,
        );
    }
    let proc_ro = mount_ok(&mounts, "/proc").is_some_and(|m| diag_probes::has_opt(&m.options, "ro"));
    check("proc_ro", proc_ro, "proc".to_string(), &mut failures);

    for dir in ["/out", "/profile", "/run", "/cache", "/tmp"] {
        let res = diag_probes::write_test(dir);
        let key = dir.trim_start_matches('/');
        println!("DIAG write_{key}={res}");
        check(&format!("write_{key}"), res == "ok", res, &mut failures);
    }
    for dir in ["/out", "/profile", "/run", "/cache", "/tmp"] {
        let res = diag_probes::exec_test(dir);
        let key = dir.trim_start_matches('/');
        println!("DIAG exec_{key}={res}");
        check(
            &format!("exec_denied_{key}"),
            res.starts_with("err:13:"),
            res,
            &mut failures,
        );
    }
    for path in [
        "/in/.ro-probe",
        "/bundle/.ro-probe",
        "/format-cache/.ro-probe",
        "/app/.ro-probe",
        "/.ro-probe",
    ] {
        let res = diag_probes::ro_write_test(path);
        let key = path.trim_start_matches('/').replace('/', "_");
        println!("DIAG ro_write_{key}={res}");
        check(
            &format!("ro_write_denied_{key}"),
            res.starts_with("err:30:") || res.starts_with("err:13:"),
            res,
            &mut failures,
        );
    }

    println!("DIAG done=1");
    println!(
        "HELPER_RESULT pass={} failures={failures:?}",
        failures.is_empty()
    );
    if failures.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(format!("helper checks failed: {failures:?}")))
    }
}
