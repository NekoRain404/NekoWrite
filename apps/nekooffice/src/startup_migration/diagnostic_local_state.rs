//! Pure clipboard-copy bookkeeping helpers shared by the copy lifecycle and
//! its unit tests. No signals, IO or toolkit objects live here.

use nsh_core::element::ClipboardWrite;

use super::diagnostic_report::{CopyFeedback, CopySurface, feedback_from_clipboard_write};

/// Pure copy bookkeeping view used by the result guard and its unit tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CopyStateView {
    pub(super) ticket: Option<u64>,
    pub(super) feedback: CopyFeedback,
}

pub(super) fn reset_copy_state() -> CopyStateView {
    CopyStateView {
        ticket: None,
        feedback: CopyFeedback::None,
    }
}

pub(super) fn next_copy_ticket(counter: u64) -> Option<u64> {
    counter.checked_add(1)
}

/// Apply one clipboard answer: only a matching ticket still held as pending
/// on the captured epoch and current surface may write feedback. When a stale
/// answer left this item's own pending ticket behind, clear it so the button
/// cannot stay disabled forever; a newer copy's pending state stays untouched.
pub(super) fn resolve_copy_result(
    state: CopyStateView,
    result_ticket: u64,
    captured_epoch: u64,
    current_epoch: u64,
    surface_current: bool,
    write: ClipboardWrite,
) -> CopyStateView {
    let held = state.ticket == Some(result_ticket) && state.feedback.is_pending();
    if held && captured_epoch == current_epoch && surface_current {
        CopyStateView {
            ticket: None,
            feedback: feedback_from_clipboard_write(write),
        }
    } else if held {
        reset_copy_state()
    } else {
        state
    }
}

pub(super) fn copy_start_allowed(feedback: CopyFeedback) -> bool {
    !feedback.is_pending()
}

pub(super) fn visible_feedback(
    feedback: CopyFeedback,
    current_surface: Option<CopySurface>,
    wanted: CopySurface,
) -> CopyFeedback {
    if current_surface == Some(wanted) {
        feedback
    } else {
        CopyFeedback::None
    }
}

#[cfg(test)]
mod tests {
    use super::super::diagnostic_report::{CopyError, CopyStatus};
    use super::*;

    fn pending(ticket: u64) -> CopyStateView {
        CopyStateView {
            ticket: Some(ticket),
            feedback: CopyFeedback::Pending,
        }
    }

    #[test]
    fn ticket_allocation_overflow_fails_closed() {
        assert_eq!(next_copy_ticket(u64::MAX), None);
        assert_eq!(next_copy_ticket(u64::MAX - 1), Some(u64::MAX));
        assert_eq!(next_copy_ticket(0), Some(1));
        assert_eq!(
            reset_copy_state(),
            CopyStateView {
                ticket: None,
                feedback: CopyFeedback::None,
            }
        );
    }

    #[test]
    fn resolve_copy_result_guards_ticket_epoch_surface_and_pending_hold() {
        let state = pending(7);
        assert_eq!(
            resolve_copy_result(state, 7, 3, 4, true, ClipboardWrite::Written),
            reset_copy_state(),
            "epoch change drops the result and clears held pending"
        );
        assert_eq!(
            resolve_copy_result(state, 7, 3, 3, false, ClipboardWrite::Written),
            reset_copy_state(),
            "surface change clears held pending"
        );
        assert_eq!(
            resolve_copy_result(state, 7, 3, 3, true, ClipboardWrite::Written),
            CopyStateView {
                ticket: None,
                feedback: CopyFeedback::Status(CopyStatus::Written),
            }
        );
        assert_eq!(
            resolve_copy_result(state, 7, 3, 3, true, ClipboardWrite::Requested).feedback,
            CopyFeedback::Status(CopyStatus::Requested)
        );
        assert_eq!(
            resolve_copy_result(state, 7, 3, 3, true, ClipboardWrite::Failed).feedback,
            CopyFeedback::Error(CopyError::ClipboardRefused)
        );
        assert_eq!(
            resolve_copy_result(pending(8), 7, 3, 3, true, ClipboardWrite::Written),
            pending(8),
            "old ticket result leaves a newer pending copy untouched"
        );
        assert_eq!(
            resolve_copy_result(reset_copy_state(), 7, 3, 3, true, ClipboardWrite::Written),
            reset_copy_state(),
            "late result after reset is dropped"
        );
        assert_eq!(
            resolve_copy_result(
                CopyStateView {
                    ticket: None,
                    feedback: CopyFeedback::Status(CopyStatus::Written),
                },
                7,
                3,
                3,
                true,
                ClipboardWrite::Failed,
            )
            .feedback,
            CopyFeedback::Status(CopyStatus::Written),
            "late result never replaces completed feedback"
        );
        assert!(!copy_start_allowed(CopyFeedback::Pending));
        assert!(copy_start_allowed(CopyFeedback::None));
        assert!(copy_start_allowed(CopyFeedback::Status(
            CopyStatus::Written
        )));
        assert!(copy_start_allowed(CopyFeedback::Error(CopyError::NoReport)));
    }

    #[test]
    fn feedback_is_scoped_to_the_surface_that_started_the_copy() {
        let status = CopyFeedback::Status(CopyStatus::Written);
        assert_eq!(
            visible_feedback(status, Some(CopySurface::Check), CopySurface::Check),
            status
        );
        assert_eq!(
            visible_feedback(
                status,
                Some(CopySurface::Check),
                CopySurface::ReconciliationReview
            ),
            CopyFeedback::None
        );
        assert_eq!(
            visible_feedback(status, None, CopySurface::Check),
            CopyFeedback::None
        );
    }
}
