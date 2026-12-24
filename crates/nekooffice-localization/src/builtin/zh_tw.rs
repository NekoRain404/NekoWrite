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
            "請授權資料夾以變更並儲存配色配置。設定已停用。",
        ),
        RawMessage::plain(StatusLoading, "正在載入已儲存的設定…"),
        RawMessage::plain(
            StatusDefault,
            "正在使用預設配色配置。變更將建立 settings.json。",
        ),
        RawMessage::plain(StatusLoaded, "已從資料夾載入配色配置。"),
        RawMessage::plain(StatusSavingColor, "正在儲存配色配置…"),
        RawMessage::plain(StatusSavingLocale, "正在儲存語言…"),
        RawMessage::plain(StatusSavedColor, "配色配置已儲存至資料夾。"),
        RawMessage::plain(StatusSavedLocale, "語言已儲存至資料夾。"),
        RawMessage::plain(
            StatusFailedColor,
            "配色配置已套用於本次工作階段，但未儲存；此寫入未變更 settings.json。",
        ),
        RawMessage::plain(
            StatusFailedLocale,
            "語言已套用於本次工作階段，但未儲存；此寫入未變更 settings.json。",
        ),
        RawMessage::plain(
            StatusUncertain,
            "儲存結果不確定；配色配置僅在本次工作階段有效。未再次變更已儲存檔案。",
        ),
        RawMessage::plain(
            StatusCorrupt,
            "settings.json 無效；檔案未變更。本次工作階段使用系統配色配置；設定唯讀。",
        ),
        RawMessage::plain(
            StatusUnsupported,
            "settings.json 使用不支援的結構；檔案未變更。本次工作階段使用系統配色配置；設定唯讀。",
        ),
        RawMessage::plain(
            StatusUnreadable,
            "無法安全讀取 settings.json；檔案未變更。本次工作階段使用系統配色配置；設定唯讀。",
        ),
        RawMessage::plain(
            StatusRootUnsafe,
            "資料夾權限對設定不安全；設定已停用並使用系統配色配置。",
        ),
        RawMessage::plain(
            StatusRootInvalid,
            "資料夾授權已失效；配色配置已恢復為跟隨系統，設定唯讀。",
        ),
        RawMessage::plain(
            ReadOnlyScope,
            "設定唯讀；本次工作階段的外觀與語言均使用「跟隨系統」。",
        ),
        RawMessage::plural(SelectionCount, &PLURAL),
    ]
}
