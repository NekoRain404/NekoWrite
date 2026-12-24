//! Shared fixtures for recycle-bin unit and crash-matrix tests.

use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use nekooffice_storage::fresh_root::CancelFlag;
use nekooffice_storage::selected_file::SelectedFileTarget;

use super::{
    TrashCaptureOutcome, TrashCaptureRequest, TrashListOutcome, TrashPort, TrashRetireOutcome,
    TrashRootEpoch,
};
use crate::{
    LinuxVerifiedRootPort, VerificationGeneration, VerifiedRoot, VerifiedRootOutcome,
    VerifiedRootPort,
};

static NEXT: AtomicU64 = AtomicU64::new(0);

pub(super) struct Fixture {
    pub(super) root: VerifiedRoot,
    pub(super) base: PathBuf,
    pub(super) root_path: PathBuf,
}

pub(super) fn fixture(label: &str) -> Fixture {
    let raw = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("apps/desktop/src-tauri/target/nko-trash-unit")
        .join(format!(
            "{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
    let _ = std::fs::remove_dir_all(&raw);
    std::fs::create_dir_all(&raw).expect("base dir");
    std::fs::set_permissions(&raw, std::fs::Permissions::from_mode(0o700)).expect("base mode");
    let base = std::fs::canonicalize(&raw).expect("canonical base");
    let target = base.join("data");
    let raw_target = target.as_os_str().as_bytes();
    let mut record = Vec::new();
    record.extend_from_slice(b"NKOROOT\0");
    record.extend_from_slice(&1u16.to_be_bytes());
    record.push(1);
    record.push(0);
    record.extend_from_slice(&(raw_target.len() as u32).to_be_bytes());
    record.extend_from_slice(raw_target);
    let request = nekooffice_storage::fresh_root::FreshRootRequest::new(
        base.as_os_str().to_os_string(),
        OsString::from("data"),
        OsString::from("dev.nekowite.app"),
        OsString::from("nekooffice.migration"),
        record,
    )
    .expect("request");
    let generation = VerificationGeneration::new(1).expect("generation");
    let root =
        match LinuxVerifiedRootPort::new().create_fresh(&request, generation, &CancelFlag::new()) {
            VerifiedRootOutcome::Authorized(root) => root,
            other => panic!("unexpected verified root outcome: {other:?}"),
        };
    Fixture {
        root,
        base,
        root_path: target,
    }
}

impl Fixture {
    pub(super) fn port(&self) -> Box<dyn TrashPort> {
        self.root.trash_port()
    }

    pub(super) fn epoch(&self) -> TrashRootEpoch {
        TrashRootEpoch::new(self.root.generation().get()).expect("epoch")
    }

    pub(super) fn write_file(&self, relative: &str, bytes: &[u8]) -> SelectedFileTarget {
        let path = self.root_path.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("parent");
            let mut current = Some(parent);
            while let Some(dir) = current {
                if dir == self.root_path || !dir.starts_with(&self.root_path) {
                    break;
                }
                std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
                    .expect("dir mode");
                current = dir.parent();
            }
        }
        std::fs::write(&path, bytes).expect("write source");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("file mode");
        SelectedFileTarget::new(path.into_os_string()).expect("target")
    }

    pub(super) fn source_path(&self, relative: &str) -> PathBuf {
        self.root_path.join(relative)
    }

    pub(super) fn capture(
        &self,
        port: &dyn TrashPort,
        target: SelectedFileTarget,
    ) -> TrashCaptureOutcome {
        port.capture(
            TrashCaptureRequest {
                root_epoch: self.epoch(),
                target,
                document_id: Some("doc-1".to_owned()),
            },
            &CancelFlag::new(),
        )
    }

    pub(super) fn retire_new(&self, relative: &str, bytes: &[u8]) -> String {
        let target = self.write_file(relative, bytes);
        let port = self.port();
        let captured = match self.capture(port.as_ref(), target) {
            TrashCaptureOutcome::Captured(captured) => captured,
            TrashCaptureOutcome::Refused(error) => panic!("capture refused: {error:?}"),
            TrashCaptureOutcome::Unknown(_) => panic!("capture unknown"),
        };
        assert_eq!(
            port.retire(captured, &CancelFlag::new()),
            TrashRetireOutcome::Retired
        );
        match port.list(self.epoch()) {
            TrashListOutcome::Listed(entries) => entries.last().expect("entry").id.clone(),
            TrashListOutcome::Refused(error) => panic!("list refused: {error:?}"),
        }
    }

    pub(super) fn list(&self, port: &dyn TrashPort) -> Vec<super::TrashEntryInfo> {
        match port.list(self.epoch()) {
            TrashListOutcome::Listed(entries) => entries,
            TrashListOutcome::Refused(error) => panic!("list refused: {error:?}"),
        }
    }

    pub(super) fn entry_dir(&self, id: &str) -> PathBuf {
        self.root_path.join("trash/v1/entries").join(id)
    }

    pub(super) fn payload_bytes(&self, id: &str) -> Option<Vec<u8>> {
        std::fs::read(self.entry_dir(id).join("payload")).ok()
    }
}
