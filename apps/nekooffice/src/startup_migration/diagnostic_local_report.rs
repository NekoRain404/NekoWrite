//! Pure helper for bounded read-only diagnostic report snapshots and plain
//! text formatting. Re-exported by `diagnostic_report`; no state or IO lives
//! here.

use std::ffi::OsStr;

use nekooffice_migration::preflight::Preflight;
use nekooffice_migration::{StartupPlan, StartupWarning, escape_inventory_display};

use super::diagnostic_report::CopyError;
use super::location_rows::{PanelRow, RowStatus};
use super::reconciliation::ReconciliationView;

pub(super) const MAX_DIAGNOSTIC_REPORT_BYTES: usize = 16_384;
pub(super) const REPORT_TRUNCATION_SUFFIX: &str = "\n[report truncated]\n";
pub(super) const REPORT_PREFIX_LIMIT: usize = MAX_DIAGNOSTIC_REPORT_BYTES - 20;
const CHECK_REPORT_TITLE: &str = "NekoOffice data location check (read-only)";
const CHECK_REPORT_BOUNDARY: &str =
    "Report boundary: Read-only report; no location was selected, verified, created, or migrated.";
const REVIEW_REPORT_TITLE: &str = "NekoOffice pending migration intent review (read-only)";
const REVIEW_REPORT_BOUNDARY: &str = "Report boundary: Read-only review; this report does not verify either location or authorize migration.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CheckReportContext {
    safe_warnings: Vec<String>,
    safe_paths: Vec<(String, String)>,
}

pub(super) fn check_report_context(
    plan: &StartupPlan,
    preflight: Option<&Preflight>,
) -> CheckReportContext {
    let safe_warnings = plan
        .warnings
        .iter()
        .map(|warning| match warning {
            StartupWarning::RelativeXdgDataHomeIgnored { path } => format!(
                "Ignored relative XDG_DATA_HOME ({}); using HOME/.local/share.",
                escape_inventory_display(path.as_os_str())
            ),
        })
        .collect();
    let config_path = plan
        .configuration_failure
        .as_ref()
        .and_then(|failure| failure.path.as_ref())
        .map(|path| escape_inventory_display(path.as_os_str()))
        .unwrap_or_default();
    let mut safe_paths = vec![("config".to_owned(), config_path)];
    if let Some(preflight) = preflight {
        for target in preflight.targets() {
            safe_paths.push((
                target.id.to_owned(),
                escape_inventory_display(target.root.as_os_str()),
            ));
        }
    }
    CheckReportContext {
        safe_warnings,
        safe_paths,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SafeReportRow {
    pub(super) label: String,
    pub(super) path: String,
    pub(super) status: &'static str,
    pub(super) detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CheckReportSnapshot {
    pub(super) summary: String,
    pub(super) warnings: Vec<String>,
    pub(super) rows: Vec<SafeReportRow>,
}

pub(super) fn capture_check_report(
    context: &CheckReportContext,
    check_completed: bool,
    summary: &str,
    rows: &[PanelRow],
) -> Result<CheckReportSnapshot, CopyError> {
    if !check_completed || rows.is_empty() {
        return Err(CopyError::NoReport);
    }
    let rows = rows
        .iter()
        .map(|row| SafeReportRow {
            label: escape_inventory_display(OsStr::new(&row.label)),
            path: context
                .safe_paths
                .iter()
                .find(|(id, _)| id == &row.id)
                .map(|(_, path)| path.clone())
                .unwrap_or_default(),
            status: row.status.label(),
            detail: match &row.status {
                RowStatus::Failed(detail) => escape_inventory_display(OsStr::new(detail)),
                _ => String::new(),
            },
        })
        .collect();
    Ok(CheckReportSnapshot {
        summary: summary.to_owned(),
        warnings: context.safe_warnings.clone(),
        rows,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReviewReportSnapshot {
    pub(super) current_source: String,
    pub(super) current_target: String,
    pub(super) marker: String,
    pub(super) review_status: String,
    pub(super) recorded_source: String,
    pub(super) recorded_target: String,
    pub(super) record_format: String,
    pub(super) confirmation_version: String,
}

pub(super) fn capture_review_report(
    view: &ReconciliationView,
) -> Result<ReviewReportSnapshot, CopyError> {
    let ReconciliationView::Outcome(paths, outcome) = view else {
        return Err(CopyError::NoReport);
    };
    let (recorded_source, recorded_target, record_format, confirmation_version) =
        match outcome.summary() {
            Some(summary) => (
                summary.source_display().to_owned(),
                summary.target_display().to_owned(),
                summary.format().to_owned(),
                summary.confirmation_version().to_owned(),
            ),
            None => (
                "not shown".to_owned(),
                "not shown".to_owned(),
                "not shown".to_owned(),
                "not shown".to_owned(),
            ),
        };
    Ok(ReviewReportSnapshot {
        current_source: paths.source_display.clone(),
        current_target: paths.target_display.clone(),
        marker: paths.marker_display.clone(),
        review_status: outcome.message().to_owned(),
        recorded_source,
        recorded_target,
        record_format,
        confirmation_version,
    })
}

fn push_line(out: &mut String, line: &str) {
    out.push_str(line);
    out.push('\n');
}

pub(super) fn cap_diagnostic_report(text: String) -> String {
    if text.len() <= MAX_DIAGNOSTIC_REPORT_BYTES {
        return text;
    }
    let mut cut = REPORT_PREFIX_LIMIT.min(text.len());
    while cut > 0 && !text.is_char_boundary(cut) {
        cut -= 1;
    }
    let prefix = &text[..cut];
    let prefix = prefix.strip_suffix('\n').unwrap_or(prefix);
    let mut capped = String::with_capacity(prefix.len() + REPORT_TRUNCATION_SUFFIX.len());
    capped.push_str(prefix);
    capped.push_str(REPORT_TRUNCATION_SUFFIX);
    capped
}

pub(super) fn format_check_report(snapshot: &CheckReportSnapshot) -> String {
    let mut report = String::new();
    push_line(&mut report, CHECK_REPORT_TITLE);
    push_line(&mut report, &format!("Summary: {}", snapshot.summary));
    push_line(&mut report, "Warnings:");
    if snapshot.warnings.is_empty() {
        push_line(&mut report, "- none");
    } else {
        for warning in &snapshot.warnings {
            push_line(&mut report, &format!("- {warning}"));
        }
    }
    push_line(&mut report, "Checked entries:");
    for row in &snapshot.rows {
        push_line(&mut report, &format!("- {}", row.label));
        push_line(&mut report, &format!("  Path: {}", row.path));
        push_line(&mut report, &format!("  Status: {}", row.status));
        push_line(&mut report, &format!("  Detail: {}", row.detail));
    }
    push_line(&mut report, CHECK_REPORT_BOUNDARY);
    cap_diagnostic_report(report)
}

pub(super) fn format_review_report(snapshot: &ReviewReportSnapshot) -> String {
    let mut report = String::new();
    push_line(&mut report, REVIEW_REPORT_TITLE);
    push_line(
        &mut report,
        &format!("Current legacy location: {}", snapshot.current_source),
    );
    push_line(
        &mut report,
        &format!("Current proposed location: {}", snapshot.current_target),
    );
    push_line(&mut report, &format!("Marker: {}", snapshot.marker));
    push_line(
        &mut report,
        &format!("Review status: {}", snapshot.review_status),
    );
    push_line(
        &mut report,
        &format!("Recorded legacy source: {}", snapshot.recorded_source),
    );
    push_line(
        &mut report,
        &format!("Recorded proposed target: {}", snapshot.recorded_target),
    );
    push_line(
        &mut report,
        &format!("Record format: {}", snapshot.record_format),
    );
    push_line(
        &mut report,
        &format!("Confirmation version: {}", snapshot.confirmation_version),
    );
    push_line(&mut report, REVIEW_REPORT_BOUNDARY);
    cap_diagnostic_report(report)
}

#[cfg(test)]
pub(super) mod fixtures {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    use nekooffice_migration::migration_intent::{
        MarkerFileBytes, MarkerInspectOutcome, MarkerSlotFailure, MarkerSlotPort,
        MarkerSlotRequest, MigrationIntentBinding,
    };
    use nekooffice_migration::preflight::Preflight;
    use nekooffice_migration::reconciliation::{
        MigrationReviewOutcome, PendingMigrationBinding, inspect_pending_migration,
    };
    use nekooffice_migration::{
        CandidateOutcome, CandidateStatus, StartupEnvironment, StartupPlan, plan_from_environment,
    };

    use super::super::reconciliation::{ReconciliationOutcome, ReconciliationPaths};

    pub(in crate::startup_migration) struct PresentPort(Vec<u8>);
    impl MarkerSlotPort for PresentPort {
        fn bind_commit_port(
            &self,
            _: &MarkerSlotRequest,
        ) -> Result<
            Box<dyn nekooffice_migration::persisted_intent::CommitPort + Send>,
            MarkerSlotFailure,
        > {
            Err(MarkerSlotFailure::Unavailable)
        }
        fn inspect(
            &self,
            _: &MarkerSlotRequest,
        ) -> Result<MarkerInspectOutcome, MarkerSlotFailure> {
            Ok(MarkerInspectOutcome::Present(
                MarkerFileBytes::new(self.0.clone()).expect("bounded"),
            ))
        }
    }

    pub(in crate::startup_migration) fn plan_for(base: &[u8]) -> StartupPlan {
        plan_from_environment(StartupEnvironment {
            xdg_data_home: Some(OsString::from_vec(base.to_vec())),
            home: None,
        })
    }

    pub(in crate::startup_migration) fn outcomes(
        preflight: &Preflight,
        present_marker: bool,
    ) -> Vec<CandidateOutcome> {
        preflight
            .targets()
            .into_iter()
            .zip([
                CandidateStatus::Absent,
                CandidateStatus::PresentUnverified,
                if present_marker {
                    CandidateStatus::PresentUnverified
                } else {
                    CandidateStatus::Absent
                },
            ])
            .map(|(target, status)| CandidateOutcome {
                id: target.id,
                status,
            })
            .collect()
    }

    pub(in crate::startup_migration) fn review_outcome(
        base: &[u8],
        record_base: &[u8],
    ) -> ReconciliationOutcome {
        let plan = plan_for(base);
        let preflight = Preflight::from_plan(&plan).expect("preflight");
        let pending = PendingMigrationBinding::from_checked_pending(
            &preflight,
            &outcomes(&preflight, true),
            1,
            2,
        )
        .expect("pending binding");
        let record_plan = plan_for(record_base);
        let record_preflight = Preflight::from_plan(&record_plan).expect("record preflight");
        let record_bytes = MigrationIntentBinding::from_checked_legacy(
            &record_preflight,
            &outcomes(&record_preflight, false),
            1,
            2,
        )
        .expect("record binding")
        .record_bytes();
        match inspect_pending_migration(&pending, &PresentPort(record_bytes)) {
            MigrationReviewOutcome::MatchesCurrent(summary) => {
                ReconciliationOutcome::MatchesCurrent(summary)
            }
            MigrationReviewOutcome::Different(summary) => ReconciliationOutcome::Different(summary),
            other => panic!("unexpected review outcome {other:?}"),
        }
    }

    pub(in crate::startup_migration) fn paths() -> ReconciliationPaths {
        ReconciliationPaths {
            source_display: "/shown/dev.nekowite.app".to_owned(),
            target_display: "/shown/nekooffice".to_owned(),
            marker_display: "/shown/nekooffice.migration".to_owned(),
        }
    }
}
