use super::support::*;
use super::*;
use nekooffice_localization::builtin::builtin_catalogs;
use nekooffice_localization::{LanguageTag, Message, MessageId};

const EDIT_REJECTED: [(&str, &str); 6] = [
    (
        "en",
        "Edit rejected; the source was restored to the last accepted memory text.",
    ),
    ("zh-CN", "编辑被拒绝；源码已恢复为上次接受的内存文本。"),
    ("zh-TW", "編輯遭拒；原始碼已還原為上次接受的記憶體文字。"),
    (
        "ja",
        "編集が拒否されたため、ソースを最後に受け付けられたメモリ内テキストに戻しました。",
    ),
    (
        "ko",
        "편집이 거부되어 소스를 마지막으로 수락된 메모리 텍스트로 되돌렸습니다.",
    ),
    (
        "es",
        "Edición rechazada; el código fuente se restauró al último texto en memoria aceptado.",
    ),
];

fn frozen_edit_rejected(locale: &str) -> &'static str {
    EDIT_REJECTED
        .iter()
        .find(|(tag, _)| *tag == locale)
        .map(|(_, text)| *text)
        .expect("known locale")
}

fn localized(locale: &str, id: MessageId) -> String {
    builtin_catalogs()
        .expect("builtins")
        .resolve(&LanguageTag::parse(locale).unwrap())
        .expect("resolve")
        .render(&Message::new(id))
        .expect("render")
}

#[test]
fn home_creates_memory_only_tex_tab_and_edits_with_model_undo() -> Result<(), String> {
    let mut app = start_english()?;
    assert!(present(&app, "id:note-home-new-latex")?);
    new_tex(&mut app)?;

    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX");
    assert_eq!(
        text(&app, "id:tex-source-badge"),
        "LaTeX source — memory only"
    );
    assert_eq!(text(&app, "id:tex-dirty-status"), CLEAN);
    assert_eq!(editor(&app), "");
    assert!(present(&app, "id:tex-document-panel")?);
    assert!(!present(&app, "id:note-document-panel")?);
    assert!(!present(&app, "id:note-editor")?);
    assert!(!present(&app, "id:note-save")?);
    assert!(!present(&app, "id:note-save-copy")?);
    assert!(!present(&app, "id:note-rename")?);
    assert!(!present(&app, "id:note-history")?);
    assert!(!enabled(&app, "id:tex-undo")?);
    assert!(!enabled(&app, "id:tex-redo")?);
    assert_eq!(text(&app, "id:tex-undo"), "Undo LaTeX edit");
    assert_eq!(text(&app, "id:tex-redo"), "Redo LaTeX edit");

    let body = "\\documentclass{article}\n\\unknowncommand{文}\n";
    paste(&mut app, body)?;
    assert_eq!(editor(&app), body);
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    assert!(enabled(&app, "id:tex-undo")?);

    app.press("id:tex-undo")?;
    assert_eq!(editor(&app), "");
    assert_eq!(text(&app, "id:tex-dirty-status"), DIRTY);
    assert!(!enabled(&app, "id:tex-undo")?);
    assert!(enabled(&app, "id:tex-redo")?);

    app.press("id:tex-redo")?;
    assert_eq!(editor(&app), body);
    assert_eq!(text(&app, "id:note-tab-1"), "#1 Untitled LaTeX •");
    Ok(())
}

#[test]
fn chinese_locale_rerenders_tex_title_badge_and_accessible_editor_label() -> Result<(), String> {
    let mut app = start_chinese()?;
    wait_text(&mut app, "id:note-home-new-latex", "新建 LaTeX 文档")?;
    new_tex(&mut app)?;
    assert_eq!(text(&app, "id:note-tab-1"), "#1 未命名 LaTeX");
    assert_eq!(text(&app, "id:note-tab-close-1"), "关闭 #1 未命名 LaTeX");
    assert_eq!(text(&app, "id:tex-source-badge"), "LaTeX 源码 — 仅内存");
    assert_eq!(text(&app, "id:tex-undo"), "撤销 LaTeX 编辑");
    assert_eq!(text(&app, "id:tex-editor"), "LaTeX 源码");
    Ok(())
}

#[test]
fn refused_tex_callback_restores_text_and_shows_existing_edit_error() -> Result<(), String> {
    let mut app = start_english()?;
    new_tex(&mut app)?;
    paste(&mut app, "accepted")?;
    paste(&mut app, "bad\0text")?;
    assert_eq!(
        text(&app, "id:tex-edit-error"),
        "Edit rejected; the source was restored to the last accepted memory text."
    );
    assert_eq!(editor(&app), "accepted");
    paste(&mut app, "accepted again")?;
    assert!(!present(&app, "id:tex-edit-error")?);
    assert_eq!(editor(&app), "acceptedaccepted again");
    Ok(())
}

#[test]
fn six_locales_render_frozen_tex_edit_rejected_and_restore_state() -> Result<(), String> {
    for (locale, expected) in EDIT_REJECTED {
        assert_eq!(
            localized(locale, MessageId::NoteEditRejected),
            expected,
            "{locale} builtin catalog"
        );
        let mut app = start_locale(locale)?;
        new_tex(&mut app)?;
        paste(&mut app, "accepted")?;
        let dirty = localized(locale, MessageId::NoteStatusDirty);
        assert_eq!(text(&app, "id:tex-dirty-status"), dirty, "{locale}");

        paste(&mut app, "bad\0text")?;
        wait_text(&mut app, "id:tex-edit-error", expected)?;
        assert_eq!(text(&app, "id:tex-edit-error"), expected, "{locale}");
        assert_eq!(editor(&app), "accepted", "{locale} restored");
        assert_eq!(text(&app, "id:tex-dirty-status"), dirty, "{locale} dirty");
        assert!(
            text(&app, "id:note-tab-1").ends_with(" •"),
            "{locale} dirty tab title"
        );
        assert!(
            !editor(&app).contains("bad"),
            "{locale} rejected text written"
        );

        assert!(enabled(&app, "id:tex-undo")?, "{locale} undo enabled");
        app.press("id:tex-undo")?;
        assert_eq!(
            editor(&app),
            "",
            "{locale} undo must skip the rejected edit"
        );
        assert!(!enabled(&app, "id:tex-undo")?, "{locale} undo exhausted");
        assert!(enabled(&app, "id:tex-redo")?, "{locale} redo enabled");
        app.press("id:tex-redo")?;
        assert_eq!(
            editor(&app),
            "accepted",
            "{locale} redo must not replay the rejected edit"
        );

        paste(&mut app, "fixed")?;
        assert!(!present(&app, "id:tex-edit-error")?, "{locale} cleared");
        assert_eq!(editor(&app), "acceptedfixed", "{locale} valid input");
    }
    Ok(())
}

#[test]
fn live_locale_switch_updates_tex_edit_rejected_while_error_stays() -> Result<(), String> {
    let tag = Arc::new(Mutex::new("ja".to_owned()));
    let calls = Arc::new(AtomicUsize::new(0));
    let mut app = start_mutable(tag.clone(), calls.clone())?;
    wait_text(&mut app, "id:note-home-new-latex", "新しい LaTeX 文書")?;
    new_tex(&mut app)?;
    paste(&mut app, "accepted")?;
    paste(&mut app, "bad\0text")?;
    wait_text(&mut app, "id:tex-edit-error", frozen_edit_rejected("ja"))?;

    for locale in ["zh-CN", "zh-TW", "ja", "ko", "es", "en"] {
        switch_locale(&tag, &mut app, locale)?;
        wait_text(&mut app, "id:tex-edit-error", frozen_edit_rejected(locale))?;
        assert!(present(&app, "id:tex-edit-error")?, "{locale} error stays");
        assert_eq!(editor(&app), "accepted", "{locale} body unchanged");
        assert_eq!(
            text(&app, "id:tex-dirty-status"),
            localized(locale, MessageId::NoteStatusDirty),
            "{locale} dirty stays"
        );
    }

    paste(&mut app, "fixed")?;
    assert!(!present(&app, "id:tex-edit-error")?);
    assert_eq!(editor(&app), "acceptedfixed");
    Ok(())
}
