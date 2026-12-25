//! Undo/Redo controls, exact history error copy and their UI guards.
//!
//! History is body-level and memory-only; buttons capture the mounted editor
//! open+generation, while session guards own cross-tab and modal rejection.

use nekooffice_docs::OpenId;
use nekooffice_localization::{Message, MessageId};
use nsh_base::button;
use nsh_core::prelude::*;

use super::note_session_history::HistoryOutcome;
use super::{BORDER, NoteUi, PANEL, TEXT};
use crate::selector::text_for;

pub(crate) fn action_button(
    note: NoteUi,
    test_id: &'static str,
    label: MessageId,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .on_press(on_press)
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || text_for(&note.locale_snapshot.get(), Message::new(label)))
                .text_size(px(13.0))
                .text_color(TEXT),
        )
}

pub(crate) fn action_button_disabled(
    note: NoteUi,
    test_id: &'static str,
    label: MessageId,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(test_id)
        .disabled(disabled)
        .on_press(on_press)
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(BORDER)
        .bg(PANEL)
        .child(
            text(move || text_for(&note.locale_snapshot.get(), Message::new(label)))
                .text_size(px(13.0))
                .text_color(TEXT),
        )
}

pub(crate) fn history_error_text(outcome: HistoryOutcome) -> Option<MessageId> {
    match outcome {
        HistoryOutcome::InputPending => Some(MessageId::NoteInputPending),
        HistoryOutcome::RevisionExhausted => Some(MessageId::NoteHistoryRevisionExhausted),
        HistoryOutcome::Applied { .. }
        | HistoryOutcome::NoOp
        | HistoryOutcome::StaleIgnored
        | HistoryOutcome::NoSuchTab
        | HistoryOutcome::PromptBlocked
        | HistoryOutcome::Rejected => None,
    }
}

pub(crate) fn history_controls(note: NoteUi, open: OpenId, generation: u64) -> impl IntoElement {
    let undo_disabled = note;
    let redo_disabled = note;
    let undo_action = note;
    let redo_action = note;
    view()
        .flex_col()
        .gap(px(4.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(action_button_disabled(
                    note,
                    "note-undo",
                    MessageId::NoteUndo,
                    move || undo_disabled.history_disabled(open, false),
                    move || undo_action.undo_history(open, generation),
                ))
                .child(action_button_disabled(
                    note,
                    "note-redo",
                    MessageId::NoteRedo,
                    move || redo_disabled.history_disabled(open, true),
                    move || redo_action.redo_history(open, generation),
                )),
        )
        .child(when(
            move || note.history_error.get().is_some(),
            move || {
                view().child(
                    text(move || {
                        note.history_error
                            .get()
                            .map(|id| text_for(&note.locale_snapshot.get(), Message::new(id)))
                            .unwrap_or_default()
                    })
                    .min_w(px(0.0))
                    .whitespace_normal()
                    .text_size(px(12.0))
                    .text_color(TEXT)
                    .test_id("note-history-error"),
                )
            },
        ))
}

impl NoteUi {
    pub(crate) fn history_disabled(&self, open: OpenId, redo: bool) -> bool {
        let view = self.view.get();
        let Some(doc) = view.active_doc.as_ref() else {
            return true;
        };
        let can = if redo { doc.can_redo } else { doc.can_undo };
        !can || doc.open != open
            || doc.input_pending
            || view.prompt.is_some()
            || self.rename_open.get().is_some()
            || self.trash_reservation_active()
    }

    pub(crate) fn undo_history(&self, open: OpenId, generation: u64) {
        self.perform_history(open, generation, false);
    }

    pub(crate) fn redo_history(&self, open: OpenId, generation: u64) {
        self.perform_history(open, generation, true);
    }

    fn perform_history(&self, open: OpenId, generation: u64, redo: bool) {
        if self.trash_reservation_active() {
            self.set_trash_busy_status();
            return;
        }
        let view = self.view.get_untracked();
        let disabled = match view.active_doc.as_ref() {
            Some(doc) => {
                let can = if redo { doc.can_redo } else { doc.can_undo };
                !can || doc.open != open
                    || doc.input_pending
                    || view.prompt.is_some()
                    || self.rename_open.get_untracked().is_some()
            }
            None => true,
        };
        if disabled {
            return;
        }
        let outcome = self.session.with(|session| {
            if redo {
                session.redo(open, generation)
            } else {
                session.undo(open, generation)
            }
        });
        match outcome {
            HistoryOutcome::Applied { .. } => {
                self.clear_save_result();
                self.history_error.set(None);
                self.sync();
            }
            other => {
                if let Some(message) = history_error_text(other) {
                    self.history_error.set(Some(message));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::{NoteKind, NoteSeed};
    use crate::route::HOME_ROUTE_ID;
    use nsh_engine::{ColorScheme, EngineConfig, Environment, Idiom, Os, Points, Size};
    use nsh_testing::Headless;

    #[test]
    fn history_outcome_error_mapping_is_exact_and_other_outcomes_are_silent() {
        assert_eq!(
            history_error_text(HistoryOutcome::InputPending),
            Some(MessageId::NoteInputPending)
        );
        assert_eq!(
            history_error_text(HistoryOutcome::RevisionExhausted),
            Some(MessageId::NoteHistoryRevisionExhausted)
        );
        for outcome in [
            HistoryOutcome::NoOp,
            HistoryOutcome::StaleIgnored,
            HistoryOutcome::NoSuchTab,
            HistoryOutcome::PromptBlocked,
            HistoryOutcome::Rejected,
        ] {
            assert_eq!(history_error_text(outcome), None);
        }
    }

    #[component]
    fn HistoryErrorSyncProbe() -> impl IntoElement {
        let note = NoteUi::new(
            NoteSeed::default(),
            false,
            0,
            signal(false),
            crate::note::NoteFilePorts::new(
                crate::startup_migration::unavailable_selected_file_port(),
                crate::startup_migration::unavailable_existing_file_port(),
                crate::startup_migration::unavailable_selected_file_read_port(),
            ),
            signal(None),
            signal(HOME_ROUTE_ID),
        );
        let open = note
            .session
            .with(|session| session.new_note(NoteKind::Md))
            .expect("md");
        let generation = note
            .session
            .with(|session| session.mount_editor(open))
            .expect("mount");
        note.session
            .with(|session| session.edit_from_editor(open, generation, None, "body"))
            .expect("edit");
        note.sync();
        note.history_error
            .set(Some(MessageId::NoteHistoryRevisionExhausted));
        let before = note.history_error.get_untracked().is_some();
        note.sync();
        let after = note.history_error.get_untracked().is_some();
        let probe = format!("{before}-{after}");
        nsh_core::element::desktop::window()
            .id("history-probe-window")
            .title("History error probe")
            .content(move || text(probe.clone()).test_id("history-sync-probe"))
    }

    #[test]
    fn sync_clears_history_error() -> Result<(), String> {
        let config = EngineConfig {
            viewport: Size::new(Points(960.0), Points(640.0)),
            environment: Environment {
                os: Os::Linux,
                idiom: Idiom::Desktop,
                color_scheme: ColorScheme::Light,
                ..Environment::default()
            },
            ..EngineConfig::new(nsh_core::element::Root::of::<HistoryErrorSyncProbe>())
        };
        let mut app = Headless::start(config).map_err(|error| error.to_string())?;
        app.wait_for("id:history-sync-probe")?;
        let node = app
            .screen()
            .accessibility(Some("id:history-sync-probe"))?
            .expect("probe node");
        assert_eq!(node.name, "true-false");
        Ok(())
    }
}
