//! TeX project confirm guard invalidation tests plus member flow order,
//! truncation, error-visibility and defensive-safeguard probes.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::note::note_file_lease::FileWorkerLease;
use crate::note::save_copy::SaveCopyPhase;
use crate::note::tex_project::{
    PreparedTexProject, PreparedTexProjectMember, TexProjectBaseline, TexProjectBaselineView,
    TexProjectMainBinding, TexProjectMemberOrigin, TexProjectMemberPhase, TexProjectRow,
};
use crate::note::tex_project_view::member_error_line;
use crate::note::{NoteFilePorts, NoteSeed, SavePhase, TrashReservation};
use crate::route::HOME_ROUTE_ID;
use nekooffice_docs::{OpenId, Page, Revision};
use nekooffice_platform::tex_project::{
    TexProjectEntryKind, TexProjectRelativePath, TexProjectRootIdentity, TexProjectRootPath,
};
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
        nekooffice_platform::tex_project::TexProjectRootPath::new("/tmp/nko-guard-root").unwrap(),
        nekooffice_platform::tex_project::TexProjectRootIdentity::new(1, 2, 3, 0o40700),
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

thread_local! {
    static MEMBER_BINDING: std::cell::RefCell<Option<TexProjectMainBinding>> =
        const { std::cell::RefCell::new(None) };
}

fn member_binding() -> TexProjectMainBinding {
    MEMBER_BINDING.with(|slot| {
        if let Some(cached) = slot.borrow().as_ref() {
            return cached.clone();
        }
        let created = prepared().into_parts().2;
        *slot.borrow_mut() = Some(created.clone());
        created
    })
}

fn member_target() -> SelectedFileTarget {
    SelectedFileTarget::new_tex("/tmp/nko-member-flow-guard/chapters/ch1.tex".to_owned()).unwrap()
}

fn member_binding_with(target: SelectedFileTarget) -> TexProjectMainBinding {
    TexProjectMainBinding::new(target, member_binding().baseline().clone())
}

fn member_baseline(truncated: bool) -> (TexProjectBaselineView, TexProjectRelativePath) {
    let relative = TexProjectRelativePath::new_tex("chapters/ch1.tex").unwrap();
    let rows = vec![TexProjectRow::new(
        0,
        "ch1.tex".to_owned(),
        TexProjectEntryKind::RegularFile,
        false,
        Some(relative.clone()),
    )];
    let baseline = TexProjectBaseline::new(
        rows,
        "main.tex".to_owned(),
        "main.tex".to_owned(),
        truncated,
        TexProjectRootPath::new("/tmp/nko-member-flow-guard").unwrap(),
        TexProjectRootIdentity::new(1, 2, 3, 0o40700),
    );
    (TexProjectBaselineView::new(baseline), relative)
}

fn open_member_project(
    note: &NoteUi,
    truncated: bool,
) -> (OpenId, TexProjectBaselineView, TexProjectRelativePath) {
    let (project, relative) = member_baseline(truncated);
    let open = note
        .session
        .with(|session| {
            session.open_tex_project(
                project.clone(),
                TexSource::from_bytes(b"body").unwrap(),
                member_binding(),
            )
        })
        .expect("open project");
    note.sync();
    (open, project, relative)
}

fn arm_member_ticket(
    note: &NoteUi,
    open: OpenId,
    project: &TexProjectBaselineView,
    relative: &TexProjectRelativePath,
    ticket: u64,
) -> CancelFlag {
    let cancel = CancelFlag::new();
    note.tex_project_member.with(|ui| {
        ui.cancel.with(|slot| *slot = Some(cancel.clone()));
        ui.origin.with(|slot| {
            *slot = Some(TexProjectMemberOrigin::new(
                open,
                project.clone(),
                relative.clone(),
                ticket,
            ))
        });
        ui.status.set(Some(
            nekooffice_localization::MessageId::TexProjectMemberReading,
        ));
        ui.error.set(None);
        ui.phase.set(TexProjectMemberPhase::Reading);
    });
    cancel
}

fn member_phase(note: &NoteUi) -> TexProjectMemberPhase {
    note.tex_project_member.with(|ui| ui.phase.get_untracked())
}

fn member_error(note: &NoteUi) -> Option<nekooffice_localization::MessageId> {
    note.tex_project_member.with(|ui| ui.error.get_untracked())
}

fn member_origin_open(note: &NoteUi) -> Option<OpenId> {
    note.tex_project_member
        .with(|ui| ui.origin.with(|slot| slot.as_ref().map(|o| o.open())))
}

fn member_cancel_slot_empty(note: &NoteUi) -> bool {
    note.tex_project_member
        .with(|ui| ui.cancel.with(|slot| slot.is_none()))
}

fn member_panic_orders_and_safeguards() -> bool {
    use nekooffice_localization::MessageId as M;
    // Guard first, then panic finish: blocker forces StateChanged; stale finish
    // only bumps UI epoch.
    let note = base_note();
    let (open, project, relative) = open_member_project(&note, false);
    let cancel = arm_member_ticket(&note, open, &project, &relative, 1);
    note.file_lease_epoch.set(7);
    note.panel_open.set(true);
    note.guard_tex_project_member();
    let guard_first = cancel.is_cancelled()
        && member_phase(&note) == TexProjectMemberPhase::Result
        && member_error(&note) == Some(M::TexProjectMemberStateChanged)
        && member_origin_open(&note) == Some(open)
        && note.file_lease_epoch.get_untracked() == 8;
    note.finish_tex_project_member_read(1, Err(()));
    let guard_first = guard_first
        && member_phase(&note) == TexProjectMemberPhase::Result
        && member_error(&note) == Some(M::TexProjectMemberStateChanged)
        && member_origin_open(&note) == Some(open)
        && note.file_lease_epoch.get_untracked() == 9
        && note.session.with(|s| s.tex_tabs.len() == 1);
    // Finish first while blocker pending: must converge to StateChanged, not
    // NoteDiskWorkerPanic, and the later guard must not change it.
    let note = base_note();
    let (open, project, relative) = open_member_project(&note, false);
    let cancel = arm_member_ticket(&note, open, &project, &relative, 1);
    note.panel_open.set(true);
    note.finish_tex_project_member_read(1, Err(()));
    let finish_first = cancel.is_cancelled()
        && member_phase(&note) == TexProjectMemberPhase::Result
        && member_error(&note) == Some(M::TexProjectMemberStateChanged)
        && member_origin_open(&note) == Some(open)
        && note.session.with(|s| s.tex_tabs.len() == 1);
    note.guard_tex_project_member();
    let finish_first = finish_first
        && member_phase(&note) == TexProjectMemberPhase::Result
        && member_error(&note) == Some(M::TexProjectMemberStateChanged);
    // No blocker, panic finish before guard: valid panic reaches
    // NoteDiskWorkerPanic and the later guard leaves the Result untouched.
    let note = base_note();
    let (open, project, relative) = open_member_project(&note, false);
    let _cancel = arm_member_ticket(&note, open, &project, &relative, 1);
    note.finish_tex_project_member_read(1, Err(()));
    let valid_panic = member_phase(&note) == TexProjectMemberPhase::Result
        && member_error(&note) == Some(M::NoteDiskWorkerPanic)
        && member_origin_open(&note) == Some(open)
        && note.file_lease_epoch.get_untracked() == 1;
    note.guard_tex_project_member();
    let valid_panic = valid_panic
        && member_phase(&note) == TexProjectMemberPhase::Result
        && member_error(&note) == Some(M::NoteDiskWorkerPanic);
    // Guard cleared before panic finish: stale no-op except UI epoch bump.
    let note = base_note();
    let (open, project, relative) = open_member_project(&note, false);
    let _cancel = arm_member_ticket(&note, open, &project, &relative, 1);
    note.panel_open.set(true);
    note.guard_tex_project_member();
    let epoch_before = note.file_lease_epoch.get_untracked();
    note.finish_tex_project_member_read(1, Err(()));
    let stale_panic = member_phase(&note) == TexProjectMemberPhase::Result
        && member_error(&note) == Some(M::TexProjectMemberStateChanged)
        && member_origin_open(&note) == Some(open)
        && note.file_lease_epoch.get_untracked() == epoch_before.wrapping_add(1)
        && note.session.with(|s| s.tex_tabs.len() == 1);
    guard_first && finish_first && valid_panic && stale_panic
}

fn member_truncated_and_origin_none_safeguards() -> bool {
    use nekooffice_localization::MessageId as M;
    let note = base_note();
    let (open, project, relative) = open_member_project(&note, true);
    let ticket = note.open_ticket.get_untracked();
    let epoch = note.file_lease_epoch.get_untracked();
    let doc = note.session.with(|s| s.next_document_seq);
    note.activate_tex_project_member_row(open, project, relative);
    let truncated_blocked = member_phase(&note) == TexProjectMemberPhase::Idle
        && note.open_ticket.get_untracked() == ticket
        && note.file_lease_epoch.get_untracked() == epoch
        && !note.file_lease_busy_untracked()
        && note
            .session
            .with(|s| s.tex_tabs.len() == 1 && s.next_document_seq == doc);

    // Reading with no origin must cancel the worker flag and bump UI epoch.
    let note = base_note();
    let cancel = CancelFlag::new();
    note.file_lease_epoch.set(7);
    note.tex_project_member.with(|ui| {
        ui.cancel.with(|slot| *slot = Some(cancel.clone()));
        ui.origin.with(|slot| *slot = None);
        ui.status.set(Some(M::TexProjectMemberReading));
        ui.error.set(None);
        ui.phase.set(TexProjectMemberPhase::Reading);
    });
    note.guard_tex_project_member();
    let origin_none_reading = cancel.is_cancelled()
        && member_phase(&note) == TexProjectMemberPhase::Idle
        && member_error(&note).is_none()
        && member_origin_open(&note).is_none()
        && member_cancel_slot_empty(&note)
        && note.file_lease_epoch.get_untracked() == 8;

    // Orphan Result (origin cleared) is also cleared by the guard.
    let note = base_note();
    note.tex_project_member.with(|ui| {
        ui.origin.with(|slot| *slot = None);
        ui.status.set(None);
        ui.error.set(Some(M::TexProjectMemberChanged));
        ui.phase.set(TexProjectMemberPhase::Result);
    });
    note.guard_tex_project_member();
    let orphan_result = member_phase(&note) == TexProjectMemberPhase::Idle
        && member_error(&note).is_none()
        && member_origin_open(&note).is_none();
    truncated_blocked && origin_none_reading && orphan_result
}

fn member_prepared_baseline_arc_mismatch_fails() -> bool {
    use nekooffice_localization::MessageId as M;
    let note = base_note();
    let (open, project, relative) = open_member_project(&note, false);
    let _cancel = arm_member_ticket(&note, open, &project, &relative, 1);
    let (fresh, _) = member_baseline(false);
    let prepared = PreparedTexProjectMember::new(
        fresh,
        "ch1.tex".to_owned(),
        TexSource::from_bytes(b"member").unwrap(),
        member_binding_with(member_target()),
    );
    note.finish_tex_project_member_read(1, Ok((1, Ok(prepared))));
    member_phase(&note) == TexProjectMemberPhase::Result
        && member_error(&note) == Some(M::TexProjectMemberStateChanged)
        && member_origin_open(&note) == Some(open)
        && note.session.with(|s| s.tex_tabs.len() == 1)
        && note.file_lease_epoch.get_untracked() == 1
}

fn member_sequence_exhausted_finish_reports_exhausted() -> bool {
    use nekooffice_localization::MessageId as M;
    let note = base_note();
    let (open, project, relative) = open_member_project(&note, false);
    let _cancel = arm_member_ticket(&note, open, &project, &relative, 1);
    note.session.with(|s| s.next_document_seq = u64::MAX);
    let prepared = PreparedTexProjectMember::new(
        project.clone(),
        "ch1.tex".to_owned(),
        TexSource::from_bytes(b"member").unwrap(),
        member_binding_with(member_target()),
    );
    note.finish_tex_project_member_read(1, Ok((1, Ok(prepared))));
    member_phase(&note) == TexProjectMemberPhase::Result
        && member_error(&note) == Some(M::TexOpenExhausted)
        && member_origin_open(&note) == Some(open)
        && note
            .session
            .with(|s| s.tex_tabs.len() == 1 && s.next_document_seq == u64::MAX)
        && note.file_lease_epoch.get_untracked() == 1
}

fn member_old_finish_orders_with_real_lease() -> bool {
    use nekooffice_localization::MessageId as M;
    // Order 1: old finish arrives after guard clear and before new Reading;
    // new Reading then acquires a real lease and stays intact.
    let note = base_note();
    let (open, project, relative) = open_member_project(&note, false);
    let old_cancel = arm_member_ticket(&note, open, &project, &relative, 1);
    note.panel_open.set(true);
    note.guard_tex_project_member();
    note.panel_open.set(false);
    note.finish_tex_project_member_read(1, Err(()));
    let before = old_cancel.is_cancelled()
        && member_phase(&note) == TexProjectMemberPhase::Result
        && member_error(&note) == Some(M::TexProjectMemberStateChanged);
    let lease = FileWorkerLease::acquire(note.file_lease.get()).expect("new worker lease");
    let new_cancel = arm_member_ticket(&note, open, &project, &relative, 2);
    let new_reading_intact = member_phase(&note) == TexProjectMemberPhase::Reading
        && member_error(&note).is_none()
        && note.tex_project_member.with(|ui| {
            ui.origin
                .with(|slot| slot.as_ref().is_some_and(|o| o.ticket() == 2))
        })
        && !new_cancel.is_cancelled()
        && note.file_lease_busy_untracked();
    drop(lease);
    let released = !note.file_lease_busy_untracked();

    // Order 2: old finish arrives after new Reading is armed while the new
    // worker's real lease is held; it is a UI epoch-only no-op.
    let note = base_note();
    let (open, project, relative) = open_member_project(&note, false);
    let _old_cancel = arm_member_ticket(&note, open, &project, &relative, 1);
    note.panel_open.set(true);
    note.guard_tex_project_member();
    note.panel_open.set(false);
    let lease = FileWorkerLease::acquire(note.file_lease.get()).expect("new worker lease");
    let new_cancel = arm_member_ticket(&note, open, &project, &relative, 2);
    let epoch_before = note.file_lease_epoch.get_untracked();
    note.finish_tex_project_member_read(1, Err(()));
    let after = member_phase(&note) == TexProjectMemberPhase::Reading
        && member_error(&note).is_none()
        && note.tex_project_member.with(|ui| {
            ui.origin
                .with(|slot| slot.as_ref().is_some_and(|o| o.ticket() == 2))
        })
        && !new_cancel.is_cancelled()
        && note.file_lease_busy_untracked()
        && note.file_lease_epoch.get_untracked() == epoch_before.wrapping_add(1);
    drop(lease);
    before && new_reading_intact && released && after && !note.file_lease_busy_untracked()
}

#[component]
fn MemberOrderProbe() -> impl IntoElement {
    let mut failed = String::new();
    let checks = [
        ("panic_orders", member_panic_orders_and_safeguards()),
        (
            "truncated_origin_none",
            member_truncated_and_origin_none_safeguards(),
        ),
        (
            "arc_mismatch",
            member_prepared_baseline_arc_mismatch_fails(),
        ),
        (
            "sequence_exhausted",
            member_sequence_exhausted_finish_reports_exhausted(),
        ),
        (
            "old_finish_orders",
            member_old_finish_orders_with_real_lease(),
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
        .id("tex-project-member-order-probe")
        .title("TeX project member order probe")
        .content(move || text(summary.clone()).test_id("tex-project-member-order-probe"))
}

#[test]
fn member_flow_order_truncation_and_safeguard_probes() -> Result<(), String> {
    let config = nsh_engine::EngineConfig {
        viewport: nsh_engine::Size::new(nsh_engine::Points(960.0), nsh_engine::Points(640.0)),
        environment: nsh_engine::Environment {
            os: nsh_engine::Os::Linux,
            ..nsh_engine::Environment::default()
        },
        ..nsh_engine::EngineConfig::new(nsh_core::element::Root::of::<MemberOrderProbe>())
    };
    let mut app = nsh_testing::Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:tex-project-member-order-probe")?;
    let name = app
        .screen()
        .accessibility(Some("id:tex-project-member-order-probe"))?
        .expect("probe")
        .name;
    assert_eq!(name, "ok");
    Ok(())
}

#[component]
fn MemberErrorProbe() -> impl IntoElement {
    let ticket_note = base_note();
    let (ticket_open, ticket_project, ticket_relative) = open_member_project(&ticket_note, false);
    ticket_note.open_ticket.set(u64::MAX);
    ticket_note.activate_tex_project_member_row(ticket_open, ticket_project, ticket_relative);
    let lease_note = base_note();
    let (lease_open, lease_project, lease_relative) = open_member_project(&lease_note, false);
    lease_note
        .file_lease
        .with(|slot| slot.store(true, std::sync::atomic::Ordering::SeqCst));
    lease_note.activate_tex_project_member_row(lease_open, lease_project, lease_relative);
    lease_note
        .file_lease
        .with(|slot| slot.store(false, std::sync::atomic::Ordering::SeqCst));
    let scenario = signal(0u8);
    let switch = scenario;
    nsh_core::element::desktop::window()
        .id("tex-project-member-error-probe")
        .title("TeX project member error probe")
        .content(move || {
            view()
                .flex_col()
                .child(
                    nsh_base::button()
                        .test_id("member-error-switch")
                        .on_press(move || switch.set(1u8.wrapping_sub(switch.get_untracked())))
                        .child(text("switch")),
                )
                .child(when(
                    move || scenario.get() == 0,
                    move || member_error_line(ticket_note, ticket_open),
                ))
                .child(when(
                    move || scenario.get() == 1,
                    move || member_error_line(lease_note, lease_open),
                ))
        })
}

#[test]
fn member_overflow_and_lease_busy_errors_render_in_panel() -> Result<(), String> {
    let config = nsh_engine::EngineConfig {
        viewport: nsh_engine::Size::new(nsh_engine::Points(960.0), nsh_engine::Points(640.0)),
        environment: nsh_engine::Environment {
            os: nsh_engine::Os::Linux,
            ..nsh_engine::Environment::default()
        },
        ..nsh_engine::EngineConfig::new(nsh_core::element::Root::of::<MemberErrorProbe>())
    };
    let mut app = nsh_testing::Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:tex-project-member-error")?;
    let name = |app: &nsh_testing::Headless| -> Result<String, String> {
        Ok(app
            .screen()
            .accessibility(Some("id:tex-project-member-error"))?
            .expect("error line")
            .name)
    };
    assert_eq!(
        name(&app)?,
        "The in-memory open sequence is exhausted; no tab was opened."
    );
    app.press("id:member-error-switch")?;
    app.wait_for("id:tex-project-member-error")?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        if name(&app)? == "Another file operation is still finishing; no tab was opened." {
            break;
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!("lease busy copy did not render: {}", name(&app)?));
        }
        app.next_change(std::time::Duration::from_millis(20))?;
    }
    Ok(())
}
