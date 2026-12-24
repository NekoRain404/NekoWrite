use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const PLURAL: [PluralBranch; 1] = [PluralBranch::new(Other, "已選取 {count} 項")];

pub(super) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(SettingsTitle, "設定"),
        RawMessage::plain(ColorSchemeTitle, "配色配置"),
        RawMessage::plain(ColorSystem, "跟隨系統"),
        RawMessage::plain(ColorLight, "淺色"),
        RawMessage::plain(ColorDark, "深色"),
        RawMessage::plain(LanguageTitle, "語言"),
        RawMessage::plain(LanguageSystem, "跟隨系統"),
        RawMessage::plain(LanguageEnglish, "English"),
        RawMessage::plain(LanguageChineseSimplified, "简体中文"),
        RawMessage::plain(LanguageChineseTraditional, "繁體中文"),
        RawMessage::plain(LanguageJapanese, "日本語"),
        RawMessage::plain(LanguageKorean, "한국어"),
        RawMessage::plain(LanguageSpanish, "Español"),
        RawMessage::plain(
            LanguageRefreshHint,
            "系統語言變更僅在返回此視窗或使用「重新整理」後生效。",
        ),
        RawMessage::plain(LanguageRefresh, "重新整理"),
        RawMessage::plain(LanguageUnknownOption, "其他：{tag}（英文回退）"),
        RawMessage::plain(LanguageOtherOption, "其他：{tag}"),
        RawMessage::plain(SettingsOpen, "設定…"),
        RawMessage::plain(Retry, "重試儲存"),
        RawMessage::plain(Close, "關閉"),
        RawMessage::plain(
            StatusRootUnavailable,
            "請授權資料資料夾以變更並儲存外觀設定。設定已停用。",
        ),
        RawMessage::plain(StatusLoading, "正在載入已儲存的設定…"),
        RawMessage::plain(
            StatusDefault,
            "正在使用預設外觀設定。變更將建立 settings.json。",
        ),
        RawMessage::plain(StatusLoaded, "已從資料資料夾載入外觀設定。"),
        RawMessage::plain(StatusSavingColor, "正在儲存外觀設定…"),
        RawMessage::plain(StatusSavingLocale, "正在儲存語言…"),
        RawMessage::plain(StatusSavedColor, "外觀設定已儲存至資料資料夾。"),
        RawMessage::plain(StatusSavedLocale, "語言已儲存至資料夾。"),
        RawMessage::plain(
            StatusFailedColor,
            "外觀已套用於本次工作階段，但未儲存；此寫入未變更 settings.json。",
        ),
        RawMessage::plain(
            StatusFailedLocale,
            "語言已套用於本次工作階段，但未儲存；此寫入未變更 settings.json。",
        ),
        RawMessage::plain(
            StatusUncertain,
            "儲存結果不確定；外觀設定僅在本次工作階段有效。未再次變更已儲存檔案。",
        ),
        RawMessage::plain(
            StatusCorrupt,
            "settings.json 無效；檔案未變更。本次工作階段使用內建外觀與系統動態效果規則；設定唯讀。",
        ),
        RawMessage::plain(
            StatusUnsupported,
            "settings.json 使用不支援的結構；檔案未變更。本次工作階段使用內建外觀與系統動態效果規則；設定唯讀。",
        ),
        RawMessage::plain(
            StatusUnreadable,
            "無法安全讀取 settings.json；檔案未變更。本次工作階段使用內建外觀與系統動態效果規則；設定唯讀。",
        ),
        RawMessage::plain(
            StatusRootUnsafe,
            "資料資料夾權限對設定不安全；設定已停用，並使用內建外觀與系統動態效果規則。",
        ),
        RawMessage::plain(
            StatusRootInvalid,
            "資料資料夾授權已失效；本次工作階段已還原內建外觀與系統動態效果規則，設定唯讀。",
        ),
        RawMessage::plain(
            ReadOnlyScope,
            "設定唯讀；本次工作階段使用內建外觀與系統動態效果規則。",
        ),
        RawMessage::plain(ThemeTitle, "主題"),
        RawMessage::plain(ThemeBuiltin, "內建"),
        RawMessage::plain(ReducedMotionTitle, "減少動態效果"),
        RawMessage::plain(ReducedMotionOnSystem, "開啟（跟隨系統）"),
        RawMessage::plain(ReducedMotionOffSystem, "關閉（跟隨系統）"),
        RawMessage::plain(ReducedMotionUnavailable, "開啟 — 無法讀取系統設定"),
        RawMessage::plain(ReducedMotionLoading, "正在讀取系統動態效果設定…"),
        RawMessage::plain(
            ThemeUnavailableWarning,
            "已儲存的主題「{id}」無法使用。正在使用內建主題。在選擇主題之前，此值會繼續保留。",
        ),
        RawMessage::plain(
            SystemColorUnknownInitialWarning,
            "無法讀取系統色彩配置。本次工作階段使用淺色。",
        ),
        RawMessage::plain(
            SystemColorUnknownKeepingLastWarning,
            "無法讀取系統色彩配置。在再次成功讀取之前，繼續使用最後已知配色。",
        ),
        RawMessage::plain(
            MotionUnknownWarning,
            "無法讀取系統減少動態效果設定；已停用動態效果。",
        ),
        RawMessage::plain(
            SubscriptionUnavailableWarning,
            "系統變更可能要等到此視窗再次取得焦點後才會更新。",
        ),
        RawMessage::plain(
            TokenFallbackWarning,
            "部分主題色彩缺失；正在使用安全後備色彩。",
        ),
        RawMessage::plural(SelectionCount, &PLURAL),
    ]
}
