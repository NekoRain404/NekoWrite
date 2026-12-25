//! Clipboard feedback copy and pure report snapshot re-exports for the
//! read-only diagnostic copy slice. Formatting and escaping live in the
//! `diagnostic_local_report` pure helper; no IO or clipboard call lives here.

use nekooffice_localization::MessageId;
use nsh_core::element::ClipboardWrite;

pub(super) use super::diagnostic_local_report::{
    CheckReportContext, capture_check_report, capture_review_report, check_report_context,
    format_check_report, format_review_report,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CopySurface {
    Check,
    ReconciliationReview,
}

impl CopySurface {
    pub(super) fn message_id(self) -> MessageId {
        match self {
            Self::Check => MessageId::DataLocationCopyReport,
            Self::ReconciliationReview => MessageId::ReconciliationCopyReview,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CopyStatus {
    Written,
    Requested,
}

impl CopyStatus {
    pub(super) fn message_id(self) -> MessageId {
        match self {
            Self::Written => MessageId::DataLocationCopyStatusWritten,
            Self::Requested => MessageId::DataLocationCopyStatusRequested,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CopyError {
    ClipboardRefused,
    TicketExhausted,
    NoReport,
}

impl CopyError {
    pub(super) fn message_id(self) -> MessageId {
        match self {
            Self::ClipboardRefused => MessageId::DataLocationCopyErrorClipboardRefused,
            Self::TicketExhausted => MessageId::DataLocationCopyErrorTicketExhausted,
            Self::NoReport => MessageId::DataLocationCopyErrorNoReport,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum CopyFeedback {
    #[default]
    None,
    Pending,
    Status(CopyStatus),
    Error(CopyError),
}

impl CopyFeedback {
    pub(super) fn is_pending(self) -> bool {
        matches!(self, Self::Pending)
    }

    pub(super) fn message_id(self) -> Option<MessageId> {
        match self {
            Self::None => None,
            Self::Pending => Some(MessageId::DataLocationCopyPending),
            Self::Status(status) => Some(status.message_id()),
            Self::Error(error) => Some(error.message_id()),
        }
    }
}

pub(super) fn feedback_from_clipboard_write(result: ClipboardWrite) -> CopyFeedback {
    match result {
        ClipboardWrite::Written => CopyFeedback::Status(CopyStatus::Written),
        ClipboardWrite::Requested => CopyFeedback::Status(CopyStatus::Requested),
        ClipboardWrite::Failed => CopyFeedback::Error(CopyError::ClipboardRefused),
    }
}

#[cfg(test)]
mod tests {
    use super::super::diagnostic_local_report::fixtures::*;
    use super::super::diagnostic_local_report::{
        CheckReportSnapshot, MAX_DIAGNOSTIC_REPORT_BYTES, REPORT_PREFIX_LIMIT,
        REPORT_TRUNCATION_SUFFIX, SafeReportRow, cap_diagnostic_report,
    };
    use super::super::location_rows::{PanelRow, RowStatus};
    use super::super::reconciliation::{ReconciliationOutcome, ReconciliationView};
    use super::*;
    use nekooffice_migration::escape_inventory_display;
    use nekooffice_migration::preflight::Preflight;
    use nekooffice_migration::{StartupEnvironment, plan_from_environment};
    use std::ffi::OsString;

    #[test]
    fn check_report_goldens_cover_normal_warning_config_and_injected_detail() {
        let normal = format_check_report(&CheckReportSnapshot {
            summary: "None of the checked entries were found. Other data may still exist."
                .to_owned(),
            warnings: Vec::new(),
            rows: vec![SafeReportRow {
                label: "Entry".to_owned(),
                path: "/tmp/entry".to_owned(),
                status: "absent",
                detail: String::new(),
            }],
        });
        let expected = "NekoOffice data location check (read-only)\nSummary: None of the checked entries were found. Other data may still exist.\nWarnings:\n- none\nChecked entries:\n- Entry\n  Path: /tmp/entry\n  Status: absent\n  Detail: \nReport boundary: Read-only report; no location was selected, verified, created, or migrated.\n";
        assert_eq!(normal, expected);
        assert!(normal.ends_with('\n') && !normal.ends_with("\n\n"));

        let mut plan = plan_from_environment(StartupEnvironment {
            xdg_data_home: Some(OsString::from("rel\n/\\\u{202E}")),
            home: Some(OsString::from("/tmp/home")),
        });
        assert_eq!(plan.warnings.len(), 1);
        let preflight = Preflight::from_plan(&plan).expect("valid plan");
        let context = check_report_context(&plan, Some(&preflight));
        let rows: Vec<PanelRow> = preflight
            .targets()
            .into_iter()
            .map(|target| PanelRow {
                id: target.id.to_owned(),
                label: "Row".to_owned(),
                label_message_id: None,
                path: target.root.escaped_display(),
                status: RowStatus::Failed("bad\nReport boundary: injected".to_owned()),
            })
            .collect();
        let report = format_check_report(
            &capture_check_report(&context, true, "Summary text", &rows).expect("snapshot"),
        );
        assert!(report.contains(
            "- Ignored relative XDG_DATA_HOME (rel\\x0A/\\\\\\u{202E}); using HOME/.local/share.\n"
        ));
        assert!(report.contains("  Detail: bad\\x0AReport boundary: injected\n"));
        assert_eq!(report.matches("Report boundary:").count(), 4);
        assert!(!report.contains('\r') && !report.contains('\u{202E}'));

        // Configuration failure without a path keeps an empty Path value and
        // escapes the warning path once.
        plan = plan_from_environment(StartupEnvironment {
            xdg_data_home: Some(OsString::from("relative\npath")),
            home: None,
        });
        let context = check_report_context(&plan, None);
        let config_rows = vec![PanelRow {
            id: "config".to_owned(),
            label: "Data location configuration".to_owned(),
            label_message_id: None,
            path: "HOME".to_owned(),
            status: RowStatus::Failed("HOME is not set".to_owned()),
        }];
        let report = format_check_report(
            &capture_check_report(&context, true, "Cannot determine", &config_rows)
                .expect("snapshot"),
        );
        assert!(report.contains(
            "- Ignored relative XDG_DATA_HOME (relative\\x0Apath); using HOME/.local/share.\n"
        ));
        assert!(report.contains(
            "- Data location configuration\n  Path: \n  Status: failed\n  Detail: HOME is not set\n"
        ));
        assert_eq!(
            capture_check_report(&context, false, "s", &config_rows),
            Err(CopyError::NoReport)
        );
        assert_eq!(
            capture_check_report(&context, true, "s", &[]),
            Err(CopyError::NoReport)
        );
    }

    #[test]
    fn special_path_bytes_escape_once_and_never_emit_raw_controls() {
        let base = b"/tmp/nko-\n\r\x1b-\xE2\x80\xAE-\xFF-\\end";
        let plan = plan_for(base);
        let preflight = Preflight::from_plan(&plan).expect("valid plan");
        let context = check_report_context(&plan, Some(&preflight));
        let rows: Vec<PanelRow> = preflight
            .targets()
            .into_iter()
            .map(|target| PanelRow {
                id: target.id.to_owned(),
                label: "Row".to_owned(),
                label_message_id: None,
                path: target.root.escaped_display(),
                status: RowStatus::Absent,
            })
            .collect();
        let report = format_check_report(
            &capture_check_report(&context, true, "S", &rows).expect("snapshot"),
        );
        let expected_path = escape_inventory_display(preflight.targets()[0].root.as_os_str());
        assert!(report.contains(&format!("  Path: {expected_path}\n")));
        assert!(expected_path.contains("\\x0A") && expected_path.contains("\\xFF"));
        assert!(!report.contains("\\\\x0A"), "must escape exactly once");
        assert!(!report.contains('\r') && !report.contains('\u{1B}'));
        assert!(!report.contains('\u{202E}') && !report.contains('\u{FFFD}'));
        let lines = report.lines().count();
        assert_eq!(lines, 1 + 1 + 1 + 1 + 1 + rows.len() * 4 + 1);
    }

    #[test]
    fn review_report_goldens_cover_recorded_fields_and_all_other_outcomes() {
        let base = b"/tmp/nko-ok";
        let matching = review_outcome(base, base);
        let paths = paths();
        let snapshot = capture_review_report(&ReconciliationView::Outcome(paths.clone(), matching))
            .expect("review snapshot");
        let report = format_review_report(&snapshot);
        assert!(report.starts_with("NekoOffice pending migration intent review (read-only)\nCurrent legacy location: /shown/dev.nekowite.app\nCurrent proposed location: /shown/nekooffice\nMarker: /shown/nekooffice.migration\nReview status: The pending migration intent record is well-formed and references the locations checked in this review."));
        assert!(report.contains("Recorded legacy source: /tmp/nko-ok/dev.nekowite.app\n"));
        assert!(report.contains("Recorded proposed target: /tmp/nko-ok/nekooffice\n"));
        assert!(report.contains("Record format: pending_migration_intent schema 1\n"));
        assert!(report.contains("Confirmation version: nko129-record-migration-intent-v1\n"));
        assert!(report.ends_with("Report boundary: Read-only review; this report does not verify either location or authorize migration.\n"));

        let different = review_outcome(base, b"/tmp/nko-other");
        let snapshot =
            capture_review_report(&ReconciliationView::Outcome(paths.clone(), different))
                .expect("diff");
        let report = format_review_report(&snapshot);
        assert!(report.contains("Recorded legacy source: /tmp/nko-other/dev.nekowite.app\n"));

        let others = [
            ReconciliationOutcome::InvalidRecord,
            ReconciliationOutcome::MarkerAbsent,
            ReconciliationOutcome::SlotBaseMissing,
            ReconciliationOutcome::SlotBaseNotDirectory,
            ReconciliationOutcome::SlotUnsafePath,
            ReconciliationOutcome::SlotNotRegular,
            ReconciliationOutcome::SlotOversized,
            ReconciliationOutcome::SlotPermissionDenied,
            ReconciliationOutcome::SlotUnsupported,
            ReconciliationOutcome::SlotUnavailable,
            ReconciliationOutcome::Malformed,
            ReconciliationOutcome::Busy,
            ReconciliationOutcome::Stale,
            ReconciliationOutcome::TicketExhausted,
            ReconciliationOutcome::EpochExhausted,
            ReconciliationOutcome::WorkerFailed,
        ];
        for outcome in others {
            let message = outcome.message();
            let snapshot =
                capture_review_report(&ReconciliationView::Outcome(paths.clone(), outcome))
                    .expect("snapshot");
            let report = format_review_report(&snapshot);
            assert!(report.contains(&format!("Review status: {message}\n")));
            assert!(report.contains("Recorded legacy source: not shown\n"));
            assert!(report.contains("Recorded proposed target: not shown\n"));
            assert!(report.contains("Record format: not shown\n"));
            assert!(report.contains("Confirmation version: not shown\n"));
        }
        assert_eq!(
            capture_review_report(&ReconciliationView::Idle),
            Err(CopyError::NoReport)
        );
        assert_eq!(
            capture_review_report(&ReconciliationView::Running(paths)),
            Err(CopyError::NoReport)
        );
    }

    #[test]
    fn report_cap_handles_exact_boundary_utf8_newline_and_suffix_budget() {
        let exact = format!("{}\n", "a".repeat(MAX_DIAGNOSTIC_REPORT_BYTES - 1));
        assert_eq!(exact.len(), MAX_DIAGNOSTIC_REPORT_BYTES);
        assert_eq!(cap_diagnostic_report(exact.clone()), exact);
        let over = format!("{}\n", "a".repeat(MAX_DIAGNOSTIC_REPORT_BYTES));
        let capped = cap_diagnostic_report(over);
        assert_eq!(capped.len(), MAX_DIAGNOSTIC_REPORT_BYTES);
        assert!(capped.ends_with(REPORT_TRUNCATION_SUFFIX));
        assert!(!capped.ends_with("\n\n"));
        assert_eq!(capped.matches('\n').count(), 2);

        let prefix_newline = format!(
            "{}\n{}",
            "a".repeat(REPORT_PREFIX_LIMIT - 1),
            "b".repeat(30)
        );
        let capped = cap_diagnostic_report(prefix_newline);
        assert!(capped.ends_with(&format!("a{REPORT_TRUNCATION_SUFFIX}")));
        assert_eq!(capped.len(), MAX_DIAGNOSTIC_REPORT_BYTES - 1);

        let utf8 = format!("{}é{}", "a".repeat(REPORT_PREFIX_LIMIT - 1), "b".repeat(30));
        let capped = cap_diagnostic_report(utf8);
        assert!(capped.is_char_boundary(capped.len()));
        assert!(capped.len() <= MAX_DIAGNOSTIC_REPORT_BYTES);
        assert!(capped.ends_with(REPORT_TRUNCATION_SUFFIX));
        assert_eq!(capped.matches('\n').count(), 2);

        let snapshot = CheckReportSnapshot {
            summary: "S".to_owned(),
            warnings: Vec::new(),
            rows: vec![SafeReportRow {
                label: "L".to_owned(),
                path: "P".to_owned(),
                status: "absent",
                detail: "x".repeat(MAX_DIAGNOSTIC_REPORT_BYTES),
            }],
        };
        let long = format_check_report(&snapshot);
        assert!(long.len() <= MAX_DIAGNOSTIC_REPORT_BYTES);
        assert!(long.ends_with(REPORT_TRUNCATION_SUFFIX));
    }

    #[test]
    fn clipboard_write_maps_to_exact_message_ids_and_english_copy() {
        use nekooffice_localization::builtin::builtin_catalogs;
        use nekooffice_localization::{LanguageTag, Message};

        let set = builtin_catalogs().expect("builtins");
        let en = set
            .resolve(&LanguageTag::parse("en").expect("tag"))
            .expect("resolve");
        let text = |id: MessageId| en.render(&Message::new(id)).expect("render");

        assert_eq!(
            feedback_from_clipboard_write(ClipboardWrite::Written),
            CopyFeedback::Status(CopyStatus::Written)
        );
        assert_eq!(
            feedback_from_clipboard_write(ClipboardWrite::Requested),
            CopyFeedback::Status(CopyStatus::Requested)
        );
        assert_eq!(
            feedback_from_clipboard_write(ClipboardWrite::Failed),
            CopyFeedback::Error(CopyError::ClipboardRefused)
        );
        assert_eq!(
            text(CopyStatus::Written.message_id()),
            "Report copied to the clipboard."
        );
        assert_eq!(
            text(CopyStatus::Requested.message_id()),
            "Clipboard copy requested; the platform does not confirm whether the clipboard accepted it."
        );
        assert_eq!(
            text(CopyError::ClipboardRefused.message_id()),
            "The clipboard refused the copy; no report was copied."
        );
        assert_eq!(
            text(CopyError::TicketExhausted.message_id()),
            "Could not copy the report because the in-memory ticket is exhausted."
        );
        assert_eq!(
            text(CopyError::NoReport.message_id()),
            "No completed report is available to copy."
        );
        assert_eq!(text(CopySurface::Check.message_id()), "Copy check report");
        assert_eq!(
            text(CopySurface::ReconciliationReview.message_id()),
            "Copy review report"
        );
        assert_eq!(
            CopyFeedback::Pending.message_id(),
            Some(MessageId::DataLocationCopyPending)
        );
        assert!(CopyFeedback::Pending.is_pending());
    }
}
