use crate::message::{MessageId::*, RawMessage};

pub(in crate::builtin) fn entries() -> Vec<RawMessage> {
    vec![
        RawMessage::plain(HomeOpenLatexFolder, "Open LaTeX folder…"),
        RawMessage::plain(TexProjectPending, "Waiting for a project folder selection…"),
        RawMessage::plain(TexProjectReading, "Reading the project folder…"),
        RawMessage::plain(TexProjectConfirmTitle, "Open LaTeX project"),
        RawMessage::plain(TexProjectMainLabel, "Main file"),
        RawMessage::plain(TexProjectTreeLabel, "Project files"),
        RawMessage::plain(
            TexProjectTreeTruncated,
            "The file tree was truncated; only a bounded portion is shown.",
        ),
        RawMessage::plain(TexProjectConfirm, "Open main file"),
        RawMessage::plain(
            TexProjectCancelled,
            "Project open cancelled; no project tab was added.",
        ),
        RawMessage::plain(
            TexProjectPathInvalid,
            "The selected folder path is not valid; no project tab was opened.",
        ),
        RawMessage::plain(
            TexProjectStateChanged,
            "The project was not opened because the window state changed; no project tab was added.",
        ),
        RawMessage::plain(
            TexProjectRootMissing,
            "The selected folder no longer exists; no project tab was opened.",
        ),
        RawMessage::plain(
            TexProjectRootNotDirectory,
            "The selected path is not a folder; no project tab was opened.",
        ),
        RawMessage::plain(
            TexProjectUnsafe,
            "The project contains an unsafe path; it was not followed and no project tab was opened.",
        ),
        RawMessage::plain(
            TexProjectPermission,
            "The project folder could not be read: permission denied; no project tab was opened.",
        ),
        RawMessage::plain(
            TexProjectUnsupported,
            "This system cannot safely read the project folder; no fallback was attempted and no project tab was opened.",
        ),
        RawMessage::plain(
            TexProjectChanged,
            "The project changed while it was being read; no project tab was opened. Try again.",
        ),
        RawMessage::plain(
            TexProjectFailed,
            "The project folder could not be read; no project tab was opened.",
        ),
        RawMessage::plain(
            TexProjectConfigMissing,
            "This folder has no nekooffice.toml project file; no project tab was opened.",
        ),
        RawMessage::plain(
            TexProjectConfigInvalid,
            "nekooffice.toml is invalid; no project tab was opened.",
        ),
        RawMessage::plain(
            TexProjectConfigUnsupported,
            "nekooffice.toml uses an unsupported schema; no project tab was opened.",
        ),
        RawMessage::plain(
            TexProjectConfigTooLarge,
            "nekooffice.toml is too large; no project tab was opened.",
        ),
        RawMessage::plain(
            TexProjectMainMissing,
            "The configured main file is not present in the project file tree; no project tab was opened.",
        ),
        RawMessage::plain(
            TexProjectMainUnsafe,
            "The configured main file is not a safe regular file inside the project; no project tab was opened.",
        ),
        RawMessage::plain(TexProjectMemberReading, "Opening the project file…"),
        RawMessage::plain(
            TexProjectMemberStateChanged,
            "The file was not opened because the window state changed; no tab was added.",
        ),
        RawMessage::plain(
            TexProjectMemberMissing,
            "The project folder or file is no longer present; no tab was added.",
        ),
        RawMessage::plain(
            TexProjectMemberUnsafe,
            "The file is not a safe regular file inside the project; no tab was added.",
        ),
        RawMessage::plain(
            TexProjectMemberPermission,
            "The file could not be read: permission denied; no tab was added.",
        ),
        RawMessage::plain(
            TexProjectMemberUnsupported,
            "This system cannot safely read the project file; no tab was added.",
        ),
        RawMessage::plain(
            TexProjectMemberChanged,
            "The project or file changed while it was being opened; no tab was added. Try again.",
        ),
        RawMessage::plain(
            TexProjectMemberFailed,
            "The project file could not be opened; no tab was added.",
        ),
    ]
}
