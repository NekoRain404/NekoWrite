use crate::message::{MessageId::*, PluralBranch, RawMessage};
use crate::plural::PluralCategory::*;

const PLURAL: [PluralBranch; 1] = [PluralBranch::new(Other, "已选择 {count} 项")];

pub(super) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(SettingsTitle, "设置"),
        RawMessage::plain(ColorSchemeTitle, "配色方案"),
        RawMessage::plain(ColorSystem, "跟随系统"),
        RawMessage::plain(ColorLight, "浅色"),
        RawMessage::plain(ColorDark, "深色"),
        RawMessage::plain(LanguageTitle, "语言"),
        RawMessage::plain(LanguageSystem, "跟随系统"),
        RawMessage::plain(LanguageEnglish, "English"),
        RawMessage::plain(LanguageChineseSimplified, "简体中文"),
        RawMessage::plain(LanguageChineseTraditional, "繁體中文"),
        RawMessage::plain(LanguageJapanese, "日本語"),
        RawMessage::plain(LanguageKorean, "한국어"),
        RawMessage::plain(LanguageSpanish, "Español"),
        RawMessage::plain(
            LanguageRefreshHint,
            "系统语言更改仅在返回此窗口或使用“刷新”后生效。",
        ),
        RawMessage::plain(LanguageRefresh, "刷新"),
        RawMessage::plain(LanguageUnknownOption, "其他：{tag}（英文回退）"),
        RawMessage::plain(LanguageOtherOption, "其他：{tag}"),
        RawMessage::plain(SettingsOpen, "设置…"),
        RawMessage::plain(Retry, "重试保存"),
        RawMessage::plain(Close, "关闭"),
        RawMessage::plain(
            StatusRootUnavailable,
            "请授权数据文件夹以更改并保存外观设置。设置已禁用。",
        ),
        RawMessage::plain(StatusLoading, "正在加载已保存的设置…"),
        RawMessage::plain(
            StatusDefault,
            "正在使用默认外观设置。更改将创建 settings.json。",
        ),
        RawMessage::plain(StatusLoaded, "已从数据文件夹加载外观设置。"),
        RawMessage::plain(StatusSavingColor, "正在保存外观设置…"),
        RawMessage::plain(StatusSavingLocale, "正在保存语言…"),
        RawMessage::plain(StatusSavedColor, "外观设置已保存到数据文件夹。"),
        RawMessage::plain(StatusSavedLocale, "语言已保存到数据文件夹。"),
        RawMessage::plain(
            StatusFailedColor,
            "外观已应用于本次会话，但未保存；此写入未更改 settings.json。",
        ),
        RawMessage::plain(
            StatusFailedLocale,
            "语言已应用于本次会话，但未保存；此写入未更改 settings.json。",
        ),
        RawMessage::plain(
            StatusUncertain,
            "保存结果不确定；外观设置仅在本次会话有效。未再次更改已保存文件。",
        ),
        RawMessage::plain(
            StatusCorrupt,
            "settings.json 无效；文件未更改。本次会话使用内置外观和系统动效规则；设置只读。",
        ),
        RawMessage::plain(
            StatusUnsupported,
            "settings.json 使用不支持的架构；文件未更改。本次会话使用内置外观和系统动效规则；设置只读。",
        ),
        RawMessage::plain(
            StatusUnreadable,
            "无法安全读取 settings.json；文件未更改。本次会话使用内置外观和系统动效规则；设置只读。",
        ),
        RawMessage::plain(
            StatusRootUnsafe,
            "数据文件夹权限对设置不安全；设置已禁用，并使用内置外观和系统动效规则。",
        ),
        RawMessage::plain(
            StatusRootInvalid,
            "数据文件夹授权已失效；本次会话已恢复内置外观和系统动效规则，设置只读。",
        ),
        RawMessage::plain(
            ReadOnlyScope,
            "设置只读；本次会话使用内置外观和系统动效规则。",
        ),
        RawMessage::plain(ThemeTitle, "主题"),
        RawMessage::plain(ThemeBuiltin, "内置"),
        RawMessage::plain(ReducedMotionTitle, "减少动效"),
        RawMessage::plain(ReducedMotionOnSystem, "开启（跟随系统）"),
        RawMessage::plain(ReducedMotionOffSystem, "关闭（跟随系统）"),
        RawMessage::plain(ReducedMotionUnavailable, "开启 — 无法读取系统设置"),
        RawMessage::plain(ReducedMotionLoading, "正在读取系统动效设置…"),
        RawMessage::plain(
            ThemeUnavailableWarning,
            "已保存的主题“{id}”不可用。正在使用内置主题。在选择主题之前，该值会继续保留。",
        ),
        RawMessage::plain(
            SystemColorUnknownInitialWarning,
            "无法读取系统配色方案。本次会话使用浅色。",
        ),
        RawMessage::plain(
            SystemColorUnknownKeepingLastWarning,
            "无法读取系统配色方案。在再次成功读取之前，继续使用最后已知配色方案。",
        ),
        RawMessage::plain(
            MotionUnknownWarning,
            "无法读取系统减少动效设置；已禁用动效。",
        ),
        RawMessage::plain(
            SubscriptionUnavailableWarning,
            "系统更改可能要等到此窗口再次获得焦点后才更新。",
        ),
        RawMessage::plain(
            TokenFallbackWarning,
            "部分主题颜色缺失；正在使用安全回退颜色。",
        ),
        RawMessage::plural(SelectionCount, &PLURAL),
    ]
}
