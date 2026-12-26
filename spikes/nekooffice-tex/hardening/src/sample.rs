// Process waiting, deadline kill and /proc sampling loop for one case.

use crate::procfs::{self, ProcSample};
use crate::sandbox;
use std::io;
use std::process::ExitStatus;
use std::thread;
use std::time::{Duration, Instant};

pub struct Outcome {
    pub sample: Option<ProcSample>,
    pub timed_out: bool,
    pub kill_sent: bool,
    pub elapsed_ms: u128,
    pub host_exit: ExitStatus,
    pub child_pgrp: Option<u32>,
}

pub fn wait_for_exit(
    launched: &mut sandbox::Launched,
    launcher_pgrp: u32,
    child_pid: Option<u32>,
    target_arg: &str,
    timeout_ms: u64,
) -> io::Result<Outcome> {
    let start = Instant::now();
    let timeout = Duration::from_millis(timeout_ms);
    let mut timed_out = false;
    let mut kill_sent = false;
    let mut kill_deadline: Option<Instant> = None;
    let mut sample: Option<ProcSample> = None;
    let mut child_pgrp = child_pid.and_then(crate::ns::read_pgrp);
    let host_exit: ExitStatus = loop {
        let target_pids = crate::ns::scan_cmdline_first(target_arg);
        if sample.is_none() {
            for pid in &target_pids {
                if let Some(s) = procfs::sample(*pid) {
                    sample = Some(s);
                    break;
                }
            }
        }
        for pid in &target_pids {
            if child_pgrp.is_none() || child_pgrp == Some(launcher_pgrp) {
                if let Some(p) = crate::ns::read_pgrp(*pid) {
                    child_pgrp = Some(p);
                }
            }
        }
        if child_pgrp.is_none() {
            if let Some(pid) = child_pid {
                child_pgrp = crate::ns::read_pgrp(pid);
            }
        }
        if let Some(status) = launched.child.try_wait()? {
            break status;
        }
        if !timed_out && start.elapsed() >= timeout {
            timed_out = true;
            kill_deadline = Some(Instant::now() + Duration::from_millis(1000));
            crate::ns::signal_pgrp(launcher_pgrp, 15);
            if let Some(p) = child_pgrp {
                crate::ns::signal_pgrp(p, 15);
            }
            for pid in &target_pids {
                crate::ns::signal_pid(*pid, 15);
            }
        }
        if timed_out && !kill_sent {
            if let Some(deadline) = kill_deadline {
                if Instant::now() >= deadline {
                    kill_sent = true;
                    crate::ns::signal_pgrp(launcher_pgrp, 9);
                    if let Some(p) = child_pgrp {
                        crate::ns::signal_pgrp(p, 9);
                    }
                    for pid in crate::ns::scan_cmdline_first(target_arg) {
                        crate::ns::signal_pid(pid, 9);
                    }
                }
            }
        }
        thread::sleep(Duration::from_millis(2));
    };
    Ok(Outcome {
        sample,
        timed_out,
        kill_sent,
        elapsed_ms: start.elapsed().as_millis(),
        host_exit,
        child_pgrp,
    })
}
