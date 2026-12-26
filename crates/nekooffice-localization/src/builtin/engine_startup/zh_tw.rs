use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(EngineStatusTitle, "引擎狀態"),
        RawMessage::plain(EngineStatusOffice, "Office 引擎"),
        RawMessage::plain(EngineStatusTex, "TeX 引擎"),
        RawMessage::plain(
            EngineStatusWaitingRoot,
            "資料資料夾就緒後才會開始檢查引擎。在此之前，引擎功能保持停用。",
        ),
        RawMessage::plain(EngineStatusChecking, "正在檢查隨包引擎檔案…"),
        RawMessage::plain(
            EngineStatusPackMatched,
            "引擎檔案與隨包清單相符。此版本不提供 worker 啟動握手，因此引擎功能保持停用。",
        ),
        RawMessage::plain(
            EngineStatusMissing,
            "隨包引擎檔案缺失。請重新安裝完整的 NekoOffice 套件；原始碼編輯仍可使用。",
        ),
        RawMessage::plain(
            EngineStatusRootUnavailable,
            "無法開啟隨包引擎資料夾。請重新安裝完整的 NekoOffice 套件，然後重試。",
        ),
        RawMessage::plain(
            EngineStatusRootUnsafe,
            "隨包引擎資料夾因路徑不安全而無法安全開啟。請重新安裝完整的 NekoOffice 套件，然後重試。",
        ),
        RawMessage::plain(
            EngineStatusRootPermission,
            "無法讀取隨包引擎資料夾：權限被拒絕。請檢查安裝權限，然後重試。",
        ),
        RawMessage::plain(
            EngineStatusRootUnsupported,
            "此系統無法安全開啟隨包引擎資料夾。請檢查系統與檔案系統支援；未嘗試回退。",
        ),
        RawMessage::plain(
            EngineStatusUnreadable,
            "無法讀取隨包引擎檔案。請重新安裝完整的 NekoOffice 套件，然後重試。",
        ),
        RawMessage::plain(
            EngineStatusTooLarge,
            "隨包引擎清單超過支援的大小上限。請重新安裝完整的 NekoOffice 套件。",
        ),
        RawMessage::plain(
            EngineStatusCorrupt,
            "隨包引擎清單已損壞。請重新安裝完整的 NekoOffice 套件。",
        ),
        RawMessage::plain(
            EngineStatusIncompatible,
            "隨包引擎與此應用程式版本不相容。請重新安裝完整的 NekoOffice 套件；引擎功能保持停用。",
        ),
        RawMessage::plain(
            EngineStatusResourceInvalid,
            "隨包引擎檔案未通過完整性檢查。請重新安裝完整的 NekoOffice 套件；引擎功能保持停用。",
        ),
        RawMessage::plain(
            EngineStatusCancelled,
            "引擎檢查已取消。引擎功能保持停用；準備好後請重試檢查。",
        ),
        RawMessage::plain(
            EngineStatusStopped,
            "引擎檢查未能完成便已停止。引擎功能保持停用；請重試檢查。",
        ),
    ]
}
