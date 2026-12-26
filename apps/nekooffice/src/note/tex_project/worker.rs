//! Worker, failure mapping and shared project-file read helper for TeX
//! project main/member opening.

use std::sync::Arc;

use nekooffice_localization::MessageId;
use nekooffice_platform::tex_project::{
    TexProjectConfigRead, TexProjectMainOutcome, TexProjectMainRefusal, TexProjectMainRequest,
    TexProjectPort, TexProjectRelativePath, TexProjectRequestError, TexProjectRootIdentity,
    TexProjectRootPath, TexProjectSnapshotOutcome, TexProjectSnapshotRefusal,
    TexProjectSnapshotRequest,
};
use nekooffice_platform::{CancelFlag, SelectedFileTarget};
use nekooffice_tex::{ProjectConfigError, TexOpenError, TexSource, parse_project_config};

use super::baseline::{TexProjectBaselineView, build_baseline, project_relative_raw_path};
use super::member::{MemberWorkerFailure, PreparedTexProjectMember};
use super::model::{
    PreparedTexProject, ProjectMainError, TexProjectMainBinding, resolve_project_main,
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

struct ReadTexFile {
    source: TexSource,
    binding: TexProjectMainBinding,
}

enum TexReadFailure {
    Cancelled,
    Request(TexProjectRequestError),
    Main(TexProjectMainRefusal),
    Changed,
    Source(TexOpenError),
    TargetInvalid,
}

/// Shared validated read of one `.tex` relative path against a snapshot's
/// expected identity, size and signature. Preserves raw root bytes for the
/// bound target and never rebuilds project baseline context.
struct TexReadSpec<'a> {
    root: &'a TexProjectRootPath,
    expected_root: TexProjectRootIdentity,
    relative: &'a TexProjectRelativePath,
    expected_size: u64,
    expected_signature: &'a nekooffice_platform::tex_project::TexProjectFileSignature,
    ticket: u64,
}

fn read_project_tex(
    port: &Arc<dyn TexProjectPort>,
    spec: TexReadSpec<'_>,
    cancel: &CancelFlag,
) -> Result<ReadTexFile, TexReadFailure> {
    if cancel.is_cancelled() {
        return Err(TexReadFailure::Cancelled);
    }
    let request = TexProjectMainRequest::new(
        spec.root.clone(),
        spec.expected_root,
        spec.relative.clone(),
        spec.expected_size,
        spec.expected_signature.clone(),
        spec.ticket,
    )
    .map_err(TexReadFailure::Request)?;
    let main = match port.read_main(&request, cancel) {
        TexProjectMainOutcome::Main(file) => file,
        TexProjectMainOutcome::Refused(refusal) => return Err(TexReadFailure::Main(refusal)),
    };
    if cancel.is_cancelled() {
        return Err(TexReadFailure::Cancelled);
    }
    if main.bytes().len() as u64 != spec.expected_size {
        return Err(TexReadFailure::Changed);
    }
    let source = TexSource::from_bytes(main.bytes()).map_err(TexReadFailure::Source)?;
    let target = SelectedFileTarget::new_tex(project_relative_raw_path(spec.root, spec.relative))
        .map_err(|_| TexReadFailure::TargetInvalid)?;
    let binding = TexProjectMainBinding::new(target, main.baseline().clone());
    Ok(ReadTexFile { source, binding })
}

fn main_read_failure(failure: TexReadFailure) -> WorkerFailure {
    match failure {
        TexReadFailure::Cancelled => WorkerFailure::Cancelled,
        TexReadFailure::Request(TexProjectRequestError::ZeroAttempt) => {
            WorkerFailure::Message(MessageId::TexProjectStateChanged)
        }
        TexReadFailure::Request(TexProjectRequestError::InvalidMainPath) => {
            WorkerFailure::Message(MessageId::TexProjectConfigInvalid)
        }
        TexReadFailure::Main(refusal) => main_failure(refusal),
        TexReadFailure::Changed => WorkerFailure::Message(MessageId::TexProjectChanged),
        TexReadFailure::Source(error) => WorkerFailure::Message(source_failure(error)),
        TexReadFailure::TargetInvalid => WorkerFailure::Message(MessageId::TexProjectFailed),
    }
}

fn member_snapshot_failure(refusal: TexProjectSnapshotRefusal) -> MemberWorkerFailure {
    use TexProjectSnapshotRefusal::*;
    match refusal {
        Cancelled => MemberWorkerFailure::Cancelled,
        RootMissing | RootNotDirectory => MemberWorkerFailure::Missing,
        UnsafePath | Unsafe => MemberWorkerFailure::Unsafe,
        PermissionDenied => MemberWorkerFailure::Permission,
        Unsupported => MemberWorkerFailure::Unsupported,
        ConfigTooLarge => MemberWorkerFailure::Failed,
        Unavailable => MemberWorkerFailure::Failed,
        Changed => MemberWorkerFailure::Changed,
    }
}

fn member_main_failure(refusal: TexProjectMainRefusal) -> MemberWorkerFailure {
    use TexProjectMainRefusal::*;
    match refusal {
        Cancelled => MemberWorkerFailure::Cancelled,
        RootChanged | Changed => MemberWorkerFailure::Changed,
        MainMissing => MemberWorkerFailure::Missing,
        MainNotRegular | MainUnsafe => MemberWorkerFailure::Unsafe,
        MainTooLarge => MemberWorkerFailure::TooLarge,
        PermissionDenied => MemberWorkerFailure::Permission,
        Unsupported => MemberWorkerFailure::Unsupported,
        Unavailable => MemberWorkerFailure::Failed,
    }
}

fn member_source_failure(error: TexOpenError) -> MemberWorkerFailure {
    match error {
        TexOpenError::InvalidUtf8 { .. } | TexOpenError::NulUnsupported => {
            MemberWorkerFailure::InvalidText
        }
        TexOpenError::SourceTooLarge | TexOpenError::ViewTooLarge => MemberWorkerFailure::TooLarge,
    }
}

fn member_lookup_failure(truncated: bool, error: ProjectMainError) -> MemberWorkerFailure {
    match error {
        // A truncated fresh tree may simply not have walked to the member;
        // report changed rather than claiming the file is gone.
        ProjectMainError::Missing if truncated => MemberWorkerFailure::Changed,
        ProjectMainError::Missing => MemberWorkerFailure::Missing,
        ProjectMainError::NotRegular | ProjectMainError::Unsafe => MemberWorkerFailure::Unsafe,
    }
}

fn member_read_failure(failure: TexReadFailure) -> MemberWorkerFailure {
    match failure {
        TexReadFailure::Cancelled => MemberWorkerFailure::Cancelled,
        TexReadFailure::Request(TexProjectRequestError::ZeroAttempt) => {
            MemberWorkerFailure::StateChanged
        }
        TexReadFailure::Request(TexProjectRequestError::InvalidMainPath) => {
            MemberWorkerFailure::Failed
        }
        TexReadFailure::Main(refusal) => member_main_failure(refusal),
        TexReadFailure::Changed => MemberWorkerFailure::Changed,
        TexReadFailure::Source(error) => member_source_failure(error),
        TexReadFailure::TargetInvalid => MemberWorkerFailure::Failed,
    }
}

pub(crate) fn run_project_worker(
    port: &Arc<dyn TexProjectPort>,
    root: TexProjectRootPath,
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
    let read = read_project_tex(
        port,
        TexReadSpec {
            root: &root,
            expected_root: snapshot.root_identity(),
            relative: &relative,
            expected_size: resolved.size_bytes,
            expected_signature: &resolved.signature,
            ticket,
        },
        cancel,
    )
    .map_err(main_read_failure)?;
    let baseline = build_baseline(snapshot.tree(), &relative, root, snapshot.root_identity());
    Ok(PreparedTexProject::new(
        TexProjectBaselineView::new(baseline),
        read.source,
        read.binding,
    ))
}

pub(crate) fn run_project_member_worker(
    port: &Arc<dyn TexProjectPort>,
    project: TexProjectBaselineView,
    relative: TexProjectRelativePath,
    ticket: u64,
    cancel: &CancelFlag,
) -> Result<PreparedTexProjectMember, MemberWorkerFailure> {
    if cancel.is_cancelled() {
        return Err(MemberWorkerFailure::Cancelled);
    }
    let root = project.root().clone();
    let snapshot_request = TexProjectSnapshotRequest::new(root.clone(), ticket)
        .map_err(|_| MemberWorkerFailure::StateChanged)?;
    let snapshot = match port.read_snapshot(&snapshot_request, cancel) {
        TexProjectSnapshotOutcome::Snapshot(snapshot) => snapshot,
        TexProjectSnapshotOutcome::Refused(refusal) => {
            return Err(member_snapshot_failure(refusal));
        }
    };
    if cancel.is_cancelled() {
        return Err(MemberWorkerFailure::Cancelled);
    }
    if snapshot.root_identity() != project.root_identity() {
        return Err(MemberWorkerFailure::Changed);
    }
    let resolved = resolve_project_main(snapshot.tree(), &relative)
        .map_err(|error| member_lookup_failure(snapshot.tree().truncated().is_some(), error))?;
    if cancel.is_cancelled() {
        return Err(MemberWorkerFailure::Cancelled);
    }
    let read = read_project_tex(
        port,
        TexReadSpec {
            root: &root,
            expected_root: snapshot.root_identity(),
            relative: &relative,
            expected_size: resolved.size_bytes,
            expected_signature: &resolved.signature,
            ticket,
        },
        cancel,
    )
    .map_err(member_read_failure)?;
    if cancel.is_cancelled() {
        return Err(MemberWorkerFailure::Cancelled);
    }
    let title = super::baseline::member_title(&relative);
    Ok(PreparedTexProjectMember::new(
        project,
        title,
        read.source,
        read.binding,
    ))
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
