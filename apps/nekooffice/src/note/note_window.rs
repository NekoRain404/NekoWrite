//! Window close signal effect, shared command shortcuts and palette keys.

use nsh_core::{
    element::desktop::WindowRef, element::on_key_with, element::on_key_with_handle, keymap::When,
    prelude::*,
};

use super::note_close_prompt;
use super::note_commands::{NoteCommandId, dispatch_keyboard_command};
use super::{CloseBlocked, IME_PENDING, NoteError, NoteUi};
use crate::settings::SettingsUi;

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn bind_window(note: NoteUi, win: &WindowRef) {
    bind_window_inner(note, win, None);
}

pub(crate) fn bind_window_with_settings(note: NoteUi, win: &WindowRef, settings: SettingsUi) {
    bind_window_inner(note, win, Some(settings));
}

fn bind_window_inner(note: NoteUi, win: &WindowRef, settings: Option<SettingsUi>) {
    let effect_win = win.clone();
    // The system/titlebar close callback only increments `close_requests`;
    // content logic owns the WindowRef and closes only after the final review.
    effect(move || {
        let requests = note.close_requests.get();
        if requests > 0 {
            let win = effect_win.clone();
            untracked(move || request_window_close(note, &win));
        }
    });
    let options = || KeyOptions {
        when: When::Always,
        ..Default::default()
    };
    on_key_with(
        "mod+shift+p",
        KeyOptions {
            when: When::Always,
            repeat: false,
            pass_through: false,
            ..Default::default()
        },
        move |_| {
            if !note.active_non_note_untracked() {
                note.open_palette_shortcut();
            }
        },
    );
    on_key_with(
        "mod+k",
        KeyOptions {
            when: When::Always,
            repeat: false,
            pass_through: false,
            ..Default::default()
        },
        move |_| dispatch_keyboard_command(&note, NoteCommandId::SearchTabs),
    );
    let up_note = note;
    let up = on_key_with_handle(
        "up",
        KeyOptions {
            when: When::Always,
            repeat: false,
            pass_through: true,
            ..Default::default()
        },
        move |_| {
            if up_note.search_open.get_untracked() {
                up_note.move_search_selection(-1);
            } else if up_note.palette_open.get_untracked()
                && !up_note.palette_composing.get_untracked()
            {
                up_note.move_palette_selection(-1);
            }
        },
    );
    let down_note = note;
    let down = on_key_with_handle(
        "down",
        KeyOptions {
            when: When::Always,
            repeat: false,
            pass_through: true,
            ..Default::default()
        },
        move |_| {
            if down_note.search_open.get_untracked() {
                down_note.move_search_selection(1);
            } else if down_note.palette_open.get_untracked()
                && !down_note.palette_composing.get_untracked()
            {
                down_note.move_palette_selection(1);
            }
        },
    );
    let search_open = note.search_open;
    let palette_open = note.palette_open;
    let palette_composing = note.palette_composing;
    effect(move || {
        let pass_through = up_down_pass_through(
            search_open.get(),
            palette_open.get(),
            palette_composing.get(),
        );
        up.set_pass_through(pass_through);
        down.set_pass_through(pass_through);
    });
    let save_focus_note = note;
    effect(move || {
        if save_focus_note.save_pending() {
            return;
        }
        if let Some(generation) = save_focus_note.palette_after_save_generation() {
            save_focus_note.finish_palette_save_focus(generation);
        }
    });
    let tab_refs_note = note;
    effect(move || {
        let open_tabs = tab_refs_note
            .view
            .get()
            .tabs
            .into_iter()
            .map(|tab| tab.open)
            .collect::<Vec<_>>();
        tab_refs_note.retain_tab_refs(&open_tabs);
    });
    let repair_note = note;
    effect(move || {
        if !repair_note.palette_open.get() {
            return;
        }
        let _ = repair_note.view.get();
        let _ = repair_note.save_phase.get();
        let _ = repair_note.open_pending.get();
        let _ = repair_note.save_copy_phase.get();
        let _ = repair_note.panel_open.get();
        let _ = repair_note.rename_open.get();
        let _ = repair_note.rename_composing.get();
        let _ = repair_note.file_lease_epoch.get();
        repair_note.repair_palette_selection();
    });
    on_key_with(
        "escape",
        KeyOptions {
            when: When::Always,
            repeat: false,
            pass_through: true,
            ..Default::default()
        },
        move |_| handle_escape(note, settings),
    );
    on_key_with("mod+n", options(), move |_| {
        dispatch_keyboard_command(&note, NoteCommandId::NewMd);
    });
    on_key_with("mod+s", options(), move |_| {
        dispatch_keyboard_command(&note, NoteCommandId::Save);
    });
    on_key_with("mod+w", options(), move |_| {
        dispatch_keyboard_command(&note, NoteCommandId::CloseTab);
    });
    let undo_note = note;
    let undo = on_key_with_handle(
        "mod+z",
        KeyOptions {
            when: When::Always,
            repeat: false,
            pass_through: true,
            ..Default::default()
        },
        move |_| undo_note.tex_history_shortcut(false),
    );
    let redo_note = note;
    let redo = on_key_with_handle(
        "mod+shift+z",
        KeyOptions {
            when: When::Always,
            repeat: false,
            pass_through: true,
            ..Default::default()
        },
        move |_| redo_note.tex_history_shortcut(true),
    );
    let undo_pass_note = note;
    effect(move || {
        let active_tex = undo_pass_note.view.get().active_tex.is_some();
        let pass_through = tex_history_pass_through(active_tex);
        undo.set_pass_through(pass_through);
        redo.set_pass_through(pass_through);
    });
    on_key_with("mod+tab", options(), move |_| {
        if note.search_open.get_untracked() || note.palette_open.get_untracked() {
            return;
        }
        note.cycle_tabs(1);
    });
    on_key_with("mod+shift+tab", options(), move |_| {
        if note.search_open.get_untracked() || note.palette_open.get_untracked() {
            return;
        }
        note.cycle_tabs(-1);
    });
}

/// Window Escape entry: the Settings path is closed only when dispatch allows.
fn handle_escape(note: NoteUi, settings: Option<SettingsUi>) {
    let settings_visible = settings.is_some_and(|settings| settings.panel_visible.get_untracked());
    dispatch_escape(note, settings_visible, || {
        if let Some(settings) = settings {
            settings.close_panel();
        }
    });
}

/// Search, palette and every active composition own Escape first. A live close
/// prompt may cancel before history or Settings, but only when no higher owner
/// is active; without a prompt, history keeps its branch before Settings.
fn dispatch_escape(note: NoteUi, settings_visible: bool, close_settings: impl FnOnce()) {
    if note.search_open.get_untracked()
        || note.search_composing.get_untracked()
        || note.palette_open.get_untracked()
        || note.palette_composing.get_untracked()
        || note.rename_composing.get_untracked()
    {
        return;
    }
    if note_close_prompt::handle_escape(note) {
        return;
    }
    if note.history_open.get_untracked() {
        if note.history_restore_pending.get_untracked() {
            return;
        }
        if note
            .view
            .get_untracked()
            .active_doc
            .as_ref()
            .is_some_and(|doc| doc.input_pending)
        {
            return;
        }
        note.close_save_history();
        return;
    }
    if settings_visible && note.settings_escape_ready() {
        close_settings();
    }
}

fn tex_history_pass_through(active_tex: bool) -> bool {
    !active_tex
}

fn up_down_pass_through(search_open: bool, palette_open: bool, palette_composing: bool) -> bool {
    !search_open && !(palette_open && !palette_composing)
}

fn request_window_close(note: NoteUi, win: &WindowRef) {
    if note.trash_reservation_active() || note.trash_panel_busy_untracked() {
        note.set_trash_busy_status();
        return;
    }
    if note.palette_open.get_untracked() {
        note.close_palette_for_window();
    }
    if note.search_open.get_untracked() {
        note.close_search_for_window();
    }
    if note.history_close_blocked() {
        return;
    }
    if note.save_close_blocked() {
        return;
    }
    if note.prompt_live_untracked() {
        // A repeated system close request never replaces the live prompt.
        return;
    }
    note.invalidate_open();
    note.invalidate_save_copy();
    let active_before = note.session.with(|session| session.active());
    let result = note.session.with(|session| session.begin_close_window());
    match result {
        Ok(progress) => {
            note_close_prompt::handle_progress(note, progress, true, Some(win), active_before)
        }
        Err(NoteError::PromptActive) => {}
        Err(NoteError::InputPending(_)) => {
            note.close_blocked.set(Some(CloseBlocked::InputPending));
            note.status.set(Some(IME_PENDING.to_owned()));
        }
        Err(_) => {}
    }
}

#[cfg(test)]
#[path = "note_window_tests.rs"]
mod tests;

#[cfg(test)]
mod pass_through_tests {
    use super::{tex_history_pass_through, up_down_pass_through};

    #[test]
    fn up_down_pass_through_freezes_search_palette_and_composition_precedence() {
        assert!(up_down_pass_through(false, false, false));
        assert!(!up_down_pass_through(true, false, false));
        assert!(!up_down_pass_through(false, true, false));
        assert!(up_down_pass_through(false, true, true));
        assert!(!up_down_pass_through(true, true, true));
    }

    #[test]
    fn note_and_other_non_tex_contexts_receive_native_undo_keys() {
        assert!(tex_history_pass_through(false));
        assert!(!tex_history_pass_through(true));
    }
}
