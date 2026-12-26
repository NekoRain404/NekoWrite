// Run one Tectonic or helper case under the hardened supervisor/bwrap/seccomp
// policy, sample the live process, verify invariants, and write evidence.

use crate::procfs;
use crate::sandbox::{self, Plan};
use crate::seccomp;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn flag(args: &[String], key: &str) -> Option<String> {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn required(args: &[String], key: &str) -> io::Result<String> {
    flag(args, key).ok_or_else(|| io::Error::other(format!("missing {key}")))
}

fn clean(text: &str) -> String {
    text.replace(['\n', '\t'], " ").trim().to_string()
}

fn join_or_none(items: &[String]) -> String {
    if items.is_empty() {
        "none".to_string()
    } else {
        items.join(",")
    }
}

fn failure_if(cond: bool, text: &str, failures: &mut Vec<String>) {
    if cond {
        failures.push(text.to_string());
    }
}

pub fn run(args: &[String]) -> io::Result<()> {
    let name = flag(args, "--name").unwrap_or_else(|| "case".into());
    let case_root = PathBuf::from(required(args, "--case-root")?);
    let input = PathBuf::from(required(args, "--input")?);
    let binary = PathBuf::from(required(args, "--binary")?);
    let ttb = PathBuf::from(required(args, "--ttb")?);
    let format_cache = PathBuf::from(required(args, "--format-cache")?);
    let mode = required(args, "--mode")?;
    let cache_mode = required(args, "--cache")?;
    let fsize: u64 = required(args, "--fsize")?
        .parse()
        .map_err(|_| io::Error::other("bad fsize"))?;
    let timeout_ms: u64 = required(args, "--timeout-ms")?
        .parse()
        .map_err(|_| io::Error::other("bad timeout-ms"))?;
    let url = flag(args, "--url");
    let warm = cache_mode == "warm";
    if !matches!(mode.as_str(), "fixed" | "nolocal" | "url" | "helper") {
        return Err(io::Error::other(format!("unknown mode {mode}")));
    }
    if mode == "url" && url.is_none() {
        return Err(io::Error::other("url mode requires --url"));
    }
    let self_exe = env::current_exe()?;

    crate::ns::enter_supervisor_ns()?;
    fs::create_dir_all(&case_root)?;
    sandbox::ensure_dirs(&case_root)?;
    let out = case_root.join("out");
    let profile = case_root.join("profile");
    let runtime = case_root.join("runtime");
    let cache = case_root.join("cache");
    let tmpfs = case_root.join("tmpfs-tmp");
    crate::ns::harden_writable_dirs(&[&out, &profile, &runtime, &cache])?;
    crate::ns::mount_private_tmpfs(&tmpfs)?;

    let cache_dir = if warm { "/format-cache" } else { "/cache" };
    let env_vars = vec![
        ("PWD".to_string(), "/out".to_string()),
        ("HOME".to_string(), "/profile".to_string()),
        ("TMPDIR".to_string(), "/tmp".to_string()),
        ("LANG".to_string(), "C.UTF-8".to_string()),
        ("TECTONIC_CACHE_DIR".to_string(), cache_dir.to_string()),
    ];
    let mut ro_binds: Vec<(PathBuf, String)> = vec![
        (binary.clone(), "/app/tectonic".to_string()),
        (input.clone(), "/in".to_string()),
    ];
    if mode == "fixed" || mode == "helper" {
        ro_binds.push((ttb.clone(), "/bundle/bundle.ttb".to_string()));
    }
    if warm {
        ro_binds.push((format_cache.clone(), "/format-cache".to_string()));
    }
    if mode == "helper" {
        ro_binds.push((self_exe, "/app/hardening-helper".to_string()));
    }
    let rw_binds: Vec<(PathBuf, String)> = vec![
        (out.clone(), "/out".to_string()),
        (profile.clone(), "/profile".to_string()),
        (runtime.clone(), "/run".to_string()),
        (cache.clone(), "/cache".to_string()),
        (tmpfs.clone(), "/tmp".to_string()),
    ];
    let (exec, exec_args) = match mode.as_str() {
        "fixed" => (
            "/app/tectonic".to_string(),
            [
                "--untrusted",
                "--only-cached",
                "--keep-logs",
                "--outdir",
                "/out",
                "-b",
                "/bundle/bundle.ttb",
                "--",
                "/in/main.tex",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>(),
        ),
        "nolocal" => (
            "/app/tectonic".to_string(),
            [
                "--untrusted",
                "--only-cached",
                "--keep-logs",
                "--outdir",
                "/out",
                "--",
                "/in/main.tex",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>(),
        ),
        "url" => (
            "/app/tectonic".to_string(),
            vec![
                "--untrusted".to_string(),
                "--keep-logs".to_string(),
                "-b".to_string(),
                url.clone().unwrap_or_default(),
                "--outdir".to_string(),
                "/out".to_string(),
                "--".to_string(),
                "/in/main.tex".to_string(),
            ],
        ),
        "helper" => (
            "/app/hardening-helper".to_string(),
            vec![
                "diag".to_string(),
                fsize.to_string(),
                cache_dir.to_string(),
            ],
        ),
        _ => unreachable!(),
    };
    let plan = Plan {
        ro_binds,
        rw_binds,
        exec,
        args: exec_args,
        env: env_vars,
        seccomp_bpf: seccomp::build_bpf(),
        seccomp_path: case_root.join("seccomp.bpf"),
        work_dir: case_root.clone(),
        stdout_path: case_root.join("stdout.log"),
        stderr_path: case_root.join("stderr.log"),
        command_log: case_root.join("launch-command.txt"),
    };
    let mut launched = sandbox::launch(&plan, fsize)?;
    let launcher_pgrp = launched.child.id();
    let child_pid = launched.child_pid;
    println!(
        "LAUNCH name={name} mode={mode} cache={cache_mode} fsize={fsize} timeout_ms={timeout_ms} child_pid={child_pid:?} status_line={:?}",
        launched.first_status_line
    );

    let target_arg = if mode == "helper" {
        "/app/hardening-helper"
    } else {
        "/app/tectonic"
    };
    let outcome = crate::sample::wait_for_exit(
        &mut launched,
        launcher_pgrp,
        child_pid,
        target_arg,
        timeout_ms,
    )?;
    let sample = outcome.sample;
    let timed_out = outcome.timed_out;
    let kill_sent = outcome.kill_sent;
    let elapsed_ms = outcome.elapsed_ms;
    let host_exit = outcome.host_exit;
    let child_pgrp = outcome.child_pgrp;
    let host_exit_text = sandbox::exit_status_code(&host_exit);
    let mut status_lines = vec![launched.first_status_line.clone()];
    status_lines.extend(launched.collect_status_rest());
    let status_text: String = status_lines
        .iter()
        .filter(|l| !l.is_empty())
        .map(|l| format!("{l}\n"))
        .collect();
    let _ = fs::write(case_root.join("bwrap-status.jsonl"), &status_text);
    let json_exit = sandbox::parse_exit_code(&status_lines);

    // Kill anything that outlived the launcher (session/process group) and
    // verify the process tree and private state are gone.
    let mut failures: Vec<String> = Vec::new();
    let launcher_gone = crate::ns::wait_pgrp_gone(launcher_pgrp, Duration::from_millis(800));
    if !launcher_gone {
        crate::ns::signal_pgrp(launcher_pgrp, 9);
        let _ = crate::ns::wait_pgrp_gone(launcher_pgrp, Duration::from_millis(800));
    }
    let mut child_gone = true;
    if let Some(p) = child_pgrp {
        child_gone = crate::ns::wait_pgrp_gone(p, Duration::from_millis(1500));
        if !child_gone {
            crate::ns::signal_pgrp(p, 9);
            child_gone = crate::ns::wait_pgrp_gone(p, Duration::from_millis(1500));
        }
    }
    let leftover_args = crate::ns::wait_arg_gone(target_arg, Duration::from_millis(600));
    for pid in &leftover_args {
        crate::ns::signal_pid(*pid, 9);
    }
    failure_if(!launcher_gone, "launcher_pgrp_alive", &mut failures);
    failure_if(!child_gone, "child_pgrp_alive", &mut failures);
    failure_if(!leftover_args.is_empty(), "leftover_tectonic_pids", &mut failures);
    failure_if(child_pid.is_none(), "no_child_pid", &mut failures);

    let runtime_entries = crate::ns::list_dir_names(&runtime);
    failure_if(!runtime_entries.is_empty(), "runtime_not_empty", &mut failures);
    let tmpfs_entries = crate::ns::list_dir_names(&tmpfs);
    let host_tmp_escape = Path::new("/tmp/nko018-tmp-escape.txt").exists();
    failure_if(host_tmp_escape, "host_tmp_escape_exists", &mut failures);
    let unmount_ok = crate::ns::unmount_private_tmpfs(&tmpfs).is_ok();
    let tmpfs_after = if unmount_ok {
        crate::ns::list_dir_names(&tmpfs)
    } else {
        vec!["unmount_failed".to_string()]
    };
    failure_if(!unmount_ok, "tmpfs_unmount_failed", &mut failures);
    failure_if(!tmpfs_after.is_empty(), "tmpfs_leftover_after_unmount", &mut failures);
    if unmount_ok && tmpfs_after.is_empty() {
        let _ = fs::remove_dir(&tmpfs);
    }

    let mut sample_fields = [
        "sample_seen".to_string(),
        "sample_seccomp".to_string(),
        "sample_filters".to_string(),
        "sample_nnp".to_string(),
        "sample_cap_eff".to_string(),
        "sample_cap_prm".to_string(),
        "sample_cap_bnd".to_string(),
        "sample_limits_cpu".to_string(),
        "sample_limits_as".to_string(),
        "sample_limits_fsize".to_string(),
        "sample_limits_nofile".to_string(),
        "sample_limits_core".to_string(),
        "sample_env_keys".to_string(),
        "sample_mounts_ok".to_string(),
    ]
    .iter()
    .map(|k| (k.clone(), "na".to_string()))
    .collect::<Vec<_>>();
    let mut set_field = |key: &str, value: String| {
        if let Some((_, slot)) = sample_fields.iter_mut().find(|(k, _)| k == key) {
            *slot = value;
        }
    };
    let sample_seen = sample.is_some();
    if let Some(s) = &sample {
        procfs::write_sample_evidence(&case_root, s);
        let verify = procfs::verify_sample(s, fsize, cache_dir, warm);
        let mounts_ok = !verify.iter().any(|v| v.starts_with("mount "));
        set_field("sample_seen", "yes".into());
        set_field(
            "sample_seccomp",
            s.status.get("Seccomp").cloned().unwrap_or_default(),
        );
        set_field(
            "sample_filters",
            s.status.get("Seccomp_filters").cloned().unwrap_or_default(),
        );
        set_field(
            "sample_nnp",
            s.status.get("NoNewPrivs").cloned().unwrap_or_default(),
        );
        set_field(
            "sample_cap_eff",
            s.status.get("CapEff").cloned().unwrap_or_default(),
        );
        set_field(
            "sample_cap_prm",
            s.status.get("CapPrm").cloned().unwrap_or_default(),
        );
        set_field(
            "sample_cap_bnd",
            s.status.get("CapBnd").cloned().unwrap_or_default(),
        );
        set_field(
            "sample_limits_cpu",
            s.limits.get("Max cpu time").cloned().unwrap_or_default(),
        );
        set_field(
            "sample_limits_as",
            s.limits.get("Max address space").cloned().unwrap_or_default(),
        );
        set_field(
            "sample_limits_fsize",
            s.limits.get("Max file size").cloned().unwrap_or_default(),
        );
        set_field(
            "sample_limits_nofile",
            s.limits.get("Max open files").cloned().unwrap_or_default(),
        );
        set_field(
            "sample_limits_core",
            s.limits.get("Max core file size").cloned().unwrap_or_default(),
        );
        set_field(
            "sample_env_keys",
            s.env.keys().cloned().collect::<Vec<_>>().join(","),
        );
        set_field("sample_mounts_ok", if mounts_ok { "yes" } else { "no" }.into());
        for v in verify {
            failures.push(format!("sample: {v}"));
        }
    } else {
        set_field("sample_seen", "no".into());
    }

    let helper_result = if mode == "helper" {
        let stdout = fs::read_to_string(case_root.join("stdout.log")).unwrap_or_default();
        let pass = stdout.contains("HELPER_RESULT pass=true");
        if !pass {
            failures.push("helper_result_failed".into());
        }
        if json_exit.unwrap_or(-1) != 0 {
            failures.push(format!("helper_exit={}", json_exit.unwrap_or(-1)));
        }
        if pass { "pass".to_string() } else { "fail".to_string() }
    } else {
        "na".to_string()
    };

    let mut lines: Vec<String> = Vec::new();
    let mut add = |k: &str, v: String| lines.push(format!("{k}={}", clean(&v)));
    add("case", name.clone());
    add("mode", mode.clone());
    add("cache", cache_mode.clone());
    add("fsize", fsize.to_string());
    add("timeout_ms", timeout_ms.to_string());
    add("supervisor", "entered".into());
    add("child_pid", child_pid.map(|p| p.to_string()).unwrap_or_else(|| "none".into()));
    add("launcher_pgrp", launcher_pgrp.to_string());
    add("child_pgrp", child_pgrp.map(|p| p.to_string()).unwrap_or_else(|| "none".into()));
    add("host_exit", host_exit_text.clone());
    add("json_exit", json_exit.map(|c| c.to_string()).unwrap_or_default());
    add("timed_out", if timed_out { "1" } else { "0" }.into());
    add("kill_sent", if kill_sent { "1" } else { "0" }.into());
    add("elapsed_ms", elapsed_ms.to_string());
    add("pgrp_gone", if launcher_gone && child_gone { "yes" } else { "no" }.into());
    add("leftover_cmdline_pids", join_or_none(&leftover_args.iter().map(|p| p.to_string()).collect::<Vec<_>>()));
    add("runtime_entries", join_or_none(&runtime_entries));
    add("tmpfs_entries", join_or_none(&tmpfs_entries));
    add("host_tmp_escape_exists", if host_tmp_escape { "yes" } else { "no" }.into());
    add("tmpfs_unmounted", if unmount_ok { "yes" } else { "no" }.into());
    add("tmpfs_after_entries", join_or_none(&tmpfs_after));
    add("sample_cmdline", sample.as_ref().map(|s| s.cmdline.clone()).unwrap_or_default());
    for (k, v) in &sample_fields {
        add(k, v.clone());
    }
    add("helper_result", helper_result);
    add("invariant_failures", failures.join("; "));
    let _ = fs::write(case_root.join("probe-result.txt"), format!("{}\n", lines.join("\n")));

    println!(
        "CASE_RESULT name={name} sample_seen={sample_seen} timed_out={timed_out} host_exit={} json_exit={:?} pgrp_gone={} failures={failures:?}",
        host_exit_text,
        json_exit,
        launcher_gone && child_gone
    );
    if failures.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(format!("invariant failures: {failures:?}")))
    }
}
