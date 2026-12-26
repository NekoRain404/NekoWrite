use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(HomeOpenWriter, "DOCX/ODT を開く…"),
        RawMessage::plain(
            WriterOpenPending,
            "DOCX または ODT ファイルの選択を待っています…",
        ),
        RawMessage::plain(WriterOpenReading, "DOCX/ODT プレビューを読み込んでいます…"),
        RawMessage::plain(
            WriterOpenCancelled,
            "開くのをキャンセルしました。タブは作成されていません。",
        ),
        RawMessage::plain(
            WriterOpenUnsupported,
            "このプレビューで開けるのは .docx と .odt ファイルのみです。",
        ),
        RawMessage::plain(
            WriterOpenTooLarge,
            "選択した文書がプレビューサイズまたはアーカイブ上限を超えています。タブは作成されていません。",
        ),
        RawMessage::plain(
            WriterOpenInvalid,
            "選択したファイルは有効な DOCX または ODT 文書ではありません。タブは作成されていません。",
        ),
        RawMessage::plain(
            WriterOpenPasswordProtected,
            "このプレビューはパスワード保護された文書に対応していません。タブは作成されていません。",
        ),
        RawMessage::plain(
            WriterOpenStateChanged,
            "ウィンドウが変わったため文書を開けません。タブは作成されていません。",
        ),
        RawMessage::plain(
            WriterOpenExhausted,
            "開く要求のシーケンスを使い切りました。タブは作成されていません。",
        ),
        RawMessage::plain(
            WriterOpenFailed,
            "文書プレビューを準備できません。タブは作成されていません。",
        ),
        RawMessage::plain(
            WriterOpenLimitReached,
            "Writer プレビューの上限に達しました。先にプレビュータブを閉じてください。",
        ),
        RawMessage::plain(WriterPreviewBadge, "読み取り専用のテキストプレビュー"),
        RawMessage::plain(
            WriterPreviewNotice,
            "読み取り専用のプレーンテキストプレビューです。書式、表、画像、ヘッダー/フッター、数式、キャッシュのないフィールド、変更履歴の削除、隠し文字は表示されません。",
        ),
        RawMessage::plain(
            WriterPreviewTruncated,
            "プレビューは先頭 262,144 文字で切り詰められています。コピー保存は元ファイル全体を書き出します。",
        ),
        RawMessage::plain(WriterCopy, "コピーを保存…"),
        RawMessage::plain(WriterCopyPending, "保存先の選択を待っています…"),
        RawMessage::plain(WriterCopyRunning, "コピーを保存しています…"),
        RawMessage::plain(
            WriterCopySaved,
            "元ファイルを選択したパスにコピーしました。",
        ),
        RawMessage::plain(
            WriterCopyCancelled,
            "コピー保存をキャンセルしました。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            WriterCopyExists,
            "選択したファイルは既に存在します。何も上書きしていません。",
        ),
        RawMessage::plain(
            WriterCopyNotCreated,
            "コピーを作成できませんでした。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            WriterCopyWrongType,
            "選択したファイル名は元ファイルの .docx または .odt 拡張子を維持する必要があります。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            WriterCopyUnknown,
            "コピーの結果を確認できませんでした。選択したファイルが存在する場合としない場合があります。再試行する前に確認してください。",
        ),
        RawMessage::plain(
            WriterCopyNotStarted,
            "コピー保存を開始できませんでした。ファイルは書き込まれていません。",
        ),
        RawMessage::plain(
            WriterCopyStale,
            "タブが変わったためコピーの結果を適用できません。ファイルが作成された可能性があります。再試行する前に確認してください。",
        ),
        RawMessage::plain(
            WriterCopyBlocked,
            "別の操作が進行中のためコピーを保存できません。",
        ),
    ]
}
