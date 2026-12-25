use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use nekooffice_platform::{
    CancelFlag, LinuxLpPrintService, LpCommandRunner, LpExitStatus, LpInvocation, LpRunOutcome,
    PrintServiceOutcome, PrintServicePort, PrintServiceRequest,
};

struct FakeRunner {
    calls: Arc<Mutex<Vec<LpInvocation>>>,
}

impl LpCommandRunner for FakeRunner {
    fn run(&self, invocation: &LpInvocation, _cancel: &CancelFlag) -> LpRunOutcome {
        self.calls.lock().unwrap().push(invocation.clone());
        LpRunOutcome::Exited {
            status: LpExitStatus::Exited(0),
            stdout: b"request id is Integration-1 (1 file(s))\n".to_vec(),
            stdout_truncated: false,
            stderr_truncated: false,
        }
    }
}

fn base() -> PathBuf {
    let target =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/target");
    let root = fs::canonicalize(&target)
        .unwrap_or(target)
        .join("nko-print-integration");
    fs::create_dir_all(&root).unwrap();
    let path = root.join(format!("run-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir(&path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    path
}

fn request(path: &Path) -> PrintServiceRequest {
    PrintServiceRequest::new(path.to_path_buf(), Some("Integration"), Some("Printer"))
        .expect("request")
}

#[test]
fn public_seam_submits_successfully_and_keeps_source() {
    let base = base();
    let source = base.join("source.pdf");
    fs::write(&source, b"public source").unwrap();
    fs::set_permissions(&source, fs::Permissions::from_mode(0o600)).unwrap();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let runner = FakeRunner {
        calls: Arc::clone(&calls),
    };
    let service = LinuxLpPrintService::with_runner_and_temp_base(runner, base.clone())
        .expect("injected base");
    let outcome = service.print_pdf(&request(&source), &CancelFlag::new());
    match outcome {
        PrintServiceOutcome::Submitted { job_id, .. } => {
            assert_eq!(job_id.unwrap().as_str(), "Integration-1");
        }
        other => panic!("unexpected {other:?}"),
    }
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].timeout(), nekooffice_platform::LP_SUBMIT_TIMEOUT);
    assert!(calls[0].temp_pdf().ends_with("print.pdf"));
    assert_eq!(fs::read(&source).unwrap(), b"public source");
    assert_eq!(
        fs::metadata(&source).unwrap().permissions().mode() & 0o7777,
        0o600
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn public_seam_rejects_invalid_injected_base() {
    let relative = PathBuf::from("relative-base");
    let error = LinuxLpPrintService::with_runner_and_temp_base(
        FakeRunner {
            calls: Arc::new(Mutex::new(Vec::new())),
        },
        relative,
    )
    .expect_err("relative base");
    assert_eq!(error, nekooffice_platform::TempBaseError::NotAbsolute);
}
