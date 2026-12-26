//! TeX project member guard invalidation, epoch notification and stale
//! finish tests.
//!
//! Probe-only entry states (not reachable from an active TeX tab through the
//! production UI): panel/check-data-locations (Home-only), search/palette
//! (keyboard entries blocked while a TeX tab is active), rename/trash (no TeX
//! controls), new md/mdx/latex, open disk, open `.tex` picker and project
//! confirm (Home-only controls). Real reachable-entry coverage lives in
//! `tests/tex_project/member.rs`: command navigation, tab close buttons and
//! prompt Cancel/Discard, mod+s save shortcut, save-copy disabled, outline and
//! 420 layouts.

use nekooffice_docs::{OpenId, Page};
use nekooffice_localization::MessageId;
use nekooffice_platform::tex_project::{
    TexProjectEntryKind, TexProjectRelativePath, TexProjectRootIdentity, TexProjectRootPath,
};
use nekooffice_platform::{
    CancelFlag, LinuxSelectedFilePort, SelectedFilePort, SelectedFileTarget,
    SelectedFileWriteRequest,
};
use nekooffice_tex::TexSource;

use super::*;
use crate::note::note_file_lease::FileWorkerLease;
use crate::note::save_copy::SaveCopyPhase;
use crate::note::tex_project::{
    TexProjectBaseline, TexProjectBaselineView, TexProjectMainBinding, TexProjectMemberOrigin,
    TexProjectMemberPhase, TexProjectRow,
};
use crate::note::{NoteFilePorts, NoteSeed, SavePhase};
use crate::route::HOME_ROUTE_ID;

fn baseline() -> (TexProjectBaselineView, TexProjectRelativePath) {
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
        false,
        TexProjectRootPath::new("/tmp/nko-member-guard-root").unwrap(),
        TexProjectRootIdentity::new(1, 2, 3, 0o40700),
    );
    (TexProjectBaselineView::new(baseline), relative)
}

static NEXT_BINDING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

thread_local! {
    static CACHED_BINDING: std::cell::RefCell<Option<TexProjectMainBinding>> =
        const { std::cell::RefCell::new(None) };
}

fn binding() -> TexProjectMainBinding {
    CACHED_BINDING.with(|slot| {
        if let Some(cached) = slot.borrow().as_ref() {
            return cached.clone();
        }
        let created = create_binding();
        *slot.borrow_mut() = Some(created.clone());
        created
    })
}

fn create_binding() -> TexProjectMainBinding {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    let base = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/target")
        })
        .join("nko-tex-member-guard");
    fs::create_dir_all(&base).expect("binding dir");
    fs::set_permissions(&base, fs::Permissions::from_mode(0o700)).expect("mode");
    let path = base.join(format!(
        "main-{}-{}.tex",
        std::process::id(),
        NEXT_BINDING.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let target = SelectedFileTarget::new_tex(path.as_os_str().to_os_string()).expect("target");
    let request =
        SelectedFileWriteRequest::new(target.clone(), b"body".to_vec(), 1).expect("request");
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
    let baseline = creation.created_baseline().cloned().expect("baseline");
    let _ = fs::remove_file(&path);
    TexProjectMainBinding::new(target, baseline)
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

fn open_project(note: &NoteUi) -> (OpenId, TexProjectBaselineView, TexProjectRelativePath) {
    let (project, relative) = baseline();
    let open = note
        .session
        .with(|session| {
            session.open_tex_project(
                project.clone(),
                TexSource::from_bytes(b"body").unwrap(),
                binding(),
            )
        })
        .expect("open project");
    note.sync();
    (open, project, relative)
}

fn arm(
    note: &NoteUi,
    open: OpenId,
    project: &TexProjectBaselineView,
    relative: &TexProjectRelativePath,
) -> CancelFlag {
    let cancel = CancelFlag::new();
    note.file_lease_epoch.set(7);
    note.tex_project_member.with(|ui| {
        ui.cancel.with(|slot| *slot = Some(cancel.clone()));
        ui.origin.with(|slot| {
            *slot = Some(TexProjectMemberOrigin::new(
                open,
                project.clone(),
                relative.clone(),
                1,
            ))
        });
        ui.status.set(Some(MessageId::TexProjectMemberReading));
        ui.error.set(None);
        ui.phase.set(TexProjectMemberPhase::Reading);
    });
    cancel
}

fn check_cancelled_result(note: &NoteUi, cancel: &CancelFlag) -> bool {
    if !cancel.is_cancelled() {
        return false;
    }
    note.tex_project_member.with(|ui| {
        ui.phase.get_untracked() == TexProjectMemberPhase::Result
            && ui.status.get_untracked().is_none()
            && ui.error.get_untracked() == Some(MessageId::TexProjectMemberStateChanged)
            && ui.origin.with(|slot| slot.is_some())
            && ui.cancel.with(|slot| slot.is_none())
    }) && note.file_lease_epoch.get_untracked() == 8
}

fn check_silent_idle(note: &NoteUi, cancel: &CancelFlag) -> bool {
    if !cancel.is_cancelled() {
        return false;
    }
    note.tex_project_member.with(|ui| {
        ui.phase.get_untracked() == TexProjectMemberPhase::Idle
            && ui.status.get_untracked().is_none()
            && ui.error.get_untracked().is_none()
            && ui.origin.with(|slot| slot.is_none())
            && ui.cancel.with(|slot| slot.is_none())
    }) && note.file_lease_epoch.get_untracked() == 8
}

fn visible_case(mutate: impl FnOnce(&NoteUi, OpenId)) -> bool {
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    let cancel = arm(&note, open, &project, &relative);
    mutate(&note, open);
    note.guard_tex_project_member();
    check_cancelled_result(&note, &cancel)
}

fn silent_case(mutate: impl FnOnce(&NoteUi, OpenId)) -> bool {
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    let cancel = arm(&note, open, &project, &relative);
    mutate(&note, open);
    note.guard_tex_project_member();
    check_silent_idle(&note, &cancel)
}

fn keep_reading_case(mutate: impl FnOnce(&NoteUi, OpenId)) -> bool {
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    let cancel = arm(&note, open, &project, &relative);
    mutate(&note, open);
    note.guard_tex_project_member();
    !cancel.is_cancelled()
        && note.tex_project_member.with(|ui| {
            ui.phase.get_untracked() == TexProjectMemberPhase::Reading
                && ui.status.get_untracked() == Some(MessageId::TexProjectMemberReading)
        })
        && note.file_lease_epoch.get_untracked() == 7
}

fn stale_finish_is_noop_after_guard_clear() -> bool {
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    let cancel = arm(&note, open, &project, &relative);
    note.panel_open.set(true);
    note.guard_tex_project_member();
    if !check_cancelled_result(&note, &cancel) {
        return false;
    }
    let before_phase = note.tex_project_member.with(|ui| ui.phase.get_untracked());
    let before_error = note.tex_project_member.with(|ui| ui.error.get_untracked());
    let before_origin = note.tex_project_member.with(|ui| {
        ui.origin
            .with(|slot| slot.as_ref().map(|origin| origin.open()))
    });
    let before_epoch = note.file_lease_epoch.get_untracked();
    note.finish_tex_project_member_read(
        1,
        Ok((
            1,
            Err(super::super::tex_project::MemberWorkerFailure::Changed),
        )),
    );
    let after_phase = note.tex_project_member.with(|ui| ui.phase.get_untracked());
    let after_error = note.tex_project_member.with(|ui| ui.error.get_untracked());
    let after_origin = note.tex_project_member.with(|ui| {
        ui.origin
            .with(|slot| slot.as_ref().map(|origin| origin.open()))
    });
    let after_epoch = note.file_lease_epoch.get_untracked();
    if !(before_phase == after_phase
        && before_error == after_error
        && before_origin == after_origin
        && after_epoch == before_epoch.wrapping_add(1))
    {
        eprintln!(
            "stale finish mismatch phase {before_phase:?}->{after_phase:?} err {before_error:?}->{after_error:?} origin {before_origin:?}->{after_origin:?} epoch {before_epoch}->{after_epoch}"
        );
        return false;
    }
    true
}

fn stale_ticket_finish_is_noop() -> bool {
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    let cancel = arm(&note, open, &project, &relative);
    note.finish_tex_project_member_read(
        2,
        Ok((
            2,
            Err(super::super::tex_project::MemberWorkerFailure::Changed),
        )),
    );
    !cancel.is_cancelled()
        && note.tex_project_member.with(|ui| {
            ui.phase.get_untracked() == TexProjectMemberPhase::Reading
                && ui.status.get_untracked() == Some(MessageId::TexProjectMemberReading)
                && ui.error.get_untracked().is_none()
                && ui
                    .origin
                    .with(|slot| slot.as_ref().is_some_and(|o| o.ticket() == 1))
        })
        && note.file_lease_epoch.get_untracked() == 8
}

fn result_origin_scoping() -> bool {
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    let _ = arm(&note, open, &project, &relative);
    note.tex_project_member.with(|ui| {
        ui.cancel.with(|slot| *slot = None);
        ui.phase.set(TexProjectMemberPhase::Result);
        ui.status.set(None);
        ui.error.set(Some(MessageId::TexProjectMemberChanged));
    });
    let other = note.session.with(|session| session.new_tex().ok());
    if other.is_none() {
        return false;
    }
    note.guard_tex_project_member();
    note.tex_project_member.with(|ui| {
        ui.phase.get_untracked() == TexProjectMemberPhase::Idle
            && ui.error.get_untracked().is_none()
            && ui.origin.with(|slot| slot.is_none())
    })
}

fn member_target() -> SelectedFileTarget {
    SelectedFileTarget::new_tex("/tmp/nko-member-guard-root/chapters/ch1.tex".to_owned()).unwrap()
}

fn member_binding_with(target: SelectedFileTarget) -> TexProjectMainBinding {
    let base = binding();
    TexProjectMainBinding::new(target, base.baseline().clone())
}

fn lease_busy_activation_records_reachable_error() -> bool {
    use std::sync::atomic::Ordering;
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    note.file_lease
        .with(|slot| slot.store(true, Ordering::SeqCst));
    let ticket_before = note.open_ticket.get_untracked();
    let epoch_before = note.file_lease_epoch.get_untracked();
    note.activate_tex_project_member_row(open, project.clone(), relative);
    let ok = note.tex_project_member.with(|ui| {
        ui.phase.get_untracked() == TexProjectMemberPhase::Result
            && ui.error.get_untracked() == Some(MessageId::NoteDiskBusy)
            && ui.status.get_untracked().is_none()
            && ui
                .origin
                .with(|slot| slot.as_ref().is_some_and(|origin| origin.open() == open))
    }) && note.open_ticket.get_untracked() == ticket_before
        && note.file_lease_epoch.get_untracked() == epoch_before
        && note.session.with(|session| session.tex_tabs.len() == 1)
        && note.file_lease_busy();
    note.file_lease
        .with(|slot| slot.store(false, Ordering::SeqCst));
    ok
}

fn ticket_overflow_reports_before_lease() -> bool {
    use std::sync::atomic::Ordering;
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    note.open_ticket.set(u64::MAX);
    note.file_lease
        .with(|slot| slot.store(true, Ordering::SeqCst));
    let epoch_before = note.file_lease_epoch.get_untracked();
    note.activate_tex_project_member_row(open, project, relative);
    let ok = note.tex_project_member.with(|ui| {
        ui.phase.get_untracked() == TexProjectMemberPhase::Result
            && ui.error.get_untracked() == Some(MessageId::TexOpenExhausted)
            && ui.status.get_untracked().is_none()
            && ui
                .origin
                .with(|slot| slot.as_ref().is_some_and(|origin| origin.open() == open))
    }) && note.open_ticket.get_untracked() == u64::MAX
        && note.file_lease_epoch.get_untracked() == epoch_before
        && note.file_lease_busy_untracked()
        && note.session.with(|session| session.tex_tabs.len() == 1);
    note.file_lease
        .with(|slot| slot.store(false, Ordering::SeqCst));
    ok
}

fn unchanged_after_blocked_activation(
    note: &NoteUi,
    open: OpenId,
    project: TexProjectBaselineView,
    relative: TexProjectRelativePath,
) -> bool {
    let ticket = note.open_ticket.get_untracked();
    let epoch = note.file_lease_epoch.get_untracked();
    let tabs = note.session.with(|session| session.tex_tabs.len());
    let doc = note.session.with(|session| session.next_document_seq);
    note.activate_tex_project_member_row(open, project, relative);
    note.tex_project_member
        .with(|ui| ui.phase.get_untracked() == TexProjectMemberPhase::Idle)
        && note.open_ticket.get_untracked() == ticket
        && note.file_lease_epoch.get_untracked() == epoch
        && !note.file_lease_busy_untracked()
        && note.session.with(|session| session.tex_tabs.len()) == tabs
        && note.session.with(|session| session.next_document_seq) == doc
}

fn flow_boundary_rejections_are_pure_noops() -> bool {
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    let missing = TexProjectRelativePath::new_tex("missing.tex").unwrap();
    if !unchanged_after_blocked_activation(&note, open, project.clone(), missing) {
        return false;
    }
    let (fresh, _) = baseline();
    if !unchanged_after_blocked_activation(&note, open, fresh, relative.clone()) {
        return false;
    }
    // Stale captured project Arc after a panel guard.
    note.panel_open.set(true);
    if !unchanged_after_blocked_activation(&note, open, project.clone(), relative.clone()) {
        return false;
    }
    note.panel_open.set(false);
    // Active document is no longer origin.
    if !note.session.with(|session| session.new_tex().is_ok()) {
        return false;
    }
    unchanged_after_blocked_activation(&note, open, project, relative)
}

fn same_target_race_completion_activates_existing() -> bool {
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    let target = member_target();
    let existing = note
        .session
        .with(|session| {
            session.open_tex_project(
                project.clone(),
                TexSource::from_bytes(b"member").unwrap(),
                member_binding_with(target.clone()),
            )
        })
        .expect("existing member tab");
    if note.session.with(|session| session.activate(open)).is_err() {
        return false;
    }
    let cancel = arm(&note, open, &project, &relative);
    let prepared = super::super::tex_project::PreparedTexProjectMember::new(
        project.clone(),
        "ch1.tex".to_owned(),
        TexSource::from_bytes(b"member2").unwrap(),
        member_binding_with(target),
    );
    note.finish_tex_project_member_read(1, Ok((1, Ok(prepared))));
    !cancel.is_cancelled()
        && note.tex_project_member.with(|ui| {
            ui.phase.get_untracked() == TexProjectMemberPhase::Idle
                && ui.error.get_untracked().is_none()
                && ui.origin.with(|slot| slot.is_none())
        })
        && note.session.with(|session| {
            session.tex_tabs.len() == 2
                && session.active() == nekooffice_docs::ActiveView::Document(existing)
        })
        && note.file_lease_epoch.get_untracked() == 8
}

fn reading_keeps_save_and_history_lease_reasons() -> bool {
    use std::sync::atomic::Ordering;
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    let _cancel = arm(&note, open, &project, &relative);
    note.file_lease
        .with(|slot| slot.store(true, Ordering::SeqCst));
    let blocked = format!("{:?}", note.save_disabled_reason_untracked()) == "Some(LeaseBusy)"
        && format!("{:?}", note.save_history_disabled_reason()) == "Some(LeaseBusy)"
        && format!("{:?}", note.tex_save_control_state_inner(true)) == "Blocked"
        && !note.tex_copy_available_untracked();
    note.file_lease
        .with(|slot| slot.store(false, Ordering::SeqCst));
    let recovered = format!("{:?}", note.save_disabled_reason_untracked()) != "Some(LeaseBusy)"
        && format!("{:?}", note.save_history_disabled_reason()) != "Some(LeaseBusy)";
    blocked && recovered
}

fn reading_keeps_after_undo() -> bool {
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    let cancel = arm(&note, open, &project, &relative);
    let generation = note.session.with(|session| session.mount_editor(open));
    let Some(generation) = generation else {
        return false;
    };
    let _ = note
        .session
        .with(|session| session.tex_edit(open, generation, None, "edited"));
    let _ = note
        .session
        .with(|session| session.tex_undo(open, generation));
    note.guard_tex_project_member();
    !cancel.is_cancelled()
        && note
            .tex_project_member
            .with(|ui| ui.phase.get_untracked() == TexProjectMemberPhase::Reading)
}

fn begin_open_folder_blocked_while_member_reading() -> bool {
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    let _cancel = arm(&note, open, &project, &relative);
    note.begin_open_tex_folder();
    note.tex_project_member
        .with(|ui| ui.phase.get_untracked() == TexProjectMemberPhase::Reading)
        && !note.open_pending.get_untracked()
        && note.open_kind.get_untracked().is_none()
        && format!("{:?}", note.open_phase.get_untracked()) == "Idle"
}

fn origin_debug_hides_context() -> bool {
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    let origin = TexProjectMemberOrigin::new(open, project, relative, 9);
    let debug = format!("{origin:?}");
    !debug.contains("nko-member-guard-root")
        && !debug.contains("chapters")
        && !debug.contains("ch1.tex")
        && debug.contains("relative_len")
}

fn old_finish_after_new_reading_is_ui_only_noop() -> bool {
    let note = base_note();
    let (open, project, relative) = open_project(&note);
    let cancel_old = arm(&note, open, &project, &relative);
    note.panel_open.set(true);
    note.guard_tex_project_member();
    if !cancel_old.is_cancelled() {
        return false;
    }
    note.panel_open.set(false);
    let cancel_new = CancelFlag::new();
    note.tex_project_member.with(|ui| {
        ui.cancel.with(|slot| *slot = Some(cancel_new.clone()));
        ui.origin.with(|slot| {
            *slot = Some(TexProjectMemberOrigin::new(
                open,
                project.clone(),
                relative.clone(),
                2,
            ))
        });
        ui.status.set(Some(MessageId::TexProjectMemberReading));
        ui.error.set(None);
        ui.phase.set(TexProjectMemberPhase::Reading);
    });
    // Real lease held by the new worker; stale finish must not release it.
    let new_lease = FileWorkerLease::acquire(note.file_lease.get()).expect("new worker lease");
    let ok = note.tex_project_member.with(|ui| {
        ui.phase.get_untracked() == TexProjectMemberPhase::Reading
            && ui.status.get_untracked() == Some(MessageId::TexProjectMemberReading)
            && ui.error.get_untracked().is_none()
            && ui
                .origin
                .with(|slot| slot.as_ref().is_some_and(|o| o.ticket() == 2))
            && ui.cancel.with(|slot| slot.is_some())
    }) && note.file_lease_busy_untracked()
        && !cancel_new.is_cancelled();
    // Old finish after new Reading armed is pure UI notification only.
    // Note: finish bumps UI epoch once even on stale paths.
    let mut ok = ok;
    if ok {
        note.finish_tex_project_member_read(
            1,
            Ok((
                1,
                Err(super::super::tex_project::MemberWorkerFailure::Changed),
            )),
        );
        ok = note.tex_project_member.with(|ui| {
            ui.phase.get_untracked() == TexProjectMemberPhase::Reading
                && ui
                    .origin
                    .with(|slot| slot.as_ref().is_some_and(|o| o.ticket() == 2))
                && ui.cancel.with(|slot| slot.is_some())
                && ui.error.get_untracked().is_none()
        }) && !cancel_new.is_cancelled()
            && note.file_lease_busy_untracked();
    }
    drop(new_lease);
    ok && !note.file_lease_busy_untracked()
}

#[component]
fn MemberGuardProbe() -> impl IntoElement {
    let mut failed = String::new();
    let checks: [(&str, bool); 19] = [
        ("panel", visible_case(|note, _| note.panel_open.set(true))),
        (
            "navigation",
            silent_case(|note, _| {
                let _ = note
                    .session
                    .with(|session| session.show_page(Page::Templates));
            }),
        ),
        (
            "save",
            visible_case(|note, _| note.save_phase.set(SavePhase::WorkerRunning)),
        ),
        (
            "save_copy",
            visible_case(|note, _| note.save_copy_phase.set(SaveCopyPhase::DialogPending)),
        ),
        (
            "tex_copy",
            visible_case(|note, _| {
                note.tex_copy.with(|ui| {
                    ui.phase
                        .set(crate::note::tex_copy::TexCopyPhase::DialogPending);
                });
            }),
        ),
        (
            "history_restore",
            visible_case(|note, _| note.history_restore_pending.set(true)),
        ),
        (
            "history_open",
            visible_case(|note, _| note.history_open.set(true)),
        ),
        (
            "rename_open",
            visible_case(|note, open| note.rename_open.set(Some(open))),
        ),
        (
            "rename_composing",
            visible_case(|note, _| note.rename_composing.set(true)),
        ),
        ("search", visible_case(|note, _| note.search_open.set(true))),
        (
            "palette",
            visible_case(|note, _| note.palette_open.set(true)),
        ),
        (
            "trash_open",
            visible_case(|note, _| note.trash_open.set(true)),
        ),
        (
            "trash_loading",
            visible_case(|note, _| note.trash_loading.set(true)),
        ),
        (
            "open_pending",
            visible_case(|note, _| note.open_pending.set(true)),
        ),
        (
            "input_pending",
            visible_case(|note, open| {
                let generation = note.session.with(|session| session.mount_editor(open));
                if let Some(generation) = generation {
                    let _ = note
                        .session
                        .with(|session| session.tex_composition_started(open, generation));
                }
            }),
        ),
        (
            "tab_switch",
            silent_case(|note, _| {
                let _ = note.session.with(|session| session.new_tex());
            }),
        ),
        (
            "ordinary_edit_keeps_reading",
            keep_reading_case(|note, open| {
                let generation = note.session.with(|session| session.mount_editor(open));
                if let Some(generation) = generation {
                    let _ = note
                        .session
                        .with(|session| session.tex_edit(open, generation, None, "edited"));
                }
            }),
        ),
        ("epoch_is_ui_only", {
            let note = base_note();
            let (open, project, relative) = open_project(&note);
            let cancel = arm(&note, open, &project, &relative);
            note.file_lease_epoch.set(99);
            note.guard_tex_project_member();
            !cancel.is_cancelled()
                && note
                    .tex_project_member
                    .with(|ui| ui.phase.get_untracked() == TexProjectMemberPhase::Reading)
                && note.file_lease_epoch.get_untracked() == 99
        }),
        (
            "stale_finish_noop",
            stale_finish_is_noop_after_guard_clear(),
        ),
        // Replaced below if space allows; keep 19 entries consistent.
    ];
    for (label, ok) in checks {
        if !ok {
            failed.push_str(label);
            failed.push(',');
        }
    }
    let extra = [
        ("stale_ticket", stale_ticket_finish_is_noop()),
        ("result_scoping", result_origin_scoping()),
        (
            "lease_busy",
            lease_busy_activation_records_reachable_error(),
        ),
        ("ticket_overflow", ticket_overflow_reports_before_lease()),
        ("flow_boundary", flow_boundary_rejections_are_pure_noops()),
        (
            "same_target_race",
            same_target_race_completion_activates_existing(),
        ),
        (
            "lease_reasons",
            reading_keeps_save_and_history_lease_reasons(),
        ),
        ("undo_keeps_reading", reading_keeps_after_undo()),
        (
            "begin_open_blocked",
            begin_open_folder_blocked_while_member_reading(),
        ),
        ("origin_debug", origin_debug_hides_context()),
        (
            "old_finish_new_reading",
            old_finish_after_new_reading_is_ui_only_noop(),
        ),
    ];
    for (label, ok) in extra {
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
        .id("tex-project-member-guard-probe")
        .title("TeX project member guard probe")
        .content(move || text(summary.clone()).test_id("tex-project-member-guard-probe"))
}

#[test]
fn member_guard_clears_and_keeps_reading_for_all_invalidation_states() -> Result<(), String> {
    let config = nsh_engine::EngineConfig {
        viewport: nsh_engine::Size::new(nsh_engine::Points(960.0), nsh_engine::Points(640.0)),
        environment: nsh_engine::Environment {
            os: nsh_engine::Os::Linux,
            ..nsh_engine::Environment::default()
        },
        ..nsh_engine::EngineConfig::new(nsh_core::element::Root::of::<MemberGuardProbe>())
    };
    let mut app = nsh_testing::Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:tex-project-member-guard-probe")?;
    let name = app
        .screen()
        .accessibility(Some("id:tex-project-member-guard-probe"))?
        .expect("probe")
        .name;
    assert_eq!(name, "ok");
    Ok(())
}
