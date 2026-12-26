//! PPTX round-trip, ODP absence and hidden-slide/notes probes.

use std::collections::BTreeMap;
use std::sync::Arc;

use deckcraft_engine::Session;
use deckcraft_model::text::TextBody;
use deckcraft_model::{LayoutType, defaults};
use serde_json::json;

use crate::report::Report;
use crate::zip_util::{rezip, unzip};

pub fn probe_pptx_roundtrip(report: &mut Report) {
    let mut session = Session::new();
    deckcraft_engine::sample::open_sample(&mut session).expect("sample deck");
    let original = session.doc().expect("doc").doc.as_ref().clone();
    let bytes = deckcraft_pptx::export(&original).expect("export sample");
    let imported = deckcraft_pptx::import(&bytes).expect("import sample");
    let problems = imported.validate();

    let mut titles_notes_shapes = original.slides.len() == imported.slides.len();
    let mut max_geom_diff = 0.0_f64;
    for (a, b) in original.slides.iter().zip(imported.slides.iter()) {
        if a.title() != b.title()
            || a.notes_text() != b.notes_text()
            || a.shapes.len() != b.shapes.len()
        {
            titles_notes_shapes = false;
            continue;
        }
        for (sa, sb) in a.shapes.iter().zip(b.shapes.iter()) {
            if sa.kind_name() != sb.kind_name()
                || sa.text.as_ref().map(|t| t.text()) != sb.text.as_ref().map(|t| t.text())
            {
                titles_notes_shapes = false;
            }
            if let (Some(x), Some(y)) = (sa.xfrm, sb.xfrm) {
                for diff in [
                    (x.x - y.x).abs(),
                    (x.y - y.y).abs(),
                    (x.w - y.w).abs(),
                    (x.h - y.h).abs(),
                    (x.rot - y.rot).abs(),
                ] {
                    max_geom_diff = max_geom_diff.max(diff);
                }
            }
        }
    }

    let bytes2 = deckcraft_pptx::export(&imported).expect("export second pass");
    let again = deckcraft_pptx::import(&bytes2).expect("import second pass");
    let stable = again.slides.len() == imported.slides.len()
        && again
            .slides
            .iter()
            .zip(imported.slides.iter())
            .all(|(a, b)| a.title() == b.title());

    report.check(
        "pptx-roundtrip.sniff",
        deckcraft_pptx::sniff(&bytes),
        &format!("bytes={}", bytes.len()),
    );
    report.check(
        "pptx-roundtrip.slides",
        original.slides.len() == imported.slides.len(),
        &format!("in={} out={}", original.slides.len(), imported.slides.len()),
    );
    report.check(
        "pptx-roundtrip.validate",
        problems.is_empty(),
        &format!(
            "problems={} masters={} layouts={}",
            problems.len(),
            imported.masters.len(),
            imported
                .masters
                .iter()
                .map(|m| m.layouts.len())
                .sum::<usize>()
        ),
    );
    report.check(
        "pptx-roundtrip.titles-notes-shapes",
        titles_notes_shapes,
        "title/notes/shape-kind/shape-text compared per slide",
    );
    report.check(
        "pptx-roundtrip.geometry",
        max_geom_diff < 0.002,
        &format!("max_diff={max_geom_diff:.6}pt"),
    );
    report.check(
        "pptx-roundtrip.second-pass",
        stable,
        &format!("slides={} bytes2={}", again.slides.len(), bytes2.len()),
    );
}

pub fn probe_odp(report: &mut Report) {
    let mut session = Session::new();
    session.execute("file.new", &json!({})).expect("file.new");
    let save_error = session
        .execute("file.saveBytes", &json!({"format": "odp"}))
        .err()
        .map(|e| e.to_string());

    let mut entries = BTreeMap::new();
    entries.insert(
        "mimetype".to_string(),
        b"application/vnd.oasis.opendocument.presentation".to_vec(),
    );
    entries.insert(
        "content.xml".to_string(),
        br#"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"/>"#.to_vec(),
    );
    let minimal_odp = rezip(&entries);
    let sniffed = deckcraft_pptx::sniff(&minimal_odp);
    let import_error = deckcraft_pptx::import(&minimal_odp)
        .err()
        .map(|e| e.to_string());

    report.check(
        "odp.save-unsupported",
        save_error.is_some(),
        &format!("saveBytes(format=odp) err={save_error:?}"),
    );
    report.check("odp.sniff-rejects", !sniffed, &format!("sniff={sniffed}"));
    report.check(
        "odp.import-rejects",
        import_error.is_some(),
        &format!("import err={import_error:?}"),
    );
}

pub fn probe_hidden_notes(report: &mut Report) {
    let mut deck = defaults::new_presentation(None);
    {
        let first = Arc::make_mut(&mut deck.slides[0]);
        first.hidden = true;
        first.notes = TextBody::from_text("Hidden slide notes\nsecond line");
        first.has_notes_slide = true;
    }
    let layout = defaults::layout_of_kind(&deck, LayoutType::TitleAndContent).expect("layout");
    let mut visible = defaults::new_slide(&mut deck, layout).expect("slide");
    visible.name = "Visible".into();
    visible.notes = TextBody::from_text("Visible notes");
    visible.has_notes_slide = true;
    deck.slides.push(Arc::new(visible));
    let mut empty_notes = defaults::new_slide(&mut deck, layout).expect("slide");
    empty_notes.name = "EmptyNotes".into();
    empty_notes.notes = TextBody::default();
    empty_notes.has_notes_slide = true;
    deck.slides.push(Arc::new(empty_notes));

    let bytes = deckcraft_pptx::export(&deck).expect("export hidden/notes");
    let entries = unzip(&bytes);
    let slide_parts: Vec<&String> = entries
        .keys()
        .filter(|k| k.starts_with("ppt/slides/slide") && k.ends_with(".xml"))
        .collect();
    let hidden_attrs = entries
        .iter()
        .filter(|(k, v)| {
            k.starts_with("ppt/slides/slide")
                && k.ends_with(".xml")
                && String::from_utf8_lossy(v).contains("show=\"0\"")
        })
        .count();
    let notes_parts = entries
        .keys()
        .filter(|k| k.starts_with("ppt/notesSlides/notesSlide") && k.ends_with(".xml"))
        .count();
    let notes_xml_has_hidden_text = entries.iter().any(|(k, v)| {
        k.starts_with("ppt/notesSlides/")
            && String::from_utf8_lossy(v).contains("Hidden slide notes")
    });

    let reloaded = deckcraft_pptx::import(&bytes).expect("import hidden/notes");
    let hidden_ok = reloaded.slides.len() == 3
        && reloaded.slides[0].hidden
        && !reloaded.slides[1].hidden
        && !reloaded.slides[2].hidden;
    let notes_ok = reloaded.slides.len() == 3
        && reloaded.slides[0].notes_text() == "Hidden slide notes\nsecond line"
        && reloaded.slides[1].notes_text() == "Visible notes";
    let empty_ok = reloaded.slides.len() == 3
        && reloaded.slides[2].notes.is_empty()
        && reloaded.slides[2].has_notes_slide;
    let flags_ok = reloaded.slides.iter().all(|s| s.has_notes_slide);
    let second = deckcraft_pptx::import(&deckcraft_pptx::export(&reloaded).expect("export again"))
        .expect("import again");
    let second_ok = second.slides.len() == 3
        && second.slides[0].hidden
        && second.slides[0].notes_text() == "Hidden slide notes\nsecond line"
        && second.slides[2].notes.is_empty()
        && second.slides[2].has_notes_slide;

    report.check(
        "hidden-notes.slide-parts",
        slide_parts.len() == 3 && hidden_attrs == 1,
        &format!(
            "slide_xml={} show=\"0\"={}",
            slide_parts.len(),
            hidden_attrs
        ),
    );
    report.check(
        "hidden-notes.notes-parts",
        notes_parts == 3 && notes_xml_has_hidden_text,
        &format!("notes_xml={notes_parts} hidden_text_in_xml={notes_xml_has_hidden_text}"),
    );
    report.check(
        "hidden-notes.hidden-flag",
        hidden_ok,
        &format!(
            "hidden_flags={:?}",
            reloaded.slides.iter().map(|s| s.hidden).collect::<Vec<_>>()
        ),
    );
    report.check(
        "hidden-notes.text",
        notes_ok && flags_ok,
        "hidden slide notes and visible notes retained",
    );
    report.check(
        "hidden-notes.empty-slide",
        empty_ok,
        &format!(
            "has_notes_slide={} notes_empty={}",
            reloaded
                .slides
                .get(2)
                .map(|s| s.has_notes_slide)
                .unwrap_or(false),
            reloaded
                .slides
                .get(2)
                .map(|s| s.notes.is_empty())
                .unwrap_or(false)
        ),
    );
    report.check(
        "hidden-notes.second-pass",
        second_ok,
        "hidden flag, text and empty notes slide stable",
    );
}
