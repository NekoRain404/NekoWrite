use super::*;
use nsh_core::ImageData;
use nsh_core::PasteEvent;
use nsh_core::picker::PickedFile;

pub(super) const CLEAN: &str = "No unsaved changes (memory only; not saved)";
pub(super) const DIRTY: &str = "Unsaved changes — memory only, not saved";

pub(super) fn start_english() -> Result<Headless, String> {
    start(Arc::new(FixedEnglish))
}

pub(super) fn start_chinese() -> Result<Headless, String> {
    start(Arc::new(FixedChinese))
}

pub(super) fn start_chinese_sized(width: f32, height: f32) -> Result<Headless, String> {
    start_sized(Arc::new(FixedChinese), width, height)
}

pub(super) fn start_japanese_sized(width: f32, height: f32) -> Result<Headless, String> {
    start_sized(Arc::new(FixedJapanese), width, height)
}

pub(super) fn start_english_ticket(seed: u64) -> Result<Headless, String> {
    start_configured(Arc::new(FixedEnglish), 960.0, 640.0, Some(seed), None)
}

pub(super) fn start_english_sequence(documents: u64, displays: u64) -> Result<Headless, String> {
    start_configured(
        Arc::new(FixedEnglish),
        960.0,
        640.0,
        None,
        Some((documents, displays)),
    )
}

pub(super) fn picked_tex(name: &str, bytes: &[u8]) -> PickedFile {
    PickedFile::new(name, "text/x-tex", ImageData::new(bytes.to_vec()))
}

pub(super) fn begin_open_latex(app: &mut Headless) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    app.press("id:note-home-open-latex")?;
    Ok(())
}

pub(super) fn new_tex(app: &mut Headless) -> Result<(), String> {
    app.wait_for("id:page-home")?;
    app.press("id:note-home-new-latex")?;
    app.wait_for("id:tex-editor")?;
    Ok(())
}

pub(super) fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:tex-editor", &PasteEvent::new(text))
}

pub(super) fn text(app: &Headless, selector: &str) -> String {
    app.screen()
        .accessibility(Some(selector))
        .expect("valid selector")
        .map(|node| node.name)
        .unwrap_or_default()
}

pub(super) fn present(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().matches(selector)
}

pub(super) fn editor(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:tex-editor")
        .expect("one TeX editor")
        .unwrap_or("")
        .to_owned()
}

pub(super) fn enabled(app: &Headless, selector: &str) -> Result<bool, String> {
    app.screen().enabled(selector)
}

pub(super) fn go_home(app: &mut Headless) -> Result<(), String> {
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    Ok(())
}

pub(super) fn wait_text(app: &mut Headless, selector: &str, expected: &str) -> Result<(), String> {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if text(app, selector) == expected {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!("timed out waiting for {selector} == {expected:?}"));
        }
        app.next_change(Duration::from_millis(20))?;
    }
}
