//! TeX project confirm guard invalidation tests.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::note::save_copy::SaveCopyPhase;
use crate::note::tex_project::{
    PreparedTexProject, TexProjectBaseline, TexProjectBaselineView, TexProjectMainBinding,
};
use crate::note::{NoteFilePorts, NoteSeed, SavePhase, TrashReservation};
use crate::route::HOME_ROUTE_ID;
use nekooffice_docs::{Page, Revision};
use nekooffice_platform::{
    CancelFlag, LinuxSelectedFilePort, SelectedFilePort, SelectedFileTarget,
    SelectedFileWriteRequest,
};
use nekooffice_tex::TexSource;

static NEXT: AtomicU64 = AtomicU64::new(1);

fn prepared() -> PreparedTexProject {
    let base = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/target")
        })
        .join("nko-tex-project-flow");
    fs::create_dir_all(&base).expect("binding dir");
    fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("binding mode");
    let path = base.join(format!(
        "main-{}-{}.tex",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let target = SelectedFileTarget::new_tex(path.as_os_str().to_os_string()).expect("target");
    let request =
        SelectedFileWriteRequest::new(target.clone(), b"body".to_vec(), 1).expect("request");
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
    let file_baseline = creation.created_baseline().cloned().expect("baseline");
    let _ = fs::remove_file(&path);
    let baseline = TexProjectBaselineView::new(TexProjectBaseline::new(
        Vec::new(),
        "main.tex".to_owned(),
        "main.tex".to_owned(),
        false,
    ));
    PreparedTexProject::new(
        baseline,
        TexSource::from_bytes(b"body").expect("source"),
        TexProjectMainBinding::new(target, file_baseline),
    )
}

fn base_note() -> NoteUi {
    NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        NoteFilePorts::new(
            crate::startup_migration::unavailable_selected_file_port(),
            crate::startup_migration::unavailable_existing_file_port(),
            crate::startup_migration::unavailable_selected_file_read_port(),
        ),
        signal(None),
        signal(HOME_ROUTE_ID),
    )
}

fn arm(note: &NoteUi) -> bool {
    note.open_pending.set(true);
    note.open_kind.set(Some(OpenKind::TexFolder));
    note.open_phase.set(OpenPhase::ConfirmProject);
    note.tex_project.with(|ui| ui.set_prepared(prepared()));
    note.sync();
    note.tex_project_confirm_visible()
}

fn verify_cleared(note: &NoteUi) -> bool {
    if note.tex_project_confirm_visible() {
        return false;
    }
    note.guard_tex_project_confirm();
    !note.tex_project.with(|ui| ui.has_prepared())
        && !note.open_pending.get_untracked()
        && note.open_phase.get_untracked() == OpenPhase::Idle
        && note.open_kind.get_untracked().is_none()
        && note.session.with(|session| {
            session
                .workspace
                .tabs()
                .iter()
                .all(|snapshot| snapshot.target.is_none())
        })
}

fn case(mutate: impl FnOnce(&NoteUi)) -> bool {
    let note = base_note();
    if !arm(&note) {
        return false;
    }
    mutate(&note);
    verify_cleared(&note)
}

fn case_with_tab(mutate: impl FnOnce(&NoteUi, nekooffice_docs::OpenId)) -> bool {
    let note = base_note();
    let Some(open) = note.session.with(|session| session.new_tex().ok()) else {
        return false;
    };
    if note
        .session
        .with(|session| session.show_page(Page::Home))
        .is_err()
    {
        return false;
    }
    note.sync();
    if !arm(&note) {
        return false;
    }
    mutate(&note, open);
    verify_cleared(&note)
}

#[component]
fn GuardProbe() -> impl IntoElement {
    let mut failed = String::new();
    let checks: [(&str, bool); 10] = [
        ("panel", case(|note| note.panel_open.set(true))),
        (
            "navigation",
            case(|note| {
                let _ = note
                    .session
                    .with(|session| session.show_page(Page::Templates));
                note.sync();
            }),
        ),
        (
            "save",
            case(|note| note.save_phase.set(SavePhase::WorkerRunning)),
        ),
        (
            "copy",
            case(|note| note.save_copy_phase.set(SaveCopyPhase::DialogPending)),
        ),
        (
            "history",
            case(|note| note.history_restore_pending.set(true)),
        ),
        (
            "rename_open",
            case_with_tab(|note, open| note.rename_open.set(Some(open))),
        ),
        (
            "rename_composing",
            case(|note| note.rename_composing.set(true)),
        ),
        ("trash_loading", case(|note| note.trash_loading.set(true))),
        ("trash_working", case(|note| note.trash_working.set(true))),
        (
            "trash_reservation",
            case_with_tab(|note, open| {
                note.trash_reservations.set(vec![TrashReservation {
                    open,
                    revision: Revision::default(),
                    generation: 0,
                    discard: false,
                    display_name: "main.tex".to_owned(),
                }]);
            }),
        ),
    ];
    for (label, ok) in checks {
        if !ok {
            failed.push_str(label);
            failed.push(',');
        }
    }
    let summary = if failed.is_empty() {
        "ok".to_owned()
    } else {
        failed
    };
    nsh_core::element::desktop::window()
        .id("tex-project-guard-probe")
        .title("TeX project guard probe")
        .content(move || text(summary.clone()).test_id("tex-project-guard-probe"))
}

#[test]
fn guard_clears_prepared_without_binding_for_all_invalidation_states() -> Result<(), String> {
    let config = nsh_engine::EngineConfig {
        viewport: nsh_engine::Size::new(nsh_engine::Points(960.0), nsh_engine::Points(640.0)),
        environment: nsh_engine::Environment {
            os: nsh_engine::Os::Linux,
            ..nsh_engine::Environment::default()
        },
        ..nsh_engine::EngineConfig::new(nsh_core::element::Root::of::<GuardProbe>())
    };
    let mut app = nsh_testing::Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:tex-project-guard-probe")?;
    let name = app
        .screen()
        .accessibility(Some("id:tex-project-guard-probe"))?
        .expect("probe")
        .name;
    assert_eq!(name, "ok");
    Ok(())
}
