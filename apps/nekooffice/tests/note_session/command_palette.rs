use super::*;

#[path = "command_palette/basic.rs"]
mod basic;
#[path = "command_palette/guards.rs"]
mod guards;
#[path = "command_palette/stale.rs"]
mod stale;

pub(super) const PALETTE: &str = "id:command-palette";
pub(super) const INPUT: &str = "id:command-palette-input";
pub(super) const NEW_MD: &str = "id:command-palette-item-note.new-md";
pub(super) const SAVE: &str = "id:command-palette-item-note.save";
pub(super) const CLOSE_TAB: &str = "id:command-palette-item-note.close-tab";
pub(super) const SEARCH_TABS: &str = "id:command-palette-item-note.search-tabs";

pub(super) fn palette_input(app: &Headless) -> String {
    app.screen()
        .input_field_text(INPUT)
        .expect("palette input")
        .unwrap_or("")
        .to_owned()
}

pub(super) fn open_palette(app: &mut Headless) -> Result<(), String> {
    app.press_key("mod+shift+p")?;
    app.wait_for(PALETTE)
}

pub(super) fn selected_is(app: &Headless, selector: &str) -> Result<bool, String> {
    Ok(app.screen().active_descendant(INPUT)? == Some(app.screen().id(selector)?))
}

pub(super) fn start_with_open_ticket_seed(seed: u64) -> Result<Headless, String> {
    let probe: std::sync::Arc<dyn nekooffice_migration::RootProbe + Send + Sync> =
        std::sync::Arc::new(super::AbsentProbe);
    let props = nekooffice_app::AppProps::new(nekooffice_migration::StartupPlan::empty(), probe)
        .with_note_open_ticket_seed(seed);
    super::start_with_props(props)
}
