//! Deterministic settings-file transaction fault tests: cancellation,
//! post-link/post-rename Unknown, panic and owned-temp cleanup identity.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::linux_verified_root::settings_file::read::{
    InspectedTarget, ReadPoint, inspect_target, inspect_target_with_hook,
};
use crate::linux_verified_root::settings_file::{
    SettingsPoint, SettingsPortImpl, port_impl_from_root,
};
use crate::linux_verified_root::{
    LinuxVerifiedRootPort, VerificationGeneration, VerifiedRoot, VerifiedRootOutcome,
    VerifiedRootPort,
};
use nekooffice_storage::fresh_root::{CancelFlag as RootCancelFlag, FreshRootRequest};
use nekooffice_storage::settings::{
    ColorSchemeChoice, SettingsCancelFlag, SettingsDocument, SettingsFilePort, SettingsFileRefusal,
    SettingsReadOutcome, SettingsRootEpoch, SettingsWriteBaseline, SettingsWriteOutcome,
    SettingsWriteRequest,
};

const TARGET: &str = "nekooffice";
const LEAF: &str = "settings.json";
static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: VerifiedRoot,
    _base: PathBuf,
    target: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Self {
        let tmp = std::env::var_os("CARGO_TARGET_TMPDIR")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("CARGO_TARGET_DIR")
                    .map(|path| PathBuf::from(path).join("nko-settings-platform-unit"))
            })
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../apps/desktop/src-tauri/target/nko-settings-platform-unit")
            });
        fs::create_dir_all(&tmp).expect("tmp");
        let base = tmp.join(format!(
            "nko-settings-unit-{label}-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&base).expect("base");
        fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("base mode");
        let target = base.join(TARGET);
        let record = record_bytes(&target);
        let request = FreshRootRequest::new(
            base.as_os_str().to_os_string(),
            TARGET,
            "dev.nekowite.app",
            "nekooffice.migration",
            record,
        )
        .expect("request");
        let root = match LinuxVerifiedRootPort::new().create_fresh(
            &request,
            VerificationGeneration::new(1).expect("generation"),
            &RootCancelFlag::new(),
        ) {
            VerifiedRootOutcome::Authorized(root) => root,
            other => panic!("root create: {other:?}"),
        };
        Self {
            root,
            _base: base,
            target,
        }
    }

    fn file(&self) -> PathBuf {
        self.target.join(LEAF)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self._base);
    }
}

fn record_bytes(target: &Path) -> Vec<u8> {
    let raw = target.as_os_str().as_encoded_bytes();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"NKOROOT\0");
    bytes.extend_from_slice(&1u16.to_be_bytes());
    bytes.extend_from_slice(&[1, 0]);
    bytes.extend_from_slice(&(raw.len() as u32).to_be_bytes());
    bytes.extend_from_slice(raw);
    bytes
}

fn bytes(choice: ColorSchemeChoice) -> nekooffice_storage::settings::SettingsBytes {
    SettingsDocument::default()
        .with_color_scheme(choice)
        .encode()
        .expect("encode")
}

fn root_epoch() -> SettingsRootEpoch {
    SettingsRootEpoch::new(1).expect("epoch")
}

fn request(baseline: SettingsWriteBaseline, choice: ColorSchemeChoice) -> SettingsWriteRequest {
    SettingsWriteRequest {
        root_epoch: root_epoch(),
        baseline,
        bytes: bytes(choice),
    }
}

fn settings_port(root: &VerifiedRoot) -> SettingsPortImpl {
    port_impl_from_root(root).expect("port")
}

fn create_initial(port: &SettingsPortImpl) -> nekooffice_storage::settings::SettingsFileBaseline {
    match port.write(
        request(SettingsWriteBaseline::Absent, ColorSchemeChoice::Light),
        &SettingsCancelFlag::new(),
    ) {
        SettingsWriteOutcome::Created { baseline } => baseline,
        other => panic!("initial create: {other:?}"),
    }
}

fn temp_names(target: &Path) -> Vec<String> {
    fs::read_dir(target)
        .expect("read dir")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.starts_with("settings.json.tmp."))
        .collect()
}

fn replace_request(
    baseline: &nekooffice_storage::settings::SettingsFileBaseline,
) -> SettingsWriteRequest {
    request(
        SettingsWriteBaseline::Existing(baseline.clone()),
        ColorSchemeChoice::Dark,
    )
}

#[test]
fn create_cancel_after_temp_and_panic_after_link_are_fail_closed() {
    let fixture = Fixture::new("create-hooks");
    let port = settings_port(&fixture.root);
    let cancel = SettingsCancelFlag::new();
    let trigger = cancel.clone();
    let outcome = port.write_with_hook(
        request(SettingsWriteBaseline::Absent, ColorSchemeChoice::Light),
        &cancel,
        move |point| {
            if point == SettingsPoint::CreateAfterTempWrite {
                trigger.cancel();
            }
        },
    );
    assert_eq!(
        outcome,
        SettingsWriteOutcome::Refused(SettingsFileRefusal::Cancelled)
    );
    assert!(!fixture.file().exists());
    assert_eq!(temp_names(&fixture.target), Vec::<String>::new());

    let fixture = Fixture::new("create-panic");
    let port = settings_port(&fixture.root);
    let outcome = port.write_with_hook(
        request(SettingsWriteBaseline::Absent, ColorSchemeChoice::Light),
        &SettingsCancelFlag::new(),
        |point| {
            if point == SettingsPoint::CreateAfterLink {
                panic!("after link");
            }
        },
    );
    assert_eq!(outcome, SettingsWriteOutcome::Unknown);
    assert!(fixture.file().is_file());
    assert_eq!(temp_names(&fixture.target), Vec::<String>::new());
}

#[test]
fn replace_cancel_panic_and_rename_failure_keep_old_or_unknown_without_temp() {
    let fixture = Fixture::new("replace-cancel");
    let port = settings_port(&fixture.root);
    let baseline = create_initial(&port);
    let old = fs::read(fixture.file()).expect("old");
    let cancel = SettingsCancelFlag::new();
    let trigger = cancel.clone();
    let outcome = port.write_with_hook(replace_request(&baseline), &cancel, move |point| {
        if point == SettingsPoint::ReplaceAfterTempWrite {
            trigger.cancel();
        }
    });
    assert_eq!(
        outcome,
        SettingsWriteOutcome::Refused(SettingsFileRefusal::Cancelled)
    );
    assert_eq!(fs::read(fixture.file()).expect("old"), old);
    assert_eq!(temp_names(&fixture.target), Vec::<String>::new());

    let fixture = Fixture::new("replace-panic-before");
    let port = settings_port(&fixture.root);
    let baseline = create_initial(&port);
    let old = fs::read(fixture.file()).expect("old");
    let outcome = port.write_with_hook(
        replace_request(&baseline),
        &SettingsCancelFlag::new(),
        |point| {
            if point == SettingsPoint::ReplaceAfterTempWrite {
                panic!("pre-rename panic");
            }
        },
    );
    assert_eq!(outcome, SettingsWriteOutcome::Unknown);
    assert_eq!(fs::read(fixture.file()).expect("old"), old);
    assert_eq!(temp_names(&fixture.target), Vec::<String>::new());

    let fixture = Fixture::new("replace-panic-after");
    let port = settings_port(&fixture.root);
    let baseline = create_initial(&port);
    let outcome = port.write_with_hook(
        replace_request(&baseline),
        &SettingsCancelFlag::new(),
        |point| {
            if point == SettingsPoint::ReplaceAfterRename {
                panic!("after rename");
            }
        },
    );
    assert_eq!(outcome, SettingsWriteOutcome::Unknown);
    assert_eq!(
        SettingsDocument::decode(&fs::read(fixture.file()).expect("new"))
            .expect("decode")
            .color_scheme(),
        ColorSchemeChoice::Dark
    );
    assert_eq!(temp_names(&fixture.target), Vec::<String>::new());

    let fixture = Fixture::new("replace-rename-fail");
    let port = settings_port(&fixture.root);
    let baseline = create_initial(&port);
    let old = fs::read(fixture.file()).expect("old");
    let target = fixture.target.clone();
    let outcome = port.write_with_hook(
        replace_request(&baseline),
        &SettingsCancelFlag::new(),
        move |point| {
            if point == SettingsPoint::ReplaceBeforeRename {
                for name in temp_names(&target) {
                    fs::remove_file(target.join(name)).expect("remove temp");
                }
            }
        },
    );
    assert_eq!(
        outcome,
        SettingsWriteOutcome::Refused(SettingsFileRefusal::Unavailable)
    );
    assert_eq!(fs::read(fixture.file()).expect("old"), old);
    assert_eq!(temp_names(&fixture.target), Vec::<String>::new());
}

#[test]
fn cleanup_checks_temporary_identity_and_preserves_mismatched_replacement() {
    let fixture = Fixture::new("cleanup-mismatch");
    let port = settings_port(&fixture.root);
    let baseline = create_initial(&port);
    let target = fixture.target.clone();
    let cancel = SettingsCancelFlag::new();
    let trigger = cancel.clone();
    let outcome = port.write_with_hook(replace_request(&baseline), &cancel, move |point| {
        if point == SettingsPoint::ReplaceAfterTempWrite {
            let names = temp_names(&target);
            assert_eq!(names.len(), 1);
            let temp = target.join(&names[0]);
            fs::remove_file(&temp).expect("replace temp");
            fs::write(&temp, b"foreign temporary file").expect("foreign temp");
            fs::set_permissions(&temp, fs::Permissions::from_mode(0o600)).expect("temp mode");
            trigger.cancel();
        }
    });
    assert_eq!(
        outcome,
        SettingsWriteOutcome::Refused(SettingsFileRefusal::Cancelled)
    );
    let names = temp_names(&fixture.target);
    assert_eq!(names.len(), 1, "mismatched temp must be preserved");
    assert_eq!(
        fs::read(fixture.target.join(&names[0])).expect("foreign"),
        b"foreign temporary file"
    );
    assert_eq!(
        SettingsDocument::decode(&fs::read(fixture.file()).expect("old"))
            .expect("decode")
            .color_scheme(),
        ColorSchemeChoice::Light
    );
}

#[test]
fn read_after_root_lost_is_stale_and_root_mode_is_strict() {
    let fixture = Fixture::new("root-check");
    let port = settings_port(&fixture.root);
    fs::set_permissions(&fixture.target, fs::Permissions::from_mode(0o500)).expect("chmod");
    assert_eq!(
        port.read(&SettingsCancelFlag::new()),
        SettingsReadOutcome::Refused(SettingsFileRefusal::UnsafeRoot)
    );
    fs::set_permissions(&fixture.target, fs::Permissions::from_mode(0o700)).expect("restore");
}

#[test]
fn post_rename_dir_sync_panic_and_readback_mismatch_are_unknown_not_success() {
    let fixture = Fixture::new("after-dir-sync-panic");
    let port = settings_port(&fixture.root);
    let baseline = create_initial(&port);
    let outcome = port.write_with_hook(
        replace_request(&baseline),
        &SettingsCancelFlag::new(),
        |point| {
            if point == SettingsPoint::ReplaceAfterDirSync {
                panic!("after dir sync");
            }
        },
    );
    assert_eq!(outcome, SettingsWriteOutcome::Unknown);
    assert_eq!(
        SettingsDocument::decode(&fs::read(fixture.file()).expect("new"))
            .expect("decode")
            .color_scheme(),
        ColorSchemeChoice::Dark
    );
    assert_eq!(temp_names(&fixture.target), Vec::<String>::new());

    let fixture = Fixture::new("readback-tamper");
    let port = settings_port(&fixture.root);
    let baseline = create_initial(&port);
    let file = fixture.file();
    let outcome = port.write_with_hook(
        replace_request(&baseline),
        &SettingsCancelFlag::new(),
        move |point| {
            if point == SettingsPoint::ReplaceBeforeReadback {
                fs::write(&file, b"tampered after rename").expect("tamper readback");
                fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).expect("mode");
            }
        },
    );
    assert_eq!(outcome, SettingsWriteOutcome::Unknown);
    assert_eq!(
        fs::read(fixture.file()).expect("tampered"),
        b"tampered after rename"
    );
}

#[test]
fn injected_fsync_failures_are_refused_or_unknown_without_overwrite() {
    let fixture = Fixture::new("temp-sync-fail");
    let port = settings_port(&fixture.root);
    port.fail_temp_sync.store(true, Ordering::SeqCst);
    let outcome = port.write(
        request(SettingsWriteBaseline::Absent, ColorSchemeChoice::Light),
        &SettingsCancelFlag::new(),
    );
    port.fail_temp_sync.store(false, Ordering::SeqCst);
    assert_eq!(
        outcome,
        SettingsWriteOutcome::Refused(SettingsFileRefusal::Unavailable)
    );
    assert!(!fixture.file().exists());
    assert_eq!(temp_names(&fixture.target), Vec::<String>::new());

    let fixture = Fixture::new("root-fsync-fail");
    let port = settings_port(&fixture.root);
    let baseline = create_initial(&port);
    let old = fs::read(fixture.file()).expect("old");
    port.fail_root_fsync.store(true, Ordering::SeqCst);
    let outcome = port.write(replace_request(&baseline), &SettingsCancelFlag::new());
    port.fail_root_fsync.store(false, Ordering::SeqCst);
    assert_eq!(outcome, SettingsWriteOutcome::Unknown);
    assert_eq!(
        SettingsDocument::decode(&fs::read(fixture.file()).expect("new"))
            .expect("decode")
            .color_scheme(),
        ColorSchemeChoice::Dark
    );
    assert_ne!(fs::read(fixture.file()).expect("new"), old);
    assert_eq!(temp_names(&fixture.target), Vec::<String>::new());
}

#[test]
fn cancel_at_every_publish_boundary_is_refused_or_unknown_never_success() {
    let fixture = Fixture::new("create-after-link-cancel");
    let port = settings_port(&fixture.root);
    let cancel = SettingsCancelFlag::new();
    let trigger = cancel.clone();
    let outcome = port.write_with_hook(
        request(SettingsWriteBaseline::Absent, ColorSchemeChoice::Light),
        &cancel,
        move |point| {
            if point == SettingsPoint::CreateAfterLink {
                trigger.cancel();
            }
        },
    );
    assert_eq!(outcome, SettingsWriteOutcome::Unknown);
    assert!(fixture.file().is_file());
    assert_eq!(temp_names(&fixture.target), Vec::<String>::new());

    for point in [
        SettingsPoint::ReplaceBeforeBaselineRecheck,
        SettingsPoint::ReplaceBeforeRename,
    ] {
        let fixture = Fixture::new("replace-cancel-pre");
        let port = settings_port(&fixture.root);
        let baseline = create_initial(&port);
        let old = fs::read(fixture.file()).expect("old");
        let cancel = SettingsCancelFlag::new();
        let trigger = cancel.clone();
        let outcome = port.write_with_hook(replace_request(&baseline), &cancel, move |got| {
            if got == point {
                trigger.cancel();
            }
        });
        assert_eq!(
            outcome,
            SettingsWriteOutcome::Refused(SettingsFileRefusal::Cancelled),
            "{point:?}"
        );
        assert_eq!(fs::read(fixture.file()).expect("old"), old);
        assert_eq!(temp_names(&fixture.target), Vec::<String>::new());
    }

    for point in [
        SettingsPoint::ReplaceAfterRename,
        SettingsPoint::ReplaceAfterDirSync,
        SettingsPoint::ReplaceBeforeReadback,
    ] {
        let fixture = Fixture::new("replace-cancel-post");
        let port = settings_port(&fixture.root);
        let baseline = create_initial(&port);
        let cancel = SettingsCancelFlag::new();
        let trigger = cancel.clone();
        let outcome = port.write_with_hook(replace_request(&baseline), &cancel, move |got| {
            if got == point {
                trigger.cancel();
            }
        });
        assert_eq!(outcome, SettingsWriteOutcome::Unknown, "{point:?}");
        assert_eq!(
            SettingsDocument::decode(&fs::read(fixture.file()).expect("new"))
                .expect("decode")
                .color_scheme(),
            ColorSchemeChoice::Dark
        );
        assert_eq!(temp_names(&fixture.target), Vec::<String>::new());
    }
}

#[test]
fn baseline_recheck_and_mid_transaction_root_record_change_fail_closed() {
    let fixture = Fixture::new("baseline-recheck-fail");
    let port = settings_port(&fixture.root);
    let baseline = create_initial(&port);
    let file = fixture.file();
    let outcome = port.write_with_hook(
        replace_request(&baseline),
        &SettingsCancelFlag::new(),
        move |point| {
            if point == SettingsPoint::ReplaceBeforeBaselineRecheck {
                let external = SettingsDocument::default()
                    .with_color_scheme(ColorSchemeChoice::System)
                    .encode()
                    .expect("bytes");
                fs::write(&file, external.as_bytes()).expect("external write");
                fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).expect("mode");
            }
        },
    );
    assert_eq!(
        outcome,
        SettingsWriteOutcome::Refused(SettingsFileRefusal::Changed)
    );
    assert_eq!(
        SettingsDocument::decode(&fs::read(fixture.file()).expect("external"))
            .expect("decode")
            .color_scheme(),
        ColorSchemeChoice::System
    );
    assert_eq!(temp_names(&fixture.target), Vec::<String>::new());

    let fixture = Fixture::new("record-change-before-rename");
    let port = settings_port(&fixture.root);
    let baseline = create_initial(&port);
    let old = fs::read(fixture.file()).expect("old");
    let record = fixture.target.join(".nekooffice-root");
    let outcome = port.write_with_hook(
        replace_request(&baseline),
        &SettingsCancelFlag::new(),
        move |point| {
            if point == SettingsPoint::ReplaceBeforeRename {
                fs::write(&record, b"changed-root-record").expect("tamper record");
            }
        },
    );
    assert_eq!(
        outcome,
        SettingsWriteOutcome::Refused(SettingsFileRefusal::StaleRoot)
    );
    assert_eq!(fs::read(fixture.file()).expect("old"), old);
    assert_eq!(temp_names(&fixture.target), Vec::<String>::new());
}

#[test]
fn read_growth_race_capacity_bound_and_identity_change_fail_closed() {
    let fixture = Fixture::new("read-growth");
    let port = settings_port(&fixture.root);
    let _ = create_initial(&port);
    let file = fixture.file();
    let grown = port.root_fd.try_clone().expect("dup");
    let result = inspect_target_with_hook(&grown, move |point| {
        if point == ReadPoint::PathStat {
            fs::write(&file, vec![b'x'; 70000]).expect("grow");
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).expect("mode");
        }
    });
    assert!(matches!(result, InspectedTarget::TooLarge));

    let fixture = Fixture::new("read-identity");
    let port = settings_port(&fixture.root);
    let baseline = create_initial(&port);
    let _ = baseline;
    let file = fixture.file();
    let bytes = fs::read(&file).expect("bytes");
    let root_fd = port.root_fd.try_clone().expect("dup");
    let result = inspect_target_with_hook(&root_fd, move |point| {
        if point == ReadPoint::Opened {
            fs::remove_file(&file).expect("remove old");
            fs::write(&file, &bytes).expect("new inode");
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).expect("mode");
        }
    });
    assert!(matches!(result, InspectedTarget::Changed));

    let fixture = Fixture::new("read-exact-max");
    let port = settings_port(&fixture.root);
    let file = fixture.file();
    fs::write(&file, vec![b'a'; 65536]).expect("max file");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).expect("mode");
    match inspect_target(&port.root_fd) {
        InspectedTarget::Present { bytes, .. } => assert_eq!(bytes.len(), 65536),
        _ => panic!("expected exact 64KiB Present"),
    }
}
