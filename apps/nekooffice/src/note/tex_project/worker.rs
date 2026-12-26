//! Worker, failure mapping and confirm error mapping for the project flow.

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use nekooffice_localization::MessageId;
use nekooffice_platform::tex_project::{
    TexProjectConfigRead, TexProjectMainOutcome, TexProjectMainRefusal, TexProjectMainRequest,
    TexProjectPort, TexProjectRelativePath, TexProjectSnapshotOutcome, TexProjectSnapshotRefusal,
    TexProjectSnapshotRequest,
};
use nekooffice_platform::{CancelFlag, SelectedFileTarget};
use nekooffice_tex::{ProjectConfigError, TexOpenError, TexSource, parse_project_config};

use super::model::{
    PreparedTexProject, ProjectMainError, TexProjectBaselineView, TexProjectMainBinding,
    build_baseline, resolve_project_main,
};
use crate::note::NoteError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorkerFailure {
    Cancelled,
    Message(MessageId),
}

fn snapshot_failure(refusal: TexProjectSnapshotRefusal) -> WorkerFailure {
    use TexProjectSnapshotRefusal::*;
    match refusal {
        Cancelled => WorkerFailure::Cancelled,
        RootMissing => WorkerFailure::Message(MessageId::TexProjectRootMissing),
        RootNotDirectory => WorkerFailure::Message(MessageId::TexProjectRootNotDirectory),
        UnsafePath | Unsafe => WorkerFailure::Message(MessageId::TexProjectUnsafe),
        PermissionDenied => WorkerFailure::Message(MessageId::TexProjectPermission),
        Unsupported => WorkerFailure::Message(MessageId::TexProjectUnsupported),
        ConfigTooLarge => WorkerFailure::Message(MessageId::TexProjectConfigTooLarge),
        Unavailable => WorkerFailure::Message(MessageId::TexProjectFailed),
        Changed => WorkerFailure::Message(MessageId::TexProjectChanged),
    }
}

fn main_failure(refusal: TexProjectMainRefusal) -> WorkerFailure {
    use TexProjectMainRefusal::*;
    match refusal {
        Cancelled => WorkerFailure::Cancelled,
        RootChanged | Changed => WorkerFailure::Message(MessageId::TexProjectChanged),
        MainMissing => WorkerFailure::Message(MessageId::TexProjectMainMissing),
        MainNotRegular | MainUnsafe => WorkerFailure::Message(MessageId::TexProjectMainUnsafe),
        MainTooLarge => WorkerFailure::Message(MessageId::TexOpenTooLarge),
        PermissionDenied => WorkerFailure::Message(MessageId::TexProjectPermission),
        Unsupported => WorkerFailure::Message(MessageId::TexProjectUnsupported),
        Unavailable => WorkerFailure::Message(MessageId::TexProjectFailed),
    }
}

fn config_failure(error: ProjectConfigError) -> MessageId {
    match error {
        ProjectConfigError::TooLarge => MessageId::TexProjectConfigTooLarge,
        ProjectConfigError::UnsupportedSchema => MessageId::TexProjectConfigUnsupported,
        _ => MessageId::TexProjectConfigInvalid,
    }
}

fn main_lookup_failure(error: ProjectMainError) -> MessageId {
    match error {
        ProjectMainError::Missing => MessageId::TexProjectMainMissing,
        ProjectMainError::NotRegular | ProjectMainError::Unsafe => MessageId::TexProjectMainUnsafe,
    }
}

fn source_failure(error: TexOpenError) -> MessageId {
    match error {
        TexOpenError::InvalidUtf8 { .. } | TexOpenError::NulUnsupported => {
            MessageId::TexOpenInvalidText
        }
        TexOpenError::SourceTooLarge | TexOpenError::ViewTooLarge => MessageId::TexOpenTooLarge,
    }
}

pub(crate) fn confirm_failure_message(error: &NoteError) -> MessageId {
    match error {
        NoteError::SequenceExhausted => MessageId::TexOpenExhausted,
        _ => MessageId::TexProjectStateChanged,
    }
}

pub(crate) fn run_project_worker(
    port: &std::sync::Arc<dyn TexProjectPort>,
    root: nekooffice_platform::tex_project::TexProjectRootPath,
    ticket: u64,
    cancel: &CancelFlag,
) -> Result<PreparedTexProject, WorkerFailure> {
    if cancel.is_cancelled() {
        return Err(WorkerFailure::Cancelled);
    }
    let snapshot_request = match TexProjectSnapshotRequest::new(root.clone(), ticket) {
        Ok(request) => request,
        Err(_) => return Err(WorkerFailure::Message(MessageId::TexProjectStateChanged)),
    };
    let snapshot = match port.read_snapshot(&snapshot_request, cancel) {
        TexProjectSnapshotOutcome::Snapshot(snapshot) => snapshot,
        TexProjectSnapshotOutcome::Refused(refusal) => return Err(snapshot_failure(refusal)),
    };
    if cancel.is_cancelled() {
        return Err(WorkerFailure::Cancelled);
    }
    let config_bytes = match snapshot.config() {
        TexProjectConfigRead::Absent => {
            return Err(WorkerFailure::Message(MessageId::TexProjectConfigMissing));
        }
        TexProjectConfigRead::Present(bytes) => bytes.bytes(),
    };
    let config = parse_project_config(config_bytes)
        .map_err(|error| WorkerFailure::Message(config_failure(error)))?;
    let relative = TexProjectRelativePath::new_tex(config.main().as_str())
        .map_err(|_| WorkerFailure::Message(MessageId::TexProjectConfigInvalid))?;
    let resolved = resolve_project_main(snapshot.tree(), &relative)
        .map_err(|error| WorkerFailure::Message(main_lookup_failure(error)))?;
    if cancel.is_cancelled() {
        return Err(WorkerFailure::Cancelled);
    }
    let main_request = TexProjectMainRequest::new(
        root.clone(),
        snapshot.root_identity(),
        relative.clone(),
        resolved.size_bytes,
        resolved.signature.clone(),
        ticket,
    )
    .map_err(|error| match error {
        nekooffice_platform::tex_project::TexProjectRequestError::ZeroAttempt => {
            WorkerFailure::Message(MessageId::TexProjectStateChanged)
        }
        nekooffice_platform::tex_project::TexProjectRequestError::InvalidMainPath => {
            WorkerFailure::Message(MessageId::TexProjectConfigInvalid)
        }
    })?;
    let main = match port.read_main(&main_request, cancel) {
        TexProjectMainOutcome::Main(file) => file,
        TexProjectMainOutcome::Refused(refusal) => return Err(main_failure(refusal)),
    };
    if cancel.is_cancelled() {
        return Err(WorkerFailure::Cancelled);
    }
    if main.bytes().len() as u64 != resolved.size_bytes {
        return Err(WorkerFailure::Message(MessageId::TexProjectChanged));
    }
    let source = TexSource::from_bytes(main.bytes())
        .map_err(|error| WorkerFailure::Message(source_failure(error)))?;
    // Rebuild the absolute target from raw root bytes and the validated
    // relative path; never round-trip the root through UTF-8 lossily.
    let mut raw = root.as_os_str().as_bytes().to_vec();
    raw.push(b'/');
    raw.extend_from_slice(relative.as_str().as_bytes());
    let target = SelectedFileTarget::new_tex(OsString::from_vec(raw))
        .map_err(|_| WorkerFailure::Message(MessageId::TexProjectFailed))?;
    let binding = TexProjectMainBinding::new(target, main.baseline().clone());
    let baseline = build_baseline(snapshot.tree(), &relative);
    Ok(PreparedTexProject::new(
        TexProjectBaselineView::new(baseline),
        source,
        binding,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failure_mapping_matches_the_frozen_table() {
        assert_eq!(
            snapshot_failure(TexProjectSnapshotRefusal::RootMissing),
            WorkerFailure::Message(MessageId::TexProjectRootMissing)
        );
        assert_eq!(
            snapshot_failure(TexProjectSnapshotRefusal::Unsafe),
            WorkerFailure::Message(MessageId::TexProjectUnsafe)
        );
        assert_eq!(
            snapshot_failure(TexProjectSnapshotRefusal::Cancelled),
            WorkerFailure::Cancelled
        );
        assert_eq!(
            main_failure(TexProjectMainRefusal::MainNotRegular),
            WorkerFailure::Message(MessageId::TexProjectMainUnsafe)
        );
        assert_eq!(
            main_failure(TexProjectMainRefusal::MainTooLarge),
            WorkerFailure::Message(MessageId::TexOpenTooLarge)
        );
        assert_eq!(
            config_failure(ProjectConfigError::TooLarge),
            MessageId::TexProjectConfigTooLarge
        );
        assert_eq!(
            config_failure(ProjectConfigError::UnsupportedSchema),
            MessageId::TexProjectConfigUnsupported
        );
        assert_eq!(
            config_failure(ProjectConfigError::ShellEscapeForbidden),
            MessageId::TexProjectConfigInvalid
        );
        assert_eq!(
            main_lookup_failure(ProjectMainError::Unsafe),
            MessageId::TexProjectMainUnsafe
        );
        assert_eq!(
            confirm_failure_message(&NoteError::SequenceExhausted),
            MessageId::TexOpenExhausted
        );
        assert_eq!(
            confirm_failure_message(&NoteError::PromptActive),
            MessageId::TexProjectStateChanged
        );
    }
}
