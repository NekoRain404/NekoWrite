use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(TexCopyAction, "コピーを保存…"),
        RawMessage::plain(TexCopyPending, "新しいファイルのパスを選択してください…"),
        RawMessage::plain(TexCopyRunning, "コピーを保存しています…"),
        RawMessage::plain(
            TexCopySaved,
            "この操作を開始した時点のソースのコピーを、選択した新しいファイルに保存しました。このタブと保存状態は変更されていません。",
        ),
        RawMessage::plain(
            TexCopyCancelled,
            "コピーの保存をキャンセルしました。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            TexCopyNotCreated,
            "コピーを書き込めませんでした。新しいファイルは作成されていません。",
        ),
        RawMessage::plain(
            TexCopyUnknown,
            "コピーの結果を確認できません。選択したファイルが存在するかどうかは不明です。再試行する前にパスを確認してください。このタブは変更されていません。",
        ),
        RawMessage::plain(
            TexCopyNotStarted,
            "コピーを開始できませんでした。ファイルは書き込まれていません。",
        ),
    ]
}
