use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(NoteSaveCopyAction, "コピーを新しいファイルに保存…"),
        RawMessage::plain(NoteSaveCopyPending, "新しいファイルのパスを待っています…"),
        RawMessage::plain(NoteSaveCopyRunning, "コピーを保存しています…"),
        RawMessage::plain(
            NoteCopySaved,
            "コピーを選択した新しいファイルに保存しました。この文書と保存状態は変更されていません。",
        ),
        RawMessage::plain(
            NoteCopySavedPromptSingle,
            "コピーを選択した新しいファイルに保存しました。このタブには未保存の変更がまだあります。閉じるには「変更を破棄」、タブを残すには「キャンセル」を選んでください。",
        ),
        RawMessage::plain(
            NoteCopySavedPromptWindow,
            "コピーを選択した新しいファイルに保存しました。このタブには未保存の変更がまだあります。閉じる操作を続けるには「変更を破棄」、タブを残すには「キャンセル」を選んでください。",
        ),
        RawMessage::plain(
            NoteCopyCancelled,
            "コピーの保存をキャンセルしました。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            NoteCopyDialogUnavailable,
            "保存ダイアログを使用できません。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            NoteCopyPathInvalid,
            "選択したパスは新しいファイルとして使用できません。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            NoteCopyExtension,
            "選択したファイル名は .md または .mdx で終わる必要があります。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            NoteCopyTooLarge,
            "ノートが 8 MiB のコピー上限を超えています。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            NoteCopyTargetExists,
            "選択したファイルはすでに存在します。何も上書きされていません。",
        ),
        RawMessage::plain(
            NoteCopyTargetConflict,
            "選択したパスを新しいファイルとして安全に使用できません。何も上書きまたは書き込みされていません。",
        ),
        RawMessage::plain(
            NoteCopyParentMissing,
            "選択したファイルのフォルダーはもう存在しません。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            NoteCopyParentNotDirectory,
            "選択したファイルの親がディレクトリではありません。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            NoteCopySymlink,
            "選択したパスはシンボリック リンク、またはシンボリック リンクを含んでいます。たどらず、ファイルも書き込まれていません。",
        ),
        RawMessage::plain(
            NoteCopyPermission,
            "選択したフォルダーに書き込めませんでした（アクセス許可が拒否されました）。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            NoteCopyUnsupported,
            "必要な安全な作成専用オープンはここではサポートされていません。フォールバックは試さず、ファイルも書き込まれていません。",
        ),
        RawMessage::plain(
            NoteCopyOsError,
            "オペレーティング システムのエラーのため、コピーを書き込めませんでした。ファイルは作成されていません。",
        ),
        RawMessage::plain(
            NoteCopyCancelledPrePublish,
            "ファイルが公開される前にコピーの保存がキャンセルされました。新しいファイルは作成されていません。",
        ),
        RawMessage::plain(
            NoteCopyNotPublished,
            "コピーを書き込めませんでした。新しいファイルは作成されていません。",
        ),
        RawMessage::plain(
            NoteCopyUnconfirmed,
            "コピーを確認できませんでした。選択したファイルが存在する場合も存在しない場合もあります。再試行する前にパスを確認してください。",
        ),
        RawMessage::plain(
            NoteCopyStateChanged,
            "ウィンドウの状態が変わったため、コピーは開始されませんでした。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            NoteCopyBusy,
            "別のコピー操作がまだ完了していません。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            NoteCopyTicketExhausted,
            "メモリ内のチケットを使い切ったため、コピーの保存を開始できませんでした。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            NoteCopyWorkerPanic,
            "コピー ワーカーが予期せず停止しました。選択したファイルが存在する場合も存在しない場合もあります。パスを確認してください。",
        ),
        RawMessage::plain(NoteUndo, "元に戻す"),
        RawMessage::plain(NoteRedo, "やり直す"),
        RawMessage::plain(
            NoteHistoryRevisionExhausted,
            "リビジョン順序を使い切ったためテキストを変更できませんでした。履歴は変更されていません。",
        ),
        RawMessage::plain(NoteRenameAction, "名前を変更…"),
        RawMessage::plain(NoteRenameInputLabel, "文書タイトル"),
        RawMessage::plain(NoteRenameConfirm, "タイトルを保存"),
        RawMessage::plain(
            NoteRenameEmpty,
            "タイトルを入力してください。タイトルは変更されていません。",
        ),
        RawMessage::plain(
            NoteRenameTooLong,
            "タイトルが長すぎます。タイトルは変更されていません。",
        ),
        RawMessage::plain(
            NoteRenameTabMissing,
            "タブはもう開かれていません。タイトルは変更されていません。",
        ),
    ]
}
