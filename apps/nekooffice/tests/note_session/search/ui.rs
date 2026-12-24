use super::super::*;

fn go_home(app: &mut Headless) -> Result<(), String> {
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    Ok(())
}

fn open_named(app: &mut Headless, name: &str, body: &str) -> Result<(), String> {
    crate::save_copy::open_copy(app, name, body)?;
    Ok(())
}

fn search_input(app: &Headless) -> String {
    app.screen()
        .input_field_text("id:note-search-input")
        .expect("input")
        .unwrap_or("")
        .to_owned()
}

#[test]
fn search_modal_opens_focuses_input_and_shows_results() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "alpha.md", "first needle")?;
    go_home(&mut app)?;
    open_named(&mut app, "beta.mdx", "second needle")?;
    app.press_key("mod+k")?;
    app.wait_for("id:note-search-overlay")?;
    assert!(present(&app, "id:note-search-input")?);
    assert!(present(&app, "id:note-search-close")?);
    assert!(!present(&app, "id:note-search-clear")?);
    assert_eq!(
        view_text(&app, "id:note-search-empty"),
        "Type to search open Markdown tabs."
    );
    app.press_key("n")?;
    assert_eq!(search_input(&app), "n");
    app.type_text("id:note-search-input", "e")?;
    assert_eq!(search_input(&app), "ne");
    app.type_text("id:note-search-input", "edle")?;
    assert_eq!(search_input(&app), "needle");
    assert_eq!(view_text(&app, "id:note-search-count"), "2 matches");
    assert!(present(&app, "id:note-search-result-1")?);
    assert_eq!(
        view_text(&app, "id:note-search-result-title-1"),
        "#1 alpha.md"
    );
    assert_eq!(
        view_text(&app, "id:note-search-result-position-1"),
        "Line 1"
    );
    assert_eq!(
        view_text(&app, "id:note-search-result-snippet-1"),
        "first needle"
    );
    assert_eq!(
        view_text(&app, "id:note-search-result-title-2"),
        "#2 beta.mdx"
    );
    let active = app.screen().active_descendant("id:note-search-input")?;
    assert_eq!(active, Some(app.screen().id("id:note-search-result-1")?));
    let state = app
        .screen()
        .accessibility_state("id:note-search-result-1")?;
    assert!(state.selected);
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-search-result-1"))?
            .expect("row")
            .name,
        "#1 alpha.md; Line 1; first needle"
    );
    app.press_key("down")?;
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-2")?)
    );
    assert!(
        app.screen()
            .accessibility_state("id:note-search-result-2")?
            .selected
    );
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    app.press_key("x")?;
    assert_eq!(editor_text(&app), "second needlex");
    Ok(())
}

#[test]
fn home_escape_restores_focus_to_new_markdown_button() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    app.press_key("mod+k")?;
    app.wait_for("id:note-search-overlay")?;
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-search-overlay"))?
            .expect("overlay")
            .role,
        Some(nsh_core::AccessibilityRole::Dialog)
    );
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-search-overlay"))?
            .expect("overlay")
            .name,
        "Search open Markdown tabs"
    );
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    app.press_key("enter")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD");
    Ok(())
}

fn open_search(app: &mut Headless) -> Result<(), String> {
    app.press_key("mod+k")?;
    app.wait_for("id:note-search-overlay")?;
    Ok(())
}

fn type_query(app: &mut Headless, query: &str) -> Result<(), String> {
    app.type_text("id:note-search-input", query)
}

#[test]
fn count_empty_and_no_results_matrix_uses_exact_copy() -> Result<(), String> {
    let mut empty = start_headless()?;
    empty.wait_for("id:page-home")?;
    open_search(&mut empty)?;
    assert!(!present(&empty, "id:note-search-count")?);
    assert!(!present(&empty, "id:note-search-no-results")?);
    assert_eq!(
        view_text(&empty, "id:note-search-empty"),
        "No Markdown tabs are open."
    );
    type_query(&mut empty, "anything")?;
    assert!(!present(&empty, "id:note-search-count")?);
    assert_eq!(
        view_text(&empty, "id:note-search-empty"),
        "No Markdown tabs are open."
    );
    assert!(!present(&empty, "id:note-search-no-results")?);
    assert!(present(&empty, "id:note-search-clear")?);
    empty.press_key("escape")?;
    empty.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;

    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "needle")?;
    open_search(&mut app)?;
    assert!(!present(&app, "id:note-search-count")?);
    assert!(!present(&app, "id:note-search-no-results")?);
    assert_eq!(
        view_text(&app, "id:note-search-empty"),
        "Type to search open Markdown tabs."
    );
    assert!(!present(&app, "id:note-search-clear")?);
    type_query(&mut app, "zzz")?;
    assert!(!present(&app, "id:note-search-count")?);
    assert!(!present(&app, "id:note-search-empty")?);
    assert_eq!(
        view_text(&app, "id:note-search-no-results"),
        "No matches in open Markdown tabs."
    );
    assert!(!present(&app, "id:note-search-results")?);
    assert!(!present(&app, "id:note-search-error")?);
    app.press("id:note-search-clear")?;
    assert_eq!(search_input(&app), "");
    assert!(!present(&app, "id:note-search-results")?);
    assert_eq!(
        view_text(&app, "id:note-search-empty"),
        "Type to search open Markdown tabs."
    );
    type_query(&mut app, "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "1 match");
    assert!(!present(&app, "id:note-search-error")?);
    app.press("id:note-search-clear")?;
    type_query(&mut app, "e")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "4 matches");
    Ok(())
}

#[test]
fn over_limit_count_and_first_hundred_rows_only() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    let body = "x ".repeat(120);
    open_named(&mut app, "many.md", &body)?;
    open_search(&mut app)?;
    type_query(&mut app, "x")?;
    assert_eq!(
        view_text(&app, "id:note-search-count"),
        "Showing first 100 of 120 matches."
    );
    assert!(present(&app, "id:note-search-result-1")?);
    assert!(present(&app, "id:note-search-result-100")?);
    assert!(!present(&app, "id:note-search-result-101")?);
    let state = app.screen().layout("id:note-search-results")?;
    assert!(state.is_some());
    Ok(())
}

#[test]
fn focus_trap_cycles_input_clear_close_and_skips_rows() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "needle")?;
    go_home(&mut app)?;
    open_named(&mut app, "two.md", "needle")?;
    open_search(&mut app)?;
    type_query(&mut app, "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "2 matches");

    // input -> Clear -> Close -> input. Result rows are not Tab stops.
    app.press_key("tab")?;
    app.press_key("enter")?;
    assert_eq!(search_input(&app), "");
    assert!(present(&app, "id:note-search-overlay")?);
    assert!(!present(&app, "id:note-search-results")?);
    // Clear returned focus to the input.
    app.press_key("n")?;
    assert_eq!(search_input(&app), "n");
    app.type_text("id:note-search-input", "eedle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "2 matches");

    app.press_key("tab")?; // Clear
    app.press_key("tab")?; // Close
    app.press_key("tab")?; // wraps to input
    app.press_key("q")?;
    assert_eq!(search_input(&app), "needleq");
    app.wait_for("id:note-search-no-results")?;

    app.press_key("shift+tab")?; // reverse wraps to Close
    app.press_key("enter")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    app.press_key("z")?;
    assert_eq!(editor_text(&app), "needlez");
    Ok(())
}

#[test]
fn empty_query_tab_trap_only_reaches_close() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "body")?;
    open_search(&mut app)?;
    assert!(!present(&app, "id:note-search-clear")?);
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    app.press_key("z")?;
    assert_eq!(editor_text(&app), "bodyz");
    Ok(())
}

#[test]
fn composition_disables_clear_and_close_and_first_escape_is_noop() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "needle")?;
    open_search(&mut app)?;
    type_query(&mut app, "n")?;
    let count_before = view_text(&app, "id:note-search-count");
    assert_eq!(count_before, "2 matches");
    app.compose("id:note-search-input", "ni")?;
    assert!(present(&app, "id:note-search-clear")?);
    assert!(!app.screen().enabled("id:note-search-clear")?);
    assert!(!app.screen().enabled("id:note-search-close")?);
    assert_eq!(view_text(&app, "id:note-search-count"), count_before);
    app.press_key("escape")?;
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(view_text(&app, "id:note-search-count"), count_before);
    assert!(present(&app, "id:note-search-clear")?);
    assert!(!app.screen().enabled("id:note-search-clear")?);
    assert!(!app.screen().enabled("id:note-search-close")?);
    let _ = app.press("id:note-search-clear");
    let _ = app.press("id:note-search-close");
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(view_text(&app, "id:note-search-count"), count_before);
    app.press_key("tab")?;
    app.press_key("tab")?;
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(search_input(&app), "n");
    app.compose("id:note-search-input", "")?;
    assert_eq!(search_input(&app), "n");
    assert!(app.screen().enabled("id:note-search-clear")?);
    assert!(app.screen().enabled("id:note-search-close")?);
    app.press_key("x")?;
    assert_eq!(search_input(&app), "nx");
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    assert_eq!(editor_text(&app), "needle");
    Ok(())
}

#[test]
fn repeated_ctrl_k_selects_utf16_query_and_composing_only_focuses() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "needle")?;
    open_search(&mut app)?;
    type_query(&mut app, "alpha")?;
    app.press_key("mod+k")?;
    app.press_key("x")?;
    assert_eq!(search_input(&app), "x");
    app.press("id:note-search-clear")?;
    app.paste("id:note-search-input", &nsh_core::PasteEvent::new("a😀b"))?;
    app.press_key("mod+k")?;
    app.press_key("z")?;
    assert_eq!(search_input(&app), "z");
    app.press("id:note-search-clear")?;
    type_query(&mut app, "alpha")?;
    app.compose("id:note-search-input", "ni")?;
    app.press_key("mod+k")?;
    app.compose("id:note-search-input", "")?;
    app.press_key("y")?;
    assert_eq!(search_input(&app), "alphay");
    app.press_key("escape")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn input_max_length_256_and_backdrop_absorbs_pointer() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "needle")?;
    go_home(&mut app)?;
    open_named(&mut app, "two.md", "needle")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "two.md");
    open_search(&mut app)?;
    type_query(&mut app, &"é".repeat(260))?;
    assert_eq!(search_input(&app).chars().count(), 256);
    assert!(!present(&app, "id:note-search-results")?);
    let before = search_input(&app);
    let covered = app
        .press("id:note-tab-1")
        .expect_err("background tab must be covered by the modal");
    assert!(covered.contains("covered"), "{covered}");
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(search_input(&app), before);
    assert_eq!(view_text(&app, "id:note-doc-title"), "two.md");
    app.press("id:note-search-clear")?;
    type_query(&mut app, "needle")?;
    app.press("id:note-search-result-1")?;
    wait_text(&mut app, "id:note-doc-title", "one.md")?;
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(search_input(&app), "needle");
    assert_eq!(view_text(&app, "id:note-search-count"), "2 matches");
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-1")?)
    );
    Ok(())
}

#[test]
fn layout_accessibility_and_selected_style_fit_960x640() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    let body = "needle\n".repeat(80);
    open_named(&mut app, "many.md", &body)?;
    open_search(&mut app)?;
    let input_node = app
        .screen()
        .accessibility(Some("id:note-search-input"))?
        .expect("input accessibility");
    assert_eq!(input_node.name, "Search open Markdown tabs");
    assert!(
        app.screen().matches("text:Search open Markdown tabs")?,
        "placeholder copy"
    );
    type_query(&mut app, "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "80 matches");
    assert_eq!(
        app.screen()
            .accessibility(Some("id:note-search-result-1"))?
            .expect("row")
            .role,
        Some(nsh_core::AccessibilityRole::Button)
    );
    let tab = app
        .screen()
        .layout("id:note-tab-1")?
        .expect("tab layout")
        .bounds;
    let tab_bottom = tab.origin.y.0 + tab.size.height.0;
    let input = app
        .screen()
        .layout("id:note-search-input")?
        .expect("input layout");
    let close = app
        .screen()
        .layout("id:note-search-close")?
        .expect("close layout");
    let results = app
        .screen()
        .layout("id:note-search-results")?
        .expect("results layout");
    for (selector, layout) in [("input", &input), ("close", &close), ("results", &results)] {
        assert!(!layout.hidden && !layout.clipped, "{selector}: {layout:?}");
        let b = layout.bounds;
        assert!(
            b.origin.x.0 >= 0.0 && b.origin.y.0 >= 0.0,
            "{selector}: {b:?}"
        );
        assert!(
            b.origin.x.0 + b.size.width.0 <= 960.0 && b.origin.y.0 + b.size.height.0 <= 640.0,
            "{selector}: {b:?}"
        );
    }
    let panel_left = input.bounds.origin.x.0 - 12.0;
    let panel_right = close.bounds.origin.x.0 + close.bounds.size.width.0 + 12.0;
    let panel_top = input.bounds.origin.y.0 - 12.0;
    let panel_bottom = results.bounds.origin.y.0 + results.bounds.size.height.0 + 12.0;
    assert!(panel_left >= 24.0, "panel_left={panel_left}");
    assert!(panel_right <= 960.0 - 24.0, "panel_right={panel_right}");
    assert!(
        panel_right - panel_left <= 720.0,
        "width={}",
        panel_right - panel_left
    );
    assert!(
        panel_top >= tab_bottom,
        "panel_top={panel_top} tab_bottom={tab_bottom}"
    );
    assert!(panel_bottom <= 640.0, "panel_bottom={panel_bottom}");
    assert!(
        results.bounds.size.height.0 <= 260.5,
        "results height={}",
        results.bounds.size.height.0
    );
    assert!(results.bounds.size.height.0 > 0.0);

    let selected_bg = app
        .screen()
        .view_style("id:note-search-result-1")?
        .expect("row 1 style")
        .background_color;
    let unselected_bg = app
        .screen()
        .view_style("id:note-search-result-2")?
        .expect("row 2 style")
        .background_color;
    assert_ne!(selected_bg, unselected_bg);
    app.press_key("down")?;
    assert_eq!(
        app.screen()
            .view_style("id:note-search-result-2")?
            .expect("row 2 style")
            .background_color,
        selected_bg
    );
    assert_eq!(
        app.screen()
            .view_style("id:note-search-result-1")?
            .expect("row 1 style")
            .background_color,
        unselected_bg
    );
    Ok(())
}

#[test]
fn title_hits_use_title_position_and_whitespace_query_hides_clear() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "UniqueTitle.md", "other body")?;
    open_search(&mut app)?;
    app.type_text("id:note-search-input", "uniquetitle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "1 match");
    assert_eq!(
        view_text(&app, "id:note-search-result-title-1"),
        "#1 UniqueTitle.md"
    );
    assert_eq!(view_text(&app, "id:note-search-result-position-1"), "Title");
    assert_eq!(
        view_text(&app, "id:note-search-result-snippet-1"),
        "UniqueTitle.md"
    );
    app.press("id:note-search-clear")?;
    app.type_text("id:note-search-input", "   ")?;
    assert_eq!(search_input(&app), "   ");
    assert!(!present(&app, "id:note-search-clear")?);
    assert!(!present(&app, "id:note-search-count")?);
    assert!(!present(&app, "id:note-search-no-results")?);
    assert!(!present(&app, "id:note-search-results")?);
    assert_eq!(
        view_text(&app, "id:note-search-empty"),
        "Type to search open Markdown tabs."
    );
    // With a whitespace query Clear is hidden and out of the Tab cycle, so
    // Tab reaches Close directly and Enter closes instead of clearing.
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for_gone("id:note-search-overlay", Duration::from_secs(2))?;
    assert_eq!(editor_text(&app), "other body");
    app.press_key("x")?;
    assert_eq!(editor_text(&app), "other bodyx");
    open_search(&mut app)?;
    assert_eq!(search_input(&app), "");
    assert!(!present(&app, "id:note-search-clear")?);
    assert_eq!(
        view_text(&app, "id:note-search-empty"),
        "Type to search open Markdown tabs."
    );
    Ok(())
}

#[test]
fn down_beyond_viewport_reveals_selected_row() -> Result<(), String> {
    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    let body = "needle\n".repeat(80);
    open_named(&mut app, "many.md", &body)?;
    open_search(&mut app)?;
    type_query(&mut app, "needle")?;
    for _ in 0..50 {
        app.press_key("down")?;
    }
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-51")?)
    );
    assert!(
        app.screen()
            .accessibility_state("id:note-search-result-51")?
            .selected
    );
    let results = app
        .screen()
        .layout("id:note-search-results")?
        .expect("results layout")
        .bounds;
    let row = app
        .screen()
        .layout("id:note-search-result-51")?
        .expect("row 51 layout");
    assert!(!row.hidden && !row.clipped, "{row:?}");
    assert!(
        row.bounds.origin.y.0 >= results.origin.y.0 - 0.5
            && row.bounds.origin.y.0 + row.bounds.size.height.0
                <= results.origin.y.0 + results.size.height.0 + 0.5,
        "row {:?} inside results {:?}",
        row.bounds,
        results
    );
    Ok(())
}

#[test]
fn backdrop_press_outside_panel_keeps_search_and_document_state() -> Result<(), String> {
    use nsh_core::geometry::{point, px};

    let mut app = start_headless()?;
    app.wait_for("id:page-home")?;
    open_named(&mut app, "one.md", "needle one")?;
    go_home(&mut app)?;
    open_named(&mut app, "two.md", "needle two")?;
    assert_eq!(view_text(&app, "id:note-doc-title"), "two.md");
    open_search(&mut app)?;
    type_query(&mut app, "needle")?;
    assert_eq!(view_text(&app, "id:note-search-count"), "2 matches");
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-1")?)
    );
    assert!(
        app.screen()
            .accessibility_state("id:note-search-result-1")?
            .selected
    );

    // The overlay is full-window; (20, 20) is outside the centered panel.
    app.press_at("id:note-search-overlay", point(px(20.0), px(20.0)))?;
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(search_input(&app), "needle");
    assert_eq!(view_text(&app, "id:note-search-count"), "2 matches");
    assert_eq!(
        app.screen().active_descendant("id:note-search-input")?,
        Some(app.screen().id("id:note-search-result-1")?)
    );
    assert!(
        app.screen()
            .accessibility_state("id:note-search-result-1")?
            .selected
    );
    assert_eq!(view_text(&app, "id:note-doc-title"), "two.md");
    assert_eq!(editor_text(&app), "needle two");
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 one.md");
    assert_eq!(view_text(&app, "id:note-tab-2"), "#2 two.md");

    // A press on the covered tab also fails with the modal coverage error.
    let covered = app
        .press("id:note-tab-1")
        .expect_err("background tab must be covered by the overlay");
    assert!(covered.contains("covered"), "{covered}");
    assert!(present(&app, "id:note-search-overlay")?);
    assert_eq!(search_input(&app), "needle");
    assert_eq!(view_text(&app, "id:note-doc-title"), "two.md");
    Ok(())
}
