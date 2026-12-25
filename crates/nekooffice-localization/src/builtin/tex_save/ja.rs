use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(TexSave, "保存…"),
        RawMessage::plain(TexSavePending, "保存先を選択してください…"),
        RawMessage::plain(TexSaveRunning, "保存しています…"),
        RawMessage::plain(TexSaveSaved, "選択したファイルに保存しました。"),
        RawMessage::plain(
            TexSaveStillDirty,
            "取得した時点の内容を保存しました。その後の編集はまだ保存されていません。",
        ),
        RawMessage::plain(
            TexSaveCancelled,
            "保存をキャンセルしました。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            TexSaveExists,
            "選択したファイルは既に存在するため、何も上書きされませんでした。",
        ),
        RawMessage::plain(
            TexSaveNotCreated,
            "ファイルを保存できず、何も書き込まれませんでした。",
        ),
        RawMessage::plain(
            TexSaveNotTex,
            "選択したファイル名は .tex で終わる必要があります。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            TexSaveUnknown,
            "保存結果を確認できません。選択したファイルが作成されたかどうかは不明です。結果が不明なため、保存と終了はブロックされています。",
        ),
        RawMessage::plain(TexSaveBound, "未保存の変更はありません。"),
        RawMessage::plain(TexSaveBlocked, "別の操作が進行中のため保存できません。"),
        RawMessage::plain(
            TexSaveNotStarted,
            "保存を開始できなかったため、ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            TexSaveStale,
            "タブが変わったため保存結果を反映できませんでした。ファイルが作成されたかどうかは不明です。再試行する前に確認してください。",
        ),
        RawMessage::plain(TexSaveBoundAction, "保存"),
        RawMessage::plain(TexSaveReplaced, "ファイルに保存しました。"),
        RawMessage::plain(
            TexSaveReplaceCancelled,
            "保存をキャンセルしました。何も上書きされていません。",
        ),
        RawMessage::plain(
            TexSaveReplaceUnknown,
            "保存結果を確認できません。ファイルが置き換えられたかどうかは不明です。結果が不明なため、保存と終了はブロックされています。",
        ),
        RawMessage::plain(
            TexSaveReplaceNotStarted,
            "保存を開始できませんでした。何も上書きされていません。",
        ),
        RawMessage::plain(
            TexSaveReplaceStale,
            "タブが変わったため保存結果を反映できませんでした。ファイルが置き換えられたかどうかは不明です。再試行する前に確認してください。",
        ),
        RawMessage::plain(
            TexSaveReplacedStale,
            "ファイルは置き換えられましたが、保存結果を反映する前にタブが変わりました。このタブは保存済みとして記録されていません。",
        ),
        RawMessage::plain(
            TexSaveNoBaseline,
            "検証済みのベースラインが利用できないため、このファイルは保存できません。何も上書きされていません。",
        ),
        RawMessage::plain(
            TexSaveChanged,
            "前回保存してからファイルがディスク上で変更されています。何も上書きされていません。編集内容はまだ保存されていません。",
        ),
        RawMessage::plain(
            TexSaveMissing,
            "保存されたファイルまたはそのフォルダーが存在しません。何も上書きされていません。編集内容はまだ保存されていません。",
        ),
        RawMessage::plain(
            TexSaveUnsafe,
            "保存されたファイルまたはそのフォルダーは安全に置き換えられません。何も上書きされていません。編集内容はまだ保存されていません。",
        ),
        RawMessage::plain(
            TexSavePermission,
            "ファイルを上書きできませんでした。アクセス許可が拒否されました。何も上書きされていません。編集内容はまだ保存されていません。",
        ),
        RawMessage::plain(
            TexSaveReplaceFailed,
            "オペレーティングシステムのエラーによりファイルを上書きできませんでした。何も上書きされていません。編集内容はまだ保存されていません。",
        ),
        RawMessage::plain(
            TexSaveTooLarge,
            "文書が 8 MiB の保存上限を超えています。何も上書きされていません。",
        ),
    ]
}
