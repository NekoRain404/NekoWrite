// Probe-local quota three-state checks on a real /out scan, plus the
// probe-only unclaimed-copy reject/cleanup model. Not a product API.
use crate::out_scan;
use crate::probe_core::{Case, err};
use std::fs;
use std::io;
use std::path::Path;

pub fn entry_count(dir: &Path) -> usize {
    if !dir.exists() {
        return 0;
    }
    let mut count = 0usize;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        if let Ok(entries) = fs::read_dir(&current) {
            for entry in entries.flatten() {
                count += 1;
                if entry.path().is_dir() {
                    stack.push(entry.path());
                }
            }
        }
    }
    count
}

pub fn quota_checks(
    case: &Case,
    name: &str,
    format: &str,
    summary: &out_scan::ScanSummary,
) -> io::Result<()> {
    let out_dir = &case.dirs.out_dir;
    let files = summary.file_count;
    let bytes = summary.total_bytes;
    let print_scan = |label: &str, scan: &out_scan::ScanSummary| {
        println!(
            "QUOTA_SCAN label={label} case={name} format={format} max_files={} max_total_bytes={} file_count={} total_bytes={} exceeded_files={} exceeded_bytes={} accepted={}",
            scan.max_files,
            scan.max_total_bytes,
            scan.file_count,
            scan.total_bytes,
            scan.exceeded_files,
            scan.exceeded_bytes,
            scan.accepted()
        );
    };

    let sufficient = out_scan::scan_out(out_dir, files + 1, bytes + 1)
        .map_err(|e| io::Error::other(format!("sufficient scan failed: {e}")))?;
    print_scan("sufficient", &sufficient);
    let accept_decision = out_scan::claim_decision(true, true, true, &Ok(sufficient.clone()));
    println!("CLAIM_DECISION label=sufficient case={name} format={format} {}", accept_decision.label());
    if !accept_decision.accepted() {
        return err("sufficient quota was not accepted");
    }

    let bytes_res = out_scan::scan_out(out_dir, files + 1, bytes.saturating_sub(1))
        .map_err(|e| io::Error::other(format!("bytes reject scan failed: {e}")))?;
    print_scan("bytes_over_reject", &bytes_res);
    let bytes_decision = out_scan::claim_decision(true, true, true, &Ok(bytes_res.clone()));
    println!("CLAIM_DECISION label=bytes_over_reject case={name} format={format} {}", bytes_decision.label());
    match &bytes_decision {
        out_scan::ClaimDecision::Reject { reason } if reason == "quota_bytes_exceeded" => {}
        other => return err(format!("bytes overrun decision unexpected: {}", other.label())),
    }
    if !bytes_res.exceeded_bytes || bytes_res.exceeded_files {
        return err("bytes overrun flags unexpected");
    }
    let publish_bytes = case.dirs.root.join("publish-reject-bytes");
    let copied = out_scan::publish_claimed(out_dir, &publish_bytes, &bytes_decision, &bytes_res.files)?;
    let entries = entry_count(&publish_bytes);
    println!(
        "PUBLISH_MODEL label=bytes_over_reject case={name} format={format} accepted=false copied_bytes={copied} publish_dir_exists={} publish_entries={entries}",
        publish_bytes.exists()
    );
    if copied != 0 || entries != 0 {
        return err("quota reject published output");
    }

    let files_res = out_scan::scan_out(out_dir, files.saturating_sub(1), bytes + 1)
        .map_err(|e| io::Error::other(format!("files reject scan failed: {e}")))?;
    print_scan("files_over_reject", &files_res);
    let files_decision = out_scan::claim_decision(true, true, true, &Ok(files_res.clone()));
    println!("CLAIM_DECISION label=files_over_reject case={name} format={format} {}", files_decision.label());
    match &files_decision {
        out_scan::ClaimDecision::Reject { reason } if reason == "quota_files_exceeded" => {}
        other => return err(format!("files overrun decision unexpected: {}", other.label())),
    }
    if !files_res.exceeded_files || files_res.exceeded_bytes {
        return err("files overrun flags unexpected");
    }
    let publish_files = case.dirs.root.join("publish-reject-files");
    let copied_files =
        out_scan::publish_claimed(out_dir, &publish_files, &files_decision, &files_res.files)?;
    let entries_files = entry_count(&publish_files);
    println!(
        "PUBLISH_MODEL label=files_over_reject case={name} format={format} accepted=false copied_bytes={copied_files} publish_dir_exists={} publish_entries={entries_files}",
        publish_files.exists()
    );
    if copied_files != 0 || entries_files != 0 {
        return err("quota files reject published output");
    }

    // Demonstrate reject + unclaimed-output cleanup on a probe-owned copy:
    // the supervisor must not delete /out after spawn (checked above by the
    // original out still scanning); a probe-local claim reject publishes
    // nothing; the harness then removes only its own copy under .work.
    let reject_copy = case.dirs.root.join("quota-reject-copy-out");
    out_scan::copy_tree_regular(out_dir, &reject_copy, &summary.files)?;
    let reject_scan = out_scan::scan_out(&reject_copy, files + 1, bytes.saturating_sub(1))
        .map_err(|e| io::Error::other(format!("reject copy scan failed: {e}")))?;
    let reject_decision = out_scan::claim_decision(true, true, true, &Ok(reject_scan.clone()));
    let reject_publish = case.dirs.root.join("publish-reject-copy");
    let reject_copied =
        out_scan::publish_claimed(&reject_copy, &reject_publish, &reject_decision, &reject_scan.files)?;
    println!(
        "QUOTA_REJECT_COPY case={name} format={format} copy_file_count={} copy_total_bytes={} accepted={} publish_copied_bytes={reject_copied} publish_entries={}",
        reject_scan.file_count,
        reject_scan.total_bytes,
        reject_decision.accepted(),
        entry_count(&reject_publish)
    );
    if reject_decision.accepted() || reject_copied != 0 || entry_count(&reject_publish) != 0 {
        return err("reject copy was accepted or published");
    }
    let copy_entries = entry_count(&reject_copy);
    fs::remove_dir_all(&reject_copy)?;
    println!(
        "UNCLAIMED_CLEANUP probe_only=true case={name} format={format} removed_entries={copy_entries} post_exists={}",
        reject_copy.exists()
    );
    let original = out_scan::scan_out(out_dir, files + 1, bytes + 1)
        .map_err(|e| io::Error::other(format!("original out rescan failed: {e}")))?;
    println!(
        "ORIGINAL_OUT_KEPT case={name} format={format} file_count={} total_bytes={} accepted={}",
        original.file_count,
        original.total_bytes,
        original.accepted()
    );
    if original.file_count != files || original.total_bytes != bytes {
        return err("original /out changed after reject-copy cleanup");
    }
    Ok(())
}
