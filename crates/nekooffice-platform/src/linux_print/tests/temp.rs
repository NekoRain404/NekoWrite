use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

use nekooffice_storage::selected_file::CancelFlag;

use super::*;
use crate::linux_print::temp_base::{
    BaseKind, BaseProbe, select_system_temp_base, validate_injected_base, validate_private_stat,
};
use crate::print_service::{
    PrintServiceFailure, PrintServiceOutcome, PrintServicePort, PrintServiceStage, PrintTempCleanup,
};

fn failed_copy(outcome: PrintServiceOutcome) -> (PrintServiceFailure, PrintTempCleanup) {
    match outcome {
        PrintServiceOutcome::Failed {
            stage,
            reason,
            cleanup,
        } => {
            assert_eq!(stage, PrintServiceStage::CopyToPrivateTemp);
            (reason, cleanup)
        }
        other => panic!("expected copy failure, got {other:?}"),
    }
}

#[test]
fn invalid_injected_bases_and_observed_stat_validation() {
    let dir = TestDir::new("temp-base");
    let base = dir.path();
    assert_eq!(
        validate_injected_base(std::path::Path::new("relative")).unwrap_err(),
        TempBaseError::NotAbsolute
    );
    assert_eq!(
        validate_injected_base(&base.join("missing")).unwrap_err(),
        TempBaseError::NotDirectory
    );
    let regular = write_source(base, "file", b"x");
    assert_eq!(
        validate_injected_base(&regular).unwrap_err(),
        TempBaseError::NotDirectory
    );
    let link = base.join("link");
    symlink(base, &link).unwrap();
    assert_eq!(
        validate_injected_base(&link).unwrap_err(),
        TempBaseError::Symlink
    );
    let wrong_mode = base.join("wrong-mode");
    fs::create_dir(&wrong_mode).unwrap();
    fs::set_permissions(&wrong_mode, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        validate_injected_base(&wrong_mode).unwrap_err(),
        TempBaseError::WrongMode {
            expected: 0o700,
            actual: 0o755
        }
    );
    assert_eq!(
        validate_private_stat(7, 0o700, 8).unwrap_err(),
        TempBaseError::WrongOwner {
            expected: 8,
            actual: 7
        }
    );
    assert_eq!(
        validate_private_stat(8, 0o755, 8).unwrap_err(),
        TempBaseError::WrongMode {
            expected: 0o700,
            actual: 0o755
        }
    );
}

#[test]
fn default_base_selection_is_pure_and_prefers_valid_private_xdg() {
    let xdg = std::path::Path::new("/run/user/1000");
    let temp = std::path::Path::new("/tmp");
    let mut probes = |path: &std::path::Path| {
        if path == xdg {
            BaseProbe::Directory {
                uid: 1000,
                mode: 0o700,
            }
        } else if path == temp {
            BaseProbe::Directory {
                uid: 0,
                mode: 0o1777,
            }
        } else {
            BaseProbe::Missing
        }
    };
    let selected = select_system_temp_base(Some(xdg), temp, 1000, &mut probes).unwrap();
    assert_eq!(selected.kind, BaseKind::Private);
    assert_eq!(selected.path, xdg);

    let mut probes = |path: &std::path::Path| {
        if path == xdg {
            BaseProbe::Directory {
                uid: 999,
                mode: 0o700,
            }
        } else {
            BaseProbe::Directory {
                uid: 0,
                mode: 0o1777,
            }
        }
    };
    let selected = select_system_temp_base(Some(xdg), temp, 1000, &mut probes).unwrap();
    assert_eq!(selected.kind, BaseKind::Fallback);
    assert_eq!(selected.path, temp);

    let mut probes = |path: &std::path::Path| {
        if path == xdg {
            BaseProbe::Symlink
        } else {
            BaseProbe::NotDirectory
        }
    };
    assert!(select_system_temp_base(Some(xdg), temp, 1000, &mut probes).is_none());
}

#[test]
fn base_replaced_by_symlink_fails_closed() {
    let dir = TestDir::new("temp-base-replaced");
    let base = dir.path().join("base");
    fs::create_dir(&base).unwrap();
    fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).unwrap();
    let source = write_source(dir.path(), "source.pdf", b"data");
    let svc = service(FakeRunner::one(success_outcome()), &base);
    let moved = dir.path().join("moved");
    fs::rename(&base, &moved).unwrap();
    symlink(&moved, &base).unwrap();
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    let (reason, cleanup) = failed_copy(outcome);
    assert_eq!(reason, PrintServiceFailure::TempUnavailable);
    assert_eq!(cleanup, PrintTempCleanup::NotNeeded);
}

#[test]
fn mkdir_failure_is_temp_unavailable_without_fallback() {
    let dir = TestDir::new("temp-mkdir");
    let base = dir.path();
    let source = write_source(base, "source.pdf", b"data");
    let runner = FakeRunner::one(success_outcome());
    let mut svc = service(runner.clone(), base);
    svc.hooks.fail_mkdir = true;
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    let (reason, cleanup) = failed_copy(outcome);
    assert_eq!(reason, PrintServiceFailure::TempUnavailable);
    assert_eq!(cleanup, PrintTempCleanup::NotNeeded);
    assert!(runner.calls().is_empty());
    assert!(temp_dir_entries(base).iter().all(|path| path == &source));
}

#[test]
fn name_collision_retries_without_using_source_name() {
    let dir = TestDir::new("temp-collision");
    let base = dir.path();
    let source = write_source(base, "secret-source-name.pdf", b"data");
    let forced = "forced-collision-name";
    let forced_path = base.join(forced);
    fs::create_dir(&forced_path).unwrap();
    fs::set_permissions(&forced_path, fs::Permissions::from_mode(0o700)).unwrap();
    let runner = FakeRunner::one(success_outcome());
    let mut svc = service(runner.clone(), base);
    svc.hooks.force_temp_name = Some(forced.to_owned());
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    assert!(matches!(
        outcome,
        PrintServiceOutcome::Submitted {
            cleanup: PrintTempCleanup::Cleaned,
            ..
        }
    ));
    let calls = runner.calls();
    let temp_dir = calls[0].temp_pdf().parent().expect("temp parent");
    assert_ne!(temp_dir.file_name().unwrap(), forced);
    let name = temp_dir.file_name().unwrap().to_string_lossy();
    assert!(!name.contains("secret-source-name"));
    assert!(forced_path.exists());
    assert_source_unchanged(&source, b"data");
}

#[test]
fn cleanup_partial_failures_and_identity_mismatch_keep_source() {
    let dir = TestDir::new("temp-cleanup");
    let base = dir.path();
    let source = write_source(base, "source.pdf", b"data");

    let runner = FakeRunner::one(success_outcome());
    let mut svc = service(runner, base);
    svc.hooks.fail_file_unlink = true;
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    assert_eq!(
        outcome,
        PrintServiceOutcome::Submitted {
            job_id: Some(
                crate::print_service::PrintJobId::parse(b"request id is Test-1 (1 file(s))\n")
                    .unwrap()
            ),
            cleanup: PrintTempCleanup::Failed,
        }
    );
    let remaining = temp_dir_entries(base);
    let job_dir = remaining
        .iter()
        .find(|path| path.is_dir())
        .expect("left temp dir");
    assert!(job_dir.join("print.pdf").exists());
    assert_source_unchanged(&source, b"data");

    let runner = FakeRunner::one(success_outcome());
    let mut svc = service(runner, base);
    svc.hooks.fail_rmdir = true;
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    assert!(matches!(
        outcome,
        PrintServiceOutcome::Submitted {
            cleanup: PrintTempCleanup::Failed,
            ..
        }
    ));
    let dirs: Vec<_> = temp_dir_entries(base)
        .into_iter()
        .filter(|path| path.is_dir())
        .collect();
    assert!(
        dirs.iter()
            .any(|path| fs::read_dir(path).unwrap().next().is_none())
    );

    let runner = FakeRunner::one(success_outcome());
    let mut svc = service(runner, base);
    let moved_holder: Arc<Mutex<Option<(PathBuf, PathBuf)>>> = Arc::new(Mutex::new(None));
    let moved = Arc::clone(&moved_holder);
    svc.hooks.before_cleanup = Some(Box::new(move |path| {
        let original_path = path.to_path_buf();
        let moved_path = path.with_extension("moved");
        fs::rename(path, &moved_path).unwrap();
        fs::create_dir(path).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        *moved.lock().unwrap() = Some((original_path, moved_path));
    }));
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    assert!(matches!(
        outcome,
        PrintServiceOutcome::Submitted {
            cleanup: PrintTempCleanup::Failed,
            ..
        }
    ));
    let (original_path, moved_path) = moved_holder
        .lock()
        .unwrap()
        .clone()
        .expect("original and moved dirs");
    assert!(moved_path.exists());
    assert!(original_path.is_dir());
    assert_eq!(
        fs::metadata(&original_path).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert!(
        temp_dir_entries(base)
            .iter()
            .any(|path| path == &original_path)
    );
    assert_source_unchanged(&source, b"data");
}

#[test]
fn cancel_during_cleanup_does_not_change_submitted_outcome() {
    let dir = TestDir::new("temp-cleanup-cancel");
    let base = dir.path();
    let source = write_source(base, "source.pdf", b"data");
    let runner = FakeRunner::one(success_outcome());
    let mut svc = service(runner, base);
    let cancel = CancelFlag::new();
    svc.hooks.cancel_during_cleanup = Some(cancel.clone());
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    assert!(cancel.is_cancelled());
    assert!(matches!(
        outcome,
        PrintServiceOutcome::Submitted {
            cleanup: PrintTempCleanup::Cleaned,
            ..
        }
    ));
    assert_source_unchanged(&source, b"data");
}

struct ModeRunner {
    modes: Arc<Mutex<Option<(u32, u32)>>>,
}

impl LpCommandRunner for ModeRunner {
    fn run(&self, invocation: &LpInvocation, _cancel: &CancelFlag) -> LpRunOutcome {
        let file = fs::metadata(invocation.temp_pdf()).unwrap();
        let dir = fs::metadata(invocation.temp_pdf().parent().unwrap()).unwrap();
        *self.modes.lock().unwrap() = Some((
            file.permissions().mode() & 0o7777,
            dir.permissions().mode() & 0o7777,
        ));
        success_outcome()
    }
}

#[test]
fn umask_helper_creates_private_temp() {
    let Some(base) = std::env::var_os("NKO_PRINT_UMASK_BASE") else {
        return;
    };
    let source = PathBuf::from(std::env::var_os("NKO_PRINT_UMASK_SOURCE").expect("source env"));
    let modes = Arc::new(Mutex::new(None));
    let svc = LinuxLpPrintService::with_runner_and_temp_base(
        ModeRunner {
            modes: Arc::clone(&modes),
        },
        PathBuf::from(base),
    )
    .expect("base");
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    assert!(matches!(outcome, PrintServiceOutcome::Submitted { .. }));
    assert_eq!(*modes.lock().unwrap(), Some((0o600, 0o700)));
}

#[test]
fn fchmod_survives_restrictive_umask() {
    let dir = TestDir::new("temp-umask");
    let base = dir.path().join("base");
    fs::create_dir(&base).unwrap();
    fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).unwrap();
    let source = write_source(dir.path(), "source.pdf", b"data");
    let exe = std::env::current_exe().unwrap();
    let output = Command::new("/bin/sh")
        .arg("-c")
        .arg("umask 0777; exec \"$0\" --nocapture umask_helper_creates_private_temp")
        .arg(&exe)
        .env("NKO_PRINT_UMASK_BASE", &base)
        .env("NKO_PRINT_UMASK_SOURCE", &source)
        .output()
        .expect("run umask helper");
    assert!(
        output.status.success(),
        "umask helper failed: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    assert_source_unchanged(&source, b"data");
}

#[test]
fn temp_creation_failure_branches_clean_up_and_map() {
    let dir = TestDir::new("temp-create-failures");
    let base = dir.path();
    let source = write_source(base, "source.pdf", b"data");
    for (hook, reason) in [
        ("dir_fchmod", PrintServiceFailure::TempUnavailable),
        ("file_open", PrintServiceFailure::TempWriteFailed),
        ("file_fchmod", PrintServiceFailure::TempWriteFailed),
    ] {
        let runner = FakeRunner::one(success_outcome());
        let mut svc = service(runner.clone(), base);
        match hook {
            "dir_fchmod" => svc.hooks.fail_dir_fchmod = true,
            "file_open" => svc.hooks.fail_file_open = true,
            "file_fchmod" => svc.hooks.fail_file_fchmod = true,
            _ => unreachable!(),
        }
        let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
        let (actual, cleanup) = failed_copy(outcome);
        assert_eq!(actual, reason);
        assert_eq!(cleanup, PrintTempCleanup::Cleaned);
        assert!(runner.calls().is_empty());
        assert_source_unchanged(&source, b"data");
        assert!(temp_dir_entries(base).iter().all(|path| path == &source));
    }
}

#[test]
fn collision_exhaustion_returns_temp_unavailable() {
    let dir = TestDir::new("temp-collision-exhausted");
    let base = dir.path();
    let source = write_source(base, "source.pdf", b"data");
    let forced = base.join("always-collides");
    fs::create_dir(&forced).unwrap();
    fs::set_permissions(&forced, fs::Permissions::from_mode(0o700)).unwrap();
    let runner = FakeRunner::one(success_outcome());
    let mut svc = service(runner.clone(), base);
    svc.hooks.force_temp_name = Some("always-collides".to_owned());
    svc.hooks.collide_all_attempts = true;
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    let (reason, cleanup) = failed_copy(outcome);
    assert_eq!(reason, PrintServiceFailure::TempUnavailable);
    assert_eq!(cleanup, PrintTempCleanup::NotNeeded);
    assert!(runner.calls().is_empty());
    assert!(forced.exists());
    assert_source_unchanged(&source, b"data");
}

#[test]
fn early_dir_open_and_fstat_failures_leave_created_path() {
    for hook in ["open", "fstat"] {
        let dir = TestDir::new("temp-early-failure");
        let base = dir.path();
        let source = write_source(base, "source.pdf", b"data");
        let runner = FakeRunner::one(success_outcome());
        let mut svc = service(runner.clone(), base);
        match hook {
            "open" => svc.hooks.fail_dir_open = true,
            "fstat" => svc.hooks.fail_dir_fstat = true,
            _ => unreachable!(),
        }
        let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
        let (reason, cleanup) = failed_copy(outcome);
        assert_eq!(reason, PrintServiceFailure::TempUnavailable);
        assert_eq!(cleanup, PrintTempCleanup::Failed);
        assert!(runner.calls().is_empty());
        assert_source_unchanged(&source, b"data");
        let dirs: Vec<_> = temp_dir_entries(base)
            .into_iter()
            .filter(|path| path.is_dir())
            .collect();
        assert_eq!(dirs.len(), 1, "early failure must leave created path");
    }
}

#[test]
fn early_replacement_race_leaves_replacement_untouched() {
    let dir = TestDir::new("temp-early-replacement");
    let base = dir.path();
    let source = write_source(base, "source.pdf", b"data");
    let runner = FakeRunner::one(success_outcome());
    let mut svc = service(runner.clone(), base);
    svc.hooks.fail_dir_fchmod = true;
    let paths: Arc<Mutex<Option<(PathBuf, PathBuf)>>> = Arc::new(Mutex::new(None));
    let captured = Arc::clone(&paths);
    svc.hooks.before_cleanup = Some(Box::new(move |path| {
        let original = path.to_path_buf();
        let moved = path.with_extension("moved");
        fs::rename(path, &moved).unwrap();
        fs::create_dir(path).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
        *captured.lock().unwrap() = Some((original, moved));
    }));
    let outcome = svc.print_pdf(&request(&source), &CancelFlag::new());
    let (reason, cleanup) = failed_copy(outcome);
    assert_eq!(reason, PrintServiceFailure::TempUnavailable);
    assert_eq!(cleanup, PrintTempCleanup::Failed);
    assert!(runner.calls().is_empty());
    let (replacement, moved) = paths.lock().unwrap().clone().expect("paths");
    assert!(replacement.is_dir());
    assert_eq!(
        fs::metadata(&replacement).unwrap().permissions().mode() & 0o7777,
        0o700
    );
    assert!(moved.is_dir());
    assert_source_unchanged(&source, b"data");
}
