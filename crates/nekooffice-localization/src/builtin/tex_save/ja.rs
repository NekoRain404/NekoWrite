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
        RawMessage::plain(
            TexSaveBound,
            "このファイルは作成済みです。このスライスでは再保存はできません。",
        ),
        RawMessage::plain(TexSaveBlocked, "別の操作が進行中のため保存できません。"),
        RawMessage::plain(
            TexSaveNotStarted,
            "保存を開始できなかったため、ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            TexSaveStale,
            "タブが変わったため保存結果を反映できませんでした。ファイルが作成されたかどうかは不明です。再試行する前に確認してください。",
        ),
    ]
}
