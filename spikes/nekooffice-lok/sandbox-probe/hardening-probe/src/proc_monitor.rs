// /proc observation helpers for the hardening probes: descendant monitoring,
// fd/map/net snapshots and worker environment reads.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct ProcInfo {
    pub pid: u32,
    pub ppid: u32,
    pub pgrp: u32,
    pub state: char,
    pub comm: String,
}

pub fn read_stat(pid: u32) -> Option<ProcInfo> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    let comm = text[open + 1..close].to_string();
    let rest: Vec<&str> = text[close + 1..].split_whitespace().collect();
    if rest.len() < 3 {
        return None;
    }
    let state = rest[0].chars().next().unwrap_or('?');
    let ppid = rest[1].parse::<u32>().ok()?;
    let pgrp = rest[2].parse::<u32>().ok()?;
    Some(ProcInfo {
        pid,
        ppid,
        pgrp,
        state,
        comm,
    })
}

pub fn all_procs() -> BTreeMap<u32, ProcInfo> {
    let mut map = BTreeMap::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return map;
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        if let Some(info) = read_stat(pid) {
            map.insert(pid, info);
        }
    }
    map
}

pub fn descendants(roots: &BTreeSet<u32>) -> Vec<ProcInfo> {
    let table = all_procs();
    let mut included = roots.clone();
    let mut changed = true;
    while changed {
        changed = false;
        for (pid, info) in &table {
            if !included.contains(pid) && included.contains(&info.ppid) {
                included.insert(*pid);
                changed = true;
            }
        }
    }
    included
        .iter()
        .filter_map(|pid| table.get(pid).cloned())
        .collect()
}

pub fn worker_pids(endpoint: &str) -> Vec<u32> {
    crate::bwrap::scan_token(endpoint)
        .into_iter()
        .filter(|pid| {
            read_stat(*pid)
                .map(|info| info.comm == "ely-lok-worker")
                .unwrap_or(false)
        })
        .collect()
}

fn child_pids_of(pid: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let Ok(tasks) = fs::read_dir(format!("/proc/{pid}/task")) else {
        return out;
    };
    for task in tasks.flatten() {
        let path = task.path().join("children");
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for token in text.split_whitespace() {
            if let Ok(child) = token.parse::<u32>() {
                out.push(child);
            }
        }
    }
    out
}

pub struct TreeReport {
    pub samples: usize,
    pub worker_pid: Option<u32>,
    pub max_threads: usize,
    pub max_rss_kb: String,
    pub children: Vec<(u32, String)>,
    pub worker_comms: BTreeSet<String>,
    pub worker_exes: BTreeSet<String>,
    pub fd_targets: BTreeSet<String>,
}

pub struct TreeMonitor {
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<TreeReport>>,
}

impl TreeMonitor {
    pub fn start(worker_pid: Option<u32>, endpoint: String) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            let mut worker = worker_pid;
            let mut samples = 0usize;
            let mut max_threads = 0usize;
            let mut max_rss = "0".to_string();
            let mut children: BTreeSet<(u32, String)> = BTreeSet::new();
            let mut worker_comms = BTreeSet::new();
            let mut worker_exes = BTreeSet::new();
            let mut fd_targets = BTreeSet::new();
            loop {
                samples += 1;
                if worker.is_none() {
                    worker = worker_pids(&endpoint).first().copied();
                }
                if let Some(wp) = worker {
                    if let Some(info) = read_stat(wp) {
                        worker_comms.insert(info.comm);
                    }
                    if let Ok(exe) = fs::read_link(format!("/proc/{wp}/exe")) {
                        worker_exes.insert(exe.display().to_string());
                    }
                    if let Ok(status) = fs::read_to_string(format!("/proc/{wp}/status")) {
                        let mut threads = 0usize;
                        for line in status.lines() {
                            if let Some(v) = line.strip_prefix("Threads:") {
                                threads = v.trim().parse().unwrap_or(0);
                            } else if let Some(v) = line.strip_prefix("VmRSS:") {
                                let kb = v.split_whitespace().next().unwrap_or("0");
                                if kb.parse::<u64>().unwrap_or(0)
                                    > max_rss.parse::<u64>().unwrap_or(0)
                                {
                                    max_rss = kb.to_string();
                                }
                            }
                        }
                        max_threads = max_threads.max(threads);
                    }
                    let mut frontier = child_pids_of(wp);
                    let mut seen = BTreeSet::new();
                    while let Some(pid) = frontier.pop() {
                        if !seen.insert(pid) {
                            continue;
                        }
                        let comm = read_stat(pid)
                            .map(|info| info.comm)
                            .unwrap_or_else(|| "?".to_string());
                        children.insert((pid, comm));
                        frontier.extend(child_pids_of(pid));
                    }
                    if samples % 4 == 0 {
                        for (_, target) in fds(wp) {
                            fd_targets.insert(target);
                        }
                    }
                }
                if stop_thread.load(Ordering::SeqCst) {
                    break;
                }
                thread::sleep(Duration::from_millis(1));
            }
            TreeReport {
                samples,
                worker_pid: worker,
                max_threads,
                max_rss_kb: max_rss,
                children: children.into_iter().collect(),
                worker_comms,
                worker_exes,
                fd_targets,
            }
        });
        Self {
            stop,
            handle: Some(handle),
        }
    }

    pub fn stop(mut self) -> TreeReport {
        self.stop.store(true, Ordering::SeqCst);
        self.handle
            .take()
            .map(|h| h.join().expect("tree monitor"))
            .expect("started")
    }
}

pub fn status_value(pid: u32, key: &str) -> String {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    status
        .lines()
        .find_map(|line| line.strip_prefix(key))
        .unwrap_or("")
        .trim()
        .to_string()
}

pub fn env_map(pid: u32) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Ok(bytes) = fs::read(format!("/proc/{pid}/environ")) else {
        return map;
    };
    for entry in bytes.split(|b| *b == 0) {
        if entry.is_empty() {
            continue;
        }
        let text = String::from_utf8_lossy(entry);
        if let Some((k, v)) = text.split_once('=') {
            map.insert(k.to_string(), v.to_string());
        }
    }
    map
}

pub fn fds(pid: u32) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(format!("/proc/{pid}/fd")) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let target = fs::read_link(entry.path())
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "?".to_string());
        if target.starts_with("/proc/") && target.ends_with("/fd") {
            continue;
        }
        out.push((name, target));
    }
    out.sort();
    out
}

pub struct MapSummary {
    pub regions: usize,
    pub paths: Vec<String>,
    pub host_paths: Vec<String>,
    pub has_kernel: bool,
    pub has_worker: bool,
}

pub fn maps(pid: u32) -> MapSummary {
    let text = fs::read_to_string(format!("/proc/{pid}/maps")).unwrap_or_default();
    let mut regions = 0usize;
    let mut set = BTreeSet::new();
    for line in text.lines() {
        regions += 1;
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() >= 6 {
            let path = fields[5..].join(" ");
            if path.starts_with('/') {
                set.insert(path);
            }
        }
    }
    let paths: Vec<String> = set.into_iter().collect();
    let host_paths: Vec<String> = paths
        .iter()
        .filter(|p| p.starts_with("/home/") || p.contains("/references/nekooffice"))
        .cloned()
        .collect();
    let has_kernel = paths.iter().any(|p| p.contains("libmergedlo"));
    let has_worker = paths.iter().any(|p| p.contains("ely-lok-worker"));
    MapSummary {
        regions,
        paths,
        host_paths,
        has_kernel,
        has_worker,
    }
}

pub struct NetSummary {
    pub tcp_lines: usize,
    pub tcp6_lines: usize,
    pub udp_lines: usize,
    pub udp6_lines: usize,
    pub unix_lines: usize,
}

pub fn net(pid: u32) -> NetSummary {
    let count = |file: &str| -> usize {
        fs::read_to_string(format!("/proc/{pid}/net/{file}"))
            .map(|text| text.lines().filter(|l| !l.trim().is_empty()).count().saturating_sub(1))
            .unwrap_or(0)
    };
    NetSummary {
        tcp_lines: count("tcp"),
        tcp6_lines: count("tcp6"),
        udp_lines: count("udp"),
        udp6_lines: count("udp6"),
        unix_lines: count("unix"),
    }
}

pub fn list_children_recursive(root: u32) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let mut frontier = child_pids_of(root);
    let mut seen = BTreeSet::new();
    while let Some(pid) = frontier.pop() {
        if !seen.insert(pid) {
            continue;
        }
        let comm = read_stat(pid)
            .map(|info| info.comm)
            .unwrap_or_else(|| "?".to_string());
        out.push((pid, comm));
        frontier.extend(child_pids_of(pid));
    }
    out
}

pub fn read_listener_line(pid: u32) -> io::Result<Vec<(u32, String)>> {
    let mut out = Vec::new();
    for pid in crate::bwrap::scan_token(&format!("pid={pid}")) {
        out.push((pid, "?".to_string()));
    }
    Ok(out)
}
