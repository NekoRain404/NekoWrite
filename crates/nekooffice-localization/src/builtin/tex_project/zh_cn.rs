use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(HomeOpenLatexFolder, "打开 LaTeX 文件夹…"),
        RawMessage::plain(TexProjectPending, "等待选择项目文件夹…"),
        RawMessage::plain(TexProjectReading, "正在读取项目文件夹…"),
        RawMessage::plain(TexProjectConfirmTitle, "打开 LaTeX 项目"),
        RawMessage::plain(TexProjectMainLabel, "主文件"),
        RawMessage::plain(TexProjectTreeLabel, "项目文件"),
        RawMessage::plain(TexProjectTreeTruncated, "文件树已截断；仅显示有界部分。"),
        RawMessage::plain(TexProjectConfirm, "打开主文件"),
        RawMessage::plain(TexProjectCancelled, "已取消打开项目；未添加项目标签页。"),
        RawMessage::plain(
            TexProjectPathInvalid,
            "所选文件夹路径无效；未打开项目标签页。",
        ),
        RawMessage::plain(
            TexProjectStateChanged,
            "窗口状态已改变，项目未打开；未添加项目标签页。",
        ),
        RawMessage::plain(
            TexProjectRootMissing,
            "所选文件夹已不存在；未打开项目标签页。",
        ),
        RawMessage::plain(
            TexProjectRootNotDirectory,
            "所选路径不是文件夹；未打开项目标签页。",
        ),
        RawMessage::plain(
            TexProjectUnsafe,
            "项目包含不安全路径；未跟随该路径，未打开项目标签页。",
        ),
        RawMessage::plain(
            TexProjectPermission,
            "无法读取项目文件夹：权限被拒绝；未打开项目标签页。",
        ),
        RawMessage::plain(
            TexProjectUnsupported,
            "此系统无法安全读取项目文件夹；未尝试回退，未打开项目标签页。",
        ),
        RawMessage::plain(
            TexProjectChanged,
            "读取期间项目发生变化；未打开项目标签页，请重试。",
        ),
        RawMessage::plain(TexProjectFailed, "无法读取项目文件夹；未打开项目标签页。"),
        RawMessage::plain(
            TexProjectConfigMissing,
            "此文件夹没有 nekooffice.toml 项目文件；未打开项目标签页。",
        ),
        RawMessage::plain(
            TexProjectConfigInvalid,
            "nekooffice.toml 无效；未打开项目标签页。",
        ),
        RawMessage::plain(
            TexProjectConfigUnsupported,
            "nekooffice.toml 使用了不支持的架构；未打开项目标签页。",
        ),
        RawMessage::plain(
            TexProjectConfigTooLarge,
            "nekooffice.toml 过大；未打开项目标签页。",
        ),
        RawMessage::plain(
            TexProjectMainMissing,
            "配置的主文件不在项目文件树中；未打开项目标签页。",
        ),
        RawMessage::plain(
            TexProjectMainUnsafe,
            "配置的主文件不是项目内的安全普通文件；未打开项目标签页。",
        ),
        RawMessage::plain(TexProjectMemberReading, "正在打开项目文件…"),
        RawMessage::plain(
            TexProjectMemberStateChanged,
            "窗口状态已改变，文件未打开；未添加标签页。",
        ),
        RawMessage::plain(
            TexProjectMemberMissing,
            "项目文件夹或文件已不存在；未添加标签页。",
        ),
        RawMessage::plain(
            TexProjectMemberUnsafe,
            "该文件不是项目内的安全普通文件；未添加标签页。",
        ),
        RawMessage::plain(
            TexProjectMemberPermission,
            "无法读取该文件：权限被拒绝；未添加标签页。",
        ),
        RawMessage::plain(
            TexProjectMemberUnsupported,
            "此系统无法安全读取项目文件；未添加标签页。",
        ),
        RawMessage::plain(
            TexProjectMemberChanged,
            "打开期间项目或文件发生变化；未添加标签页，请重试。",
        ),
        RawMessage::plain(TexProjectMemberFailed, "无法打开项目文件；未添加标签页。"),
    ]
}
