// NKO-120 cgroup evidence spike helper (std-only).
//
// Subcommands:
//   enter-exec <cgroup_dir> -- <cmd> [args...]
//       Moves this process into the given cgroup v2 directory (writing its own
//       PID to cgroup.procs), prints /proc/self/cgroup, then execs the command.
//       Exec preserves the PID so no extra task is accounted against pids.max.
//   mem-stress <target_mib> [chunk_mib] [hold_ms]
//       Allocates and touches `target_mib` MiB of anonymous memory in chunks,
//       printing progress + memory.current, then holds briefly. Used to cross
//       memory.max and be OOM-killed (SIGKILL, not a catchable error).
//   run-watch -- <cmd> [args...]
//       Spawns the command as a child, samples memory.current of this cgroup,
//       and reports the child's wait status (exit code vs signal) plus
//       memory.events / memory.peak / pids.events. Exits 0 when the child was
//       spawned and observed, regardless of how the child died, so expected
//       OOM kills are recorded as evidence rather than runner failures.
use std::env;
use std::fs;
use std::io::{self, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{self, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

fn read_trim(path: &str) -> String {
    fs::read_to_string(path)
        .map(|text| text.trim().to_string())
        .unwrap_or_else(|_| "na".to_string())
}

fn read_events(path: &str) -> String {
    match fs::read_to_string(path) {
        Ok(text) => text
            .lines()
            .map(|line| line.trim().replace(' ', "="))
            .collect::<Vec<_>>()
            .join(";"),
        Err(_) => "na".to_string(),
    }
}

fn cgroup_dir_from_proc() -> Option<String> {
    let text = fs::read_to_string("/proc/self/cgroup").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("0::") {
            return Some(format!("/sys/fs/cgroup{}", rest.trim()));
        }
    }
    None
}

fn self_cgroup_line() -> String {
    fs::read_to_string("/proc/self/cgroup")
        .map(|text| text.trim().replace('\n', ";"))
        .unwrap_or_else(|_| "na".to_string())
}

fn proc_status_field(name: &str) -> String {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|line| line.strip_prefix(name))
        .unwrap_or("")
        .trim()
        .split_whitespace()
        .next()
        .unwrap_or("na")
        .to_string()
}

fn usage() -> ! {
    eprintln!(
        "usage: cgroup_launcher <enter-exec <cgroup_dir> -- <cmd...> | mem-stress <target_mib> [chunk_mib] [hold_ms] | run-watch -- <cmd...>>"
    );
    process::exit(2);
}

fn enter_exec(args: &[String]) -> io::Result<()> {
    let (dir, rest) = if let Some(pos) = args.iter().position(|a| a == "--") {
        (&args[..pos], &args[pos + 1..])
    } else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "enter-exec requires -- <cmd...>",
        ));
    };
    let Some(cgroup_dir) = dir.first() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "enter-exec requires <cgroup_dir>",
        ));
    };
    let Some(program) = rest.first() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "enter-exec requires a command after --",
        ));
    };
    let pid = process::id();
    let procs_path = format!("{cgroup_dir}/cgroup.procs");
    // Moving ourselves is the delegation boundary under test: the write must
    // succeed only if the delegated subtree is actually writable by this uid.
    fs::write(&procs_path, format!("{pid}\n"))?;
    let target = cgroup_dir.trim_end_matches('/');
    let expected_line = format!("0::{}", target_relative(target));
    let actual_line = self_cgroup_line();
    println!("LAUNCHER_ENTERED pid={pid} target={target}");
    println!("LAUNCHER_SELF_CGROUP {actual_line}");
    println!(
        "LAUNCHER_CGROUP_MATCH ok={}",
        actual_line.contains(&expected_line)
    );
    let _ = io::stdout().flush();
    let err = Command::new(program).args(&rest[1..]).exec();
    Err(io::Error::new(
        err.kind(),
        format!("exec {program}: {err}"),
    ))
}

fn target_relative(target: &str) -> &str {
    target.strip_prefix("/sys/fs/cgroup").unwrap_or(target)
}

fn mem_stress(args: &[String]) -> io::Result<()> {
    let target_mib: usize = args
        .first()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing target_mib"))?;
    let chunk_mib: usize = args
        .get(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(16)
        .max(1);
    let hold_ms: u64 = args
        .get(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(1000);
    let cgroup = cgroup_dir_from_proc().unwrap_or_else(|| "na".to_string());
    println!(
        "MEM_STRESS start pid={} target_mib={} chunk_mib={} hold_ms={} cgroup={}",
        process::id(),
        target_mib,
        chunk_mib,
        hold_ms,
        cgroup
    );
    let _ = io::stdout().flush();
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    let mut touched_mib = 0usize;
    while touched_mib < target_mib {
        let this_mib = chunk_mib.min(target_mib - touched_mib);
        let bytes = this_mib * 1024 * 1024;
        let mut chunk = vec![0u8; bytes];
        let mut offset = 0usize;
        while offset < bytes {
            chunk[offset] = (offset / 4096 % 251) as u8;
            offset += 4096;
        }
        // Touch the last byte too so the final page is committed.
        let last = bytes - 1;
        chunk[last] = 1;
        chunks.push(chunk);
        touched_mib += this_mib;
        let current = if cgroup == "na" {
            "na".to_string()
        } else {
            read_trim(&format!("{cgroup}/memory.current"))
        };
        println!(
            "MEM_STRESS chunk touched_mib={} rss_kb={} memory_current={}",
            touched_mib,
            proc_status_field("VmRSS:"),
            current
        );
        let _ = io::stdout().flush();
    }
    let current = if cgroup == "na" {
        "na".to_string()
    } else {
        read_trim(&format!("{cgroup}/memory.current"))
    };
    println!(
        "MEM_STRESS_READY touched_mib={} rss_kb={} memory_current={}",
        touched_mib,
        proc_status_field("VmRSS:"),
        current
    );
    let _ = io::stdout().flush();
    thread::sleep(Duration::from_millis(hold_ms));
    println!(
        "MEM_STRESS_DONE touched_mib={} rss_kb={}",
        touched_mib,
        proc_status_field("VmRSS:")
    );
    let _ = io::stdout().flush();
    Ok(())
}

fn run_watch(args: &[String]) -> io::Result<()> {
    let rest = if args.first().map(String::as_str) == Some("--") {
        &args[1..]
    } else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "run-watch requires -- <cmd...>",
        ));
    };
    let Some(program) = rest.first() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "run-watch requires a command after --",
        ));
    };
    let cgroup = cgroup_dir_from_proc();
    println!("WATCH_SELF_CGROUP {}", self_cgroup_line());
    match &cgroup {
        Some(dir) => {
            println!("WATCH_CGROUP_DIR {dir}");
            println!("WATCH_MEMORY_MAX {}", read_trim(&format!("{dir}/memory.max")));
            println!(
                "WATCH_MEMORY_SWAP_MAX {}",
                read_trim(&format!("{dir}/memory.swap.max"))
            );
            println!("WATCH_PIDS_MAX {}", read_trim(&format!("{dir}/pids.max")));
        }
        None => println!("WATCH_CGROUP_DIR na"),
    }
    let _ = io::stdout().flush();
    let mut child = Command::new(program).args(&rest[1..]).spawn()?;
    let stop = Arc::new(AtomicBool::new(false));
    let sample_cgroup = cgroup.clone();
    let sampler = {
        let stop = Arc::clone(&stop);
        thread::spawn(move || {
            let mut max = 0u64;
            let read_current = || -> Option<u64> {
                let dir = sample_cgroup.as_ref()?;
                let text = fs::read_to_string(format!("{dir}/memory.current")).ok()?;
                text.trim().parse::<u64>().ok()
            };
            while !stop.load(Ordering::Relaxed) {
                if let Some(value) = read_current() {
                    if value > max {
                        max = value;
                    }
                }
                thread::sleep(Duration::from_millis(5));
            }
            if let Some(value) = read_current() {
                if value > max {
                    max = value;
                }
            }
            max
        })
    };
    let status = child.wait()?;
    stop.store(true, Ordering::Relaxed);
    let max_current = sampler.join().unwrap_or(0);
    println!(
        "WATCH_CHILD_EXIT code={:?} signal={:?}",
        status.code(),
        status.signal()
    );
    println!("WATCH_MAX_CURRENT {max_current}");
    match &cgroup {
        Some(dir) => {
            println!(
                "WATCH_MEMORY_CURRENT_AFTER {}",
                read_trim(&format!("{dir}/memory.current"))
            );
            println!("WATCH_MEMORY_PEAK {}", read_trim(&format!("{dir}/memory.peak")));
            println!(
                "WATCH_MEMORY_EVENTS {}",
                read_events(&format!("{dir}/memory.events"))
            );
            println!(
                "WATCH_PIDS_CURRENT_AFTER {}",
                read_trim(&format!("{dir}/pids.current"))
            );
            println!("WATCH_PIDS_PEAK {}", read_trim(&format!("{dir}/pids.peak")));
            println!(
                "WATCH_PIDS_EVENTS {}",
                read_events(&format!("{dir}/pids.events"))
            );
        }
        None => println!("WATCH_MEMORY_EVENTS na"),
    }
    let _ = io::stdout().flush();
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("enter-exec") => enter_exec(&args[1..]),
        Some("mem-stress") => mem_stress(&args[1..]),
        Some("run-watch") => run_watch(&args[1..]),
        _ => usage(),
    };
    if let Err(error) = result {
        eprintln!("cgroup_launcher: {error}");
        process::exit(1);
    }
}
