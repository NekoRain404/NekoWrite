// Deterministic selftest for the probe-side scan_out / claim / publish model
// (no worker involved; synthetic files under the probe .work directory).
use crate::out_scan::{self, ClaimDecision, ScanErrorKind, ScanSummary};
use crate::probe_core::err;
use std::env;
use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::Path;

fn expect(cond: bool, what: &str) -> io::Result<()> {
    if cond {
        Ok(())
    } else {
        Err(io::Error::other(format!("SCAN_SELFTEST_FAIL {what}")))
    }
}

fn scan(
    path: &Path,
    max_files: u64,
    max_bytes: u64,
) -> io::Result<Result<ScanSummary, out_scan::ScanError>> {
    Ok(out_scan::scan_out(path, max_files, max_bytes))
}

fn reject_reason(decision: &ClaimDecision) -> String {
    match decision {
        ClaimDecision::Accept { .. } => "accept".to_string(),
        ClaimDecision::Reject { reason } => reason.clone(),
    }
}

pub fn selftest_mode(args: &[String]) -> io::Result<()> {
    let [workdir] = args else {
        return err("usage: quota-selftest <workdir>");
    };
    let root = Path::new(workdir).join("scan-selftest");
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&root)?;
    let mut cases = 0u32;

    let empty = root.join("empty");
    fs::create_dir_all(&empty)?;
    let summary = scan(&empty, 10, 1000)?
        .map_err(|e| io::Error::other(format!("empty scan failed: {e}")))?;
    expect(
        summary.file_count == 0 && summary.total_bytes == 0 && summary.accepted(),
        "empty accept",
    )?;
    println!(
        "SCAN_CASE label=empty file_count={} total_bytes={} dir_count={} accepted={}",
        summary.file_count,
        summary.total_bytes,
        summary.dir_count,
        summary.accepted()
    );
    cases += 1;

    let mixed = root.join("mixed");
    fs::create_dir_all(mixed.join("sub"))?;
    fs::write(mixed.join("a.txt"), b"0123456789")?;
    fs::write(mixed.join("sub/b.bin"), vec![0u8; 20])?;
    fs::write(mixed.join("sub/c.bin"), b"")?;
    let summary = scan(&mixed, 4, 31)?
        .map_err(|e| io::Error::other(format!("mixed scan failed: {e}")))?;
    let names: Vec<&str> = summary.files.iter().map(|f| f.rel.as_str()).collect();
    expect(
        summary.file_count == 3
            && summary.total_bytes == 30
            && summary.dir_count == 1
            && summary.accepted(),
        "mixed accept",
    )?;
    expect(
        names == vec!["a.txt", "sub/b.bin", "sub/c.bin"],
        "mixed deterministic order",
    )?;
    println!(
        "SCAN_CASE label=mixed file_count={} total_bytes={} dir_count={} max_files=4 max_total_bytes=31 accepted={}",
        summary.file_count,
        summary.total_bytes,
        summary.dir_count,
        summary.accepted()
    );
    cases += 1;

    let exact = scan(&mixed, 3, 30)?.map_err(|e| io::Error::other(e.to_string()))?;
    expect(exact.accepted() && !exact.exceeded_files && !exact.exceeded_bytes, "exact cap")?;
    println!(
        "SCAN_CASE label=exact_cap file_count={} total_bytes={} max_files=3 max_total_bytes=30 accepted={}",
        exact.file_count,
        exact.total_bytes,
        exact.accepted()
    );
    cases += 1;

    let bytes_bad = scan(&mixed, 4, 29)?.map_err(|e| io::Error::other(e.to_string()))?;
    expect(
        !bytes_bad.accepted()
            && bytes_bad.exceeded_bytes
            && !bytes_bad.exceeded_files
            && bytes_bad.reject_reason() == Some("quota_bytes_exceeded"),
        "bytes reject",
    )?;
    println!(
        "SCAN_CASE label=bytes_reject file_count={} total_bytes={} max_files=4 max_total_bytes=29 exceeded_files={} exceeded_bytes={} accepted={}",
        bytes_bad.file_count,
        bytes_bad.total_bytes,
        bytes_bad.exceeded_files,
        bytes_bad.exceeded_bytes,
        bytes_bad.accepted()
    );
    cases += 1;

    let files_bad = scan(&mixed, 2, 31)?.map_err(|e| io::Error::other(e.to_string()))?;
    expect(
        !files_bad.accepted()
            && files_bad.exceeded_files
            && !files_bad.exceeded_bytes
            && files_bad.reject_reason() == Some("quota_files_exceeded"),
        "files reject",
    )?;
    println!(
        "SCAN_CASE label=files_reject file_count={} total_bytes={} max_files=2 max_total_bytes=31 exceeded_files={} exceeded_bytes={} accepted={}",
        files_bad.file_count,
        files_bad.total_bytes,
        files_bad.exceeded_files,
        files_bad.exceeded_bytes,
        files_bad.accepted()
    );
    cases += 1;

    let outside = root.join("outside.txt");
    fs::write(&outside, b"OUTSIDE")?;
    let sym_file = root.join("symlink-file");
    fs::create_dir_all(&sym_file)?;
    symlink(&outside, sym_file.join("link"))?;
    let error = scan(&sym_file, 10, 1000)?
        .err()
        .ok_or_else(|| io::Error::other("symlink to file was followed"))?;
    expect(
        error.kind == ScanErrorKind::Symlink && error.rel == "link",
        "symlink file fail closed",
    )?;
    println!(
        "SCAN_CASE label=symlink_file kind={} rel={} fail_closed=true",
        error.kind, error.rel
    );
    cases += 1;

    let sym_dangling = root.join("symlink-dangling");
    fs::create_dir_all(&sym_dangling)?;
    symlink(root.join("missing-target"), sym_dangling.join("dangling"))?;
    let error = scan(&sym_dangling, 10, 1000)?
        .err()
        .ok_or_else(|| io::Error::other("dangling symlink was followed"))?;
    expect(
        error.kind == ScanErrorKind::Symlink && error.rel == "dangling",
        "dangling symlink fail closed",
    )?;
    println!(
        "SCAN_CASE label=symlink_dangling kind={} rel={} fail_closed=true",
        error.kind, error.rel
    );
    cases += 1;

    let sym_root = root.join("symlink-root");
    symlink(&mixed, &sym_root)?;
    let error = scan(&sym_root, 10, 1000)?
        .err()
        .ok_or_else(|| io::Error::other("symlink root was followed"))?;
    expect(
        error.kind == ScanErrorKind::Symlink && error.rel == ".",
        "symlink root fail closed",
    )?;
    println!(
        "SCAN_CASE label=symlink_root kind={} rel={} fail_closed=true",
        error.kind, error.rel
    );
    cases += 1;

    let nonregular = root.join("nonregular");
    fs::create_dir_all(&nonregular)?;
    let old = env::current_dir()?;
    env::set_current_dir(&nonregular)?;
    let listener = UnixListener::bind("s.sock");
    env::set_current_dir(&old)?;
    let listener = listener?;
    let error = scan(&nonregular, 10, 1000)?
        .err()
        .ok_or_else(|| io::Error::other("non-regular entry was counted"))?;
    expect(
        error.kind == ScanErrorKind::NonRegular && error.rel == "s.sock",
        "non-regular fail closed",
    )?;
    println!(
        "SCAN_CASE label=nonregular kind={} rel={} fail_closed=true",
        error.kind, error.rel
    );
    drop(listener);
    cases += 1;

    let unreadable_dir = root.join("unreadable-dir");
    let locked_dir = unreadable_dir.join("secret");
    fs::create_dir_all(&locked_dir)?;
    fs::write(locked_dir.join("x.txt"), b"x")?;
    fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o000))?;
    let result = scan(&unreadable_dir, 10, 1000)?;
    fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o700))?;
    let error = result
        .err()
        .ok_or_else(|| io::Error::other("unreadable dir was counted"))?;
    expect(error.kind == ScanErrorKind::Unreadable, "unreadable dir fail closed")?;
    println!(
        "SCAN_CASE label=unreadable_dir kind={} rel={} fail_closed=true",
        error.kind, error.rel
    );
    cases += 1;

    let unreadable_file = root.join("unreadable-file");
    fs::create_dir_all(&unreadable_file)?;
    let locked_file = unreadable_file.join("locked");
    fs::write(&locked_file, b"locked")?;
    fs::set_permissions(&locked_file, fs::Permissions::from_mode(0o000))?;
    let result = scan(&unreadable_file, 10, 1000)?;
    fs::set_permissions(&locked_file, fs::Permissions::from_mode(0o600))?;
    let error = result
        .err()
        .ok_or_else(|| io::Error::other("unreadable file was counted"))?;
    expect(error.kind == ScanErrorKind::Unreadable, "unreadable file fail closed")?;
    println!(
        "SCAN_CASE label=unreadable_file kind={} rel={} fail_closed=true",
        error.kind, error.rel
    );
    cases += 1;

    let error = scan(&root.join("missing-dir"), 10, 1000)?
        .err()
        .ok_or_else(|| io::Error::other("missing dir was accepted"))?;
    expect(error.kind == ScanErrorKind::Missing, "missing fail closed")?;
    println!(
        "SCAN_CASE label=missing kind={} rel={} fail_closed=true",
        error.kind, error.rel
    );
    cases += 1;

    let error = scan(&outside, 10, 1000)?
        .err()
        .ok_or_else(|| io::Error::other("regular file root was accepted"))?;
    expect(error.kind == ScanErrorKind::NotDir, "not-dir fail closed")?;
    println!(
        "SCAN_CASE label=not_dir kind={} rel={} fail_closed=true",
        error.kind, error.rel
    );
    cases += 1;

    let ok_summary = scan(&mixed, 100, 1000)?
        .map_err(|e| io::Error::other(format!("ok summary failed: {e}")))?;
    let ok_result: Result<ScanSummary, out_scan::ScanError> = Ok(ok_summary.clone());
    let accept = out_scan::claim_decision(true, true, true, &ok_result);
    expect(accept.accepted(), "claim accept")?;
    println!("SCAN_CASE label=claim_accept decision={}", accept.label());
    cases += 1;

    let decision = out_scan::claim_decision(false, true, true, &ok_result);
    expect(
        reject_reason(&decision) == "worker_exit_not_success",
        "claim worker exit reject",
    )?;
    println!("SCAN_CASE label=claim_worker_exit_reject decision={}", decision.label());
    cases += 1;

    let decision = out_scan::claim_decision(true, false, true, &ok_result);
    expect(
        reject_reason(&decision) == "save_reply_not_ok",
        "claim save refused reject",
    )?;
    println!("SCAN_CASE label=claim_save_refused_reject decision={}", decision.label());
    cases += 1;

    let decision = out_scan::claim_decision(true, true, false, &ok_result);
    expect(
        reject_reason(&decision) == "output_incomplete_or_invalid",
        "claim incomplete reject",
    )?;
    println!("SCAN_CASE label=claim_incomplete_reject decision={}", decision.label());
    cases += 1;

    let scan_error = out_scan::scan_out(&sym_file, 100, 1000);
    let decision = out_scan::claim_decision(true, true, true, &scan_error);
    expect(
        reject_reason(&decision).starts_with("scan_fail_closed:"),
        "claim scan error reject",
    )?;
    println!("SCAN_CASE label=claim_scan_error_reject decision={}", decision.label());
    cases += 1;

    let bytes_result: Result<ScanSummary, out_scan::ScanError> = Ok(bytes_bad.clone());
    let decision = out_scan::claim_decision(true, true, true, &bytes_result);
    expect(
        reject_reason(&decision) == "quota_bytes_exceeded",
        "claim quota bytes reject",
    )?;
    println!("SCAN_CASE label=claim_quota_bytes_reject decision={}", decision.label());
    cases += 1;

    let files_result: Result<ScanSummary, out_scan::ScanError> = Ok(files_bad.clone());
    let decision = out_scan::claim_decision(true, true, true, &files_result);
    expect(
        reject_reason(&decision) == "quota_files_exceeded",
        "claim quota files reject",
    )?;
    println!("SCAN_CASE label=claim_quota_files_reject decision={}", decision.label());
    cases += 1;

    let publish_reject = root.join("publish-reject");
    let copied = out_scan::publish_claimed(
        &mixed,
        &publish_reject,
        &out_scan::claim_decision(true, true, true, &bytes_result),
        &bytes_bad.files,
    )?;
    expect(copied == 0 && !publish_reject.exists(), "publish reject stays empty")?;
    println!(
        "SCAN_CASE label=publish_reject copied_bytes={copied} publish_exists={} published_files=0",
        publish_reject.exists()
    );
    cases += 1;

    let publish_accept = root.join("publish-accept");
    let copied = out_scan::publish_claimed(&mixed, &publish_accept, &accept, &ok_summary.files)?;
    let copied_summary = scan(&publish_accept, 10, 1000)?
        .map_err(|e| io::Error::other(format!("published scan failed: {e}")))?;
    expect(
        copied == 30 && copied_summary.file_count == 3 && copied_summary.total_bytes == 30,
        "publish accept copies",
    )?;
    println!(
        "SCAN_CASE label=publish_accept copied_bytes={copied} file_count={} total_bytes={} accepted={}",
        copied_summary.file_count,
        copied_summary.total_bytes,
        copied_summary.accepted()
    );
    cases += 1;

    println!("SCAN_SELFTEST_OK cases={cases}");
    fs::remove_dir_all(&root)?;
    println!("SCAN_SELFTEST_CLEANED root_exists={}", root.exists());
    Ok(())
}
