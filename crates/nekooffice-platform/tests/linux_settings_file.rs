//! Public Linux settings-file adapter tests over real VerifiedRoot fixtures.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use nekooffice_platform::{
    LinuxVerifiedRootPort, RootCurrentState, SettingsPortError, VerificationGeneration,
    VerifiedRoot, VerifiedRootOutcome, VerifiedRootPort,
};
use nekooffice_storage::fresh_root::{
    CancelFlag as RootCancelFlag, FreshRootRequest, ROOT_RECORD_LEAF,
};
use nekooffice_storage::settings::{
    ColorSchemeChoice, SettingsCancelFlag, SettingsDocument, SettingsFileRefusal,
    SettingsReadOutcome, SettingsRootEpoch, SettingsWriteBaseline, SettingsWriteOutcome,
    SettingsWriteRequest,
};
use rustix::fs::chown;
use rustix::fs::{CWD, Mode, mkfifoat};
use rustix::process::{Uid, geteuid, umask};

const TARGET: &str = "nekooffice";
const GUARD_LEGACY: &str = "dev.nekowite.app";
const GUARD_MARKER: &str = "nekooffice.migration";
const LEAF: &str = "settings.json";
static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);
static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|error| error.into_inner())
}

struct Fixture {
    root: PathBuf,
    base: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let tmp = std::env::var_os("CARGO_TARGET_TMPDIR")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("CARGO_TARGET_DIR")
                    .map(|path| PathBuf::from(path).join("nko-settings-platform-integration"))
            })
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../apps/desktop/src-tauri/target/nko-settings-platform-integration")
            });
        fs::create_dir_all(&tmp).expect("tmpdir");
        let root = tmp.join(format!(
            "nko-settings-{label}-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).expect("fixture root");
        let base = root.join("base");
        fs::create_dir(&base).expect("base");
        fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("base mode");
        Self { root, base }
    }

    fn make_root(&self, generation: u64) -> (VerifiedRoot, PathBuf) {
        let target = self.base.join(TARGET);
        let record = record_bytes(&target);
        let request = FreshRootRequest::new(
            self.base.as_os_str().to_os_string(),
            TARGET,
            GUARD_LEGACY,
            GUARD_MARKER,
            record,
        )
        .expect("request");
        let generation = VerificationGeneration::new(generation).expect("generation");
        match LinuxVerifiedRootPort::new().create_fresh(
            &request,
            generation,
            &RootCancelFlag::new(),
        ) {
            VerifiedRootOutcome::Authorized(root) => (root, target),
            other => panic!("expected Authorized, got {other:?}"),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn cancel() -> SettingsCancelFlag {
    SettingsCancelFlag::new()
}

fn record_bytes(target: &Path) -> Vec<u8> {
    let raw = target.as_os_str().as_encoded_bytes();
    let mut bytes = Vec::with_capacity(16 + raw.len());
    bytes.extend_from_slice(b"NKOROOT\0");
    bytes.extend_from_slice(&1u16.to_be_bytes());
    bytes.extend_from_slice(&[1, 0]);
    bytes.extend_from_slice(&(raw.len() as u32).to_be_bytes());
    bytes.extend_from_slice(raw);
    bytes
}

fn epoch(root: &VerifiedRoot) -> SettingsRootEpoch {
    SettingsRootEpoch::new(root.generation().get()).expect("epoch")
}

fn bytes_for(choice: ColorSchemeChoice) -> nekooffice_storage::settings::SettingsBytes {
    SettingsDocument::default()
        .with_color_scheme(choice)
        .encode()
        .expect("encode")
}

fn request(
    root: &VerifiedRoot,
    baseline: SettingsWriteBaseline,
    bytes: nekooffice_storage::settings::SettingsBytes,
) -> SettingsWriteRequest {
    SettingsWriteRequest {
        root_epoch: epoch(root),
        baseline,
        bytes,
    }
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .expect("read dir")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

fn write_valid_file(path: &Path, bytes: &[u8], mode: u32) {
    fs::write(path, bytes).expect("write file");
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("file mode");
}

#[test]
fn first_write_is_create_only_0600_and_read_round_trips() {
    let _serial = serial();
    let fixture = Fixture::new("first");
    let (root, target) = fixture.make_root(1);
    let port = root.settings_file_port().expect("port");
    assert_eq!(port.read(&cancel()), SettingsReadOutcome::Absent);
    let light = bytes_for(ColorSchemeChoice::Light);
    let outcome = port.write(
        request(&root, SettingsWriteBaseline::Absent, light.clone()),
        &cancel(),
    );
    let baseline = match outcome {
        SettingsWriteOutcome::Created { baseline } => baseline,
        other => panic!("expected Created, got {other:?}"),
    };
    assert_eq!(baseline.size(), light.len() as u64);
    let file = target.join(LEAF);
    let meta = fs::symlink_metadata(&file).expect("meta");
    assert!(meta.is_file());
    assert_eq!(meta.uid(), geteuid().as_raw());
    assert_eq!(meta.mode() & 0o777, 0o600);
    assert_eq!(meta.nlink(), 1);
    assert_eq!(fs::read(&file).expect("bytes"), light.as_bytes());
    assert_eq!(
        entries(&target),
        vec![ROOT_RECORD_LEAF.to_owned(), LEAF.to_owned()]
    );
    let read = port.read(&cancel());
    match read {
        SettingsReadOutcome::Present {
            bytes,
            baseline: got,
        } => {
            assert_eq!(bytes, light);
            assert_eq!(got, baseline);
        }
        other => panic!("expected Present, got {other:?}"),
    }
    assert!(matches!(
        port.read(&cancel()),
        SettingsReadOutcome::Present { .. }
    ));
}

#[test]
fn existing_file_replaces_atomically_with_new_baseline_and_no_temp_residue() {
    let _serial = serial();
    let fixture = Fixture::new("replace");
    let (root, target) = fixture.make_root(2);
    let port = root.settings_file_port().expect("port");
    let light = bytes_for(ColorSchemeChoice::Light);
    let SettingsWriteOutcome::Created { baseline } = port.write(
        request(&root, SettingsWriteBaseline::Absent, light),
        &cancel(),
    ) else {
        panic!("first create failed");
    };
    let dark = bytes_for(ColorSchemeChoice::Dark);
    let outcome = port.write(
        request(
            &root,
            SettingsWriteBaseline::Existing(baseline.clone()),
            dark.clone(),
        ),
        &cancel(),
    );
    let new_baseline = match outcome {
        SettingsWriteOutcome::Replaced { baseline } => baseline,
        other => panic!("expected Replaced, got {other:?}"),
    };
    assert_ne!(new_baseline, baseline);
    assert_eq!(fs::read(target.join(LEAF)).expect("bytes"), dark.as_bytes());
    assert_eq!(
        entries(&target),
        vec![ROOT_RECORD_LEAF.to_owned(), LEAF.to_owned()]
    );
    let meta = fs::symlink_metadata(target.join(LEAF)).expect("meta");
    assert_eq!(meta.mode() & 0o777, 0o600);
}

#[test]
fn root_must_be_exactly_0700_and_epoch_must_match() {
    let _serial = serial();
    let fixture = Fixture::new("root-mode");
    let (root, target) = fixture.make_root(3);
    let port = root.settings_file_port().expect("port");
    for mode in [0o500, 0o300, 0o755] {
        fs::set_permissions(&target, fs::Permissions::from_mode(mode)).expect("chmod");
        assert_eq!(
            port.read(&cancel()),
            SettingsReadOutcome::Refused(SettingsFileRefusal::UnsafeRoot)
        );
        assert_eq!(
            port.write(
                request(
                    &root,
                    SettingsWriteBaseline::Absent,
                    bytes_for(ColorSchemeChoice::Dark)
                ),
                &cancel()
            ),
            SettingsWriteOutcome::Refused(SettingsFileRefusal::UnsafeRoot)
        );
        fs::set_permissions(&target, fs::Permissions::from_mode(0o700)).expect("restore");
    }
    let wrong_epoch = SettingsWriteRequest {
        root_epoch: SettingsRootEpoch::new(root.generation().get() + 1).expect("epoch"),
        baseline: SettingsWriteBaseline::Absent,
        bytes: bytes_for(ColorSchemeChoice::Dark),
    };
    assert_eq!(
        port.write(wrong_epoch, &cancel()),
        SettingsWriteOutcome::Refused(SettingsFileRefusal::StaleRoot)
    );
}

#[test]
fn unsafe_targets_bad_metadata_size_and_extra_hardlinks_are_refused() {
    let _serial = serial();
    let fixture = Fixture::new("unsafe");
    let (root, target) = fixture.make_root(4);
    let port = root.settings_file_port().expect("port");
    let file = target.join(LEAF);
    let valid = bytes_for(ColorSchemeChoice::System);
    symlink("missing-settings", &file).expect("symlink");
    assert_eq!(
        port.read(&cancel()),
        SettingsReadOutcome::Refused(SettingsFileRefusal::UnsafeTarget)
    );
    fs::remove_file(&file).expect("remove symlink");
    mkfifoat(CWD, &file, Mode::RUSR | Mode::WUSR).expect("fifo");
    assert_eq!(
        port.read(&cancel()),
        SettingsReadOutcome::Refused(SettingsFileRefusal::UnsafeTarget)
    );
    fs::remove_file(&file).expect("remove fifo");
    fs::create_dir(&file).expect("dir");
    assert_eq!(
        port.read(&cancel()),
        SettingsReadOutcome::Refused(SettingsFileRefusal::UnsafeTarget)
    );
    fs::remove_dir(&file).expect("remove dir");
    write_valid_file(&file, valid.as_bytes(), 0o644);
    assert_eq!(
        port.read(&cancel()),
        SettingsReadOutcome::Refused(SettingsFileRefusal::UnsafeTarget)
    );
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).expect("mode");
    let hard = target.join("settings.hard");
    fs::hard_link(&file, &hard).expect("hardlink");
    assert_eq!(
        port.read(&cancel()),
        SettingsReadOutcome::Refused(SettingsFileRefusal::UnsafeTarget)
    );
    fs::remove_file(&hard).expect("remove hardlink");
    fs::write(&file, vec![b'a'; 65537]).expect("oversize");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).expect("mode");
    assert_eq!(
        port.read(&cancel()),
        SettingsReadOutcome::Refused(SettingsFileRefusal::TooLarge)
    );
}

#[test]
fn external_baseline_change_and_root_recheck_fail_closed() {
    let _serial = serial();
    let fixture = Fixture::new("changed");
    let (root, target) = fixture.make_root(5);
    let port = root.settings_file_port().expect("port");
    let light = bytes_for(ColorSchemeChoice::Light);
    let SettingsWriteOutcome::Created { baseline } = port.write(
        request(&root, SettingsWriteBaseline::Absent, light),
        &cancel(),
    ) else {
        panic!("create");
    };
    let changed = bytes_for(ColorSchemeChoice::Dark);
    write_valid_file(&target.join(LEAF), changed.as_bytes(), 0o600);
    let before = fs::read(target.join(LEAF)).expect("bytes");
    assert_eq!(
        port.write(
            request(
                &root,
                SettingsWriteBaseline::Existing(baseline),
                bytes_for(ColorSchemeChoice::System),
            ),
            &cancel()
        ),
        SettingsWriteOutcome::Refused(SettingsFileRefusal::Changed)
    );
    assert_eq!(fs::read(target.join(LEAF)).expect("unchanged"), before);

    let moved = fixture.base.join("moved-target");
    fs::rename(&target, &moved).expect("move root");
    assert_eq!(
        port.read(&cancel()),
        SettingsReadOutcome::Refused(SettingsFileRefusal::StaleRoot)
    );
    assert_eq!(
        port.write(
            request(
                &root,
                SettingsWriteBaseline::Absent,
                bytes_for(ColorSchemeChoice::Dark)
            ),
            &cancel()
        ),
        SettingsWriteOutcome::Refused(SettingsFileRefusal::StaleRoot)
    );
}

#[test]
fn cancel_and_first_create_existing_target_fail_without_mutation() {
    let _serial = serial();
    let fixture = Fixture::new("cancel");
    let (root, target) = fixture.make_root(6);
    let port = root.settings_file_port().expect("port");
    let cancelled = cancel();
    cancelled.cancel();
    assert_eq!(
        port.read(&cancelled),
        SettingsReadOutcome::Refused(SettingsFileRefusal::Cancelled)
    );
    assert_eq!(
        port.write(
            request(
                &root,
                SettingsWriteBaseline::Absent,
                bytes_for(ColorSchemeChoice::Light)
            ),
            &cancelled
        ),
        SettingsWriteOutcome::Refused(SettingsFileRefusal::Cancelled)
    );
    assert!(!target.join(LEAF).exists());
    let existing = bytes_for(ColorSchemeChoice::Dark);
    write_valid_file(&target.join(LEAF), existing.as_bytes(), 0o600);
    assert_eq!(
        port.write(
            request(
                &root,
                SettingsWriteBaseline::Absent,
                bytes_for(ColorSchemeChoice::Light)
            ),
            &cancel()
        ),
        SettingsWriteOutcome::Refused(SettingsFileRefusal::Changed)
    );
    assert_eq!(
        fs::read(target.join(LEAF)).expect("bytes"),
        existing.as_bytes()
    );
}

#[test]
fn umask_does_not_change_created_or_replaced_file_mode() {
    let _serial = serial();
    let fixture = Fixture::new("umask");
    let (root, target) = fixture.make_root(7);
    let port = root.settings_file_port().expect("port");
    let previous = umask(Mode::WUSR);
    let result = port.write(
        request(
            &root,
            SettingsWriteBaseline::Absent,
            bytes_for(ColorSchemeChoice::Light),
        ),
        &cancel(),
    );
    umask(previous);
    let baseline = match result {
        SettingsWriteOutcome::Created { baseline } => baseline,
        other => panic!("umask create failed: {other:?}"),
    };
    assert_eq!(
        fs::symlink_metadata(target.join(LEAF))
            .expect("meta")
            .mode()
            & 0o777,
        0o600
    );

    let previous = umask(Mode::RUSR | Mode::WUSR | Mode::XUSR);
    let replaced = port.write(
        request(
            &root,
            SettingsWriteBaseline::Existing(baseline),
            bytes_for(ColorSchemeChoice::Dark),
        ),
        &cancel(),
    );
    umask(previous);
    assert!(matches!(replaced, SettingsWriteOutcome::Replaced { .. }));
    assert_eq!(
        fs::symlink_metadata(target.join(LEAF))
            .expect("meta")
            .mode()
            & 0o777,
        0o600
    );
}

#[test]
fn invalid_root_port_generation_and_type_boundaries() {
    let _serial = serial();
    let _ = SettingsPortError::Unavailable;
    assert!(SettingsRootEpoch::new(0).is_none());
    let fixture = Fixture::new("cleanup");
    let (root, _) = fixture.make_root(8);
    let port = root.settings_file_port().expect("port");
    let _ = port.read(&cancel());
    assert_eq!(root.generation().get(), 8);
    let _ = RootCurrentState::Current;
}

#[test]
fn wrong_owner_root_is_refused_or_explicitly_blocked_without_privilege() {
    let _serial = serial();
    let fixture = Fixture::new("root-owner");
    let (root, target) = fixture.make_root(9);
    if geteuid().as_raw() != 0 {
        eprintln!(
            "BLOCKED: non-root cannot construct wrong-owner root fixture; owner check is exercised by code inspection"
        );
        return;
    }
    chown(&target, Some(Uid::from_raw(65534)), None).expect("change root owner");
    let port = root.settings_file_port().expect("port");
    assert_eq!(
        port.read(&cancel()),
        SettingsReadOutcome::Refused(SettingsFileRefusal::UnsafeRoot)
    );
    assert_eq!(
        port.write(
            request(
                &root,
                SettingsWriteBaseline::Absent,
                bytes_for(ColorSchemeChoice::Light)
            ),
            &cancel()
        ),
        SettingsWriteOutcome::Refused(SettingsFileRefusal::UnsafeRoot)
    );
}
