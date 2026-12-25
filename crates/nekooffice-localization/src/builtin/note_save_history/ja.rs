use crate::message::{MessageId::*, RawMessage};

macro_rules! entries {
    ($($id:ident => $text:literal),* $(,)?) => {
        vec![$(RawMessage::plain($id, $text)),*]
    };
}

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    entries! {
        NoteSaveHistoryAction => "保存履歴…",
        NoteSaveHistoryTitle => "保存履歴",
        NoteSaveHistoryDescription => "このファイルが上書きされる前に保存されたバージョンです。復元すると新しいコピーが作成され、現在のファイルやこのタブは変更されません。",
        NoteSaveHistoryEmpty => "このファイルにはまだ保存されたバージョンがありません。",
        NoteSaveHistoryLoading => "保存履歴を読み込んでいます…",
        NoteSaveHistoryUnavailable => "現在のデータフォルダーでは保存履歴を利用できません。ファイルは変更されていません。",
        NoteSaveHistoryLoadFailed => "保存履歴を読み込めませんでした。もう一度お試しください。",
        NoteSaveHistoryEarlierPath => "以前のパスの履歴 — 復元前に確認してください",
        NoteSaveHistoryConfirm => "これらのバージョンはこのパスの別のファイルに属している可能性があります。それでもコピーとして復元…",
        NoteSaveHistoryUnreconciled => "未照合 — 安全のため保持",
        NoteSaveHistoryProtected => "保護済み",
        NoteSaveHistoryRestore => "コピーとして復元…",
        NoteSaveHistoryRestoreConfirm => "それでもコピーとして復元…",
        NoteSaveHistoryRestoring => "履歴バージョンを復元しています…",
        NoteSaveHistoryRetry => "再試行",
        NoteSaveHistoryTicketExhausted => "メモリ内のチケットを使い切ったため、履歴操作を開始できませんでした。",
        NoteSaveHistoryVersionRow => "バージョン {sequence} · {bytes} バイト · {captured_at_ms} ms",
        NoteSaveHistoryCurrentDocument => "現在の文書",
        NoteSaveHistoryRestoreTargetExists => "その場所にはすでにファイルがあります。新しい名前を選択してください。何も上書きされていません。",
        NoteSaveHistoryRestoreExpired => "この履歴バージョンは利用できなくなりました。保存履歴を開き直してください。",
        NoteSaveHistoryRestoreIntegrity => "この履歴バージョンは整合性チェックに失敗したため、復元されませんでした。",
        NoteSaveHistoryRestoreCancelled => "復元をキャンセルしました。コピーは作成されていません。",
        NoteSaveHistoryRestoreStale => "選択した履歴バージョンまたは文書が変更されました。コピーは作成されていません。",
        NoteSaveHistoryRestoreCreateFailed => "コピーを作成できませんでした。現在のファイルとタブは変更されていません。",
        NoteSaveHistoryRestoreTooLarge => "この履歴バージョンは現在の 8 MB のコピー上限を超えているため、復元されませんでした。",
        NoteSaveHistoryRestoreDialogFailed => "復元ダイアログを利用できません。コピーは作成されていません。",
        NoteSaveHistoryRestoreExtension => "選択したファイル名は .md または .mdx で終わる必要があります。コピーは作成されていません。",
        NoteSaveHistoryRestorePathInvalid => "選択したパスは新しいファイルとして使用できません。コピーは作成されていません。",
        NoteSaveHistoryRestoreReadbackMismatch => "コピーは選択した場所に作成されましたが、内容が選択した履歴バージョンと一致しなかったため、開かれませんでした。コピーは保持されています。",
        NoteSaveHistoryRestoreReadbackUnverified => "コピーは選択した場所に作成されましたが、確認できなかったため、開かれませんでした。コピーは保持されています。",
        NoteSaveHistoryRestoreOpenFailed => "コピーは選択した場所に作成されましたが、新しいタブで開けませんでした。コピーは保持されています。現在のファイルとタブは変更されていません。",
        NoteSaveHistoryRestoreBusy => "別のファイル操作がまだ完了していません。コピーは作成されていません。",
    }
}
