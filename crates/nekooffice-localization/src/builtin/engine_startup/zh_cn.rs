use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(EngineStatusTitle, "引擎状态"),
        RawMessage::plain(EngineStatusOffice, "Office 引擎"),
        RawMessage::plain(EngineStatusTex, "TeX 引擎"),
        RawMessage::plain(
            EngineStatusWaitingRoot,
            "数据文件夹就绪后才开始检查引擎。在此之前，引擎功能保持禁用。",
        ),
        RawMessage::plain(EngineStatusChecking, "正在检查随包引擎文件…"),
        RawMessage::plain(
            EngineStatusPackMatched,
            "引擎文件与随包清单匹配。此版本不提供 worker 启动握手，因此引擎功能保持禁用。",
        ),
        RawMessage::plain(
            EngineStatusMissing,
            "随包引擎文件缺失。请重新安装完整的 NekoOffice 包；源码编辑仍然可用。",
        ),
        RawMessage::plain(
            EngineStatusRootUnavailable,
            "无法打开随包引擎文件夹。请重新安装完整的 NekoOffice 包，然后重试。",
        ),
        RawMessage::plain(
            EngineStatusRootUnsafe,
            "随包引擎文件夹因路径不安全而无法安全打开。请重新安装完整的 NekoOffice 包，然后重试。",
        ),
        RawMessage::plain(
            EngineStatusRootPermission,
            "无法读取随包引擎文件夹：权限被拒绝。请检查安装权限，然后重试。",
        ),
        RawMessage::plain(
            EngineStatusRootUnsupported,
            "此系统无法安全打开随包引擎文件夹。请检查系统与文件系统支持；未尝试回退。",
        ),
        RawMessage::plain(
            EngineStatusUnreadable,
            "无法读取随包引擎文件。请重新安装完整的 NekoOffice 包，然后重试。",
        ),
        RawMessage::plain(
            EngineStatusTooLarge,
            "随包引擎清单超过支持的大小上限。请重新安装完整的 NekoOffice 包。",
        ),
        RawMessage::plain(
            EngineStatusCorrupt,
            "随包引擎清单已损坏。请重新安装完整的 NekoOffice 包。",
        ),
        RawMessage::plain(
            EngineStatusIncompatible,
            "随包引擎与此应用版本不匹配。请重新安装完整的 NekoOffice 包；引擎功能保持禁用。",
        ),
        RawMessage::plain(
            EngineStatusResourceInvalid,
            "随包引擎文件未通过完整性检查。请重新安装完整的 NekoOffice 包；引擎功能保持禁用。",
        ),
        RawMessage::plain(
            EngineStatusCancelled,
            "引擎检查已取消。引擎功能保持禁用；准备好后请重试检查。",
        ),
        RawMessage::plain(
            EngineStatusStopped,
            "引擎检查未能完成便已停止。引擎功能保持禁用；请重试检查。",
        ),
    ]
}
