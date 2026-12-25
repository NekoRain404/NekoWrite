use crate::message::{MessageId::*, RawMessage};

macro_rules! entries {
    ($($id:ident => $text:literal),* $(,)?) => {
        vec![$(RawMessage::plain($id, $text)),*]
    };
}

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    entries! {
        DataLocationSummaryChecking => "データの保存場所を確認しています…",
        DataLocationSummaryIndeterminate => "移行状態を判断できません。何も変更されていません。",
        DataLocationSummaryReconciliationRequired => "移行が完了していない可能性があります。続行する前に照合してください。",
        DataLocationSummaryConflictCheckRequired => "両方の保存場所が存在します。移行する前に確認してください。",
        DataLocationSummaryNewLocationNeedsVerification => "提案された保存場所は存在しますが、まだ検証が必要です。",
        DataLocationSummaryLegacyLocationNeedsMigrationReview => "旧保存場所から提案された保存場所への移行を確認してください。現在は何もコピーされません。",
        DataLocationSummaryCheckedTargetsAbsent => "確認した項目は見つかりませんでした。他のデータが存在する可能性があります。",
        DataLocationRowConfiguration => "データの保存場所の設定",
        DataLocationRowNekoOffice => "NekoOffice のデータ保存場所（XDG_DATA_HOME/nekooffice）",
        DataLocationRowLegacy => "旧 NekoOffice のデータ保存場所（XDG_DATA_HOME/dev.nekowite.app）",
        DataLocationRowMigrationMarker => "保留中の移行意図マーカー（XDG_DATA_HOME/nekooffice.migration）",
        DataLocationCopyReport => "チェックレポートをコピー",
        DataLocationCopyPending => "クリップボードへのコピーを要求しています…",
        DataLocationCopyStatusWritten => "レポートをクリップボードにコピーしました。",
        DataLocationCopyStatusRequested => "クリップボードへのコピーを要求しました。プラットフォームはクリップボードが受け取ったかどうかを確認しません。",
        DataLocationCopyErrorClipboardRefused => "クリップボードがコピーを拒否しました。レポートはコピーされていません。",
        DataLocationCopyErrorTicketExhausted => "メモリ内のチケットを使い切ったため、レポートをコピーできませんでした。",
        DataLocationCopyErrorNoReport => "コピーできる完了済みのレポートがありません。",
    }
}
