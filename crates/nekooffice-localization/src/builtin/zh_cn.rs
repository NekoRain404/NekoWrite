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
        RawMessage::plain(TrashOpen, "回收站…"),
        RawMessage::plain(TrashPanelTitle, "回收站"),
        RawMessage::plain(TrashMoveOpen, "移到回收站…"),
        RawMessage::plain(TrashMoveConfirm, "移到回收站"),
        RawMessage::plain(TrashCancel, "取消"),
        RawMessage::plain(TrashSaveAndMove, "保存并移动"),
        RawMessage::plain(TrashDiscardAndMove, "丢弃并移动"),
        RawMessage::plain(TrashSaveFailed, "无法保存。文档未被移动。"),
        RawMessage::plain(TrashMoving, "正在移到回收站…"),
        RawMessage::plain(
            TrashSourceChanged,
            "此文件已在磁盘上更改。未移动任何内容。请检查后重试。",
        ),
        RawMessage::plain(
            TrashRestoreUnavailable,
            "请打开包含此文档的保险库以恢复它。",
        ),
        RawMessage::plain(TrashDeleteDescription, "此操作无法撤销。"),
        RawMessage::plain(TrashDeleteConfirm, "永久删除"),
        RawMessage::plain(TrashEmptyTitle, "回收站为空"),
        RawMessage::plain(
            TrashEmptyDescription,
            "已删除的文档会保留在此处，直到你永久删除它们。",
        ),
        RawMessage::plain(TrashNeedsAttentionGeneric, "需要处理"),
        RawMessage::plain(TrashRestoreLabel, "恢复"),
        RawMessage::plain(TrashLoading, "正在加载回收站…"),
        RawMessage::plain(TrashConfirmScope, "此数据文件夹"),
        RawMessage::plain(
            TrashMoveUnavailableOutsideRoot,
            "无法将授权数据文件夹之外的文件移到回收站。",
        ),
        RawMessage::plain(
            TrashMoveFailedNothingChanged,
            "无法将文档移到回收站。未更改任何内容。",
        ),
        RawMessage::plain(
            TrashMoveRootChanged,
            "授权数据文件夹已更改；未移动任何内容。",
        ),
        RawMessage::plain(TrashRestoreFailed, "无法恢复此文档。未覆盖任何内容。"),
        RawMessage::plain(TrashListFailed, "无法加载回收站。"),
        RawMessage::plain(
            TrashMoveNeedsAttention,
            "需要处理：移动需要恢复后才能完成。",
        ),
        RawMessage::plain(
            TrashRestoreNeedsAttention,
            "需要处理：恢复需要恢复后才能完成。",
        ),
        RawMessage::plain(
            TrashDeleteNeedsAttention,
            "需要处理：删除需要恢复后才能完成。",
        ),
        RawMessage::plain(TrashBusy, "回收站操作仍在完成中；请重试。"),
        RawMessage::plain(
            TrashChangedBeforeMove,
            "此文档在移动前已更改。未移动任何内容。",
        ),
        RawMessage::plain(TrashMovedNotice, "已将文档移到回收站。"),
        RawMessage::plain(TrashTabKept, "文档在移动过程中已更改；标签页保持打开。"),
        RawMessage::plain(TrashDeleteFailedGeneric, "无法删除此文档。它仍在回收站中。"),
        RawMessage::plain(TrashUnreadableEntryName, "[无法读取的回收站条目]"),
        RawMessage::plain(TrashCheckingRestore, "正在检查文档是否已恢复…"),
        RawMessage::plain(TrashMoveConfirmTitle, "将“{name}”移到回收站？"),
        RawMessage::plain(TrashDirtyTitle, "在将“{name}”移到回收站前保存更改？"),
        RawMessage::plain(TrashCheckingTitle, "正在检查是否已移动“{name}”…"),
        RawMessage::plain(
            TrashRestoreOccupied,
            "无法恢复“{name}”，因为其原始位置已被占用。未覆盖任何内容。",
        ),
        RawMessage::plain(TrashDeleteTitle, "永久删除“{name}”？"),
        RawMessage::plain(TrashDeleteFailed, "无法删除“{name}”。它仍在回收站中。"),
        RawMessage::plain(TrashDeleteSuccess, "已永久删除“{name}”。"),
        RawMessage::plain(TrashRestoreSuccess, "已将“{name}”恢复到原始位置。"),
        RawMessage::plain(TrashQuarantine, "隔离：{name}"),
        RawMessage::plain(
            TrashMoveConfirmDescription,
            "它将离开{vault}，并在你永久删除前保持可恢复。",
        ),
        RawMessage::plain(TrashNeedsAttentionReason, "需要处理：{reason}"),
        RawMessage::plain(TrashRowBytes, "{size} 字节"),
        RawMessage::plain(TrashRowDeletedAt, "删除于 {time}"),
        RawMessage::plural(SelectionCount, &PLURAL),
    ]
}
