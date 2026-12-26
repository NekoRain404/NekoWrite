// Lifecycle modes for the output-quota spike: baseline out facts + quota
// three-state check, FSIZE overrun observation, and pre-existing SAVE_AS
// target behavior. Probe-only; no product API is claimed here.
use crate::bwrap::status_text;
use crate::out_scan;
use crate::quota_check::{entry_count, quota_checks};
use crate::probe_core::{
    CaseDirs, EDIT_MARK, LaunchSpec, enter_supervisor, err, inspect_out, kernel_id_of,
    launch_case, runtime_mounts, sample_worker, sha256_host, verify_worker, worker_args,
};
use crate::wire::Reply;
use std::fs;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const NO_LIMIT_FILES: u64 = 1_000_000;
const NO_LIMIT_BYTES: u64 = 1_000_000_000;

fn edit_marker_present(host: &Path, format: &str) -> io::Result<bool> {
    let member = match format {
        "docx" => "word/document.xml",
        "xlsx" => "xl/sharedStrings.xml",
        "pptx" => "ppt/notesSlides/notesSlide1.xml",
        other => return err(format!("unknown format {other}")),
    };
    let output = Command::new("/usr/bin/unzip")
        .args(["-p"])
        .arg(host)
        .arg(member)
        .output()
        .map_err(|e| io::Error::other(format!("unzip spawn: {e}")))?;
    if !output.status.success() {
        return err(format!(
            "unzip -p failed for {format}: rc={} stderr={}",
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text.contains(EDIT_MARK))
}


pub fn baseline_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, limits, name, format, export_flag] = args else {
        return err("usage: baseline <worker> <instdir> <fixture-dir> <workdir> <limits> <name> <format> <export_pdf:0|1>");
    };
    let export_pdf = export_flag == "1";
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    enter_supervisor()?;
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = kernel_id_of(instdir)?;
    let began = Instant::now();
    let endpoint = format!("lok-sec-{}-{}", std::process::id(), name);
    let mut case = launch_case(
        workdir,
        name,
        worker,
        instdir,
        fixture_dir,
        &runtime,
        LaunchSpec {
            exec: "/app/ely-lok-worker",
            args: worker_args(&endpoint),
            cache: true,
            limits,
        },
        None,
    )?;
    println!(
        "BASELINE_LAUNCH case={name} format={format} limits={limits} ready_ok={} bwrap_child_pid={:?} status_line={:?}",
        case.ready_ok(),
        case.launched.child_pid,
        case.launched.status_line
    );
    if !case.ready_ok() {
        let status = case.launched.wait_exit(Duration::from_secs(10));
        case.log_tail(name, 8);
        case.cleanup(name);
        return err(format!(
            "worker did not listen; exit={:?}",
            status.map(|s| status_text(&s))
        ));
    }
    let ctx = format!("case={name} format={format} limits={limits}");
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id)?;
        sample_worker(&case, &format!("{ctx} phase=HELLO"));
        verify_worker(&case, &format!("{ctx} phase=HELLO"))?;
        case.build_id()?;
        let (doc_id, _) = case.load(&format!("/in/input.{format}"))?;
        sample_worker(&case, &format!("{ctx} phase=LOAD"));
        case.edit(format, doc_id)?;
        let saved = case.save(format, doc_id, &format!("/out/saved.{format}"))?;
        let marker = edit_marker_present(&saved, format)?;
        println!("EDIT_MARKER case={name} format={format} saved_marker_present={marker}");
        if !marker {
            return err(format!("saved {format} output missing edit marker"));
        }
        sample_worker(&case, &format!("{ctx} phase=SAVE"));
        let mut exported = false;
        if export_pdf {
            case.export_pdf(doc_id, "/out/export.pdf")?;
            exported = true;
        }
        case.close(doc_id)?;
        let status = case.shutdown()?;
        let (left, socket, temp) = case.cleanup(name);
        let summary = inspect_out(
            &case.dirs.out_dir,
            "baseline",
            name,
            NO_LIMIT_FILES,
            NO_LIMIT_BYTES,
        )
        .map_err(|e| io::Error::other(e.to_string()))?;
        let out_cache_exists = case.dirs.out_dir.join(".cache").exists();
        println!(
            "RESULT case={name} format={format} limits={limits} status={} total_ms={} events={} files={} bytes={}",
            status_text(&status),
            began.elapsed().as_millis(),
            case.conn.as_ref().map_or(0, |c| c.events),
            summary.file_count,
            summary.total_bytes
        );
        if !status.success() || !left.is_empty() || socket || temp {
            return err(format!(
                "cleanup failed: exit={} left={left:?} socket={socket} temp={temp}",
                status_text(&status)
            ));
        }
        if out_cache_exists {
            return err("hardened run wrote /out/.cache");
        }
        quota_checks(&case, name, format, &summary)?;
        println!(
            "BASELINE_OK case={name} format={format} files={} bytes={} export_pdf={exported}",
            summary.file_count, summary.total_bytes
        );
        Ok(())
    })();
    if let Err(error) = outcome {
        case.fail_cleanup(name, &error);
        return Err(error);
    }
    Ok(())
}

pub fn fsize_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, limits, name, format] = args else {
        return err("usage: fsize <worker> <instdir> <fixture-dir> <workdir> <limits> <name> <format>");
    };
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    enter_supervisor()?;
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = kernel_id_of(instdir)?;
    let began = Instant::now();
    let endpoint = format!("lok-sec-{}-{}", std::process::id(), name);
    let mut case = launch_case(
        workdir,
        name,
        worker,
        instdir,
        fixture_dir,
        &runtime,
        LaunchSpec {
            exec: "/app/ely-lok-worker",
            args: worker_args(&endpoint),
            cache: true,
            limits,
        },
        None,
    )?;
    println!(
        "FSIZE_LAUNCH case={name} format={format} limits={limits} ready_ok={} bwrap_child_pid={:?} status_line={:?}",
        case.ready_ok(),
        case.launched.child_pid,
        case.launched.status_line
    );
    if !case.ready_ok() {
        let status = case.launched.wait_exit(Duration::from_secs(10));
        case.log_tail(name, 12);
        println!(
            "FSIZE_READY_FAILED case={name} format={format} limits={limits} status={:?}",
            status.as_ref().map(status_text).unwrap_or_else(|e| format!("no_exit:{e}"))
        );
        let scan = inspect_out(
            &case.dirs.out_dir,
            "fsize",
            name,
            NO_LIMIT_FILES,
            NO_LIMIT_BYTES,
        );
        println!(
            "CLAIM_DECISION label={name} case={name} format={format} reject reason=worker_not_ready scan_ok={}",
            scan.as_ref().map(|s| s.accepted()).unwrap_or(false)
        );
        let error = io::Error::other(format!(
            "worker did not listen under fsize limit limits={limits}"
        ));
        case.fail_cleanup(name, &error);
        return Err(error);
    }
    let mut stopped = false;
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id)?;
        sample_worker(&case, &format!("case={name} format={format} limits={limits} phase=HELLO"));
        verify_worker(&case, &format!("case={name} format={format} limits={limits} phase=HELLO"))?;
        case.build_id()?;
        let (doc_id, _) = case.load(&format!("/in/input.{format}"))?;
        sample_worker(&case, &format!("case={name} format={format} limits={limits} phase=LOAD"));
        case.edit(format, doc_id)?;
        sample_worker(&case, &format!("case={name} format={format} limits={limits} phase=EDIT"));
        let guest_out = format!("/out/saved.{format}");
        let mut save_reply_ok = false;
        match case.save_request(format, doc_id, &guest_out) {
            Ok(Reply::Ok(_)) => {
                save_reply_ok = true;
                println!("SAVE_REPLY case={name} format={format} limits={limits} ok=true");
            }
            Ok(Reply::Err(text)) => {
                println!(
                    "SAVE_REPLY case={name} format={format} limits={limits} ok=false err={text:?}"
                );
            }
            Err(error) => {
                println!(
                    "SAVE_REPLY case={name} format={format} limits={limits} ok=false io_error={error}"
                );
            }
        }
        let host = case.dirs.out_dir.join(format!("saved.{format}"));
        let mut output_valid = false;
        if host.exists() {
            let data = fs::read(&host)?;
            let zip = out_scan::zip_check(&data);
            output_valid = zip.complete;
            println!(
                "FSIZE_OUTPUT case={name} format={format} limits={limits} present=true bytes={} zip_magic={} zip_eocd={} zip_complete={} entries={} sha256={}",
                data.len(),
                zip.magic_pk,
                zip.eocd,
                zip.complete,
                zip.entries,
                sha256_host(&host)
            );
        } else {
            println!(
                "FSIZE_OUTPUT case={name} format={format} limits={limits} present=false bytes=0"
            );
        }
        if save_reply_ok && output_valid {
            let _ = case.close(doc_id);
        }
        let (status_value, left, clean) = case.stop_and_cleanup(name, true);
        stopped = true;
        println!(
            "FSIZE_STOP case={name} format={format} limits={limits} status={status_value} token_left={left:?} clean={clean} total_ms={} events={}",
            began.elapsed().as_millis(),
            case.conn.as_ref().map_or(0, |c| c.events)
        );
        case.log_tail(name, 14);
        case.log_markers(name);
        let scan_result = inspect_out(
            &case.dirs.out_dir,
            "fsize",
            name,
            NO_LIMIT_FILES,
            NO_LIMIT_BYTES,
        );
        let scan_ok = scan_result.as_ref().map(|s| s.accepted()).unwrap_or(false);
        let worker_exit_ok = status_value == "code=0";
        let decision =
            out_scan::claim_decision(worker_exit_ok, save_reply_ok, output_valid, &scan_result);
        println!("CLAIM_DECISION label={name} case={name} format={format} {}", decision.label());
        let files: &[out_scan::FileFact] = match &scan_result {
            Ok(summary) => &summary.files,
            Err(_) => &[],
        };
        let publish_dir = case.dirs.root.join("publish");
        let copied = out_scan::publish_claimed(&case.dirs.out_dir, &publish_dir, &decision, files)?;
        let entries = entry_count(&publish_dir);
        println!(
            "PUBLISH_MODEL label={name} case={name} format={format} limits={limits} accepted={} copied_bytes={copied} publish_dir_exists={} publish_entries={entries}",
            decision.accepted(),
            publish_dir.exists()
        );
        let expected_accept = save_reply_ok && output_valid && worker_exit_ok && scan_ok;
        if decision.accepted() != expected_accept {
            return err("claim decision mismatch");
        }
        if !decision.accepted() && (copied != 0 || entries != 0) {
            return err("rejected claim published output");
        }
        if expected_accept && clean && left.is_empty() {
            let bytes = host.metadata().map(|m| m.len()).unwrap_or(0);
            println!("FSIZE_OK case={name} format={format} limits={limits} bytes={bytes}");
            return Ok(());
        }
        if !save_reply_ok {
            return err(format!(
                "FSIZE_SAVE_REFUSED case={name} format={format} limits={limits} (observed; claim rejected)"
            ));
        }
        if !output_valid {
            return err(format!(
                "FSIZE_PARTIAL_OUTPUT case={name} format={format} limits={limits} (observed; claim rejected)"
            ));
        }
        if !worker_exit_ok {
            return err(format!("FSIZE_WORKER_FAILED status={status_value}"));
        }
        if !clean || !left.is_empty() {
            return err(format!("FSIZE_CLEANUP_FAILED clean={clean} left={left:?}"));
        }
        err("FSIZE_UNEXPECTED")
    })();
    if let Err(error) = outcome {
        if !stopped {
            case.log_tail(name, 14);
            case.log_markers(name);
            let _ = inspect_out(
                &case.dirs.out_dir,
                "fsize",
                name,
                NO_LIMIT_FILES,
                NO_LIMIT_BYTES,
            );
            case.fail_cleanup(name, &error);
        }
        return Err(error);
    }
    Ok(())
}

pub fn target_exists_mode(args: &[String]) -> io::Result<()> {
    let [worker, instdir, fixture_dir, workdir, limits, name, format] = args else {
        return err("usage: target-exists <worker> <instdir> <fixture-dir> <workdir> <limits> <name> <format>");
    };
    let (worker, instdir, fixture_dir, workdir) = (
        Path::new(worker),
        Path::new(instdir),
        Path::new(fixture_dir),
        Path::new(workdir),
    );
    enter_supervisor()?;
    let runtime = runtime_mounts(workdir, worker, instdir)?;
    let kernel_id = kernel_id_of(instdir)?;
    let endpoint = format!("lok-sec-{}-{}", std::process::id(), name);
    let sentinel: Vec<u8> = b"SENTINEL-EXISTING-FILE-NKO120".to_vec();
    let target_rel = format!("saved.{format}");
    let prepare = |dirs: &CaseDirs| -> io::Result<()> {
        let path = dirs.out_dir.join(&target_rel);
        fs::write(&path, &sentinel)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        let set = out_scan::set_xattr(&path, "user.nko_probe", "pre");
        let meta = fs::metadata(&path)?;
        println!(
            "TARGET_PRE rel={target_rel} bytes={} mode=0o{:04o} uid={} gid={} xattr_set={:?} xattr={}",
            meta.len(),
            meta.mode() & 0o7777,
            meta.uid(),
            meta.gid(),
            set,
            out_scan::xattr_summary(&path)
        );
        Ok(())
    };
    let mut case = launch_case(
        workdir,
        name,
        worker,
        instdir,
        fixture_dir,
        &runtime,
        LaunchSpec {
            exec: "/app/ely-lok-worker",
            args: worker_args(&endpoint),
            cache: true,
            limits,
        },
        Some(&prepare),
    )?;
    println!(
        "TARGET_LAUNCH case={name} format={format} limits={limits} ready_ok={} bwrap_child_pid={:?}",
        case.ready_ok(),
        case.launched.child_pid
    );
    if !case.ready_ok() {
        let status = case.launched.wait_exit(Duration::from_secs(10));
        case.log_tail(name, 8);
        case.cleanup(name);
        return err(format!(
            "worker did not listen; exit={:?}",
            status.map(|s| status_text(&s))
        ));
    }
    let outcome = (|| -> io::Result<()> {
        case.hello(&kernel_id)?;
        verify_worker(&case, &format!("case={name} format={format} limits={limits} phase=HELLO"))?;
        case.build_id()?;
        let (doc_id, _) = case.load(&format!("/in/input.{format}"))?;
        case.edit(format, doc_id)?;
        let save_reply_ok = match case.save_request(format, doc_id, &format!("/out/{target_rel}"))? {
            Reply::Ok(_) => true,
            Reply::Err(text) => {
                println!("TARGET_SAVE_REPLY case={name} format={format} err={text:?}");
                false
            }
        };
        let path = case.dirs.out_dir.join(&target_rel);
        let data = fs::read(&path)?;
        let meta = fs::metadata(&path)?;
        let zip = out_scan::zip_check(&data);
        let xattr = out_scan::xattr_summary(&path);
        let overwritten = data != sentinel;
        let mode = meta.mode() & 0o7777;
        let mode_preserved = mode == 0o600;
        let xattr_preserved = xattr.contains("user.nko_probe");
        let marker = if zip.complete {
            edit_marker_present(&path, format).unwrap_or(false)
        } else {
            false
        };
        println!(
            "TARGET_RESULT case={name} format={format} save_reply_ok={save_reply_ok} overwritten={overwritten} bytes={} mode=0o{mode:04o} mode_preserved={mode_preserved} uid={} gid={} xattr={xattr} xattr_preserved={xattr_preserved} zip_complete={} entries={} edit_marker={marker} sha256={}",
            data.len(),
            meta.uid(),
            meta.gid(),
            zip.complete,
            zip.entries,
            sha256_host(&path)
        );
        if save_reply_ok {
            let _ = case.close(doc_id);
        }
        let (status_value, left, clean) = case.stop_and_cleanup(name, true);
        println!(
            "TARGET_STOP case={name} format={format} status={status_value} token_left={left:?} clean={clean}"
        );
        if status_value != "code=0" || !clean || !left.is_empty() {
            return err(format!(
                "target-exists cleanup failed: status={status_value} left={left:?} clean={clean}"
            ));
        }
        if !save_reply_ok {
            return err(format!("target-exists SAVE_AS refused for format={format}"));
        }
        println!("TARGET_OK case={name} format={format}");
        Ok(())
    })();
    if let Err(error) = outcome {
        case.fail_cleanup(name, &error);
        return Err(error);
    }
    Ok(())
}
