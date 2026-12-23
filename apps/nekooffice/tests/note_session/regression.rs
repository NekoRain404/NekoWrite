use super::*;
use std::ffi::OsString;
use std::path::Path;

use nekooffice_app::startup_migration::pending_open::parse_invocation;
use nsh_core::PasteEvent;

const DIRTY: &str = "Unsaved changes — memory only, not saved";

fn paste(app: &mut Headless, text: &str) -> Result<(), String> {
    app.paste("id:note-editor", &PasteEvent::new(text))
}

#[test]
fn check_panel_and_pending_queue_keep_note_session_and_do_not_consume_each_other()
-> Result<(), String> {
    let snapshot = parse_invocation(&[OsString::from("/tmp/nko-note-pending.md")], None::<&Path>);
    let probe: Arc<dyn RootProbe + Send + Sync> = Arc::new(AbsentProbe);
    let props = AppProps::with_pending_open(StartupPlan::empty(), probe, snapshot);
    let mut app = start_with_props(props)?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    assert_eq!(view_text(&app, "id:pending-open-count"), "Pending opens: 1");

    new_note(&mut app, false)?;
    paste(&mut app, "keep")?;
    let rev = view_text(&app, "id:note-revision");
    app.press("id:command-home")?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    assert_eq!(view_text(&app, "id:pending-open-count"), "Pending opens: 1");
    assert!(present(&app, "id:note-tabs")?);

    app.press("id:check-data-locations")?;
    app.wait_for("id:data-location-panel")?;
    assert!(present(&app, "id:note-tabs")?);
    assert_eq!(view_text(&app, "id:note-tab-1"), "#1 Untitled MD •");
    app.press("id:data-location-close")?;
    app.wait_for("id:page-home")?;
    app.wait_for("id:pending-open-panel")?;
    assert_eq!(view_text(&app, "id:pending-open-count"), "Pending opens: 1");

    app.press("id:note-tab-1")?;
    app.wait_for("id:note-editor")?;
    assert_eq!(editor_text(&app), "keep");
    assert_eq!(memory_source(&app), "keep");
    assert_eq!(view_text(&app, "id:note-revision"), rev);
    assert_eq!(view_text(&app, "id:note-dirty-status"), DIRTY);
    Ok(())
}

#[test]
fn long_source_scrolls_to_memory_output_at_960x640() -> Result<(), String> {
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    let long: String = (0..160).map(|i| format!("line {i}\n")).collect();
    paste(&mut app, &long)?;
    assert_eq!(editor_text(&app), long);
    assert!(has_text(&app, &long));
    assert_eq!(memory_source(&app), long.trim_end());
    assert_eq!(view_text(&app, "id:note-revision"), "Revision 1");

    app.scroll("id:note-memory-source", nsh_engine::Points(100_000.0))?;
    let after = app
        .screen()
        .layout("id:note-memory-source")?
        .ok_or("memory source has layout after scroll")?;
    assert!(!after.hidden, "memory source remains mounted");
    let top = after.bounds.origin.y.0;
    let bottom = top + after.bounds.size.height.0;
    assert!(
        after.bounds.origin.x.0 >= 0.0
            && after.bounds.origin.x.0 + after.bounds.size.width.0 <= 960.0,
        "memory source stays inside 960 width: {:?}",
        after.bounds
    );
    assert!(
        top < 640.0 && bottom > 0.0,
        "memory source is reachable by scrolling inside 960x640: {:?}",
        after.bounds
    );
    // Fixed controls stay reachable too.
    let save = app.screen().layout("id:note-save")?.ok_or("save layout")?;
    assert!(!save.hidden && !save.clipped);
    Ok(())
}

#[test]
fn new_note_editor_and_memory_source_have_visible_nonzero_layout_at_960x640() -> Result<(), String>
{
    let mut app = start_headless()?;
    new_note(&mut app, false)?;
    paste(&mut app, "hello")?;
    for selector in [
        "id:note-editor",
        "id:note-memory-source-title",
        "id:note-memory-source",
    ] {
        let layout = app
            .screen()
            .layout(selector)?
            .ok_or_else(|| format!("{selector} has layout"))?;
        assert!(
            !layout.hidden && !layout.clipped,
            "{selector} must be visible without clipping: {layout:?}"
        );
        assert!(
            layout.bounds.size.width.0 > 0.0 && layout.bounds.size.height.0 > 0.0,
            "{selector} must have nonzero bounds: {layout:?}"
        );
        let bounds = layout.bounds;
        assert!(
            bounds.origin.x.0 >= 0.0
                && bounds.origin.y.0 >= 0.0
                && bounds.origin.x.0 + bounds.size.width.0 <= 960.0
                && bounds.origin.y.0 + bounds.size.height.0 <= 640.0,
            "{selector} must stay inside the 960x640 viewport: {bounds:?}"
        );
    }
    Ok(())
}
