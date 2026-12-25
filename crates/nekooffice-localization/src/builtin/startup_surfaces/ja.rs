use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(MigrationIntentAction, "移行意図を記録…"),
        RawMessage::plain(MigrationIntentConfirmTitle, "移行意図を記録"),
        RawMessage::plain(
            MigrationIntentConfirmNote,
            "保留中の移行意図マーカーのみを作成します。データはコピーされず、フォルダーも検証、選択、移行されません。",
        ),
        RawMessage::plain(MigrationIntentTargetLabel, "提案された場所（存在しない）"),
        RawMessage::plain(
            MigrationIntentMarkerLabel,
            "保留中の移行意図マーカー（存在しない。作成予定）",
        ),
        RawMessage::plain(
            MigrationIntentImpact,
            "保留中の移行意図マーカーのみを作成します。移行データはコピーされず、フォルダーも検証、選択、変更されず、設定、文書、サービスも開かれません。",
        ),
        RawMessage::plain(MigrationIntentConfirmAction, "意図を記録"),
        RawMessage::plain(MigrationIntentRunningTitle, "移行意図を記録中"),
        RawMessage::plain(
            MigrationIntentRunningMessage,
            "保留中の移行意図マーカーを作成しています…",
        ),
        RawMessage::plain(
            MigrationIntentRunningCancelRequested,
            "キャンセルが要求されました。意図操作の停止を待っています…",
        ),
        RawMessage::plain(MigrationIntentOutcomeRecorded, "移行意図を記録しました"),
        RawMessage::plain(
            MigrationIntentOutcomeAlreadyRecorded,
            "移行意図は既に記録されています",
        ),
        RawMessage::plain(
            MigrationIntentOutcomeNotConfirmed,
            "移行意図を確認できません",
        ),
        RawMessage::plain(
            MigrationIntentOutcomeNotRecorded,
            "移行意図は記録されていません",
        ),
        RawMessage::plain(
            LegacyPreviewTitle,
            "旧フォルダーのプレビュー（読み取り専用）",
        ),
        RawMessage::plain(
            LegacyPreviewNote,
            "旧フォルダー内の最上位エントリを読み取り専用で一覧表示します。ファイルの内容は読み取りません。",
        ),
        RawMessage::plain(
            LegacyPreviewBoundary,
            "エントリやファイル内容はコピー、作成、変更、移行されません。ファイルシステムのアクセス時刻メタデータは更新される場合があります。",
        ),
        RawMessage::plain(
            LegacyPreviewRunningMessage,
            "最上位エントリを一覧表示中（読み取り専用）。ファイルの内容は読み取りません。",
        ),
        RawMessage::plain(LegacyPreviewEmpty, "最上位エントリが見つかりませんでした。"),
        RawMessage::plain(
            LegacyPreviewTruncated,
            "切り詰められました。最上位エントリの限られた先頭部分のみ表示しています。さらにエントリが存在する可能性があります。",
        ),
        RawMessage::plain(
            LegacyPreviewSymlinkNote,
            "シンボリックリンクのエントリは、追跡せずに一覧表示されます。",
        ),
        RawMessage::plain(
            LegacyPreviewSpecialNote,
            "特殊エントリはメタデータのみから一覧表示され、開いたり読み取ったりしません。",
        ),
        RawMessage::plain(
            LegacyPreviewSizeOverflow,
            "一覧表示された通常ファイルの合計サイズが大きすぎて安全に表示できません。",
        ),
        RawMessage::plain(LegacyPreviewCount, "一覧表示された最上位エントリ：{count}"),
        RawMessage::plain(
            LegacyPreviewCountTruncated,
            "一覧表示された最上位エントリ：{count}（切り詰め済み。さらにエントリが存在する可能性があります）",
        ),
        RawMessage::plain(
            LegacyPreviewTypes,
            "一覧表示された種類：ディレクトリ {directories}、通常ファイル {regular_files}、シンボリックリンク {symlinks}、FIFO {fifos}、ソケット {sockets}、ブロックデバイス {block_devices}、キャラクターデバイス {character_devices}、不明 {unknown}",
        ),
        RawMessage::plain(
            LegacyPreviewSize,
            "一覧表示された通常ファイルのサイズ（メタデータのみ。内容は読み取りません）：{bytes} バイト",
        ),
        RawMessage::plain(
            LegacyPreviewSizePartial,
            "一覧表示された通常ファイルのサイズ（メタデータのみ。内容は読み取りません。一部）：{bytes} バイト",
        ),
        RawMessage::plain(LegacyPreviewEntryKindDirectory, "ディレクトリ"),
        RawMessage::plain(LegacyPreviewEntryKindRegularFile, "通常ファイル"),
        RawMessage::plain(
            LegacyPreviewEntryKindSymlink,
            "シンボリックリンク（追跡しない）",
        ),
        RawMessage::plain(LegacyPreviewEntryKindFifo, "FIFO（開かない）"),
        RawMessage::plain(LegacyPreviewEntryKindSocket, "ソケット（開かない）"),
        RawMessage::plain(
            LegacyPreviewEntryKindBlockDevice,
            "ブロックデバイス（開かない）",
        ),
        RawMessage::plain(
            LegacyPreviewEntryKindCharacterDevice,
            "キャラクターデバイス（開かない）",
        ),
        RawMessage::plain(LegacyPreviewEntryKindUnknown, "不明な種類（開かない）"),
        RawMessage::plain(
            LegacyPreviewEntrySize,
            "サイズ：{bytes} バイト（メタデータのみ。内容は読み取りません）",
        ),
        RawMessage::plain(LegacyPreviewEntrySizeNotShown, "サイズ：表示なし"),
        RawMessage::plain(ReconciliationTitle, "保留中の移行意図（読み取り専用）"),
        RawMessage::plain(
            ReconciliationNote,
            "保留中の移行意図マーカーを読み取り専用で確認します。移行、検証、上書き、削除は一切行いません。",
        ),
        RawMessage::plain(
            ReconciliationCurrentSourceLabel,
            "現在の旧保存場所（未検証）",
        ),
        RawMessage::plain(ReconciliationCurrentTargetLabel, "現在の提案された保存場所"),
        RawMessage::plain(ReconciliationMarkerLabel, "保留中の移行意図マーカー"),
        RawMessage::plain(
            ReconciliationRunningMessage,
            "保留中の移行意図マーカーを読み取り専用で読み取っています…",
        ),
        RawMessage::plain(ReconciliationRecordSourceLabel, "記録済みの旧ソース"),
        RawMessage::plain(ReconciliationRecordTargetLabel, "記録済みの提案ターゲット"),
        RawMessage::plain(ReconciliationRecordFormat, "記録形式：{format}"),
        RawMessage::plain(
            ReconciliationRecordConfirmation,
            "確認バージョン：{version}",
        ),
        RawMessage::plain(ReconciliationCopyReview, "レビューレポートをコピー"),
        RawMessage::plain(StartupLegacyFolderUnverified, "旧フォルダー（未検証）"),
        RawMessage::plain(
            StartupRunningNoteWrite,
            "閉じるとホームに戻ります。進行中の書き込みは中断されず、遅れて届いた結果は破棄されます。",
        ),
        RawMessage::plain(
            StartupRunningNoteRead,
            "閉じるとホームに戻ります。進行中の読み取りは中断されず、遅れて届いた結果は破棄されます。",
        ),
    ]
}
