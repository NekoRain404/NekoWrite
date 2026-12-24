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
        RawMessage::plural(SelectionCount, &PLURAL),
    ]
}
