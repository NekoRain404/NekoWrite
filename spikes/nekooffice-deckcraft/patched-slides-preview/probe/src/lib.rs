//! Isolated compile/test evidence for the Slides preview patches.

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::io::{Cursor, Read, Write};
    use std::sync::Arc;

    use deckcraft_model::defaults;
    use deckcraft_model::text::TextBody;
    use deckcraft_model::{LayoutType, Presentation};
    use deckcraft_pptx::{PptxError, PreviewLimits, import_preview_report};
    use deckcraft_render::{RenderOpts, inject_panic_for_test, try_render_slide};
    use zip::write::SimpleFileOptions;
    use zip::{ZipArchive, ZipWriter};

    fn unzip(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
        let mut archive = ZipArchive::new(Cursor::new(bytes)).expect("zip archive");
        let mut out = BTreeMap::new();
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).expect("zip entry");
            let name = entry.name().to_string();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).expect("read zip entry");
            out.insert(name, data);
        }
        out
    }

    fn rezip(entries: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in entries {
            writer.start_file(name.as_str(), SimpleFileOptions::default()).expect("start entry");
            writer.write_all(data).expect("write entry");
        }
        writer.finish().expect("finish zip").into_inner()
    }

    fn sample_deck() -> Presentation {
        let mut deck = defaults::new_presentation(None);
        if let Some(layout) = defaults::layout_of_kind(&deck, LayoutType::TitleAndContent) {
            let mut slide = defaults::new_slide(&mut deck, layout).expect("slide");
            if let Some(shape) = slide.shapes.first_mut() {
                shape.text = Some(TextBody::from_text("Probe title text"));
            }
            slide.notes = TextBody::from_text("Probe notes");
            slide.has_notes_slide = true;
            slide.hidden = true;
            deck.slides.push(Arc::new(slide));
        }
        deck
    }

    fn sample_pptx() -> Vec<u8> {
        deckcraft_pptx::export(&sample_deck()).expect("export")
    }

    #[test]
    fn render_panic_is_returned_as_err_not_blank_success() {
        let deck = defaults::new_presentation(None);
        let opts = RenderOpts { scale: 0.25, ..Default::default() };
        assert!(try_render_slide(&deck, 0, &opts).is_ok(), "baseline render works");
        inject_panic_for_test();
        let err = try_render_slide(&deck, 0, &opts).expect_err("injected panic must be Err");
        assert_eq!(err.slide_index, 0, "panic carries per-call slide index");
        assert!(try_render_slide(&deck, 0, &opts).is_ok(), "next render is clean");
    }

    #[test]
    fn strict_preview_limits_accept_small_deck_and_reject_low_limits() {
        let bytes = sample_pptx();
        let ok = import_preview_report(&bytes, &PreviewLimits::strict()).expect("strict import");
        assert_eq!(ok.presentation.slides.len(), 2);
        assert!(ok.lost_slides.is_empty());
        assert!(ok.warnings.is_empty());

        let mut input = PreviewLimits::strict();
        input.max_input_bytes = (bytes.len() as u64).saturating_sub(1);
        assert!(matches!(import_preview_report(&bytes, &input), Err(PptxError::ResourceLimit(_))));

        let mut total = PreviewLimits::strict();
        total.max_total_bytes = 64;
        assert!(matches!(import_preview_report(&bytes, &total), Err(PptxError::ResourceLimit(_))));

        let mut slides = PreviewLimits::strict();
        slides.max_slides = 1;
        assert!(matches!(import_preview_report(&bytes, &slides), Err(PptxError::ResourceLimit(_))));

        let mut shapes = PreviewLimits::strict();
        shapes.max_shapes_per_slide = 0;
        assert!(matches!(import_preview_report(&bytes, &shapes), Err(PptxError::ResourceLimit(_))));

        let mut text = PreviewLimits::strict();
        text.max_text_bytes_per_slide = 1;
        assert!(matches!(import_preview_report(&bytes, &text), Err(PptxError::ResourceLimit(_))));
    }

    #[test]
    fn lost_slide_and_truncated_are_not_silent_success() {
        let bytes = sample_pptx();
        let mut entries = unzip(&bytes);
        let removed = entries.remove("ppt/slides/slide2.xml");
        assert!(removed.is_some(), "fixture has slide2");
        let missing = rezip(&entries);
        let report = import_preview_report(&missing, &PreviewLimits::strict()).expect("report");
        assert!(!report.lost_slides.is_empty(), "missing slide is reported");

        let truncated = &bytes[..bytes.len() / 2];
        assert!(matches!(
            import_preview_report(truncated, &PreviewLimits::strict()),
            Err(PptxError::Malformed(_)) | Err(PptxError::ResourceLimit(_))
        ));
    }

    #[test]
    fn forged_central_directory_is_rejected() {
        let mut bytes = sample_pptx();
        let pos = bytes.windows(4).rposition(|w| w == b"PK\x05\x06").expect("EOCD");
        let offset = pos + 16;
        bytes[offset..offset + 4].copy_from_slice(&0u32.to_le_bytes());
        assert!(matches!(import_preview_report(&bytes, &PreviewLimits::strict()), Err(PptxError::Malformed(_))));
    }

    #[test]
    fn zip_bomb_declared_small_actual_large_is_rejected() {
        let mut entries = BTreeMap::new();
        entries.insert("bomb.bin".to_string(), vec![0u8; 256 * 1024]);
        let mut bytes = rezip(&entries);
        // Change the uncompressed size field in the local and central headers to 10 bytes.
        for signature in [b"PK\x03\x04".as_slice(), b"PK\x01\x02".as_slice()] {
            if let Some(pos) = bytes.windows(4).position(|w| w == signature) {
                let field = if signature == b"PK\x03\x04" { pos + 22 } else { pos + 24 };
                if field + 4 <= bytes.len() {
                    bytes[field..field + 4].copy_from_slice(&10u32.to_le_bytes());
                }
            }
        }
        let result = import_preview_report(&bytes, &PreviewLimits::strict());
        assert!(matches!(result, Err(PptxError::Malformed(_)) | Err(PptxError::ResourceLimit(_))));
    }

    fn with_extra_part(entries: &mut BTreeMap<String, Vec<u8>>, name: &str, data: Vec<u8>) -> Vec<u8> {
        entries.insert(name.to_string(), data);
        rezip(entries)
    }

    #[test]
    fn upstream_defaults_exceeding_preview_limits_are_rejected() {
        let base = sample_pptx();
        let entries = unzip(&base);

        let mut tags = entries.clone();
        tags.insert("ppt/tags/tag1.xml".into(), vec![b'a'; 300 * 1024]);
        assert!(matches!(import_preview_report(&rezip(&tags), &PreviewLimits::strict()), Err(PptxError::ResourceLimit(_))));

        let mut kept = entries.clone();
        kept.insert("customXml/item1.xml".into(), vec![b'x'; 3 * 1024 * 1024]);
        assert!(matches!(import_preview_report(&rezip(&kept), &PreviewLimits::strict()), Err(PptxError::ResourceLimit(_))));

        let mut fonts = entries.clone();
        for i in 0..9 {
            fonts.insert(format!("ppt/fonts/font{i}.fntdata"), vec![1u8; 8]);
        }
        assert!(matches!(import_preview_report(&rezip(&fonts), &PreviewLimits::strict()), Err(PptxError::ResourceLimit(_))));

        let mut chart = entries.clone();
        let mut xml = String::from("<c:chartSpace xmlns:c=\"urn:c\">");
        for _ in 0..50_001 {
            xml.push_str("<c:pt/>");
        }
        xml.push_str("</c:chartSpace>");
        chart.insert("ppt/charts/chart1.xml".into(), xml.into_bytes());
        assert!(matches!(import_preview_report(&rezip(&chart), &PreviewLimits::strict()), Err(PptxError::ResourceLimit(_))));

        let mut chart_bytes = entries.clone();
        chart_bytes.insert("ppt/charts/chart2.xml".into(), vec![b' '; 9 * 1024 * 1024]);
        assert!(matches!(import_preview_report(&rezip(&chart_bytes), &PreviewLimits::strict()), Err(PptxError::ResourceLimit(_))));

        let mut font_bytes = entries.clone();
        font_bytes.insert("ppt/fonts/font.fntdata".into(), vec![0u8; 9 * 1024 * 1024]);
        assert!(matches!(import_preview_report(&rezip(&font_bytes), &PreviewLimits::strict()), Err(PptxError::ResourceLimit(_))));

        let mut kept_bytes = entries.clone();
        kept_bytes.insert("customXml/big.xml".into(), vec![0u8; 33 * 1024 * 1024]);
        assert!(matches!(import_preview_report(&rezip(&kept_bytes), &PreviewLimits::strict()), Err(PptxError::ResourceLimit(_))));

        let mut kept_many = entries.clone();
        for i in 0..129 {
            kept_many.insert(format!("customXml/item{i}.xml"), b"<x/>".to_vec());
        }
        assert!(matches!(import_preview_report(&rezip(&kept_many), &PreviewLimits::strict()), Err(PptxError::ResourceLimit(_))));
    }

    #[allow(dead_code)]
    fn _unused(mut entries: BTreeMap<String, Vec<u8>>) -> Vec<u8> {
        let mut e = entries.remove("x").unwrap_or_default();
        e.push(0);
        with_extra_part(&mut entries, "x", e)
    }
}
