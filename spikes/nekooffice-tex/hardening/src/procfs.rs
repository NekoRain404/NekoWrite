// Host-side /proc inspection for sampling the running Tectonic process and
// writing bounded evidence. Read-only; never touches host secrets.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct MountEntry {
    pub mount_point: String,
    pub options: String,
    pub fstype: String,
    pub source: String,
    pub super_options: String,
}

pub struct ProcSample {
    pub status: BTreeMap<String, String>,
    pub limits: BTreeMap<String, String>,
    pub mounts: Vec<MountEntry>,
    pub cmdline: String,
    pub env: BTreeMap<String, String>,
}

pub fn read_cmdline(pid: u32) -> String {
    let raw = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    raw.split(|b| *b == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn read_status_map(pid: u32) -> BTreeMap<String, String> {
    let text = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let mut map = BTreeMap::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once(':') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

fn read_limit_name(pid: u32, name: &str) -> Option<String> {
    let text = fs::read_to_string(format!("/proc/{pid}/limits")).ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(name) {
            let fields: Vec<&str> = rest.split_whitespace().collect();
            if fields.len() >= 2 {
                return Some(format!("{}:{}", fields[0], fields[1]));
            }
        }
    }
    None
}

pub fn read_limits_map(pid: u32) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for name in [
        "Max cpu time",
        "Max address space",
        "Max file size",
        "Max open files",
        "Max core file size",
        "Max processes",
    ] {
        if let Some(v) = read_limit_name(pid, name) {
            map.insert(name.to_string(), v);
        }
    }
    map
}

pub fn parse_mountinfo_text(text: &str) -> Vec<MountEntry> {
    let mut out = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 7 {
            continue;
        }
        let Some(dash) = fields.iter().position(|f| *f == "-") else {
            continue;
        };
        out.push(MountEntry {
            mount_point: fields[4].to_string(),
            options: fields[5].to_string(),
            fstype: fields.get(dash + 1).copied().unwrap_or("?").to_string(),
            source: fields.get(dash + 2).copied().unwrap_or("?").to_string(),
            super_options: fields.get(dash + 3).copied().unwrap_or("?").to_string(),
        });
    }
    out
}

pub fn read_mountinfo(pid: u32) -> Vec<MountEntry> {
    let text = fs::read_to_string(format!("/proc/{pid}/mountinfo")).unwrap_or_default();
    parse_mountinfo_text(&text)
}

pub fn read_env_map(pid: u32) -> BTreeMap<String, String> {
    let raw = fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
    let mut map = BTreeMap::new();
    for part in raw.split(|b| *b == 0).filter(|p| !p.is_empty()) {
        let s = String::from_utf8_lossy(part);
        if let Some((k, v)) = s.split_once('=') {
            map.insert(k.to_string(), v.to_string());
        }
    }
    map
}

pub fn sample(pid: u32) -> Option<ProcSample> {
    let status = read_status_map(pid);
    if status.is_empty() {
        return None;
    }
    let cmdline = read_cmdline(pid);
    if cmdline.is_empty() {
        return None;
    }
    Some(ProcSample {
        status,
        limits: read_limits_map(pid),
        mounts: read_mountinfo(pid),
        cmdline,
        env: read_env_map(pid),
    })
}

pub fn has_opt(options: &str, needle: &str) -> bool {
    options.split(',').any(|part| part == needle)
}

pub fn mount_for<'a>(mounts: &'a [MountEntry], point: &str) -> Option<&'a MountEntry> {
    mounts.iter().find(|m| m.mount_point == point)
}

fn status_is_zero(sample: &ProcSample, key: &str) -> bool {
    sample
        .status
        .get(key)
        .is_some_and(|v| v == "0000000000000000")
}

fn rw_noexec(mounts: &[MountEntry], point: &str, failures: &mut Vec<String>) {
    match mount_for(mounts, point) {
        Some(m) => {
            let ok = has_opt(&m.options, "rw")
                && has_opt(&m.options, "nosuid")
                && has_opt(&m.options, "nodev")
                && has_opt(&m.options, "noexec");
            if !ok {
                failures.push(format!(
                    "mount {point} not rw,nosuid,nodev,noexec: {}",
                    m.options
                ));
            }
        }
        None => failures.push(format!("mount {point} missing")),
    }
}

fn ro_mount(mounts: &[MountEntry], point: &str, failures: &mut Vec<String>) {
    match mount_for(mounts, point) {
        Some(m) => {
            if !has_opt(&m.options, "ro") {
                failures.push(format!("mount {point} not ro: {}", m.options));
            }
        }
        None => failures.push(format!("mount {point} missing")),
    }
}

/// Validate a sampled Tectonic process against the expected hardening state.
/// `fsize` and `cache_dir` are per-case expectations.
pub fn verify_sample(
    sample: &ProcSample,
    fsize: u64,
    cache_dir: &str,
    warm: bool,
) -> Vec<String> {
    let mut failures = Vec::new();
    let status = &sample.status;
    let get = |k: &str| status.get(k).map(String::as_str).unwrap_or("");
    if get("Seccomp") != "2" || get("Seccomp_filters") != "1" {
        failures.push(format!(
            "seccomp state Seccomp={} filters={}",
            get("Seccomp"),
            get("Seccomp_filters")
        ));
    }
    if get("NoNewPrivs") != "1" {
        failures.push(format!("NoNewPrivs={}", get("NoNewPrivs")));
    }
    for key in ["CapEff", "CapPrm", "CapBnd"] {
        if !status_is_zero(sample, key) {
            failures.push(format!("{key}={}", get(key)));
        }
    }
    let fsize_limit = format!("{fsize}:{fsize}");
    let expect_limits = [
        ("Max cpu time", "20:30"),
        ("Max address space", "1073741824:1073741824"),
        ("Max file size", fsize_limit.as_str()),
        ("Max open files", "256:256"),
        ("Max core file size", "0:0"),
    ];
    for (name, want) in &expect_limits {
        match sample.limits.get(*name) {
            Some(v) if v == want => {}
            other => failures.push(format!("limit {name}={other:?} want={want}")),
        }
    }
    for point in ["/out", "/profile", "/run", "/cache", "/tmp"] {
        rw_noexec(&sample.mounts, point, &mut failures);
    }
    for point in ["/in", "/app/tectonic", "/bundle/bundle.ttb"] {
        ro_mount(&sample.mounts, point, &mut failures);
    }
    if warm {
        ro_mount(&sample.mounts, "/format-cache", &mut failures);
    } else if mount_for(&sample.mounts, "/format-cache").is_some() {
        failures.push("cold run unexpectedly mounted /format-cache".to_string());
    }
    ro_mount(&sample.mounts, "/", &mut failures);
    // Environment must be exactly the fixed set; no host PATH/CA/secret.
    let allowed = ["HOME", "LANG", "PWD", "TECTONIC_CACHE_DIR", "TMPDIR"];
    for key in sample.env.keys() {
        if !allowed.contains(&key.as_str()) {
            failures.push(format!("unexpected env key {key}"));
        }
    }
    let env_want = [
        ("PWD", "/out"),
        ("HOME", "/profile"),
        ("TMPDIR", "/tmp"),
        ("LANG", "C.UTF-8"),
        ("TECTONIC_CACHE_DIR", cache_dir),
    ];
    for (k, v) in env_want {
        match sample.env.get(k).map(String::as_str) {
            Some(got) if got == v => {}
            other => failures.push(format!("env {k}={other:?} want={v}")),
        }
    }
    failures
}

pub fn write_sample_evidence(dir: &Path, sample: &ProcSample) {
    let _ = fs::write(
        dir.join("sampled-status.txt"),
        sample
            .status
            .iter()
            .map(|(k, v)| format!("{k}: {v}\n"))
            .collect::<String>(),
    );
    let _ = fs::write(
        dir.join("sampled-limits.txt"),
        sample
            .limits
            .iter()
            .map(|(k, v)| format!("{k}: {v}\n"))
            .collect::<String>(),
    );
    let _ = fs::write(
        dir.join("sampled-environ.txt"),
        sample
            .env
            .iter()
            .map(|(k, v)| format!("{k}={v}\n"))
            .collect::<String>(),
    );
    let _ = fs::write(
        dir.join("sampled-mountinfo.txt"),
        sample
            .mounts
            .iter()
            .map(|m| {
                format!(
                    "{} options={} fstype={} source={} super={}\n",
                    m.mount_point, m.options, m.fstype, m.source, m.super_options
                )
            })
            .collect::<String>(),
    );
}
