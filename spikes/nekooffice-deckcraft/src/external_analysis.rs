//! Snapshot, loss comparison and hit-probe helpers for the external fixture probe.

//! External real-fixture PPTX/ODP probe for NKO-010.
//!
//! Reads copied LibreOffice reference fixtures (read-only evidence), runs Deckcraft import/export/
//! validate/hit probes, writes Deckcraft-exported PPTX files for the LO reference step, and emits
//! a JSON/TSV record of supported, rejected and lossy findings.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use deckcraft_engine::tools::Hit;
use deckcraft_engine::{DocState, Session};
use deckcraft_model::resolve::{self, Ctx};
use deckcraft_model::text::TextBody;
use deckcraft_model::{defaults, LayoutType, Presentation, ShapeKind};
use serde_json::{json, Value};

use crate::zip_util::unzip;

#[derive(Clone, Default)]
struct DeckStats {
    slides: usize,
    masters: usize,
    layouts: usize,
    media: usize,
    sections: usize,
    notes_slides: usize,
    hidden: Vec<usize>,
    slide_texts: Vec<String>,
    notes_texts: Vec<String>,
    shape_counts: Vec<usize>,
    kind_counts: BTreeMap<String, usize>,
    media_fp: Vec<String>,
    media_names: Vec<String>,
    kept_parts: Vec<(String, String, String)>,
    section_names: Vec<String>,
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn shape_texts(shapes: &[deckcraft_model::Shape]) -> String {
    let mut parts = Vec::new();
    deckcraft_model::walk(shapes, &mut |shape, _| {
        if let Some(text) = &shape.text {
            let value = text.text();
            if !value.is_empty() {
                parts.push(value);
            }
        }
        if let ShapeKind::Table(table) = &shape.kind {
            for row in &table.rows {
                for cell in &row.cells {
                    let value = cell.text.text();
                    if !value.is_empty() {
                        parts.push(value);
                    }
                }
            }
        }
    });
    parts.join("\n")
}

fn stats(presentation: &Presentation) -> DeckStats {
    let mut out = DeckStats {
        slides: presentation.slides.len(),
        masters: presentation.masters.len(),
        layouts: presentation.masters.iter().map(|m| m.layouts.len()).sum(),
        media: presentation.media.len(),
        sections: presentation.sections.len(),
        section_names: presentation.sections.iter().map(|s| s.name.clone()).collect(),
        media_fp: presentation
            .media
            .iter()
            .map(|m| format!("{}:{}:{:016x}", m.content_type, m.data.len(), fnv1a(&m.data)))
            .collect(),
        media_names: presentation.media.iter().map(|m| m.name.clone()).collect(),
        kept_parts: presentation
            .kept_parts
            .iter()
            .map(|k| (k.name.clone(), k.content_type.clone(), k.xml.clone()))
            .collect(),
        ..DeckStats::default()
    };
    out.media_fp.sort();
    out.kept_parts.sort();
    for (index, slide) in presentation.slides.iter().enumerate() {
        if slide.hidden {
            out.hidden.push(index);
        }
        if !slide.notes.is_empty() || slide.has_notes_slide {
            out.notes_slides += 1;
        }
        out.slide_texts.push(shape_texts(&slide.shapes));
        out.notes_texts.push(slide.notes_text());
        let mut count = 0;
        deckcraft_model::walk(&slide.shapes, &mut |shape, _| {
            count += 1;
            *out.kind_counts.entry(shape.kind_name().to_string()).or_insert(0) += 1;
        });
        out.shape_counts.push(count);
    }
    out
}

fn compare_stats(a: &DeckStats, b: &DeckStats) -> Vec<String> {
    let mut losses = Vec::new();
    if a.slides != b.slides {
        losses.push(format!("slides {}->{}", a.slides, b.slides));
    }
    if a.masters != b.masters || a.layouts != b.layouts {
        losses.push(format!("masters/layouts {}/{} -> {}/{}", a.masters, a.layouts, b.masters, b.layouts));
    }
    if a.hidden != b.hidden {
        losses.push(format!("hidden {:?} -> {:?}", a.hidden, b.hidden));
    }
    if a.sections != b.sections || a.section_names != b.section_names {
        losses.push(format!("sections {:?} -> {:?}", a.section_names, b.section_names));
    }
    if a.shape_counts != b.shape_counts {
        losses.push(format!("shape counts {:?} -> {:?}", a.shape_counts, b.shape_counts));
    }
    if a.kind_counts != b.kind_counts {
        losses.push(format!("shape kinds {:?} -> {:?}", a.kind_counts, b.kind_counts));
    }
    if a.media != b.media || a.media_fp != b.media_fp {
        losses.push(format!("media {} {:?} -> {} {:?}", a.media, a.media_fp, b.media, b.media_fp));
    }
    if a.kept_parts != b.kept_parts {
        let names = |v: &[(String, String, String)]| v.iter().map(|x| x.0.clone()).collect::<Vec<_>>();
        losses.push(format!("kept parts {:?} -> {:?}", names(&a.kept_parts), names(&b.kept_parts)));
    }
    for i in 0..a.slides.max(b.slides) {
        if a.slide_texts.get(i) != b.slide_texts.get(i) {
            losses.push(format!("slide {i} text differs: {:?} -> {:?}", a.slide_texts.get(i), b.slide_texts.get(i)));
        }
        if a.notes_texts.get(i) != b.notes_texts.get(i) {
            losses.push(format!("slide {i} notes differ: {:?} -> {:?}", a.notes_texts.get(i), b.notes_texts.get(i)));
        }
    }
    losses
}

fn hit_probe(presentation: &Presentation, name: &str) -> Value {
    let mut session = Session::new();
    session.add_document(DocState::new(presentation.clone(), None, name.to_string()));
    let mut tested = 0usize;
    let mut some = 0usize;
    let mut self_hits = 0usize;
    let mut text_hits = 0usize;
    let mut hidden_tested = 0usize;
    let mut hidden_leaks = 0usize;
    let mut misses = Vec::new();
    let mut leaks = Vec::new();
    for (index, slide) in presentation.slides.iter().enumerate() {
        if let Ok(doc) = session.doc_mut() {
            doc.selection.slide = index;
        }
        let Some(ctx) = Ctx::for_slide(presentation, slide) else { continue };
        for shape in &slide.shapes {
            let xfrm = shape.xfrm.unwrap_or_else(|| resolve::xfrm(&ctx, shape));
            if !(xfrm.x.is_finite() && xfrm.y.is_finite() && xfrm.w.is_finite() && xfrm.h.is_finite())
                || xfrm.w <= 0.0
                || xfrm.h <= 0.0
            {
                continue;
            }
            let center = xfrm.center();
            if shape.hidden {
                hidden_tested += 1;
                if let Some(Hit::Shape { id, .. }) = session.hit_test(center, 3.0)
                    && id == shape.id
                {
                    hidden_leaks += 1;
                    if leaks.len() < 20 {
                        leaks.push(format!("slide {index} hidden shape {}", shape.id.0));
                    }
                }
                continue;
            }
            tested += 1;
            match session.hit_test(center, 3.0) {
                Some(Hit::Shape { id, text }) => {
                    some += 1;
                    if text {
                        text_hits += 1;
                    }
                    if id == shape.id {
                        self_hits += 1;
                    } else if misses.len() < 20 {
                        misses.push(format!("slide {index} shape {} -> id {}", shape.id.0, id.0));
                    }
                }
                Some(other) => {
                    some += 1;
                    if misses.len() < 20 {
                        misses.push(format!("slide {index} shape {} -> {:?}", shape.id.0, other));
                    }
                }
                None => {
                    if misses.len() < 20 {
                        misses.push(format!("slide {index} shape {} -> None", shape.id.0));
                    }
                }
            }
        }
    }
    json!({
        "tested": tested,
        "some": some,
        "self": self_hits,
        "text": text_hits,
        "hidden_tested": hidden_tested,
        "hidden_leaks": hidden_leaks,
        "miss_samples": misses,
        "leak_samples": leaks,
    })
}

fn missing_entries(original: &[u8], exported: &[u8]) -> (Vec<String>, usize, usize) {
    let orig = unzip(original);
    let exp = unzip(exported);
    let orig_keys: BTreeSet<String> = orig.keys().filter(|k| !k.ends_with('/')).cloned().collect();
    let exp_keys: BTreeSet<String> = exp.keys().filter(|k| !k.ends_with('/')).cloned().collect();
    let missing = orig_keys.difference(&exp_keys).cloned().collect();
    (missing, orig_keys.len(), exp_keys.len())
}

pub(crate) fn analyze_presentation(
    name: &str,
    kind: &str,
    imported: Presentation,
    missing_slides: Vec<String>,
    warnings: Vec<String>,
    original: Option<&[u8]>,
    exports_dir: &Path,
) -> Value {
    let imported_stats = stats(&imported);
    let problems = imported.validate();
    let exported_path = exports_dir.join(format!("{}.exported.pptx", name.trim_end_matches(".pptx")));
    let export_result = deckcraft_pptx::export(&imported);
    let (export_ok, export_bytes, export_error, zip_entries, missing_entries_list) = match export_result {
        Ok(bytes) => {
            fs::write(&exported_path, &bytes).expect("write exported pptx");
            let entries = unzip(&bytes).keys().filter(|k| !k.ends_with('/')).count();
            let missing = original
                .map(|orig| missing_entries(orig, &bytes))
                .map(|(m, _, _)| m)
                .unwrap_or_default();
            (true, Some(bytes.len()), None, Some(entries), missing)
        }
        Err(error) => (false, None, Some(error.to_string()), None, Vec::new()),
    };
    let (reimport_ok, reimport_stats, reimport_problems, losses) = match (export_ok, export_bytes) {
        (true, Some(_)) => match fs::read(&exported_path) {
            Ok(bytes) => match deckcraft_pptx::import(&bytes) {
                Ok(reimported) => {
                    let reimported_stats = stats(&reimported);
                    let losses = compare_stats(&imported_stats, &reimported_stats);
                    let problems = reimported.validate();
                    (true, Some(reimported_stats), problems, losses)
                }
                Err(error) => (
                    false,
                    None,
                    vec![format!("reimport error: {error}")],
                    vec![format!("reimport error: {error}")],
                ),
            },
            Err(error) => (
                false,
                None,
                vec![format!("read export error: {error}")],
                vec![format!("read export error: {error}")],
            ),
        },
        _ => (false, None, Vec::new(), Vec::new()),
    };
    let reimport_stats = reimport_stats.unwrap_or_default();
    let hit = hit_probe(&imported, name);
    json!({
        "file": name,
        "kind": kind,
        "bytes": original.map(|b| b.len()).unwrap_or(0),
        "sniff": original.map(deckcraft_pptx::sniff),
        "import_ok": true,
        "error": null,
        "slides": imported_stats.slides,
        "masters": imported_stats.masters,
        "layouts": imported_stats.layouts,
        "media": imported_stats.media,
        "media_names": imported_stats.media_names,
        "kept_parts": imported_stats.kept_parts.iter().map(|k| k.0.clone()).collect::<Vec<_>>(),
        "sections": imported_stats.sections,
        "notes_slides": imported_stats.notes_slides,
        "hidden": imported_stats.hidden,
        "slide_texts": imported_stats.slide_texts,
        "notes_texts": imported_stats.notes_texts,
        "shape_kinds": imported_stats.kind_counts,
        "missing_slides": missing_slides,
        "warnings": warnings,
        "validate_problems": problems,
        "export": {
            "ok": export_ok,
            "bytes": export_bytes,
            "error": export_error,
            "path": if export_ok { Some(exported_path.to_string_lossy().to_string()) } else { None },
            "zip_entries": zip_entries,
            "missing_original_entries": missing_entries_list,
        },
        "roundtrip": {
            "ok": reimport_ok && losses.is_empty(),
            "reimport_ok": reimport_ok,
            "slides_equal": imported_stats.slides == reimport_stats.slides,
            "hidden_equal": imported_stats.hidden == reimport_stats.hidden,
            "notes_equal": imported_stats.notes_texts == reimport_stats.notes_texts,
            "text_equal": imported_stats.slide_texts == reimport_stats.slide_texts,
            "media_equal": imported_stats.media_fp == reimport_stats.media_fp,
            "kept_parts_equal": imported_stats.kept_parts == reimport_stats.kept_parts,
            "validate_problems": reimport_problems,
            "losses": losses,
        },
        "hit": hit,
    })
}

pub(crate) fn analyze_odp(name: &str, bytes: &[u8]) -> Value {
    let sniff = deckcraft_pptx::sniff(bytes);
    let error = deckcraft_pptx::import(bytes).err().map(|e| e.to_string());
    let entries = unzip(bytes).keys().filter(|k| !k.ends_with('/')).count();
    json!({
        "file": name,
        "kind": "odp",
        "bytes": bytes.len(),
        "sniff": sniff,
        "import_ok": false,
        "error": error,
        "zip_entries": entries,
        "slides": null,
        "hidden": [],
        "notes_texts": [],
        "slide_texts": [],
        "validate_problems": [],
        "export": {"ok": false, "error": "ODP has no Deckcraft import path"},
        "roundtrip": {"ok": false, "losses": []},
        "hit": {"tested": 0, "some": 0, "self": 0, "text": 0, "hidden_tested": 0, "hidden_leaks": 0},
    })
}

pub(crate) fn generated_hidden_deck() -> Presentation {
    let mut deck = defaults::new_presentation(None);
    {
        let first = Arc::make_mut(&mut deck.slides[0]);
        first.hidden = true;
        first.name = "Hidden".into();
        if let Some(shape) = first.shapes.first_mut() {
            shape.text = Some(TextBody::from_text("Hidden title"));
        }
        if let Some(shape) = first.shapes.get_mut(1) {
            shape.text = Some(TextBody::from_text("Hidden subtitle"));
        }
        first.notes = TextBody::from_text("Hidden slide notes\nsecond line");
        first.has_notes_slide = true;
    }
    let layout = defaults::layout_of_kind(&deck, LayoutType::TitleAndContent).expect("layout");
    let mut visible = defaults::new_slide(&mut deck, layout).expect("slide");
    visible.name = "Visible".into();
    if let Some(shape) = visible.shapes.first_mut() {
        shape.text = Some(TextBody::from_text("Visible title"));
    }
    if let Some(shape) = visible.shapes.get_mut(1) {
        shape.text = Some(TextBody::from_text("Visible body text\nsecond bullet"));
    }
    visible.notes = TextBody::from_text("Visible notes");
    visible.has_notes_slide = true;
    deck.slides.push(Arc::new(visible));
    let title_only = defaults::layout_of_kind(&deck, LayoutType::TitleOnly).expect("titleOnly");
    let mut empty_notes = defaults::new_slide(&mut deck, title_only).expect("slide");
    empty_notes.name = "EmptyNotes".into();
    if let Some(shape) = empty_notes.shapes.first_mut() {
        shape.text = Some(TextBody::from_text("Empty notes slide"));
    }
    empty_notes.notes = TextBody::default();
    empty_notes.has_notes_slide = true;
    deck.slides.push(Arc::new(empty_notes));
    deck
}
