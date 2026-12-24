use std::sync::Arc;

use nsh_core::element::Root;
use nsh_core::prelude::*;
use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
use nsh_testing::Headless;

use super::note_file_lease::{FileWorkerLease, lease_busy};
use super::note_save::test_ports::test_history;
use super::note_save_history_policy::{
    HistoryDocumentGates, RESTORE_CANCELLED, RESTORE_STALE_SELECTION,
};
use super::note_session_restore_worker::restore_cleanup_error;
use super::{NoteFilePorts, NoteSeed, NoteUi};
use crate::route::HOME_ROUTE_ID;

#[component]
fn StaleProbe() -> impl IntoElement {
    let ports = NoteFilePorts::new(
        crate::startup_migration::unavailable_selected_file_port(),
        crate::startup_migration::unavailable_existing_file_port(),
        crate::startup_migration::unavailable_selected_file_read_port(),
    )
    .with_history_access(test_history());
    let note = NoteUi::new(
        NoteSeed::default(),
        false,
        0,
        signal(false),
        ports,
        signal(None),
        signal(HOME_ROUTE_ID),
    );
    note.history_restore_pending.set(true);
    note.open_ticket.set(2);
    let lease = FileWorkerLease::acquire(note.file_lease.get()).expect("lease");
    let guard = test_history().acquire().expect("guard");
    let gates = Arc::new(HistoryDocumentGates::default());
    let gate = gates.try_acquire("doc").expect("gate");
    restore_cleanup_error(note, 1, lease, guard, gate, RESTORE_CANCELLED);
    let pending = note.history_restore_pending.get_untracked();
    let error =
        note.history_restore_error.get_untracked().as_deref() == Some(RESTORE_STALE_SELECTION);
    let lease_free = !lease_busy(&note.file_lease.get());
    let gate_free = gates.try_acquire("doc").is_some();
    let summary = format!("{pending}|{error}|{lease_free}|{gate_free}");
    nsh_core::element::desktop::window()
        .id("stale-ticket-probe")
        .content(move || text(summary.clone()).test_id("stale-ticket-probe"))
}

#[test]
fn stale_chooser_ticket_clears_pending_and_releases_lease() -> Result<(), String> {
    let config = EngineConfig {
        viewport: Size::new(Points(960.0), Points(640.0)),
        environment: Environment {
            os: Os::Linux,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<StaleProbe>())
    };
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("id:stale-ticket-probe")?;
    let node = app
        .screen()
        .accessibility(Some("id:stale-ticket-probe"))?
        .expect("probe node");
    assert_eq!(node.name, "false|true|true|true");
    Ok(())
}
