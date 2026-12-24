use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const PLURAL: [PluralBranch; 1] = [PluralBranch::new(Other, "{count} 件選択中")];

pub(super) fn entries() -> Vec<RawMessage> {
    vec![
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
            "配色を変更して保存するにはデータフォルダーを承認してください。設定は無効です。",
        ),
        RawMessage::plain(StatusLoading, "保存済み設定を読み込み中…"),
        RawMessage::plain(
            StatusDefault,
            "既定の配色を使用しています。変更すると settings.json が作成されます。",
        ),
        RawMessage::plain(StatusLoaded, "データフォルダーから配色を読み込みました。"),
        RawMessage::plain(StatusSavingColor, "配色を保存中…"),
        RawMessage::plain(StatusSavingLocale, "言語を保存中…"),
        RawMessage::plain(StatusSavedColor, "配色をデータフォルダーに保存しました。"),
        RawMessage::plain(StatusSavedLocale, "言語をデータフォルダーに保存しました。"),
        RawMessage::plain(
            StatusFailedColor,
            "配色はこのセッションに適用されましたが保存されていません。settings.json は変更されていません。",
        ),
        RawMessage::plain(
            StatusFailedLocale,
            "言語はこのセッションに適用されましたが保存されていません。settings.json は変更されていません。",
        ),
        RawMessage::plain(
            StatusUncertain,
            "保存結果は不明です。配色はこのセッションでのみ有効です。保存済みファイルは再変更されていません。",
        ),
        RawMessage::plain(
            StatusCorrupt,
            "settings.json は無効です。ファイルは変更されていません。このセッションではシステム配色を使用し、設定は読み取り専用です。",
        ),
        RawMessage::plain(
            StatusUnsupported,
            "settings.json は未対応のスキーマです。ファイルは変更されていません。このセッションではシステム配色を使用し、設定は読み取り専用です。",
        ),
        RawMessage::plain(
            StatusUnreadable,
            "settings.json を安全に読み込めませんでした。ファイルは変更されていません。このセッションではシステム配色を使用し、設定は読み取り専用です。",
        ),
        RawMessage::plain(
            StatusRootUnsafe,
            "データフォルダーの権限が設定に安全ではありません。設定は無効で、システム配色が使用されます。",
        ),
        RawMessage::plain(
            StatusRootInvalid,
            "データフォルダーの承認が無効になりました。配色はシステムに戻り、設定は読み取り専用です。",
        ),
        RawMessage::plain(
            ReadOnlyScope,
            "設定は読み取り専用です。このセッションでは外観と言語はシステムに従います。",
        ),
        RawMessage::plural(SelectionCount, &PLURAL),
    ]
}
