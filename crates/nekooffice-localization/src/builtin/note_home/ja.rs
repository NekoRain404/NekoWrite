use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(
            NoteHomeMarkdownNotice,
            "Markdown ソース：タブを作成するか、メモリコピーを開くか、ディスクから Markdown ファイルを開きます。ディスクから開いたファイルを保存すると、安全チェック後にそのファイルが更新されます。新しいファイルを作成するには「コピーを保存」を使用します。",
        ),
        RawMessage::plain(
            NoteTemplatesNotice,
            "このスライスではテンプレートは接続されていません（保管庫やカタログはありません）。テンプレートページを表示している間も Markdown タブは開いたままで、ホームから作成または開いてください。",
        ),
        RawMessage::plain(
            NoteOpenMemoryLabel,
            "Markdown ファイルを開く（メモリのみ）…",
        ),
        RawMessage::plain(NoteOpenPending, "ファイルの選択を待っています…"),
        RawMessage::plain(
            NoteOpenCancelled,
            "ファイルが選択されなかったため、タブは追加されませんでした。",
        ),
        RawMessage::plain(NoteOpenReading, "選択したファイルを読み取っています…"),
        RawMessage::plain(
            NoteNewFailed,
            "新しいメモリタブを開けませんでした。メモリ内の文書通し番号を使い切りました。",
        ),
        RawMessage::plain(
            NoteOpenedCopyNotice,
            "メモリコピーとしてのみ開きました。元のファイルは変更されません。保存すると新しいファイルに書き込まれ、元のファイルを上書きすることはありません。",
        ),
        RawMessage::plain(
            NoteOpenedDiskNotice,
            "元のファイルから開きました。保存すると安全チェック後にこのファイルへ書き戻されます。新しいファイルを作成するには「コピーを保存」を使用します。",
        ),
        RawMessage::plain(NoteEditorLabel, "Markdown ソース"),
        RawMessage::plain(NoteEditorPlaceholder, "Markdown ソースを入力…"),
        RawMessage::plain(NoteMemorySourceTitle, "メモリ内ソース（未保存）"),
        RawMessage::plain(NoteDocumentSourceTitle, "文書ソース"),
        RawMessage::plain(
            NoteEditRejected,
            "編集が拒否されたため、ソースを最後に受け付けられたメモリ内テキストに戻しました。",
        ),
        RawMessage::plain(NoteRevision, "リビジョン {revision}"),
        RawMessage::plain(NoteUntitledMd, "無題の MD"),
        RawMessage::plain(NoteUntitledMdx, "無題の MDX"),
        RawMessage::plain(
            NoteInputPending,
            "先に入力メソッドの変換を確定（Enter）またはキャンセル（Esc）してください。",
        ),
        RawMessage::plain(
            NoteOpenTooLargeMemory,
            "選択したファイルはメモリのみの上限 8 MiB を超えているため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            NoteOpenNotMarkdown,
            "選択したファイルは .md または .mdx ファイルではないため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            NoteOpenInvalidText,
            "選択したファイルは有効な UTF-8 テキストではないため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            NoteOpenUnreadable,
            "選択したファイルを読み取れなかったため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            NoteOpenStateChanged,
            "ウィンドウの状態が変わったためファイルを開かず、タブも追加しませんでした。",
        ),
        RawMessage::plain(
            NoteOpenTicketExhausted,
            "メモリ内のチケットを使い切ったためファイル選択を開始できず、タブを開きませんでした。",
        ),
        RawMessage::plain(
            NoteOpenSequenceExhausted,
            "新しいメモリタブを開けませんでした。メモリ内の文書通し番号を使い切りました。",
        ),
        RawMessage::plain(
            NoteDiskDialogUnavailable,
            "ファイル ダイアログを使用できないため、タブは追加されませんでした。",
        ),
        RawMessage::plain(
            NoteDiskPathInvalid,
            "選択したパスは Markdown ファイルとして使用できないため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            NoteDiskTooLarge,
            "選択したファイルは 8 MiB の読み込み上限を超えているため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            NoteDiskMissing,
            "選択したファイルはもう存在しないため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            NoteDiskUnsafe,
            "選択したパスは安全な通常ファイルではないため、開かずタブも追加しませんでした。",
        ),
        RawMessage::plain(
            NoteDiskUnsafePath,
            "選択したパスにシンボリック リンクが含まれているため、たどらずタブも開きませんでした。",
        ),
        RawMessage::plain(
            NoteDiskParentMissing,
            "選択したファイルのフォルダーはもう存在しないため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            NoteDiskParentNotDirectory,
            "選択したファイルの親がディレクトリではないため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            NoteDiskPermission,
            "選択したファイルを読み取れませんでした（アクセス許可が拒否されました）。タブは開きませんでした。",
        ),
        RawMessage::plain(
            NoteDiskUnsupported,
            "このシステムでは選択したファイルを安全に開けないため、フォールバックは試さず、タブも開きませんでした。",
        ),
        RawMessage::plain(
            NoteDiskChanged,
            "読み取り中に選択したファイルが変更されたため、タブを開きませんでした。もう一度開いて再試行してください。",
        ),
        RawMessage::plain(
            NoteDiskSequenceExhausted,
            "新しいファイルタブを開けませんでした。メモリ内の文書通し番号を使い切りました。",
        ),
        RawMessage::plain(
            NoteDiskBusy,
            "別のファイル操作がまだ完了していないため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            NoteDiskFormatConflict,
            "選択したファイルは別の Markdown 形式ですでに開かれているため、タブは追加されませんでした。",
        ),
        RawMessage::plain(
            NoteDiskWorkerPanic,
            "ファイルを開くワーカーが予期せず停止したため、タブは追加されませんでした。",
        ),
    ]
}
