use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(MigrationIntentAction, "记录迁移意图…"),
        RawMessage::plain(MigrationIntentConfirmTitle, "记录迁移意图"),
        RawMessage::plain(
            MigrationIntentConfirmNote,
            "此操作仅创建待处理迁移意图标记。不会复制任何数据，也不会验证、选择或迁移任何文件夹。",
        ),
        RawMessage::plain(MigrationIntentTargetLabel, "拟议位置（不存在）"),
        RawMessage::plain(
            MigrationIntentMarkerLabel,
            "待处理迁移意图标记（不存在；将创建）",
        ),
        RawMessage::plain(
            MigrationIntentImpact,
            "只会创建待处理迁移意图标记。不会复制任何迁移数据；不会验证、选择或更改任何文件夹；不会打开任何设置、文档或服务。",
        ),
        RawMessage::plain(MigrationIntentConfirmAction, "记录意图"),
        RawMessage::plain(MigrationIntentRunningTitle, "正在记录迁移意图"),
        RawMessage::plain(MigrationIntentRunningMessage, "正在创建待处理迁移意图标记…"),
        RawMessage::plain(
            MigrationIntentRunningCancelRequested,
            "已请求取消；正在等待意图操作停止…",
        ),
        RawMessage::plain(MigrationIntentOutcomeRecorded, "迁移意图已记录"),
        RawMessage::plain(MigrationIntentOutcomeAlreadyRecorded, "迁移意图已存在记录"),
        RawMessage::plain(MigrationIntentOutcomeNotConfirmed, "迁移意图未确认"),
        RawMessage::plain(MigrationIntentOutcomeNotRecorded, "迁移意图未记录"),
        RawMessage::plain(LegacyPreviewTitle, "旧文件夹预览（只读）"),
        RawMessage::plain(
            LegacyPreviewNote,
            "只读列出旧文件夹中的顶层条目。不会读取文件内容。",
        ),
        RawMessage::plain(
            LegacyPreviewBoundary,
            "不会复制、创建、修改或迁移任何条目或文件内容；文件系统访问时间元数据仍可能更新。",
        ),
        RawMessage::plain(
            LegacyPreviewRunningMessage,
            "正在列出顶层条目（只读）。不会读取文件内容。",
        ),
        RawMessage::plain(LegacyPreviewEmpty, "未找到顶层条目。"),
        RawMessage::plain(
            LegacyPreviewTruncated,
            "已截断：仅显示有限数量的顶层条目前缀。可能存在更多条目。",
        ),
        RawMessage::plain(LegacyPreviewSymlinkNote, "符号链接条目会列出，但不会跟随。"),
        RawMessage::plain(
            LegacyPreviewSpecialNote,
            "特殊条目仅根据元数据列出；不会打开或读取。",
        ),
        RawMessage::plain(
            LegacyPreviewSizeOverflow,
            "列出的普通文件大小总计过大，无法安全显示。",
        ),
        RawMessage::plain(LegacyPreviewCount, "列出的顶层条目：{count}"),
        RawMessage::plain(
            LegacyPreviewCountTruncated,
            "列出的顶层条目：{count}（已截断；可能存在更多条目）",
        ),
        RawMessage::plain(
            LegacyPreviewTypes,
            "列出的类型：目录 {directories}、普通文件 {regular_files}、符号链接 {symlinks}、FIFO {fifos}、套接字 {sockets}、块设备 {block_devices}、字符设备 {character_devices}、未知 {unknown}",
        ),
        RawMessage::plain(
            LegacyPreviewSize,
            "列出的普通文件大小（仅元数据；不读取内容）：{bytes} 字节",
        ),
        RawMessage::plain(
            LegacyPreviewSizePartial,
            "列出的普通文件大小（仅元数据；不读取内容；部分）：{bytes} 字节",
        ),
        RawMessage::plain(LegacyPreviewEntryKindDirectory, "目录"),
        RawMessage::plain(LegacyPreviewEntryKindRegularFile, "普通文件"),
        RawMessage::plain(LegacyPreviewEntryKindSymlink, "符号链接（未跟随）"),
        RawMessage::plain(LegacyPreviewEntryKindFifo, "FIFO（未打开）"),
        RawMessage::plain(LegacyPreviewEntryKindSocket, "套接字（未打开）"),
        RawMessage::plain(LegacyPreviewEntryKindBlockDevice, "块设备（未打开）"),
        RawMessage::plain(LegacyPreviewEntryKindCharacterDevice, "字符设备（未打开）"),
        RawMessage::plain(LegacyPreviewEntryKindUnknown, "未知类型（未打开）"),
        RawMessage::plain(
            LegacyPreviewEntrySize,
            "大小：{bytes} 字节（仅元数据；不读取内容）",
        ),
        RawMessage::plain(LegacyPreviewEntrySizeNotShown, "大小：未显示"),
        RawMessage::plain(ReconciliationTitle, "待处理迁移意图（只读）"),
        RawMessage::plain(
            ReconciliationNote,
            "对待处理的迁移意图标记进行只读查看。不会迁移、验证、覆盖或删除任何内容。",
        ),
        RawMessage::plain(ReconciliationCurrentSourceLabel, "当前旧位置（未验证）"),
        RawMessage::plain(ReconciliationCurrentTargetLabel, "当前拟议位置"),
        RawMessage::plain(ReconciliationMarkerLabel, "待处理迁移意图标记"),
        RawMessage::plain(
            ReconciliationRunningMessage,
            "正在读取待处理迁移意图标记（只读）…",
        ),
        RawMessage::plain(ReconciliationRecordSourceLabel, "已记录的旧来源"),
        RawMessage::plain(ReconciliationRecordTargetLabel, "已记录的拟议目标"),
        RawMessage::plain(ReconciliationRecordFormat, "记录格式：{format}"),
        RawMessage::plain(ReconciliationRecordConfirmation, "确认版本：{version}"),
        RawMessage::plain(ReconciliationCopyReview, "复制查看报告"),
        RawMessage::plain(StartupLegacyFolderUnverified, "旧文件夹（未验证）"),
        RawMessage::plain(
            StartupRunningNoteWrite,
            "关闭将返回首页；已开始的写入不会中断，迟到结果会被丢弃。",
        ),
        RawMessage::plain(
            StartupRunningNoteRead,
            "关闭将返回首页；已开始的读取不会中断，迟到结果会被丢弃。",
        ),
    ]
}
