use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const PLURAL: [PluralBranch; 1] = [PluralBranch::new(Other, "{count} 件選択中")];

pub(super) fn entries() -> Vec<RawMessage> {
    let mut entries = vec![
        RawMessage::plain(SettingsTitle, "設定"),
        RawMessage::plain(ColorSchemeTitle, "配色"),
        RawMessage::plain(ColorSystem, "システム"),
        RawMessage::plain(ColorLight, "ライト"),
        RawMessage::plain(ColorDark, "ダーク"),
        RawMessage::plain(LanguageTitle, "言語"),
        RawMessage::plain(LanguageSystem, "システム"),
        RawMessage::plain(LanguageEnglish, "English"),
        RawMessage::plain(LanguageChineseSimplified, "简体中文"),
        RawMessage::plain(LanguageChineseTraditional, "繁體中文"),
        RawMessage::plain(LanguageJapanese, "日本語"),
        RawMessage::plain(LanguageKorean, "한국어"),
        RawMessage::plain(LanguageSpanish, "Español"),
        RawMessage::plain(
            LanguageRefreshHint,
            "システム言語の変更は、このウィンドウに戻るか更新した後にのみ反映されます。",
        ),
        RawMessage::plain(LanguageRefresh, "更新"),
        RawMessage::plain(
            LanguageUnknownOption,
            "その他: {tag}（英語へフォールバック）",
        ),
        RawMessage::plain(LanguageOtherOption, "その他: {tag}"),
        RawMessage::plain(SettingsOpen, "設定…"),
        RawMessage::plain(Retry, "保存を再試行"),
        RawMessage::plain(Close, "閉じる"),
        RawMessage::plain(
            StatusRootUnavailable,
            "外観設定を変更して保存するにはデータフォルダーを承認してください。設定は無効です。",
        ),
        RawMessage::plain(StatusLoading, "保存済み設定を読み込み中…"),
        RawMessage::plain(
            StatusDefault,
            "既定の外観設定を使用しています。変更すると settings.json が作成されます。",
        ),
        RawMessage::plain(
            StatusLoaded,
            "データフォルダーから外観設定を読み込みました。",
        ),
        RawMessage::plain(StatusSavingColor, "外観設定を保存しています…"),
        RawMessage::plain(StatusSavingLocale, "言語を保存中…"),
        RawMessage::plain(
            StatusSavedColor,
            "外観設定をデータフォルダーに保存しました。",
        ),
        RawMessage::plain(StatusSavedLocale, "言語をデータフォルダーに保存しました。"),
        RawMessage::plain(
            StatusFailedColor,
            "外観はこのセッションに適用されましたが、保存されていません。この書き込みは settings.json を変更しませんでした。",
        ),
        RawMessage::plain(
            StatusFailedLocale,
            "言語はこのセッションに適用されましたが保存されていません。settings.json は変更されていません。",
        ),
        RawMessage::plain(
            StatusUncertain,
            "保存結果は不明です。外観設定はこのセッションでのみ有効です。保存済みファイルは再変更されていません。",
        ),
        RawMessage::plain(
            StatusCorrupt,
            "settings.json は無効です。ファイルは変更されていません。このセッションでは組み込みの外観とシステムのモーション規則を使用します。設定は読み取り専用です。",
        ),
        RawMessage::plain(
            StatusUnsupported,
            "settings.json は未対応のスキーマを使用しています。ファイルは変更されていません。このセッションでは組み込みの外観とシステムのモーション規則を使用します。設定は読み取り専用です。",
        ),
        RawMessage::plain(
            StatusUnreadable,
            "settings.json を安全に読み取れませんでした。ファイルは変更されていません。このセッションでは組み込みの外観とシステムのモーション規則を使用します。設定は読み取り専用です。",
        ),
        RawMessage::plain(
            StatusRootUnsafe,
            "データフォルダーの権限が設定に安全ではありません。設定は無効で、組み込みの外観とシステムのモーション規則が使用されます。",
        ),
        RawMessage::plain(
            StatusRootInvalid,
            "データフォルダーの承認は最新ではありません。このセッションでは組み込みの外観とシステムのモーション規則が復元され、設定は読み取り専用です。",
        ),
        RawMessage::plain(
            ReadOnlyScope,
            "設定は読み取り専用です。このセッションでは組み込みの外観とシステムのモーション規則が使用されます。",
        ),
        RawMessage::plain(ThemeTitle, "テーマ"),
        RawMessage::plain(ThemeBuiltin, "組み込み"),
        RawMessage::plain(ReducedMotionTitle, "視差効果を減らす"),
        RawMessage::plain(ReducedMotionOnSystem, "オン（システム）"),
        RawMessage::plain(ReducedMotionOffSystem, "オフ（システム）"),
        RawMessage::plain(
            ReducedMotionUnavailable,
            "オン — システム設定を読み取れません",
        ),
        RawMessage::plain(
            ReducedMotionLoading,
            "システムのモーション設定を読み込み中…",
        ),
        RawMessage::plain(
            ThemeUnavailableWarning,
            "保存されたテーマ「{id}」は利用できません。組み込みテーマを使用しています。テーマを選択するまで保持されます。",
        ),
        RawMessage::plain(
            SystemColorUnknownInitialWarning,
            "システムのカラースキームを利用できません。このセッションではライトを使用します。",
        ),
        RawMessage::plain(
            SystemColorUnknownKeepingLastWarning,
            "システムのカラースキームを読み取れませんでした。再度読み取れるまで、最後に確認した配色を使用します。",
        ),
        RawMessage::plain(
            MotionUnknownWarning,
            "システムの視差効果設定を読み取れませんでした。モーションは無効です。",
        ),
        RawMessage::plain(
            SubscriptionUnavailableWarning,
            "システムの変更は、このウィンドウが再びフォーカスされるまで反映されない場合があります。",
        ),
        RawMessage::plain(
            TokenFallbackWarning,
            "一部のテーマカラーが不足しています。安全な代替カラーを使用しています。",
        ),
        RawMessage::plain(TrashOpen, "ごみ箱…"),
        RawMessage::plain(TrashPanelTitle, "ごみ箱"),
        RawMessage::plain(TrashMoveOpen, "ごみ箱へ移動…"),
        RawMessage::plain(TrashMoveConfirm, "ごみ箱へ移動"),
        RawMessage::plain(TrashCancel, "キャンセル"),
        RawMessage::plain(TrashSaveAndMove, "保存して移動"),
        RawMessage::plain(TrashDiscardAndMove, "破棄して移動"),
        RawMessage::plain(
            TrashSaveFailed,
            "保存できませんでした。文書は移動されていません。",
        ),
        RawMessage::plain(TrashMoving, "ごみ箱へ移動中…"),
        RawMessage::plain(
            TrashSourceChanged,
            "このファイルはディスク上で変更されました。何も移動していません。確認してから再試行してください。",
        ),
        RawMessage::plain(
            TrashRestoreUnavailable,
            "この文書を含む保管庫を開いて復元してください。",
        ),
        RawMessage::plain(TrashDeleteDescription, "この操作は元に戻せません。"),
        RawMessage::plain(TrashDeleteConfirm, "完全に削除"),
        RawMessage::plain(TrashEmptyTitle, "ごみ箱は空です"),
        RawMessage::plain(
            TrashEmptyDescription,
            "削除された文書は完全に削除するまでここに残ります。",
        ),
        RawMessage::plain(TrashNeedsAttentionGeneric, "要注意"),
        RawMessage::plain(TrashRestoreLabel, "復元"),
        RawMessage::plain(TrashLoading, "ごみ箱を読み込み中…"),
        RawMessage::plain(TrashConfirmScope, "このデータフォルダー"),
        RawMessage::plain(
            TrashMoveUnavailableOutsideRoot,
            "承認されたデータフォルダー外のファイルはごみ箱へ移動できません。",
        ),
        RawMessage::plain(
            TrashMoveFailedNothingChanged,
            "文書をごみ箱へ移動できませんでした。何も変更されていません。",
        ),
        RawMessage::plain(
            TrashMoveRootChanged,
            "承認されたデータフォルダーが変更されました。何も移動していません。",
        ),
        RawMessage::plain(
            TrashRestoreFailed,
            "この文書を復元できませんでした。何も上書きしていません。",
        ),
        RawMessage::plain(TrashListFailed, "ごみ箱を読み込めませんでした。"),
        RawMessage::plain(
            TrashMoveNeedsAttention,
            "要注意：移動を完了する前に復旧が必要です。",
        ),
        RawMessage::plain(
            TrashRestoreNeedsAttention,
            "要注意：復元を完了する前に復旧が必要です。",
        ),
        RawMessage::plain(
            TrashDeleteNeedsAttention,
            "要注意：削除を完了する前に復旧が必要です。",
        ),
        RawMessage::plain(
            TrashBusy,
            "ごみ箱の操作がまだ完了していません。再試行してください。",
        ),
        RawMessage::plain(
            TrashChangedBeforeMove,
            "この文書は移動前に変更されました。何も移動していません。",
        ),
        RawMessage::plain(TrashMovedNotice, "文書をごみ箱へ移動しました。"),
        RawMessage::plain(
            TrashTabKept,
            "移動中に文書が変更されました。タブは開いたままです。",
        ),
        RawMessage::plain(
            TrashDeleteFailedGeneric,
            "この文書を削除できませんでした。まだごみ箱にあります。",
        ),
        RawMessage::plain(TrashUnreadableEntryName, "[読み取れないごみ箱項目]"),
        RawMessage::plain(TrashCheckingRestore, "文書が復元されたか確認中…"),
        RawMessage::plain(TrashMoveConfirmTitle, "「{name}」をごみ箱へ移動しますか？"),
        RawMessage::plain(
            TrashDirtyTitle,
            "「{name}」をごみ箱へ移動する前に変更を保存しますか？",
        ),
        RawMessage::plain(TrashCheckingTitle, "「{name}」が移動されたか確認中…"),
        RawMessage::plain(
            TrashRestoreOccupied,
            "「{name}」の元の場所が使用中のため復元できません。何も上書きしていません。",
        ),
        RawMessage::plain(TrashDeleteTitle, "「{name}」を完全に削除しますか？"),
        RawMessage::plain(
            TrashDeleteFailed,
            "「{name}」を削除できませんでした。まだごみ箱にあります。",
        ),
        RawMessage::plain(TrashDeleteSuccess, "「{name}」を完全に削除しました。"),
        RawMessage::plain(TrashRestoreSuccess, "「{name}」を元の場所に復元しました。"),
        RawMessage::plain(TrashQuarantine, "隔離: {name}"),
        RawMessage::plain(
            TrashMoveConfirmDescription,
            "{vault}から離れ、完全に削除するまで復元可能なまま残ります。",
        ),
        RawMessage::plain(TrashNeedsAttentionReason, "要注意: {reason}"),
        RawMessage::plain(TrashRowBytes, "{size} バイト"),
        RawMessage::plain(TrashRowDeletedAt, "削除日時: {time}"),
        RawMessage::plain(FontsTitle, "フォント"),
        RawMessage::plain(FontSourceTitle, "フォントの取得元"),
        RawMessage::plain(FontSourceBundled, "同梱"),
        RawMessage::plain(FontSourceSystem, "システム"),
        RawMessage::plain(FontCjkTitle, "既定の CJK フォントファミリー"),
        RawMessage::plain(FontLocaleDefault, "ロケールの既定"),
        RawMessage::plain(FontUiRole, "インターフェースフォント（プレビューのみ）"),
        RawMessage::plain(FontSourceRole, "ソーステキストフォント（プレビューのみ）"),
        RawMessage::plain(FontEditorRole, "描画ノートフォント（プレビューのみ）"),
        RawMessage::plain(FontFollowViewDefault, "ビューの既定に従う"),
        RawMessage::plain(FontDefaultOption, "既定"),
        RawMessage::plain(
            FontPreviewOnly,
            "プレビューのみ — これらの設定はまだアプリのビューを変更しません。",
        ),
        RawMessage::plain(
            FontBundledNotPackaged,
            "このビルドには同梱の Noto CJK フォントが含まれていません。",
        ),
        RawMessage::plain(
            FontBundledCatalogInvalid,
            "同梱フォントカタログが無効なため導入されませんでした。",
        ),
        RawMessage::plain(FontMonospaced, "等幅"),
        RawMessage::plain(FontProportional, "プロポーショナル"),
        RawMessage::plain(FontUnknown, "不明"),
        RawMessage::plain(FontUnverified, "未検証"),
        RawMessage::plain(FontRefresh, "更新"),
        RawMessage::plain(FontRetry, "再試行"),
        RawMessage::plain(FontLoadingSystem, "システムフォントを読み込み中…"),
        RawMessage::plain(FontLoadingBundled, "同梱フォントカタログを読み込み中…"),
        RawMessage::plain(
            FontSystemNotLoaded,
            "システムフォントはまだ読み込まれていません。",
        ),
        RawMessage::plain(FontCheckingFamily, "“{family}” が利用可能か確認中…"),
        RawMessage::plain(FontVerifyFailed, "システムフォントを検証できませんでした。"),
        RawMessage::plain(FontScanFailed, "システムフォントを読み込めませんでした。"),
        RawMessage::plain(
            FontScanFailedKeeping,
            "システムフォントを読み込めませんでした。最後に検証した一覧を保持します。",
        ),
        RawMessage::plain(
            FontNoSystemFonts,
            "システムフォントが見つかりませんでした。",
        ),
        RawMessage::plain(
            FontPreviewUnavailable,
            "このプラットフォームではフォントプレビューを利用できません。",
        ),
        RawMessage::plain(
            FontCjkAppliedFamily,
            "既定の CJK フォントファミリー：{family}",
        ),
        RawMessage::plain(
            FontCjkAppliedPlatform,
            "既定の CJK フォントファミリー：プラットフォームの既定",
        ),
        RawMessage::plain(FontUsingSelected, "選択したフォント “{family}” を使用中。"),
        RawMessage::plain(FontUsingDefault, "既定のフォント “{family}” を使用中。"),
        RawMessage::plain(
            FontUsingPlatform,
            "プラットフォームの既定フォントを使用中。",
        ),
        RawMessage::plain(
            FontFallbackBundled,
            "選択したフォント “{family}” は利用できません。同梱の代替 “{fallback}” を表示しています。選択は保持されています。",
        ),
        RawMessage::plain(
            FontFallbackPlatform,
            "選択したフォント “{family}” は利用できません。プラットフォームの既定を表示しています。選択は保持されています。",
        ),
        RawMessage::plain(
            FontInvalidPreference,
            "保存されたフォント設定は無効なため変更していません。このセッションでは既定値を使います。",
        ),
        RawMessage::plain(
            FontFutureSource,
            "保存されたフォント設定は新しい形式です。このバージョンではフォント設定は読み取り専用です。",
        ),
        RawMessage::plain(FontSaving, "フォント設定を保存中…"),
        RawMessage::plain(
            FontSaved,
            "フォント設定を保存しました。プレビューのみ — まだアプリのビューには適用されていません。",
        ),
        RawMessage::plain(
            FontSavedSession,
            "このセッションのみ保存しました。プレビューのみ — まだアプリのビューには適用されていません。",
        ),
        RawMessage::plain(
            FontSaveUncertain,
            "保存結果は不明です。このフォント設定はこのセッションのプレビューにのみ適用されます。",
        ),
        RawMessage::plain(HomeNewMd, "新しい Markdown（.md）"),
        RawMessage::plain(HomeNewMdx, "新しい Markdown（.mdx）"),
        RawMessage::plain(HomeNewLatex, "新しい LaTeX 文書"),
        RawMessage::plain(HomeOpenLatex, "LaTeX ファイルを開く（メモリのみ）…"),
        RawMessage::plain(TexTabTitle, "無題の LaTeX"),
        RawMessage::plain(TexEditorLabel, "LaTeX ソース"),
        RawMessage::plain(TexSourceBadge, "LaTeX ソース — メモリのみ"),
        RawMessage::plain(TexUndo, "LaTeX の編集を元に戻す"),
        RawMessage::plain(TexRedo, "LaTeX の編集をやり直す"),
        RawMessage::plain(TexOpenPending, "ファイルの選択を待っています…"),
        RawMessage::plain(
            TexOpenCancelled,
            "ファイルが選択されなかったため、タブは追加されませんでした。",
        ),
        RawMessage::plain(
            TexOpenNotTex,
            "選択したファイルは .tex ファイルではないため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            TexOpenTooLarge,
            "選択したファイルはメモリのみの読み込み上限を超えているため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            TexOpenInvalidText,
            "選択したファイルは NUL 文字を含まないプレーンな UTF-8 テキストではないため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            TexOpenUnreadable,
            "選択したファイルを読み取れなかったため、タブを開きませんでした。",
        ),
        RawMessage::plain(
            TexOpenStateChanged,
            "ウィンドウの状態が変わったためファイルを開かず、タブも追加しませんでした。",
        ),
        RawMessage::plain(
            TexOpenExhausted,
            "メモリ内のオープン通し番号を使い切ったため、タブを開きませんでした。",
        ),
        RawMessage::plain(HomeOpenDiskFile, "Markdown ファイルを開く…"),
        RawMessage::plain(
            NoteStatusClean,
            "未保存の変更はありません（メモリ内のみ。保存されていません）",
        ),
        RawMessage::plain(
            NoteStatusDirty,
            "未保存の変更があります — メモリ内のみで、保存されていません",
        ),
        RawMessage::plain(
            NoteStatusCleanSaved,
            "未保存の変更はありません（ファイルに保存済み）。",
        ),
        RawMessage::plain(
            NoteStatusDirtySaved,
            "未保存の変更があります — ファイルに保存されていません。",
        ),
        RawMessage::plain(
            NoteStatusComposing,
            "変換入力中（未確定文字は文書テキストではありません）",
        ),
        RawMessage::plain(
            NoteStatusReconciling,
            "保存結果が未確認のため、保存と閉じる操作はブロックされています。",
        ),
        RawMessage::plain(NoteTabCloseLabel, "#{display} {title} を閉じる"),
        RawMessage::plain(
            NoteCloseTabTitle,
            "#{display} {title} を閉じますか？このタブを閉じると、未保存の変更は失われます。",
        ),
        RawMessage::plain(
            NoteCloseWindowTitle,
            "#{display} {title} に未保存の変更があります。ウィンドウを閉じますか？",
        ),
        RawMessage::plain(NoteCloseSaveDisabled, "保存（使用不可）"),
        RawMessage::plain(NoteCloseSaveCopy, "コピーを保存…"),
        RawMessage::plain(NoteCloseDiscard, "変更を破棄"),
        RawMessage::plain(NoteCloseCancel, "キャンセル"),
        RawMessage::plain(HomeCheckDataLocations, "データの保存場所を確認"),
        RawMessage::plain(
            DataLocationCheckNote,
            "提案された 2 つのデータの保存場所と保留中の移行意図マーカーを読み取り専用で確認します。選択、検証、作成、移行は一切行いません。",
        ),
        RawMessage::plain(DataLocationStatusChecking, "確認中"),
        RawMessage::plain(DataLocationStatusAbsent, "存在しない"),
        RawMessage::plain(DataLocationStatusPresentUnverified, "存在（未検証）"),
        RawMessage::plain(DataLocationStatusFailed, "失敗"),
        RawMessage::plain(
            DataLocationPreviewLegacy,
            "旧データをプレビュー（読み取り専用）",
        ),
        RawMessage::plain(
            DataLocationReviewIntent,
            "保留中の移行意図を確認（読み取り専用）",
        ),
        RawMessage::plain(DataLocationRetry, "再試行"),
        RawMessage::plain(DataLocationCancel, "キャンセル"),
        RawMessage::plain(StartupCreateEmptyEntry, "空のデータフォルダーを作成…"),
        RawMessage::plain(StartupObserveExistingEntry, "既存のデータフォルダーを観察…"),
        RawMessage::plain(StartupConfirm, "確認"),
        RawMessage::plain(StartupRetryCheck, "確認を再試行"),
        RawMessage::plain(StartupCancelCheck, "確認をキャンセル"),
        RawMessage::plain(StartupCreateTitle, "空のデータフォルダーを作成"),
        RawMessage::plain(
            StartupCreateNote,
            "確認済みの保存場所と 1 つの限られたターゲットのみを表示します。何も開かず、接続しません。",
        ),
        RawMessage::plain(StartupCreateSingleTarget, "単一のターゲット"),
        RawMessage::plain(
            StartupCreateImpact,
            "空のフォルダーとそのルート記録のみを作成します。ファイルは開かず、移行も実行せず、設定、文書、サービスも接続しません。",
        ),
        RawMessage::plain(
            StartupCreateBoundary,
            "存在しない親フォルダーは作成せず、設定、データベース、インデックス、ファイル、移行、サービスも開かず接続しません。",
        ),
        RawMessage::plain(StartupCreateRunningTitle, "空のデータフォルダーを作成中"),
        RawMessage::plain(
            StartupCreateRunningMessage,
            "単一の空フォルダーとそのルート記録を作成しています…",
        ),
        RawMessage::plain(
            StartupCreateCancelRequested,
            "キャンセルが要求されました。作成操作の停止を待っています…",
        ),
        RawMessage::plain(
            StartupCreateResultBoundary,
            "この結果は限定的な構造レポートのみであり、設定、文書、サービスは接続されません。",
        ),
        RawMessage::plain(
            StartupObserveTitle,
            "既存のデータフォルダーを観察（読み取り専用）",
        ),
        RawMessage::plain(
            StartupObserveRunningMessage,
            "既存のフォルダー記録構造を、何も作成または変更せずに読み取っています…",
        ),
        RawMessage::plain(
            StartupObserveBoundary,
            "観察は読み取り専用の構造レポートのみであり、サービスの許可を与えず、作成の受領確認でもありません。",
        ),
        RawMessage::plain(StartupKindSuccess, "成功"),
        RawMessage::plain(StartupKindNoChange, "変更なし"),
        RawMessage::plain(StartupKindAlreadyPresent, "既に存在"),
        RawMessage::plain(StartupKindMayHaveChanged, "変更された可能性"),
        RawMessage::plain(StartupKindUncertain, "不確実"),
        RawMessage::plain(StartupKindFailed, "失敗"),
        RawMessage::plain(StartupKindStale, "期限切れ"),
        RawMessage::plain(StartupKindBusy, "ビジー"),
        RawMessage::plain(StartupKindRejected, "拒否"),
        RawMessage::plain(StartupKindObserved, "観察済み"),
        RawMessage::plain(VerifiedCreateEntry, "データフォルダーを作成して使用…"),
        RawMessage::plain(VerifiedVerifyEntry, "データフォルダーを検証して使用…"),
        RawMessage::plain(VerifiedConfirmCreateTitle, "データフォルダーを作成して使用"),
        RawMessage::plain(VerifiedConfirmVerifyTitle, "データフォルダーを検証して使用"),
        RawMessage::plain(
            VerifiedConfirmCreateImpact,
            "空のデータフォルダーとそのルート記録のみを作成し、このセッション用にそのフォルダーを承認します。ファイルは移行も開かれもせず、設定、文書、サービスも接続しません。",
        ),
        RawMessage::plain(
            VerifiedConfirmVerifyImpact,
            "既存のデータフォルダー記録を検証し、このセッション用にそのフォルダーを承認します。何も作成、上書き、削除されず、設定、文書、サービスも接続しません。",
        ),
        RawMessage::plain(VerifiedActionCreateAndUse, "作成して使用"),
        RawMessage::plain(VerifiedActionVerifyAndUse, "検証して使用"),
        RawMessage::plain(VerifiedRunningTitle, "データフォルダーを承認中"),
        RawMessage::plain(
            VerifiedRunningMessage,
            "確認済みのデータフォルダーをこのセッション用に承認しています…",
        ),
        RawMessage::plain(
            VerifiedRunningCancelRequested,
            "キャンセルが要求されました。承認操作の停止を待っています…",
        ),
        RawMessage::plain(
            VerifiedReadyStatus,
            "データフォルダーはこのセッション用に承認されました。設定、文書、サービスは接続されていません。",
        ),
        RawMessage::plain(
            VerifiedInvalidStatus,
            "データフォルダーの承認は現在無効です。設定、文書、サービスは接続されていません。",
        ),
        RawMessage::plain(VerifiedRecheck, "データフォルダーを再確認"),
        RawMessage::plain(StartupKindAuthorized, "承認済み"),
        RawMessage::plain(StartupKindRefused, "拒否"),
        RawMessage::plain(StartupKindIndeterminate, "不確定"),
        RawMessage::plain(StartupKindCancelled, "キャンセル済み"),
        RawMessage::plain(StartupPendingCount, "保留中のオープン：{count}"),
        RawMessage::plain(
            StartupPendingRejectedCount,
            "コマンドライン引数 {count} 件を拒否しました。何もキューに入れていません。",
        ),
        RawMessage::plain(StartupPendingFirstId, "最初のリクエスト ID：{id}"),
        RawMessage::plain(
            StartupPendingNotOpened,
            "まだ開いていません — 保留中のオープンは検証済みデータルートを待っています。",
        ),
        RawMessage::plain(
            StartupPendingRootUnverified,
            "データルートはまだ検証されていません。ファイルは読み取られていません。",
        ),
        RawMessage::plain(
            StartupPendingNotKept,
            "保留中のオープンは終了後に保持されません。",
        ),
        RawMessage::plain(
            StartupPendingCancelFirst,
            "最初の保留中のオープンをキャンセル",
        ),
        RawMessage::plural(SelectionCount, &PLURAL),
        RawMessage::plain(TexOutlineToggle, "アウトライン"),
        RawMessage::plain(
            TexOutlineEmpty,
            "セクションまたはインクルードのコマンドが見つかりません。",
        ),
        RawMessage::plain(TexOutlineTruncated, "一部の構成項目を省略しました。"),
    ];
    entries.extend(super::startup_surfaces::ja::entries());
    entries.extend(super::data_location_check::ja::entries());
    entries.extend(super::tex_save::ja::entries());
    entries.extend(super::tex_copy::ja::entries());
    entries.extend(super::tex_project::ja::entries());
    entries.extend(super::note_overlays::ja::entries());
    entries.extend(super::note_home::ja::entries());
    entries.extend(super::note_actions::ja::entries());
    entries.extend(super::note_save::ja::entries());
    entries.extend(super::note_save_history::ja::entries());
    entries.extend(super::engine_startup::ja::entries());
    entries.extend(super::writer::ja::entries());
    entries
}
