use super::*;

use std::time::Duration;

use nekooffice_platform::existing_file_replace::{
    ExistingFileReplaceOutcome, ExistingFileReplacePort, ExistingFileReplaceRequest,
};
use nekooffice_platform::{CancelFlag, LinuxExistingFilePort, LinuxExistingFileReplacePort};

const SAVED_OVERWRITE: &str = "Saved to the file.";
const DIRTY_SAVED: &str = "Unsaved changes — not saved to file.";
const STILL_DIRTY_MSG: &str = "Saved the captured version; newer edits are still unsaved.";
const CANCELLED: &str = "Save cancelled; nothing was overwritten.";
const UNKNOWN: &str = "The save could not be confirmed; the file may or may not have been replaced. Saving and closing are blocked because the result is unknown.";
const RECONCILING: &str = "Save result unconfirmed — saving and closing are blocked.";
const CLOSE_RECONCILE: &str = "Close cannot complete because a previous save result could not be confirmed; nothing was discarded.";

struct CancelReplace {
    inner: LinuxExistingFileReplacePort,
}

impl ExistingFileReplacePort for CancelReplace {
    fn replace_existing(
        &self,
        request: &ExistingFileReplaceRequest,
        cancel: &CancelFlag,
    ) -> ExistingFileReplaceOutcome {
        cancel.cancel();
        self.inner.replace_existing(request, cancel)
    }
}

struct UnknownReplace;

impl ExistingFileReplacePort for UnknownReplace {
    fn replace_existing(
        &self,
        _request: &ExistingFileReplaceRequest,
        _cancel: &CancelFlag,
    ) -> ExistingFileReplaceOutcome {
        ExistingFileReplaceOutcome::Unknown
    }
}

struct PanicReplace;

impl ExistingFileReplacePort for PanicReplace {
    fn replace_existing(
        &self,
        _request: &ExistingFileReplaceRequest,
        _cancel: &CancelFlag,
    ) -> ExistingFileReplaceOutcome {
        panic!("scripted project replace panic");
    }
}

struct GatedReplace {
    gate: Arc<Gate>,
    inner: LinuxExistingFileReplacePort,
}

impl ExistingFileReplacePort for GatedReplace {
    fn replace_existing(
        &self,
        request: &ExistingFileReplaceRequest,
        cancel: &CancelFlag,
    ) -> ExistingFileReplaceOutcome {
        self.gate.enter_and_wait();
        self.inner.replace_existing(request, cancel)
    }
}

#[test]
fn cancel_replace_reports_cancelled_and_keeps_dirty() -> Result<(), String> {
    let fixture = project("cancel-replace", "main.tex", b"body");
    let main = fixture.path("main.tex");
    let mut app = start_with_ports(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
        Arc::new(LinuxExistingFilePort::new()),
        Arc::new(CancelReplace {
            inner: LinuxExistingFileReplacePort::new(),
        }),
    )?;
    open_project(&mut app, &fixture)?;
    paste_tex(&mut app, "edit")?;
    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-error", CANCELLED)?;
    assert_eq!(fs::read(&main).unwrap(), b"body");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert!(!present(&app, "id:tex-save-status")?);
    assert!(app.screen().enabled("id:tex-save")?);
    Ok(())
}

#[test]
fn unknown_and_panic_replace_report_unknown_and_lock_reconcile() -> Result<(), String> {
    for panic in [false, true] {
        let fixture = project(
            if panic {
                "panic-replace"
            } else {
                "unknown-replace"
            },
            "main.tex",
            b"body",
        );
        let main = fixture.path("main.tex");
        let replace: Arc<dyn ExistingFileReplacePort> = if panic {
            Arc::new(PanicReplace)
        } else {
            Arc::new(UnknownReplace)
        };
        let mut app = start_with_ports(
            "en",
            960.0,
            640.0,
            Arc::new(LinuxTexProjectPort::new()),
            None,
            Arc::new(LinuxExistingFilePort::new()),
            replace,
        )?;
        open_project(&mut app, &fixture)?;
        paste_tex(&mut app, "edit")?;
        app.press("id:tex-save")?;
        wait_text(&mut app, "id:tex-save-error", UNKNOWN)?;
        assert_eq!(fs::read(&main).unwrap(), b"body");
        assert_eq!(text(&app, "id:tex-dirty-status"), RECONCILING);
        assert!(!app.screen().enabled("id:tex-save")?);
        assert!(!present(&app, "id:tex-save-reason")?);
        assert!(!present(&app, "id:tex-save-status")?);
        app.press("id:note-tab-close-1")?;
        assert!(!present(&app, "id:note-close-prompt")?);
        wait_text(&mut app, "id:note-close-blocked", CLOSE_RECONCILE)?;
        assert!(present(&app, "id:note-tab-1")?);
    }
    Ok(())
}

#[test]
fn edit_during_gated_replace_reports_still_dirty_and_adopts_baseline() -> Result<(), String> {
    let fixture = project("gated-replace", "main.tex", b"body");
    let main = fixture.path("main.tex");
    let gate = Arc::new(Gate::new());
    let mut app = start_with_ports(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
        Arc::new(LinuxExistingFilePort::new()),
        Arc::new(GatedReplace {
            gate: gate.clone(),
            inner: LinuxExistingFileReplacePort::new(),
        }),
    )?;
    open_project(&mut app, &fixture)?;
    paste_tex(&mut app, "A")?;
    app.press("id:tex-save")?;
    app.wait_for("id:tex-save-running")?;
    gate.wait_entered();
    paste_tex(&mut app, "B")?;
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    gate.release();
    wait_text(&mut app, "id:tex-save-status", STILL_DIRTY_MSG)?;
    assert_eq!(fs::read(&main).unwrap(), b"bodyA");
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex •");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY_SAVED);
    assert!(app.screen().enabled("id:tex-save")?);

    app.press("id:tex-save")?;
    wait_text(&mut app, "id:tex-save-status", SAVED_OVERWRITE)?;
    assert_eq!(fs::read(&main).unwrap(), b"bodyAB");
    assert_eq!(text(&app, "id:note-tab-1"), "#1 main.tex");
    assert_eq!(
        text(&app, "id:tex-dirty-status"),
        "No unsaved changes (saved to file)."
    );
    Ok(())
}

#[test]
fn confirm_cancel_navigation_and_panel_leave_no_binding() -> Result<(), String> {
    let fixture = project("confirm-invalidation", "main.tex", b"body");
    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_to_confirm(&mut app, &fixture)?;
    app.press("id:tex-project-cancel")?;
    wait_text(
        &mut app,
        "id:note-open-status",
        "Project open cancelled; no project tab was added.",
    )?;
    assert!(!present(&app, "id:tex-editor")?);
    assert!(!present(&app, "id:note-tab-1")?);

    open_to_confirm(&mut app, &fixture)?;
    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    assert!(!present(&app, "id:tex-project-confirm-panel")?);
    assert!(!present(&app, "id:tex-editor")?);
    assert!(!present(&app, "id:note-tab-1")?);

    let mut app = start(
        "en",
        960.0,
        640.0,
        Arc::new(LinuxTexProjectPort::new()),
        None,
    )?;
    open_to_confirm(&mut app, &fixture)?;
    app.press("id:command-templates")?;
    app.wait_for("id:page-templates")?;
    app.next_change(Duration::from_millis(20))?;
    assert!(!present(&app, "id:tex-project-confirm-panel")?);
    assert!(!present(&app, "id:tex-editor")?);
    assert!(!present(&app, "id:note-tab-1")?);
    Ok(())
}
