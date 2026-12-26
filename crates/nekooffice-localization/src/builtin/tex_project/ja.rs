use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(HomeOpenLatexFolder, "LaTeX フォルダーを開く…"),
        RawMessage::plain(
            TexProjectPending,
            "プロジェクトフォルダーの選択を待っています…",
        ),
        RawMessage::plain(
            TexProjectReading,
            "プロジェクトフォルダーを読み込んでいます…",
        ),
        RawMessage::plain(TexProjectConfirmTitle, "LaTeX プロジェクトを開く"),
        RawMessage::plain(TexProjectMainLabel, "メインファイル"),
        RawMessage::plain(TexProjectTreeLabel, "プロジェクトファイル"),
        RawMessage::plain(
            TexProjectTreeTruncated,
            "ファイルツリーは切り詰められました。一部のみ表示しています。",
        ),
        RawMessage::plain(TexProjectConfirm, "メインファイルを開く"),
        RawMessage::plain(
            TexProjectCancelled,
            "プロジェクトを開く操作をキャンセルしました。プロジェクトタブは追加されていません。",
        ),
        RawMessage::plain(
            TexProjectPathInvalid,
            "選択したフォルダーパスは無効です。プロジェクトタブは開かれていません。",
        ),
        RawMessage::plain(
            TexProjectStateChanged,
            "ウィンドウの状態が変わったため、プロジェクトは開かれませんでした。プロジェクトタブは追加されていません。",
        ),
        RawMessage::plain(
            TexProjectRootMissing,
            "選択したフォルダーはもう存在しません。プロジェクトタブは開かれていません。",
        ),
        RawMessage::plain(
            TexProjectRootNotDirectory,
            "選択したパスはフォルダーではありません。プロジェクトタブは開かれていません。",
        ),
        RawMessage::plain(
            TexProjectUnsafe,
            "プロジェクトに安全でないパスが含まれています。追従せず、プロジェクトタブは開かれていません。",
        ),
        RawMessage::plain(
            TexProjectPermission,
            "プロジェクトフォルダーを読み込めませんでした：アクセスが拒否されました。プロジェクトタブは開かれていません。",
        ),
        RawMessage::plain(
            TexProjectUnsupported,
            "このシステムではプロジェクトフォルダーを安全に読み込めません。代替手段は試されず、プロジェクトタブは開かれていません。",
        ),
        RawMessage::plain(
            TexProjectChanged,
            "読み込み中にプロジェクトが変更されました。プロジェクトタブは開かれていません。もう一度試してください。",
        ),
        RawMessage::plain(
            TexProjectFailed,
            "プロジェクトフォルダーを読み込めませんでした。プロジェクトタブは開かれていません。",
        ),
        RawMessage::plain(
            TexProjectConfigMissing,
            "このフォルダーには nekooffice.toml プロジェクトファイルがありません。プロジェクトタブは開かれていません。",
        ),
        RawMessage::plain(
            TexProjectConfigInvalid,
            "nekooffice.toml は無効です。プロジェクトタブは開かれていません。",
        ),
        RawMessage::plain(
            TexProjectConfigUnsupported,
            "nekooffice.toml はサポートされていないスキーマを使用しています。プロジェクトタブは開かれていません。",
        ),
        RawMessage::plain(
            TexProjectConfigTooLarge,
            "nekooffice.toml は大きすぎます。プロジェクトタブは開かれていません。",
        ),
        RawMessage::plain(
            TexProjectMainMissing,
            "設定されたメインファイルがプロジェクトファイルツリーにありません。プロジェクトタブは開かれていません。",
        ),
        RawMessage::plain(
            TexProjectMainUnsafe,
            "設定されたメインファイルはプロジェクト内の安全な通常ファイルではありません。プロジェクトタブは開かれていません。",
        ),
        RawMessage::plain(
            TexProjectMemberReading,
            "プロジェクトファイルを開いています…",
        ),
        RawMessage::plain(
            TexProjectMemberStateChanged,
            "ウィンドウの状態が変わったため、ファイルは開かれませんでした。タブは追加されていません。",
        ),
        RawMessage::plain(
            TexProjectMemberMissing,
            "プロジェクトフォルダーまたはファイルが見つかりません。タブは追加されていません。",
        ),
        RawMessage::plain(
            TexProjectMemberUnsafe,
            "このファイルはプロジェクト内の安全な通常ファイルではありません。タブは追加されていません。",
        ),
        RawMessage::plain(
            TexProjectMemberPermission,
            "ファイルを読み込めませんでした（権限が拒否されました）。タブは追加されていません。",
        ),
        RawMessage::plain(
            TexProjectMemberUnsupported,
            "このシステムではプロジェクトファイルを安全に読み込めません。タブは追加されていません。",
        ),
        RawMessage::plain(
            TexProjectMemberChanged,
            "開いている間にプロジェクトまたはファイルが変更されました。タブは追加されていません。再試行してください。",
        ),
        RawMessage::plain(
            TexProjectMemberFailed,
            "プロジェクトファイルを開けませんでした。タブは追加されていません。",
        ),
    ]
}
