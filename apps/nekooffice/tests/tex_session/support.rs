use super::*;
use nekooffice_platform::ExistingFileCheckPort;
use nekooffice_platform::SelectedFilePort;
use nekooffice_platform::existing_file_replace::ExistingFileReplacePort;
use nsh_core::ImageData;
use nsh_core::PasteEvent;
use nsh_core::picker::PickedFile;

pub(super) const CLEAN: &str = "No unsaved changes (memory only; not saved)";
pub(super) const DIRTY: &str = "Unsaved changes — memory only, not saved";
pub(super) const CLEAN_SAVED: &str = "No unsaved changes (saved to file).";
pub(super) const DIRTY_SAVED: &str = "Unsaved changes — not saved to file.";

pub(super) fn start_english() -> Result<Headless, String> {
    start(Arc::new(FixedEnglish))
}

struct FixedLocale {
    tag: &'static str,
}

impl SystemLocalePort for FixedLocale {
    fn read(&self, _cancel: &SettingsCancelFlag) -> SystemLocaleRead {
        SystemLocaleRead::Candidates(vec![
            nekooffice_localization::LanguageTag::parse(self.tag).expect("tag"),
        ])
    }

    fn refresh_capability(&self) -> LocaleRefreshCapability {
        LocaleRefreshCapability::ManualOnly
    }
}

pub(super) fn start_locale(tag: &'static str) -> Result<Headless, String> {
    start(Arc::new(FixedLocale { tag }))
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

pub(super) fn start_mutable_with_save_port(
    tag: Arc<Mutex<String>>,
    calls: Arc<AtomicUsize>,
    port: Arc<dyn SelectedFilePort>,
) -> Result<Headless, String> {
    start_full(
        Arc::new(MutableLocale { tag, calls }),
        960.0,
        640.0,
        None,
        None,
        Some(port),
    )
}

pub(super) fn start_english_with_save_port(
    port: Arc<dyn SelectedFilePort>,
) -> Result<Headless, String> {
    start_full(Arc::new(FixedEnglish), 960.0, 640.0, None, None, Some(port))
}

pub(super) fn start_english_with_ports(
    selected: Arc<dyn SelectedFilePort>,
    existing: Arc<dyn ExistingFileCheckPort>,
    replace: Arc<dyn ExistingFileReplacePort>,
) -> Result<Headless, String> {
    start_ports_full(
        Arc::new(FixedEnglish),
        960.0,
        640.0,
        None,
        None,
        Some(selected),
        Some(existing),
        Some(replace),
    )
}

pub(super) fn start_chinese_sized_with_ports(
    width: f32,
    height: f32,
    selected: Arc<dyn SelectedFilePort>,
    existing: Arc<dyn ExistingFileCheckPort>,
    replace: Arc<dyn ExistingFileReplacePort>,
) -> Result<Headless, String> {
    start_ports_full(
        Arc::new(FixedChinese),
        width,
        height,
        None,
        None,
        Some(selected),
        Some(existing),
        Some(replace),
    )
}

pub(super) fn start_chinese_with_save_port(
    port: Arc<dyn SelectedFilePort>,
) -> Result<Headless, String> {
    start_full(Arc::new(FixedChinese), 960.0, 640.0, None, None, Some(port))
}

pub(super) fn start_chinese_sized_with_save_port(
    width: f32,
    height: f32,
    port: Arc<dyn SelectedFilePort>,
) -> Result<Headless, String> {
    start_full(
        Arc::new(FixedChinese),
        width,
        height,
        None,
        None,
        Some(port),
    )
}

pub(super) fn start_japanese_sized_with_save_port(
    width: f32,
    height: f32,
    port: Arc<dyn SelectedFilePort>,
) -> Result<Headless, String> {
    start_full(
        Arc::new(FixedJapanese),
        width,
        height,
        None,
        None,
        Some(port),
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
