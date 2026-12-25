use crate::message::{MessageId::*, RawMessage};

macro_rules! entries {
    ($($id:ident => $text:literal),* $(,)?) => {
        vec![$(RawMessage::plain($id, $text)),*]
    };
}

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    entries! {
        DataLocationSummaryChecking => "Checking data locations…",
        DataLocationSummaryIndeterminate => "Cannot determine migration status. Nothing was changed.",
        DataLocationSummaryReconciliationRequired => "A migration may be unfinished. Reconcile before proceeding.",
        DataLocationSummaryConflictCheckRequired => "Both locations exist. Verify them before any migration.",
        DataLocationSummaryNewLocationNeedsVerification => "The proposed location exists and still needs verification.",
        DataLocationSummaryLegacyLocationNeedsMigrationReview => "Review migration from the legacy location to the proposed location. Nothing will be copied now.",
        DataLocationSummaryCheckedTargetsAbsent => "None of the checked entries were found. Other data may still exist.",
        DataLocationRowConfiguration => "Data location configuration",
        DataLocationRowNekoOffice => "NekoOffice data location (XDG_DATA_HOME/nekooffice)",
        DataLocationRowLegacy => "Legacy NekoOffice data location (XDG_DATA_HOME/dev.nekowite.app)",
        DataLocationRowMigrationMarker => "Pending migration intent marker (XDG_DATA_HOME/nekooffice.migration)",
        DataLocationCopyReport => "Copy check report",
        DataLocationCopyPending => "Requesting the clipboard copy…",
        DataLocationCopyStatusWritten => "Report copied to the clipboard.",
        DataLocationCopyStatusRequested => "Clipboard copy requested; the platform does not confirm whether the clipboard accepted it.",
        DataLocationCopyErrorClipboardRefused => "The clipboard refused the copy; no report was copied.",
        DataLocationCopyErrorTicketExhausted => "Could not copy the report because the in-memory ticket is exhausted.",
        DataLocationCopyErrorNoReport => "No completed report is available to copy.",
    }
}
