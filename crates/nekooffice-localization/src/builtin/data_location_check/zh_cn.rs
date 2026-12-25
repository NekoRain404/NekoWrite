use crate::message::{MessageId::*, RawMessage};

macro_rules! entries {
    ($($id:ident => $text:literal),* $(,)?) => {
        vec![$(RawMessage::plain($id, $text)),*]
    };
}

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    entries! {
        DataLocationSummaryChecking => "正在检查数据位置…",
        DataLocationSummaryIndeterminate => "无法确定迁移状态。未更改任何内容。",
        DataLocationSummaryReconciliationRequired => "迁移可能尚未完成。请先对账再继续。",
        DataLocationSummaryConflictCheckRequired => "两个位置都存在。进行任何迁移前请先验证。",
        DataLocationSummaryNewLocationNeedsVerification => "拟议位置存在，仍需验证。",
        DataLocationSummaryLegacyLocationNeedsMigrationReview => "请查看从旧位置到拟议位置的迁移。现在不会复制任何内容。",
        DataLocationSummaryCheckedTargetsAbsent => "未找到任何已检查的条目。其他数据可能仍然存在。",
        DataLocationRowConfiguration => "数据位置配置",
        DataLocationRowNekoOffice => "NekoOffice 数据位置（XDG_DATA_HOME/nekooffice）",
        DataLocationRowLegacy => "旧版 NekoOffice 数据位置（XDG_DATA_HOME/dev.nekowite.app）",
        DataLocationRowMigrationMarker => "待处理迁移意图标记（XDG_DATA_HOME/nekooffice.migration）",
        DataLocationCopyReport => "复制检查报告",
        DataLocationCopyPending => "正在请求复制到剪贴板…",
        DataLocationCopyStatusWritten => "报告已复制到剪贴板。",
        DataLocationCopyStatusRequested => "已请求复制到剪贴板；平台不会确认剪贴板是否已接收。",
        DataLocationCopyErrorClipboardRefused => "剪贴板拒绝了复制；未复制任何报告。",
        DataLocationCopyErrorTicketExhausted => "内存中的票据已耗尽，无法复制报告。",
        DataLocationCopyErrorNoReport => "没有可复制的已完成报告。",
    }
}
