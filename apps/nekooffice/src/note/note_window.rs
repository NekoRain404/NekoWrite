//! Window close signal effect and Ctrl+S shortcut.

use nsh_core::{element::desktop::WindowRef, keymap::When, prelude::*};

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
    on_key_with(
        "mod+n",
        KeyOptions {
            when: When::Always,
            repeat: false,
            pass_through: false,
            ..Default::default()
        },
        move |_| note.new_note_shortcut(),
    );
    on_key_with("mod+s", options(), move |_| note.save_shortcut());
    on_key_with("mod+w", options(), move |_| note.close_active_tab());
    on_key_with("mod+tab", options(), move |_| note.cycle_tabs(1));
    on_key_with("mod+shift+tab", options(), move |_| note.cycle_tabs(-1));
}

fn request_window_close(note: NoteUi, win: &WindowRef) {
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
