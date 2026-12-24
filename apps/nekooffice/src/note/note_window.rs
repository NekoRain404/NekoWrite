//! Window close signal effect and Ctrl+S shortcut.

use nsh_core::{
    element::desktop::WindowRef, element::on_key_with_handle, keymap::When, prelude::*,
};

use super::note_close_prompt;
use super::{IME_PENDING, NoteError, NoteUi};

pub(crate) fn bind_window(note: NoteUi, win: &WindowRef) {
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
    let open_search = note;
    on_key_with(
        "mod+k",
        KeyOptions {
            when: When::Always,
            repeat: false,
            pass_through: false,
            ..Default::default()
        },
        move |_| open_search.open_search(),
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
            }
        },
    );
    let search_open = note.search_open;
    effect(move || {
        let open = search_open.get();
        up.set_pass_through(!open);
        down.set_pass_through(!open);
    });
    on_key_with(
        "mod+n",
        KeyOptions {
            when: When::Always,
            repeat: false,
            pass_through: false,
            ..Default::default()
        },
        move |_| {
            if note.search_open.get_untracked() {
                return;
            }
            note.new_note_shortcut();
        },
    );
    on_key_with("mod+s", options(), move |_| {
        if note.search_open.get_untracked() {
            return;
        }
        note.save_shortcut();
    });
    on_key_with("mod+w", options(), move |_| {
        if note.search_open.get_untracked() {
            return;
        }
        note.close_active_tab();
    });
    on_key_with("mod+tab", options(), move |_| {
        if note.search_open.get_untracked() {
            return;
        }
        note.cycle_tabs(1);
    });
    on_key_with("mod+shift+tab", options(), move |_| {
        if note.search_open.get_untracked() {
            return;
        }
        note.cycle_tabs(-1);
    });
}

fn request_window_close(note: NoteUi, win: &WindowRef) {
    if note.search_open.get_untracked() {
        note.close_search_for_window();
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
            note.close_blocked.set(Some(IME_PENDING.to_owned()));
            note.status.set(Some(IME_PENDING.to_owned()));
        }
        Err(_) => {}
    }
}

#[cfg(test)]
#[path = "note_window_tests.rs"]
mod tests;
