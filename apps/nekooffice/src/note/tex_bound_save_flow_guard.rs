//! Boundary tests for bound TeX overwrite guards and stale callbacks.

use super::*;
use crate::note::note_file_lease::FileWorkerLease;
use crate::note::{
    BoundSaveContext, CLOSE_SAVE_PENDING, FirstSaveStart, NoteFilePorts, NoteSeed, SavePhase,
};
use crate::route::HOME_ROUTE_ID;
use crate::selector::text_for;
use crate::snapshot::{LocaleGeneration, LocaleSnapshot};
use nekooffice_docs::{OpenId, SaveOutcome, SaveTargetId};
use nekooffice_localization::{Catalog, CatalogSet, LanguageTag, Message, MessageId, RawMessage};
use nekooffice_platform::existing_file_replace::ExistingFileReplaceOutcome;
use nekooffice_platform::{
    CancelFlag, CreatedFileBaseline, LinuxSelectedFilePort, SelectedFilePort, SelectedFileTarget,
    SelectedFileWriteRequest,
};
use nsh_core::element::Root;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_BASELINE: AtomicU64 = AtomicU64::new(1);

fn baseline() -> CreatedFileBaseline {
    let base = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src-tauri/target")
        })
        .join("nko-tex-bound-guard");
    std::fs::create_dir_all(&base).expect("baseline dir");
    std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700)).expect("mode");
    let path = base.join(format!(
        "baseline-{}-{}.tex",
        std::process::id(),
        NEXT_BASELINE.fetch_add(1, Ordering::Relaxed)
    ));
    let target = SelectedFileTarget::new_tex(path.as_os_str().to_os_string()).expect("target");
    let request = SelectedFileWriteRequest::new(target, b"x".to_vec(), 1).expect("request");
    let creation =
        LinuxSelectedFilePort::new().write_new_file_with_baseline(&request, &CancelFlag::new());
    let baseline = creation.created_baseline().cloned().expect("baseline");
    let _ = std::fs::remove_file(path);
    baseline
}

fn target(name: &str) -> SelectedFileTarget {
    SelectedFileTarget::new_tex(format!("/tmp/{name}")).expect("target")
}

fn bound_note() -> (NoteUi, OpenId, u64, SaveTargetId, CreatedFileBaseline) {
    let note = NoteUi::new(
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
    );
    let open = note.session.with(|session| session.new_tex()).expect("tex");
    let generation = note
        .session
        .with(|session| session.mount_editor(open))
        .expect("mount");
    note.session
        .with(|session| session.tex_edit(open, generation, None, "body"))
        .expect("edit");
    let target_id = SaveTargetId::new("tex-first-save:guard");
    let captured = note
        .session
        .with(|session| session.capture_active_tex_save())
        .expect("capture");
    let FirstSaveStart::Started { ticket, .. } = note
        .session
        .with(|session| session.begin_tex_first_save(open, captured.revision, target_id.clone()))
    else {
        panic!("ticket");
    };
    let _ = note
        .session
        .with(|session| session.complete_tex_first_save(ticket, SaveOutcome::Saved));
    let baseline = baseline();
    assert!(note.session.with(|session| {
        session.record_tex_bound_target(
            open,
            target_id.clone(),
            target("guard.tex"),
            Some(baseline.clone()),
        )
    }));
    note.sync();
    (note, open, generation, target_id, baseline)
}

fn missing_catalog_snapshot() -> LocaleSnapshot {
    let locale = LanguageTag::parse("en").unwrap();
    let entries: Vec<RawMessage> = MessageId::ALL
        .iter()
        .copied()
        .filter(|id| id.critical())
        .map(|id| {
            let text = if id.argument_names().is_empty() {
                "x".to_owned()
            } else {
                id.argument_names()
                    .iter()
                    .map(|name| format!("{{{name}}}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            RawMessage::plain(id, Box::leak(text.into_boxed_str()))
        })
        .collect();
    let set = CatalogSet::from_catalogs(vec![Catalog::new(locale, 1, &entries).unwrap()]).unwrap();
    let resolved = set
        .resolve_system_candidates(&[LanguageTag::parse("en").unwrap()])
        .unwrap();
    LocaleSnapshot::from_resolved(
        LocaleGeneration::initial(),
        nekooffice_localization::LocalePreference::System,
        resolved,
    )
}

#[component]
fn OldAttemptProbe() -> impl IntoElement {
    let (note, open, generation, target_id, baseline) = bound_note();
    note.session
        .with(|session| session.tex_edit(open, generation, None, "body2"))
        .expect("edit");
    note.sync();
    let capture = note
        .session
        .with(|session| session.capture_active_tex_bound_save())
        .expect("capture");
    let current = note
        .session
        .with(|session| session.begin_tex_bound_save(&capture));
    let BoundSaveBegin::Started(ticket) = current else {
        panic!("started");
    };
    let attempt = ticket.number;
    note.save_ticket.set(Some(attempt));
    note.save_phase.set(SavePhase::WorkerRunning);
    note.bound_save_context.with(|slot| {
        *slot = Some(BoundSaveContext {
            open,
            target_id: target_id.clone(),
            target: target("guard.tex"),
            baseline: baseline.clone(),
            docs_ticket: ticket,
            attempt,
        })
    });
    let old = attempt.wrapping_sub(1);
    note.finish_tex_bound_save_worker(
        old,
        Ok((
            old,
            TexBoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Changed),
        )),
    );
    let old_ignored = note.save_phase.get_untracked() == SavePhase::WorkerRunning
        && note.save_ticket.get_untracked() == Some(attempt)
        && note.bound_save_context.with(|slot| {
            slot.as_ref().is_some_and(|context| {
                context.attempt == attempt && context.docs_ticket.number == attempt
            })
        })
        && note.save_error.get_untracked().is_none();

    note.finish_tex_bound_save_worker(
        attempt,
        Ok((
            attempt,
            TexBoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Changed),
        )),
    );
    let dirty = note
        .session
        .with(|session| session.workspace.snapshot(open).expect("snap").dirty);
    let settled = note.save_phase.get_untracked() == SavePhase::Result
        && note.bound_save_context.with(|slot| slot.is_none())
        && note.save_error.get_untracked().as_deref()
            == Some(
                "The file changed on disk since it was last saved; nothing was overwritten. Your edits are still unsaved.",
            )
        && dirty;
    let summary = format!("{old_ignored}|{settled}");
    nsh_core::element::desktop::window()
        .id("tex-bound-old-probe")
        .title("TeX bound old attempt probe")
        .content(move || text(summary.clone()).test_id("tex-bound-old-probe"))
}

#[component]
fn LeaseCloseProbe() -> impl IntoElement {
    let (note, open, generation, _target_id, _baseline) = bound_note();
    note.session
        .with(|session| session.tex_edit(open, generation, None, "dirty"))
        .expect("edit");
    note.sync();
    let lease = FileWorkerLease::acquire(note.file_lease.get()).expect("lease");
    let blocked = note.tex_save_control_state() == TexSaveControlState::Blocked;
    note.begin_tex_bound_save();
    let idle = note.save_phase.get_untracked() == SavePhase::Idle
        && note.save_ticket.get_untracked().is_none()
        && note.bound_save_context.with(|slot| slot.is_none())
        && note.tex_save_context.with(|slot| slot.is_none());
    drop(lease);

    note.finish_tex_bound_lease_failure();
    let lease_failure = note.save_phase.get_untracked() == SavePhase::Result
        && note.save_error.get_untracked().as_deref()
            == Some(localized_text(&note, MessageId::TexSaveBlocked).as_str());
    note.save_phase.set(SavePhase::Idle);
    note.save_error.set(None);

    note.save_phase.set(SavePhase::WorkerRunning);
    note.save_ticket.set(Some(99));
    note.close_blocked.set(Some(CLOSE_SAVE_PENDING.to_owned()));
    note.finish_tex_bound_lease_failure();
    note.begin_tex_bound_save();
    let close_kept = note.save_phase.get_untracked() == SavePhase::WorkerRunning
        && note.save_ticket.get_untracked() == Some(99)
        && note.close_blocked.get_untracked().as_deref() == Some(CLOSE_SAVE_PENDING);
    note.close_blocked.set(None);
    note.save_ticket.set(None);
    note.save_phase.set(SavePhase::Idle);
    let summary = format!("{blocked}|{idle}|{lease_failure}|{close_kept}");
    nsh_core::element::desktop::window()
        .id("tex-bound-lease-probe")
        .title("TeX bound lease probe")
        .content(move || text(summary.clone()).test_id("tex-bound-lease-probe"))
}

#[component]
fn NoBaselineProbe() -> impl IntoElement {
    let (note, open, generation, target_id, _baseline) = bound_note();
    note.session
        .with(|session| session.tex_edit(open, generation, None, "dirty"))
        .expect("edit");
    note.sync();
    let snapshot = missing_catalog_snapshot();
    note.locale_snapshot.set(snapshot.clone());
    let available = note.tex_save_available();
    let action_placeholder =
        text_for(&snapshot, Message::new(MessageId::TexSaveBoundAction)) == "[unavailable]";
    assert!(note.session.with(|session| {
        session.record_tex_bound_target(open, target_id, target("guard.tex"), None)
    }));
    note.sync();
    let no_baseline = note.tex_save_control_state() == TexSaveControlState::NoBaseline;
    let reason = localized_text(&note, MessageId::TexSaveNoBaseline);
    let state_preserved = note.tex_save_control_state() == TexSaveControlState::NoBaseline;
    let missing_reason = note.tex_save_reason_text().as_deref() == Some("[unavailable]");
    let disabled = !note.tex_save_available();
    note.begin_tex_bound_save();
    let no_action = note.save_phase.get_untracked() == SavePhase::Idle
        && note.save_ticket.get_untracked().is_none();
    let summary = format!(
        "{available}|{action_placeholder}|{no_baseline}|{reason}|{state_preserved}|{missing_reason}|{disabled}|{no_action}"
    );
    nsh_core::element::desktop::window()
        .id("tex-bound-no-baseline-probe")
        .title("TeX bound no baseline probe")
        .content(move || text(summary.clone()).test_id("tex-bound-no-baseline-probe"))
}

fn read_probe(root: Root, id: &str) -> Result<String, String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(root)
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for(id)?;
    Ok(app.screen().accessibility(Some(id))?.expect("probe").name)
}

fn localized_text(note: &NoteUi, id: MessageId) -> String {
    text_for(&note.locale_snapshot.get_untracked(), Message::new(id))
}

#[test]
fn old_attempt_callback_is_ignored_and_current_context_survives() -> Result<(), String> {
    let name = read_probe(Root::of::<OldAttemptProbe>(), "id:tex-bound-old-probe")?;
    assert_eq!(name, "true|true");
    Ok(())
}

#[test]
fn lease_block_and_close_pending_never_mint_a_ticket_or_clear_other_state() -> Result<(), String> {
    let name = read_probe(Root::of::<LeaseCloseProbe>(), "id:tex-bound-lease-probe")?;
    assert_eq!(name, "true|true|true|true");
    Ok(())
}

#[test]
fn no_baseline_state_and_missing_catalog_are_state_preserving() -> Result<(), String> {
    let name = read_probe(
        Root::of::<NoBaselineProbe>(),
        "id:tex-bound-no-baseline-probe",
    )?;
    assert_eq!(name, "true|true|true|[unavailable]|true|true|true|true");
    Ok(())
}
#[cfg(test)]
mod session_tests {
    use super::*;
    use crate::note::note_session_save::FirstSaveStart;
    use crate::note::tex_open::OpenedTex;
    use crate::note::{NoteSeed, NoteSession};
    use nekooffice_docs::{Refusal, SaveOutcome, SaveResult, SaveTargetId, SaveTicket};
    use nekooffice_platform::MAX_SELECTED_FILE_BYTES;
    use nekooffice_tex::TexSource;

    fn target(name: &str) -> SelectedFileTarget {
        SelectedFileTarget::new_tex(format!("/tmp/{name}")).expect("target")
    }

    fn bind(
        session: &mut NoteSession,
        raw: &[u8],
    ) -> (OpenId, u64, SaveTargetId, CreatedFileBaseline) {
        let open = session
            .open_tex_memory(OpenedTex {
                title: "a.tex".to_owned(),
                source: TexSource::from_bytes(raw).expect("source"),
            })
            .expect("tex");
        let generation = session.mount_editor(open).expect("mount");
        let target_id = SaveTargetId::new("tex-first-save:test");
        let captured = session.capture_active_tex_save().expect("capture");
        let FirstSaveStart::Started { ticket, .. } =
            session.begin_tex_first_save(open, captured.revision, target_id.clone())
        else {
            panic!("first ticket");
        };
        assert_eq!(
            session
                .complete_tex_first_save(ticket, SaveOutcome::Saved)
                .result,
            SaveResult::Clean
        );
        let baseline = super::baseline();
        assert!(session.record_tex_bound_target(
            open,
            target_id.clone(),
            target("a.tex"),
            Some(baseline.clone())
        ));
        (open, generation, target_id, baseline)
    }

    #[test]
    fn capture_keeps_exact_bytes_and_rejects_clean_no_baseline_and_stale_identity() {
        let mut session = NoteSession::new(NoteSeed::default());
        let raw = b"\xef\xbb\xbf\\unknown{A}\r\nline\rlast";
        let (open, generation, _target_id, baseline) = bind(&mut session, raw);
        // Clean bound tab: no capture.
        assert_eq!(
            session.capture_active_tex_bound_save().unwrap_err(),
            BoundSaveCaptureError::NotDirty
        );
        session
            .tex_edit(open, generation, None, "\\unknown{A}\r\nline\rlast!")
            .expect("edit");
        let captured = session.capture_active_tex_bound_save().expect("capture");
        assert_eq!(captured.bytes, b"\xef\xbb\xbf\\unknown{A}\r\nline\rlast!");
        assert_eq!(captured.baseline, baseline);
        assert_eq!(captured.target_id, SaveTargetId::new("tex-first-save:test"));
        assert!(session.tex_bound_target_matches(
            &SaveTicket {
                open,
                number: 1,
                revision: captured.revision,
                target: captured.target_id.clone(),
                owner: captured.owner,
            },
            &baseline
        ));

        // Defensive bound-without-baseline state is rejected, not overwritten.
        let mut no_baseline = NoteSession::new(NoteSeed::default());
        let (open2, gen2, target2, _) = bind(&mut no_baseline, b"body");
        no_baseline
            .tex_edit(open2, gen2, None, "body2")
            .expect("edit");
        assert!(no_baseline.record_tex_bound_target(
            open2,
            target2,
            target("no-baseline.tex"),
            None
        ));
        assert_eq!(
            no_baseline.capture_active_tex_bound_save().unwrap_err(),
            BoundSaveCaptureError::NoBaseline
        );

        // Too-large manual capture fails at begin before a ticket or IO.
        let oversized = TexBoundSaveCapture {
            open,
            target_id: SaveTargetId::new("tex-first-save:test"),
            target: target("a.tex"),
            baseline: baseline.clone(),
            revision: captured.revision,
            owner: captured.owner,
            bytes: vec![0u8; MAX_SELECTED_FILE_BYTES + 1],
        };
        assert_eq!(
            session.begin_tex_bound_save(&oversized),
            BoundSaveBegin::TooLarge
        );
    }

    fn bound_session() -> (NoteSession, OpenId, u64, SaveTargetId, CreatedFileBaseline) {
        let mut session = NoteSession::new(NoteSeed::default());
        let (open, generation, target_id, baseline) = bind(&mut session, b"body");
        session
            .tex_edit(open, generation, None, "dirty")
            .expect("edit");
        (session, open, generation, target_id, baseline)
    }

    #[test]
    fn capture_and_begin_negative_matrix_is_fail_closed() {
        let mut unbound = NoteSession::new(NoteSeed::default());
        let open = unbound.new_tex().expect("tex");
        let generation = unbound.mount_editor(open).expect("mount");
        unbound
            .tex_edit(open, generation, None, "dirty")
            .expect("edit");
        assert_eq!(
            unbound.capture_active_tex_bound_save().unwrap_err(),
            BoundSaveCaptureError::TargetMismatch
        );

        let (mut session, open, _generation, _target_id, _baseline) = bound_session();
        let capture = session.capture_active_tex_bound_save().expect("capture");
        let _ = session.begin_close_tab(open);
        assert_eq!(
            session.capture_active_tex_bound_save().unwrap_err(),
            BoundSaveCaptureError::PromptActive
        );
        assert_eq!(
            session.begin_tex_bound_save(&capture),
            BoundSaveBegin::Blocked
        );

        let (mut ime, open, generation, _target, _baseline) = bound_session();
        let capture = ime.capture_active_tex_bound_save().expect("capture");
        let _ = ime.tex_composition_started(open, generation).expect("ime");
        assert_eq!(
            ime.capture_active_tex_bound_save().unwrap_err(),
            BoundSaveCaptureError::InputPending
        );
        assert_eq!(
            ime.begin_tex_bound_save(&capture),
            BoundSaveBegin::Refused(Refusal::InputPending(open))
        );

        let (mut reconciling, open, _generation, _target, baseline) = bound_session();
        let capture = reconciling
            .capture_active_tex_bound_save()
            .expect("capture");
        let BoundSaveBegin::Started(ticket) = reconciling.begin_tex_bound_save(&capture) else {
            panic!("started");
        };
        let _ = reconciling.complete_tex_bound_save(ticket, SaveOutcome::Unknown, &baseline, None);
        assert_eq!(
            reconciling.capture_active_tex_bound_save().unwrap_err(),
            BoundSaveCaptureError::Reconciling
        );
        assert_eq!(
            reconciling.begin_tex_bound_save(&capture),
            BoundSaveBegin::Refused(Refusal::Reconciling(open))
        );

        let (mut stale, open, generation, target_id, baseline) = bound_session();
        let capture = stale.capture_active_tex_bound_save().expect("capture");
        let mut bad_target = capture.clone();
        bad_target.target_id = SaveTargetId::new("other");
        assert_eq!(
            stale.begin_tex_bound_save(&bad_target),
            BoundSaveBegin::TargetMismatch
        );
        let mut bad_revision = capture.clone();
        stale
            .tex_edit(open, generation, None, "newer")
            .expect("edit");
        assert_eq!(
            stale.begin_tex_bound_save(&bad_revision),
            BoundSaveBegin::TargetMismatch
        );
        bad_revision.revision = stale.workspace.snapshot(open).expect("snap").revision;
        let other = super::baseline();
        assert!(stale.record_tex_bound_target(open, target_id, target("a.tex"), Some(other),));
        assert_eq!(
            stale.begin_tex_bound_save(&bad_revision),
            BoundSaveBegin::TargetMismatch
        );

        let mut owner = NoteSession::new(NoteSeed::default());
        let (open, generation, _target, _baseline) = bind(&mut owner, b"body");
        let old_owner = owner.workspace.snapshot(open).expect("snap").owner;
        assert!(owner.workspace.advance_owner_generation(open).is_ok());
        owner
            .tex_edit(open, generation, None, "newer")
            .expect("edit");
        let mut capture = owner.capture_active_tex_bound_save().expect("capture");
        capture.owner = old_owner;
        assert_eq!(
            owner.begin_tex_bound_save(&capture),
            BoundSaveBegin::TargetMismatch
        );
        let _ = baseline;
    }

    #[test]
    fn owner_is_checked_by_ticket_and_revision_is_not() {
        let mut session = NoteSession::new(NoteSeed::default());
        let (open, generation, _target_id, baseline) = bind(&mut session, b"one");
        session
            .tex_edit(open, generation, None, "one two")
            .expect("edit");
        let capture = session.capture_active_tex_bound_save().expect("capture");
        let BoundSaveBegin::Started(ticket) = session.begin_tex_bound_save(&capture) else {
            panic!("started");
        };
        // Editing while in-flight keeps the same context: revision is not a stale check.
        session
            .tex_edit(open, generation, None, "one two three")
            .expect("edit");
        assert!(session.tex_bound_target_matches(&ticket, &baseline));
        assert_eq!(
            session
                .complete_tex_bound_save(ticket, SaveOutcome::Failed, &baseline, None)
                .result,
            SaveResult::Failed
        );

        // Owner-generation mismatch invalidates an otherwise matching target/baseline.
        let mut clean = NoteSession::new(NoteSeed::default());
        let (open2, _generation, _target2, baseline2) = bind(&mut clean, b"body");
        let clean_snapshot = clean.workspace.snapshot(open2).expect("snap");
        let old_ticket = SaveTicket {
            open: open2,
            number: 1,
            revision: clean_snapshot.revision,
            target: clean_snapshot.target.clone().expect("target"),
            owner: clean_snapshot.owner,
        };
        assert!(clean.tex_bound_target_matches(&old_ticket, &baseline2));
        assert!(clean.workspace.advance_owner_generation(open2).is_ok());
        assert!(!clean.tex_bound_target_matches(&old_ticket, &baseline2));
    }

    #[test]
    fn baseline_updates_only_for_current_clean_or_still_dirty_success() {
        let mut session = NoteSession::new(NoteSeed::default());
        let (open, generation, _target_id, baseline) = bind(&mut session, b"one");
        session
            .tex_edit(open, generation, None, "one two")
            .expect("edit");
        let capture = session.capture_active_tex_bound_save().expect("capture");
        let BoundSaveBegin::Started(ticket) = session.begin_tex_bound_save(&capture) else {
            panic!("started");
        };
        session
            .tex_edit(open, generation, None, "one two three")
            .expect("edit");
        let next = super::baseline();
        let completion = session.complete_tex_bound_save(
            ticket.clone(),
            SaveOutcome::Saved,
            &baseline,
            Some(next.clone()),
        );
        assert_eq!(completion.result, SaveResult::StillDirty);
        assert_eq!(
            session.tex_tabs[&open]
                .bound_target
                .as_ref()
                .and_then(|bound| bound.baseline.as_ref()),
            Some(&next)
        );

        // A duplicate Saved receipt is Stale and must not replace the baseline.
        let stale_next = super::baseline();
        let stale = session.complete_tex_bound_save(
            ticket,
            SaveOutcome::Saved,
            &baseline,
            Some(stale_next),
        );
        assert_eq!(stale.result, SaveResult::Stale);
        assert_eq!(
            session.tex_tabs[&open]
                .bound_target
                .as_ref()
                .and_then(|bound| bound.baseline.as_ref()),
            Some(&next)
        );

        let mut unknown = NoteSession::new(NoteSeed::default());
        let (uopen, ugen, _utarget, ubaseline) = bind(&mut unknown, b"one");
        unknown
            .tex_edit(uopen, ugen, None, "one two")
            .expect("edit");
        let capture = unknown.capture_active_tex_bound_save().expect("capture");
        let BoundSaveBegin::Started(ticket) = unknown.begin_tex_bound_save(&capture) else {
            panic!("started");
        };
        let completion =
            unknown.complete_tex_bound_save(ticket, SaveOutcome::Unknown, &ubaseline, None);
        assert_eq!(completion.result, SaveResult::Unknown);
        let snapshot = unknown.workspace.snapshot(uopen).expect("snap");
        assert!(snapshot.reconciling);
        assert_eq!(
            unknown.tex_tabs[&uopen]
                .bound_target
                .as_ref()
                .and_then(|bound| bound.baseline.as_ref()),
            Some(&ubaseline)
        );
    }
}

#[component]
fn ReplacedContextStaleProbe() -> impl IntoElement {
    let (note, open, generation, target_id, old_baseline) = bound_note();
    note.session
        .with(|session| session.tex_edit(open, generation, None, "body2"))
        .expect("edit");
    note.sync();
    let capture = note
        .session
        .with(|session| session.capture_active_tex_bound_save())
        .expect("capture");
    let BoundSaveBegin::Started(ticket) = note
        .session
        .with(|session| session.begin_tex_bound_save(&capture))
    else {
        panic!("started");
    };
    let attempt = ticket.number;
    note.save_ticket.set(Some(attempt));
    note.save_phase.set(SavePhase::WorkerRunning);
    note.bound_save_context.with(|slot| {
        *slot = Some(BoundSaveContext {
            open,
            target_id: target_id.clone(),
            target: target("guard.tex"),
            baseline: old_baseline.clone(),
            docs_ticket: ticket,
            attempt,
        })
    });
    let intervening = baseline();
    assert!(note.session.with(|session| {
        session.record_tex_bound_target(
            open,
            target_id,
            target("guard.tex"),
            Some(intervening.clone()),
        )
    }));
    let replacement = baseline();
    note.finish_tex_bound_save_worker(
        attempt,
        Ok((
            attempt,
            TexBoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Replaced {
                baseline: replacement,
            }),
        )),
    );
    let baseline_kept = note.session.with(|session| {
        session
            .tex_tabs
            .get(&open)
            .and_then(|tab| tab.bound_target.as_ref())
            .and_then(|bound| bound.baseline.as_ref())
            == Some(&intervening)
    });
    let dirty = note
        .session
        .with(|session| session.workspace.snapshot(open).expect("snap").dirty);
    let error = note.save_error.get_untracked().unwrap_or_default();
    let summary = format!("{baseline_kept}|{dirty}|{error}");
    nsh_core::element::desktop::window()
        .id("tex-bound-replaced-stale-probe")
        .title("TeX bound replaced stale probe")
        .content(move || text(summary.clone()).test_id("tex-bound-replaced-stale-probe"))
}

#[test]
fn replaced_with_changed_context_reports_stale_and_keeps_baseline() -> Result<(), String> {
    let name = read_probe(
        Root::of::<ReplacedContextStaleProbe>(),
        "id:tex-bound-replaced-stale-probe",
    )?;
    assert_eq!(
        name,
        "true|true|The file was replaced, but the tab changed before the save could be applied; this tab was not marked saved."
    );
    Ok(())
}

#[component]
fn UnknownPersistenceProbe() -> impl IntoElement {
    let (note, open, generation, target_id, baseline) = bound_note();
    note.session
        .with(|session| session.tex_edit(open, generation, None, "body2"))
        .expect("edit");
    note.sync();
    let capture = note
        .session
        .with(|session| session.capture_active_tex_bound_save())
        .expect("capture");
    let BoundSaveBegin::Started(ticket) = note
        .session
        .with(|session| session.begin_tex_bound_save(&capture))
    else {
        panic!("started");
    };
    let attempt = ticket.number;
    note.save_ticket.set(Some(attempt));
    note.save_phase.set(SavePhase::WorkerRunning);
    note.bound_save_context.with(|slot| {
        *slot = Some(BoundSaveContext {
            open,
            target_id: target_id.clone(),
            target: target("guard.tex"),
            baseline: baseline.clone(),
            docs_ticket: ticket,
            attempt,
        })
    });
    note.finish_tex_bound_save_worker(
        attempt,
        Ok((
            attempt,
            TexBoundWorkerOutcome::Replace(ExistingFileReplaceOutcome::Unknown),
        )),
    );
    let expected = localized_text(&note, MessageId::TexSaveReplaceUnknown);
    let first = note.tex_save_error_text().as_deref() == Some(expected.as_str())
        && note.tex_save_control_state() == TexSaveControlState::Reconciling;
    let _ = note
        .session
        .with(|session| session.new_note(crate::note::NoteKind::Md));
    note.sync();
    let on_note = note.view.get_untracked().active_tex.is_none();
    let _ = note.session.with(|session| session.activate(open));
    note.sync();
    let after = note.tex_save_error_text().as_deref() == Some(expected.as_str())
        && note.tex_save_control_state() == TexSaveControlState::Reconciling
        && note.session.with(|session| {
            session
                .workspace
                .snapshot(open)
                .is_some_and(|snapshot| snapshot.reconciling)
        });
    let summary = format!("{first}|{on_note}|{after}");
    nsh_core::element::desktop::window()
        .id("tex-bound-unknown-persistence-probe")
        .title("TeX bound unknown persistence probe")
        .content(move || text(summary.clone()).test_id("tex-bound-unknown-persistence-probe"))
}

#[test]
fn unknown_error_persists_across_note_switch_and_back() -> Result<(), String> {
    let name = read_probe(
        Root::of::<UnknownPersistenceProbe>(),
        "id:tex-bound-unknown-persistence-probe",
    )?;
    assert_eq!(name, "true|true|true");
    Ok(())
}
