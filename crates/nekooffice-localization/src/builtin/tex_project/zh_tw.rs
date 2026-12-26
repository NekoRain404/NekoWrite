use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(HomeOpenLatexFolder, "開啟 LaTeX 資料夾…"),
        RawMessage::plain(TexProjectPending, "等待選擇專案資料夾…"),
        RawMessage::plain(TexProjectReading, "正在讀取專案資料夾…"),
        RawMessage::plain(TexProjectConfirmTitle, "開啟 LaTeX 專案"),
        RawMessage::plain(TexProjectMainLabel, "主檔案"),
        RawMessage::plain(TexProjectTreeLabel, "專案檔案"),
        RawMessage::plain(TexProjectTreeTruncated, "檔案樹已截斷；僅顯示有界部分。"),
        RawMessage::plain(TexProjectConfirm, "開啟主檔案"),
        RawMessage::plain(TexProjectCancelled, "已取消開啟專案；未新增專案分頁。"),
        RawMessage::plain(
            TexProjectPathInvalid,
            "所選資料夾路徑無效；未開啟專案分頁。",
        ),
        RawMessage::plain(
            TexProjectStateChanged,
            "視窗狀態已改變，專案未開啟；未新增專案分頁。",
        ),
        RawMessage::plain(
            TexProjectRootMissing,
            "所選資料夾已不存在；未開啟專案分頁。",
        ),
        RawMessage::plain(
            TexProjectRootNotDirectory,
            "所選路徑不是資料夾；未開啟專案分頁。",
        ),
        RawMessage::plain(
            TexProjectUnsafe,
            "專案包含不安全路徑；未跟隨該路徑，未開啟專案分頁。",
        ),
        RawMessage::plain(
            TexProjectPermission,
            "無法讀取專案資料夾：權限被拒絕；未開啟專案分頁。",
        ),
        RawMessage::plain(
            TexProjectUnsupported,
            "此系統無法安全讀取專案資料夾；未嘗試回退，未開啟專案分頁。",
        ),
        RawMessage::plain(
            TexProjectChanged,
            "讀取期間專案發生變化；未開啟專案分頁，請重試。",
        ),
        RawMessage::plain(TexProjectFailed, "無法讀取專案資料夾；未開啟專案分頁。"),
        RawMessage::plain(
            TexProjectConfigMissing,
            "此資料夾沒有 nekooffice.toml 專案檔案；未開啟專案分頁。",
        ),
        RawMessage::plain(
            TexProjectConfigInvalid,
            "nekooffice.toml 無效；未開啟專案分頁。",
        ),
        RawMessage::plain(
            TexProjectConfigUnsupported,
            "nekooffice.toml 使用了不支援的架構；未開啟專案分頁。",
        ),
        RawMessage::plain(
            TexProjectConfigTooLarge,
            "nekooffice.toml 過大；未開啟專案分頁。",
        ),
        RawMessage::plain(
            TexProjectMainMissing,
            "設定的主檔案不在專案檔案樹中；未開啟專案分頁。",
        ),
        RawMessage::plain(
            TexProjectMainUnsafe,
            "設定的主檔案不是專案內的安全一般檔案；未開啟專案分頁。",
        ),
        RawMessage::plain(TexProjectMemberReading, "正在開啟專案檔案…"),
        RawMessage::plain(
            TexProjectMemberStateChanged,
            "視窗狀態已改變，檔案未開啟；未新增分頁。",
        ),
        RawMessage::plain(
            TexProjectMemberMissing,
            "專案資料夾或檔案已不存在；未新增分頁。",
        ),
        RawMessage::plain(
            TexProjectMemberUnsafe,
            "該檔案不是專案內的安全一般檔案；未新增分頁。",
        ),
        RawMessage::plain(
            TexProjectMemberPermission,
            "無法讀取該檔案：權限被拒絕；未新增分頁。",
        ),
        RawMessage::plain(
            TexProjectMemberUnsupported,
            "此系統無法安全讀取專案檔案；未新增分頁。",
        ),
        RawMessage::plain(
            TexProjectMemberChanged,
            "開啟期間專案或檔案發生變化；未新增分頁，請重試。",
        ),
        RawMessage::plain(TexProjectMemberFailed, "無法開啟專案檔案；未新增分頁。"),
    ]
}
