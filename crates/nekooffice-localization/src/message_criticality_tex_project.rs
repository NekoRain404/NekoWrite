//! Non-critical TeX project baseline message classification.

use crate::message_id::MessageId;

impl MessageId {
    pub(crate) fn is_non_critical_tex_project(self) -> bool {
        matches!(self, |Self::HomeOpenLatexFolder| Self::TexProjectPending
            | Self::TexProjectReading
            | Self::TexProjectConfirmTitle
            | Self::TexProjectMainLabel
            | Self::TexProjectTreeLabel
            | Self::TexProjectTreeTruncated
            | Self::TexProjectConfirm
            | Self::TexProjectCancelled
            | Self::TexProjectPathInvalid
            | Self::TexProjectStateChanged
            | Self::TexProjectRootMissing
            | Self::TexProjectRootNotDirectory
            | Self::TexProjectUnsafe
            | Self::TexProjectPermission
            | Self::TexProjectUnsupported
            | Self::TexProjectChanged
            | Self::TexProjectFailed
            | Self::TexProjectConfigMissing
            | Self::TexProjectConfigInvalid
            | Self::TexProjectConfigUnsupported
            | Self::TexProjectConfigTooLarge
            | Self::TexProjectMainMissing
            | Self::TexProjectMainUnsafe
            | Self::TexProjectMemberReading
            | Self::TexProjectMemberStateChanged
            | Self::TexProjectMemberMissing
            | Self::TexProjectMemberUnsafe
            | Self::TexProjectMemberPermission
            | Self::TexProjectMemberUnsupported
            | Self::TexProjectMemberChanged
            | Self::TexProjectMemberFailed)
    }
}
