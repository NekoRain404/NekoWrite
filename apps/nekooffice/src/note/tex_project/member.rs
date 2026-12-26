//! Pure member-open UI state, prepared payload and worker failure mapping.

use std::fmt;

use nekooffice_docs::OpenId;
use nekooffice_localization::MessageId;
use nekooffice_platform::CancelFlag;
use nekooffice_platform::tex_project::TexProjectRelativePath;
use nekooffice_tex::TexSource;
use nsh_core::prelude::*;

use super::baseline::TexProjectBaselineView;
use super::model::TexProjectMainBinding;

pub(crate) struct PreparedTexProjectMember {
    baseline: TexProjectBaselineView,
    title: String,
    source: TexSource,
    binding: TexProjectMainBinding,
}

impl PreparedTexProjectMember {
    pub(crate) fn new(
        baseline: TexProjectBaselineView,
        title: String,
        source: TexSource,
        binding: TexProjectMainBinding,
    ) -> Self {
        Self {
            baseline,
            title,
            source,
            binding,
        }
    }

    pub(crate) fn into_parts(
        self,
    ) -> (
        TexProjectBaselineView,
        String,
        TexSource,
        TexProjectMainBinding,
    ) {
        (self.baseline, self.title, self.source, self.binding)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MemberWorkerFailure {
    Cancelled,
    StateChanged,
    Changed,
    Missing,
    Unsafe,
    Permission,
    Unsupported,
    Failed,
    TooLarge,
    InvalidText,
}

pub(crate) type PreparedTexProjectMemberResult =
    Result<(u64, Result<PreparedTexProjectMember, MemberWorkerFailure>), ()>;

pub(crate) fn member_failure_message(failure: MemberWorkerFailure) -> MessageId {
    match failure {
        MemberWorkerFailure::Cancelled | MemberWorkerFailure::StateChanged => {
            MessageId::TexProjectMemberStateChanged
        }
        MemberWorkerFailure::Changed => MessageId::TexProjectMemberChanged,
        MemberWorkerFailure::Missing => MessageId::TexProjectMemberMissing,
        MemberWorkerFailure::Unsafe => MessageId::TexProjectMemberUnsafe,
        MemberWorkerFailure::Permission => MessageId::TexProjectMemberPermission,
        MemberWorkerFailure::Unsupported => MessageId::TexProjectMemberUnsupported,
        MemberWorkerFailure::Failed => MessageId::TexProjectMemberFailed,
        MemberWorkerFailure::TooLarge => MessageId::TexOpenTooLarge,
        MemberWorkerFailure::InvalidText => MessageId::TexOpenInvalidText,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TexProjectMemberPhase {
    Idle,
    Reading,
    Result,
}

#[derive(Clone)]
pub(crate) struct TexProjectMemberOrigin {
    open: OpenId,
    project: TexProjectBaselineView,
    relative: TexProjectRelativePath,
    ticket: u64,
}

impl TexProjectMemberOrigin {
    pub(crate) fn new(
        open: OpenId,
        project: TexProjectBaselineView,
        relative: TexProjectRelativePath,
        ticket: u64,
    ) -> Self {
        Self {
            open,
            project,
            relative,
            ticket,
        }
    }

    pub(crate) fn open(&self) -> OpenId {
        self.open
    }

    pub(crate) fn project(&self) -> &TexProjectBaselineView {
        &self.project
    }

    pub(crate) fn relative(&self) -> &TexProjectRelativePath {
        &self.relative
    }

    pub(crate) fn ticket(&self) -> u64 {
        self.ticket
    }
}

impl fmt::Debug for TexProjectMemberOrigin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TexProjectMemberOrigin")
            .field("open", &self.open)
            .field("project_rows", &self.project.rows().len())
            .field("relative_len", &self.relative.as_str().len())
            .field("ticket", &self.ticket)
            .finish()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct TexProjectMemberUi {
    pub(crate) phase: Signal<TexProjectMemberPhase>,
    pub(crate) status: Signal<Option<MessageId>>,
    pub(crate) error: Signal<Option<MessageId>>,
    pub(crate) origin: Stored<Option<TexProjectMemberOrigin>>,
    pub(crate) cancel: Stored<Option<CancelFlag>>,
}

impl TexProjectMemberUi {
    pub(crate) fn new() -> Self {
        Self {
            phase: signal(TexProjectMemberPhase::Idle),
            status: signal(None::<MessageId>),
            error: signal(None::<MessageId>),
            origin: stored(None),
            cancel: stored(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nekooffice_localization::MessageId as M;

    #[test]
    fn failure_mapping_is_exact() {
        let cases = [
            (
                MemberWorkerFailure::Cancelled,
                M::TexProjectMemberStateChanged,
            ),
            (
                MemberWorkerFailure::StateChanged,
                M::TexProjectMemberStateChanged,
            ),
            (MemberWorkerFailure::Changed, M::TexProjectMemberChanged),
            (MemberWorkerFailure::Missing, M::TexProjectMemberMissing),
            (MemberWorkerFailure::Unsafe, M::TexProjectMemberUnsafe),
            (
                MemberWorkerFailure::Permission,
                M::TexProjectMemberPermission,
            ),
            (
                MemberWorkerFailure::Unsupported,
                M::TexProjectMemberUnsupported,
            ),
            (MemberWorkerFailure::Failed, M::TexProjectMemberFailed),
            (MemberWorkerFailure::TooLarge, M::TexOpenTooLarge),
            (MemberWorkerFailure::InvalidText, M::TexOpenInvalidText),
        ];
        for (failure, expected) in cases {
            assert_eq!(member_failure_message(failure), expected, "{failure:?}");
        }
    }
}
