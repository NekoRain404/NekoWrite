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
    use zip::{CompressionMethod, ZipArchive, ZipWriter};

    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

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
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, data) in entries {
            writer
                .start_file(name.as_str(), options)
                .expect("start entry");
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

    fn insert_before(entries: &mut BTreeMap<String, Vec<u8>>, part: &str, close: &str, xml: &str) {
        let bytes = entries.get_mut(part).expect("fixture part");
        let mut text = String::from_utf8(std::mem::take(bytes)).expect("UTF-8 part");
        let pos = text.rfind(close).expect("close tag");
        text.insert_str(pos, xml);
        *bytes = text.into_bytes();
    }

    fn replace_in_part(entries: &mut BTreeMap<String, Vec<u8>>, part: &str, old: &str, new: &str) {
        let bytes = entries.get_mut(part).expect("fixture part");
        let text = String::from_utf8(std::mem::take(bytes)).expect("UTF-8 part");
        *bytes = text.replace(old, new).into_bytes();
    }

    fn replace_first_in_part(
        entries: &mut BTreeMap<String, Vec<u8>>,
        part: &str,
        old: &str,
        new: &str,
    ) {
        let bytes = entries.get_mut(part).expect("fixture part");
        let text = String::from_utf8(std::mem::take(bytes)).expect("UTF-8 part");
        *bytes = text.replacen(old, new, 1).into_bytes();
    }

    fn add_rel(
        entries: &mut BTreeMap<String, Vec<u8>>,
        rels: &str,
        id: &str,
        kind: &str,
        target: &str,
        external: bool,
    ) {
        let mode = if external {
            r#" TargetMode="External""#
        } else {
            ""
        };
        let xml =
            format!(r#"<Relationship Id="{id}" Type="{REL}{kind}" Target="{target}"{mode}/>"#);
        insert_before(entries, rels, "</Relationships>", &xml);
    }

    fn move_part(entries: &mut BTreeMap<String, Vec<u8>>, from: &str, to: &str) {
        let data = entries.remove(from).expect("move fixture part");
        entries.insert(to.to_string(), data);
    }

    fn chart_frame(rid: &str, id: u32) -> String {
        format!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id}" name="Chart"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="{rid}"/></a:graphicData></a:graphic></p:graphicFrame>"#
        )
    }

    fn diagram_frame(rid: &str, id: u32, extra: &str) -> String {
        format!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id}" name="SmartArt"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:relIds xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" r:dm="{rid}"/>{extra}</a:graphicData></a:graphic></p:graphicFrame>"#
        )
    }

    fn add_diagram_parts(entries: &mut BTreeMap<String, Vec<u8>>, data: &[u8], drawing: &[u8]) {
        add_rel(
            entries,
            "ppt/slides/_rels/slide1.xml.rels",
            "rIdDiagData",
            "diagramData",
            "../diagrams/data1.xml",
            false,
        );
        add_rel(
            entries,
            "ppt/slides/_rels/slide1.xml.rels",
            "rIdDiagDraw",
            "diagramDrawing",
            "../diagrams/drawing1.xml",
            false,
        );
        entries.insert("ppt/diagrams/data1.xml".into(), data.to_vec());
        entries.insert("ppt/diagrams/drawing1.xml".into(), drawing.to_vec());
    }

    fn add_chart_ref(
        entries: &mut BTreeMap<String, Vec<u8>>,
        rid: &str,
        target: &str,
        chart_part: &str,
        chart_xml: Vec<u8>,
    ) {
        add_rel(
            entries,
            "ppt/slides/_rels/slide1.xml.rels",
            rid,
            "chart",
            target,
            false,
        );
        entries.insert(chart_part.to_string(), chart_xml);
        let frame = chart_frame(rid, 900);
        insert_before(entries, "ppt/slides/slide1.xml", "</p:spTree>", &frame);
    }

    fn add_tag_ref(
        entries: &mut BTreeMap<String, Vec<u8>>,
        rid: &str,
        target: &str,
        part: &str,
        xml: &[u8],
    ) {
        add_rel(
            entries,
            "ppt/slides/_rels/slide1.xml.rels",
            rid,
            "tags",
            target,
            false,
        );
        entries.insert(part.to_string(), xml.to_vec());
        insert_before(
            entries,
            "ppt/slides/slide1.xml",
            "</p:cSld>",
            &format!(r#"<p:custDataLst><p:tags r:id="{rid}"/></p:custDataLst>"#),
        );
    }

    fn add_font_ref(
        entries: &mut BTreeMap<String, Vec<u8>>,
        rid: &str,
        target: &str,
        part: &str,
        data: Vec<u8>,
        index: usize,
    ) {
        add_rel(
            entries,
            "ppt/_rels/presentation.xml.rels",
            rid,
            "font",
            target,
            false,
        );
        entries.insert(part.to_string(), data);
        let font = format!(
            r#"<p:embeddedFont><p:font typeface="ProbeFont{index}"/><p:regular r:id="{rid}"/></p:embeddedFont>"#
        );
        let bytes = entries
            .get_mut("ppt/presentation.xml")
            .expect("presentation");
        let mut text = String::from_utf8(std::mem::take(bytes)).expect("UTF-8 presentation");
        if let Some(pos) = text.rfind("</p:embeddedFontLst>") {
            text.insert_str(pos, &font);
        } else {
            let pos = text.rfind("</p:presentation>").expect("presentation close");
            text.insert_str(
                pos,
                &format!("<p:embeddedFontLst>{font}</p:embeddedFontLst>"),
            );
        }
        *bytes = text.into_bytes();
    }

    fn assert_rejected(result: Result<deckcraft_pptx::PreviewImport, PptxError>) {
        assert!(matches!(
            result,
            Err(PptxError::ResourceLimit(_))
                | Err(PptxError::Malformed(_))
                | Err(PptxError::NotPptx(_))
        ));
    }

    fn assert_resource_limit(result: Result<deckcraft_pptx::PreviewImport, PptxError>) {
        assert!(matches!(result, Err(PptxError::ResourceLimit(_))));
    }

    fn assert_malformed(result: Result<deckcraft_pptx::PreviewImport, PptxError>) {
        assert!(matches!(result, Err(PptxError::Malformed(_))));
    }

    fn assert_unsupported(result: Result<deckcraft_pptx::PreviewImport, PptxError>) {
        assert!(matches!(result, Err(PptxError::Unsupported(_))));
    }

    fn patch_name_all(bytes: &mut [u8], old: &[u8], new: &[u8]) {
        assert_eq!(old.len(), new.len());
        let mut at = 0usize;
        let mut count = 0usize;
        while at + old.len() <= bytes.len() {
            if bytes.get(at..at + old.len()) == Some(old) {
                bytes[at..at + old.len()].copy_from_slice(new);
                at += old.len();
                count += 1;
            } else {
                at += 1;
            }
        }
        assert!(
            count >= 2,
            "fixture name must appear in local and central headers"
        );
    }

    #[test]
    fn render_panic_is_returned_as_err_not_blank_success() {
        let deck = defaults::new_presentation(None);
        let opts = RenderOpts {
            scale: 0.25,
            ..Default::default()
        };
        assert!(
            try_render_slide(&deck, 0, &opts).is_ok(),
            "baseline render works"
        );
        inject_panic_for_test();
        let err = try_render_slide(&deck, 0, &opts).expect_err("injected panic must be Err");
        assert_eq!(err.slide_index, 0, "panic carries per-call slide index");
        assert!(
            try_render_slide(&deck, 0, &opts).is_ok(),
            "next render is clean"
        );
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
        assert!(matches!(
            import_preview_report(&bytes, &input),
            Err(PptxError::ResourceLimit(_))
        ));

        let mut total = PreviewLimits::strict();
        total.max_total_bytes = 64;
        assert!(matches!(
            import_preview_report(&bytes, &total),
            Err(PptxError::ResourceLimit(_))
        ));

        let mut slides = PreviewLimits::strict();
        slides.max_slides = 1;
        assert!(matches!(
            import_preview_report(&bytes, &slides),
            Err(PptxError::ResourceLimit(_))
        ));

        let mut shapes = PreviewLimits::strict();
        shapes.max_shapes_per_slide = 0;
        assert!(matches!(
            import_preview_report(&bytes, &shapes),
            Err(PptxError::ResourceLimit(_))
        ));

        let mut text = PreviewLimits::strict();
        text.max_text_bytes_per_slide = 1;
        assert!(matches!(
            import_preview_report(&bytes, &text),
            Err(PptxError::ResourceLimit(_))
        ));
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
        let pos = bytes
            .windows(4)
            .rposition(|w| w == b"PK\x05\x06")
            .expect("EOCD");
        let offset = pos + 16;
        bytes[offset..offset + 4].copy_from_slice(&0u32.to_le_bytes());
        assert!(matches!(
            import_preview_report(&bytes, &PreviewLimits::strict()),
            Err(PptxError::Malformed(_))
        ));
    }

    #[test]
    fn zip_bomb_declared_small_actual_large_is_rejected() {
        let mut entries = BTreeMap::new();
        entries.insert("bomb.bin".to_string(), vec![0u8; 256 * 1024]);
        let mut bytes = rezip(&entries);
        for signature in [b"PK\x03\x04".as_slice(), b"PK\x01\x02".as_slice()] {
            if let Some(pos) = bytes.windows(4).position(|w| w == signature) {
                let field = if signature == b"PK\x03\x04" {
                    pos + 22
                } else {
                    pos + 24
                };
                if field + 4 <= bytes.len() {
                    bytes[field..field + 4].copy_from_slice(&10u32.to_le_bytes());
                }
            }
        }
        assert_rejected(import_preview_report(&bytes, &PreviewLimits::strict()));
    }

    #[test]
    fn strict_opc_rejects_traversal_non_utf8_and_overlap() {
        let base = sample_pptx();
        let mut traversal = unzip(&base);
        traversal.insert("eviltraverse.txt".into(), b"x".to_vec());
        let mut bytes = rezip(&traversal);
        patch_name_all(&mut bytes, b"eviltraverse.txt", b"../eviltraverse.");
        assert_rejected(import_preview_report(&bytes, &PreviewLimits::strict()));

        let mut non_utf8 = unzip(&base);
        non_utf8.insert("zzzzzzzz".into(), b"x".to_vec());
        let mut bytes = rezip(&non_utf8);
        patch_name_all(&mut bytes, b"zzzzzzzz", &[0xff; 8]);
        assert_rejected(import_preview_report(&bytes, &PreviewLimits::strict()));

        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        writer.start_file("first", options).expect("first");
        writer.write_all(b"payload").expect("payload");
        writer.shallow_copy_file("first", "alias").expect("alias");
        let overlap = writer.finish().expect("finish").into_inner();
        assert_rejected(import_preview_report(&overlap, &PreviewLimits::strict()));
    }

    #[test]
    fn nonstandard_slide_and_layout_relationship_paths_are_rejected() {
        let base = sample_pptx();
        let mut entries = unzip(&base);
        move_part(
            &mut entries,
            "ppt/slides/slide1.xml",
            "ppt/custom/slide1.xml",
        );
        move_part(
            &mut entries,
            "ppt/slides/_rels/slide1.xml.rels",
            "ppt/custom/_rels/slide1.xml.rels",
        );
        replace_in_part(
            &mut entries,
            "ppt/_rels/presentation.xml.rels",
            "Target=\"slides/slide1.xml\"",
            "Target=\"custom/slide1.xml\"",
        );
        assert_rejected(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        let mut entries = unzip(&base);
        move_part(&mut entries, "ppt/slides/slide1.xml", "custom/slide1.xml");
        replace_in_part(
            &mut entries,
            "ppt/_rels/presentation.xml.rels",
            "Target=\"slides/slide1.xml\"",
            "Target=\"../custom/slide1.xml\"",
        );
        assert_rejected(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        let mut entries = unzip(&base);
        move_part(
            &mut entries,
            "ppt/slideLayouts/slideLayout1.xml",
            "ppt/custom/slideLayout1.xml",
        );
        replace_in_part(
            &mut entries,
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            "Target=\"../slideLayouts/slideLayout1.xml\"",
            "Target=\"../custom/slideLayout1.xml\"",
        );
        assert_rejected(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));
    }

    #[test]
    fn nonstandard_chart_and_media_relationship_paths_are_rejected() {
        let base = sample_pptx();
        let mut entries = unzip(&base);
        add_chart_ref(
            &mut entries,
            "rIdChart",
            "../custom/chart1.xml",
            "ppt/custom/chart1.xml",
            b"<c:chartSpace xmlns:c=\"urn:c\"><c:pt/></c:chartSpace>".to_vec(),
        );
        assert_rejected(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        let mut entries = unzip(&base);
        add_chart_ref(
            &mut entries,
            "rIdChart",
            "../../custom/chart1.xml",
            "custom/chart1.xml",
            b"<c:chartSpace xmlns:c=\"urn:c\"><c:pt/></c:chartSpace>".to_vec(),
        );
        assert_rejected(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        let mut entries = unzip(&base);
        add_rel(
            &mut entries,
            "ppt/slides/_rels/slide1.xml.rels",
            "rIdImg",
            "image",
            "../custom/image1.png",
            false,
        );
        entries.insert("ppt/custom/image1.png".into(), vec![1u8; 16]);
        assert_rejected(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        let mut entries = unzip(&base);
        add_rel(
            &mut entries,
            "ppt/slides/_rels/slide1.xml.rels",
            "rIdImg",
            "image",
            "../../custom/image1.png",
            false,
        );
        entries.insert("custom/image1.png".into(), vec![1u8; 16]);
        assert_rejected(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        let mut entries = unzip(&base);
        add_font_ref(
            &mut entries,
            "rIdFont",
            "custom/font.fntdata",
            "ppt/custom/font.fntdata",
            vec![1u8; 8],
            0,
        );
        assert_rejected(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        let mut entries = unzip(&base);
        add_tag_ref(
            &mut entries,
            "rIdTag",
            "../custom/tag1.xml",
            "ppt/custom/tag1.xml",
            b"<tagLst><tag name=\"a\" val=\"b\"/></tagLst>",
        );
        assert_rejected(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));
    }

    #[test]
    fn external_relationships_are_rejected_without_being_followed() {
        let base = sample_pptx();
        let mut entries = unzip(&base);
        add_rel(
            &mut entries,
            "ppt/slides/_rels/slide1.xml.rels",
            "rIdExtLink",
            "hyperlink",
            "https://example.invalid/nko-preview",
            true,
        );
        assert!(matches!(
            import_preview_report(&rezip(&entries), &PreviewLimits::strict()),
            Err(PptxError::Unsupported(_))
        ));

        let mut entries = unzip(&base);
        add_rel(
            &mut entries,
            "ppt/slides/_rels/slide1.xml.rels",
            "rIdExtMedia",
            "image",
            "file:///etc/passwd",
            true,
        );
        assert!(matches!(
            import_preview_report(&rezip(&entries), &PreviewLimits::strict()),
            Err(PptxError::Unsupported(_))
        ));
    }

    #[test]
    fn model_budgets_cover_tags_kept_fonts_chart_and_media() {
        let base = sample_pptx();

        let mut entries = unzip(&base);
        let mut tag_xml = String::from("<tagLst><tag name=\"k\" val=\"");
        tag_xml.push_str(&"a".repeat(300 * 1024));
        tag_xml.push_str("\"/></tagLst>");
        add_tag_ref(
            &mut entries,
            "rIdTag",
            "../tags/tag1.xml",
            "ppt/tags/tag1.xml",
            tag_xml.as_bytes(),
        );
        assert!(matches!(
            import_preview_report(&rezip(&entries), &PreviewLimits::strict()),
            Err(PptxError::ResourceLimit(_))
        ));

        let mut entries = unzip(&base);
        add_rel(
            &mut entries,
            "ppt/_rels/presentation.xml.rels",
            "rIdKept",
            "customXml",
            "../customXml/item1.xml",
            false,
        );
        entries.insert("customXml/item1.xml".into(), vec![b'x'; 3 * 1024 * 1024]);
        assert!(matches!(
            import_preview_report(&rezip(&entries), &PreviewLimits::strict()),
            Err(PptxError::ResourceLimit(_))
        ));

        let mut entries = unzip(&base);
        for i in 0..129 {
            add_rel(
                &mut entries,
                "ppt/_rels/presentation.xml.rels",
                &format!("rIdKept{i}"),
                "customXml",
                &format!("../customXml/item{i}.xml"),
                false,
            );
            entries.insert(format!("customXml/item{i}.xml"), b"<x/>".to_vec());
        }
        assert!(matches!(
            import_preview_report(&rezip(&entries), &PreviewLimits::strict()),
            Err(PptxError::ResourceLimit(_))
        ));

        let mut entries = unzip(&base);
        for i in 0..9 {
            add_font_ref(
                &mut entries,
                &format!("rIdFont{i}"),
                &format!("fonts/font{i}.fntdata"),
                &format!("ppt/fonts/font{i}.fntdata"),
                vec![1u8; 8],
                i,
            );
        }
        assert!(matches!(
            import_preview_report(&rezip(&entries), &PreviewLimits::strict()),
            Err(PptxError::ResourceLimit(_))
        ));

        let mut entries = unzip(&base);
        add_font_ref(
            &mut entries,
            "rIdFontBig",
            "fonts/font.fntdata",
            "ppt/fonts/font.fntdata",
            vec![0u8; 9 * 1024 * 1024],
            0,
        );
        assert!(matches!(
            import_preview_report(&rezip(&entries), &PreviewLimits::strict()),
            Err(PptxError::ResourceLimit(_))
        ));

        let mut entries = unzip(&base);
        add_chart_ref(
            &mut entries,
            "rIdChart",
            "../charts/chart1.xml",
            "ppt/charts/chart1.xml",
            b"<c:chartSpace xmlns:c=\"urn:c\"><c:numCache><c:ptCount val=\"50001\"/></c:numCache></c:chartSpace>".to_vec(),
        );
        assert_resource_limit(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        let mut entries = unzip(&base);
        add_chart_ref(
            &mut entries,
            "rIdChart",
            "../charts/chart1.xml",
            "ppt/charts/chart1.xml",
            vec![b' '; 9 * 1024 * 1024],
        );
        assert!(matches!(
            import_preview_report(&rezip(&entries), &PreviewLimits::strict()),
            Err(PptxError::ResourceLimit(_))
        ));

        let mut entries = unzip(&base);
        add_rel(
            &mut entries,
            "ppt/slides/_rels/slide1.xml.rels",
            "rIdMedia",
            "image",
            "../media/big.png",
            false,
        );
        entries.insert("ppt/media/big.png".into(), vec![0u8; 17 * 1024 * 1024]);
        assert!(matches!(
            import_preview_report(&rezip(&entries), &PreviewLimits::strict()),
            Err(PptxError::ResourceLimit(_))
        ));
    }

    #[test]
    fn chart_points_follow_sparse_idx_chartex_and_lossy_numbers() {
        let base = sample_pptx();
        let cases: [(&str, &[u8]); 6] = [
            (
                "sparse_idx",
                br#"<c:chartSpace xmlns:c="urn:c"><c:numCache><c:ptCount val="1"/><c:pt idx="99999"><c:v>1</c:v></c:pt></c:numCache></c:chartSpace>"#,
            ),
            (
                "chartex_lvl_ptcount",
                br#"<c:chartSpace xmlns:cx="urn:cx"><cx:chartData><cx:data id="0"><cx:numDim type="val"><cx:lvl ptCount="100000"><cx:pt idx="0"><cx:v>1</cx:v></cx:pt></cx:lvl></cx:numDim></cx:data></cx:chartData></c:chartSpace>"#,
            ),
            (
                "chartex_sparse_idx",
                br#"<c:chartSpace xmlns:cx="urn:cx"><cx:chartData><cx:data id="0"><cx:numDim type="val"><cx:lvl><cx:pt idx="99999"><cx:v>1</cx:v></cx:pt></cx:lvl></cx:numDim></cx:data></cx:chartData></c:chartSpace>"#,
            ),
            (
                "fraction_ptcount",
                br#"<c:chartSpace xmlns:c="urn:c"><c:numCache><c:ptCount val="50001.0"/></c:numCache></c:chartSpace>"#,
            ),
            (
                "whitespace_ptcount",
                br#"<c:chartSpace xmlns:c="urn:c"><c:numCache><c:ptCount val=" 
 50001 	 "/></c:numCache></c:chartSpace>"#,
            ),
            (
                "multi_cache",
                br#"<c:chartSpace xmlns:c="urn:c"><c:numCache><c:ptCount val="26000"/></c:numCache><c:numCache><c:ptCount val="25000"/></c:numCache></c:chartSpace>"#,
            ),
        ];
        for (name, chart) in cases {
            let mut entries = unzip(&base);
            add_chart_ref(
                &mut entries,
                "rIdChart",
                "../charts/chart1.xml",
                "ppt/charts/chart1.xml",
                chart.to_vec(),
            );
            let result = import_preview_report(&rezip(&entries), &PreviewLimits::strict());
            assert!(
                matches!(result, Err(PptxError::ResourceLimit(_))),
                "{name} must be rejected by chart point budget"
            );
        }
    }

    #[test]
    fn missing_slide_relationships_are_rejected_not_silently_dropped() {
        let base = sample_pptx();
        let mut entries = unzip(&base);
        let rel4 = r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/>"#;
        replace_in_part(&mut entries, "ppt/_rels/presentation.xml.rels", rel4, "");
        assert_malformed(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        let mut entries = unzip(&base);
        let rel3 = r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>"#;
        replace_in_part(&mut entries, "ppt/_rels/presentation.xml.rels", rel3, "");
        replace_in_part(&mut entries, "ppt/_rels/presentation.xml.rels", rel4, "");
        assert_malformed(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));
    }

    #[test]
    fn raw_model_budget_covers_docprops_table_styles_and_opaque_shapes() {
        let base = sample_pptx();

        let mut entries = unzip(&base);
        let big = "A".repeat(5 * 1024 * 1024);
        entries.insert(
            "docProps/core.xml".into(),
            format!(
                r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{big}</dc:title></cp:coreProperties>"#
            )
            .into_bytes(),
        );
        assert_resource_limit(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        let mut entries = unzip(&base);
        entries.insert(
            "ppt/tableStyles.xml".into(),
            format!(
                r#"<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{{00000000-0000-0000-0000-000000000000}}">{}</a:tblStyleLst>"#,
                " ".repeat(5 * 1024 * 1024)
            )
            .into_bytes(),
        );
        assert_resource_limit(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        let mut entries = unzip(&base);
        let big = "B".repeat(5 * 1024 * 1024);
        let frame = format!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="901" name="Opaque"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></p:xfrm><a:graphic><a:graphicData uri="urn:opaque"><x:big xmlns:x="urn:x">{big}</x:big></a:graphicData></a:graphic></p:graphicFrame>"#
        );
        insert_before(&mut entries, "ppt/slides/slide1.xml", "</p:spTree>", &frame);
        assert_resource_limit(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        // A failed chart (relationship target missing) still keeps the raw graphicFrame XML.
        let mut entries = unzip(&base);
        let big = "C".repeat(5 * 1024 * 1024);
        let frame = format!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="902" name="MissingChart"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rIdMissing"/><x:big xmlns:x="urn:x">{big}</x:big></a:graphicData></a:graphic></p:graphicFrame>"#
        );
        insert_before(&mut entries, "ppt/slides/slide1.xml", "</p:spTree>", &frame);
        assert_resource_limit(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        // A failed SmartArt (no relIds) also falls back to raw Opaque XML.
        let mut entries = unzip(&base);
        let big = "D".repeat(5 * 1024 * 1024);
        let frame = format!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="903" name="FailedDiagram"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/diagram"><x:big xmlns:x="urn:x">{big}</x:big></a:graphicData></a:graphic></p:graphicFrame>"#
        );
        insert_before(&mut entries, "ppt/slides/slide1.xml", "</p:spTree>", &frame);
        assert_resource_limit(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        for (tag, big) in [
            ("scene3d", "E".repeat(5 * 1024 * 1024)),
            ("sp3d", "F".repeat(5 * 1024 * 1024)),
        ] {
            let mut entries = unzip(&base);
            replace_first_in_part(
                &mut entries,
                "ppt/slides/slide1.xml",
                "<p:spPr></p:spPr>",
                &format!(
                    r#"<p:spPr><a:{tag} xmlns:a="urn:a"><a:big>{big}</a:big></a:{tag}></p:spPr>"#
                ),
            );
            assert_resource_limit(import_preview_report(
                &rezip(&entries),
                &PreviewLimits::strict(),
            ));
        }
    }

    #[test]
    fn external_relationships_in_loaded_metadata_parts_are_rejected() {
        let base = sample_pptx();

        let mut entries = unzip(&base);
        entries.insert(
            "ppt/_rels/tableStyles.xml.rels".into(),
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.invalid/table" TargetMode="External"/></Relationships>"#.to_vec(),
        );
        assert_unsupported(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        let mut entries = unzip(&base);
        entries.insert(
            "ppt/_rels/viewProps.xml.rels".into(),
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="file:///etc/passwd" TargetMode="External"/></Relationships>"#.to_vec(),
        );
        assert_unsupported(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));

        let mut entries = unzip(&base);
        add_rel(
            &mut entries,
            "ppt/slides/_rels/slide1.xml.rels",
            "rIdComments",
            "comments",
            "../comments/comment1.xml",
            false,
        );
        entries.insert(
            "ppt/comments/comment1.xml".into(),
            br#"<p:cmLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#
                .to_vec(),
        );
        entries.insert(
            "ppt/comments/_rels/comment1.xml.rels".into(),
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.invalid/comment" TargetMode="External"/></Relationships>"#.to_vec(),
        );
        assert_unsupported(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));
    }

    #[test]
    fn chart_sidecar_budget_counts_own_rels_and_long_relationship_strings() {
        let base = sample_pptx();
        let mut entries = unzip(&base);
        let mut rels = String::from(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        );
        for i in 0..700 {
            let id = format!("rId{i}{}", "a".repeat(3000));
            rels.push_str(&format!(
                r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/small.bin"/>"#
            ));
        }
        rels.push_str("</Relationships>");
        entries.insert("ppt/charts/_rels/chart1.xml.rels".into(), rels.into_bytes());
        entries.insert("ppt/media/small.bin".into(), vec![1u8; 16]);
        add_chart_ref(
            &mut entries,
            "rIdChart",
            "../charts/chart1.xml",
            "ppt/charts/chart1.xml",
            b"<c:chartSpace xmlns:c=\"urn:c\"><c:numCache><c:ptCount val=\"1\"/></c:numCache></c:chartSpace>".to_vec(),
        );
        assert_resource_limit(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));
    }

    #[test]
    fn chart_direct_v_fallback_counts_series_values() {
        let base = sample_pptx();
        let mut xml = String::from(r#"<c:chartSpace xmlns:c="urn:c"><c:chart><c:plotArea>"#);
        for _ in 0..51 {
            xml.push_str(r#"<c:barChart><c:barDir val="col"/>"#);
            for _ in 0..1000 {
                xml.push_str(r#"<c:ser><c:idx val="0"/><c:val><c:v>1</c:v></c:val></c:ser>"#);
            }
            xml.push_str("</c:barChart>");
        }
        xml.push_str("</c:plotArea></c:chart></c:chartSpace>");
        let mut entries = unzip(&base);
        add_chart_ref(
            &mut entries,
            "rIdChart",
            "../charts/chart1.xml",
            "ppt/charts/chart1.xml",
            xml.into_bytes(),
        );
        assert_resource_limit(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));
    }

    #[test]
    fn nested_chart_sidecar_external_relationship_is_rejected() {
        let base = sample_pptx();
        let mut entries = unzip(&base);
        entries.insert(
            "ppt/charts/_rels/chart1.xml.rels".into(),
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"></Relationships>"#.to_vec(),
        );
        add_rel(
            &mut entries,
            "ppt/charts/_rels/chart1.xml.rels",
            "rIdEmbed",
            "package",
            "../embeddings/embed1.bin",
            false,
        );
        entries.insert("ppt/embeddings/embed1.bin".into(), vec![1u8; 16]);
        entries.insert(
            "ppt/embeddings/_rels/embed1.bin.rels".into(),
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.invalid/embed" TargetMode="External"/></Relationships>"#.to_vec(),
        );
        add_chart_ref(
            &mut entries,
            "rIdChart",
            "../charts/chart1.xml",
            "ppt/charts/chart1.xml",
            b"<c:chartSpace xmlns:c=\"urn:c\"><c:numCache><c:ptCount val=\"1\"/></c:numCache></c:chartSpace>".to_vec(),
        );
        assert_unsupported(import_preview_report(
            &rezip(&entries),
            &PreviewLimits::strict(),
        ));
    }

    #[test]
    fn chart_pt_missing_or_invalid_idx_counts_a_slot() {
        let base = sample_pptx();
        for attr in ["", r#" idx="bad""#] {
            let mut xml = String::from(r#"<c:chartSpace xmlns:c="urn:c"><c:chart><c:plotArea>"#);
            for _ in 0..51 {
                xml.push_str(r#"<c:barChart><c:barDir val="col"/>"#);
                for _ in 0..1000 {
                    xml.push_str(&format!(
                        r#"<c:ser><c:idx val="0"/><c:val><c:numCache><c:ptCount val="0"/><c:pt{attr}><c:v>1</c:v></c:pt></c:numCache></c:val></c:ser>"#
                    ));
                }
                xml.push_str("</c:barChart>");
            }
            xml.push_str("</c:plotArea></c:chart></c:chartSpace>");
            let mut entries = unzip(&base);
            add_chart_ref(
                &mut entries,
                "rIdChart",
                "../charts/chart1.xml",
                "ppt/charts/chart1.xml",
                xml.into_bytes(),
            );
            assert_resource_limit(import_preview_report(
                &rezip(&entries),
                &PreviewLimits::strict(),
            ));
        }
    }

    #[test]
    fn parser_chart_limits_are_authoritative_without_preview_audit() {
        let base = sample_pptx();
        let mut entries = unzip(&base);
        let chart = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:barChart><c:barDir val="col"/><c:ser><c:idx val="0"/><c:val><c:numLit><c:ptCount val="8"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt><c:pt idx="2"><c:v>3</c:v></c:pt><c:pt idx="3"><c:v>4</c:v></c:pt><c:pt idx="4"><c:v>5</c:v></c:pt><c:pt idx="5"><c:v>6</c:v></c:pt><c:pt idx="6"><c:v>7</c:v></c:pt><c:pt idx="7"><c:v>8</c:v></c:pt></c:numLit></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:barChart></c:plotArea></c:chart></c:chartSpace>"#;
        add_chart_ref(
            &mut entries,
            "rIdChart",
            "../charts/chart1.xml",
            "ppt/charts/chart1.xml",
            chart.as_bytes().to_vec(),
        );
        let bytes = rezip(&entries);

        let pkg = craft_pptx::Package::open(&bytes).expect("package");
        let points = craft_pptx::import_report_from_package_with_chart_limits(
            pkg,
            &craft_pptx::Plain,
            5,
            1024 * 1024,
        );
        assert!(matches!(points, Err(craft_pptx::Error::Limit(_))));

        let pkg = craft_pptx::Package::open(&bytes).expect("package");
        let decode = craft_pptx::import_report_from_package_with_chart_limits(
            pkg,
            &craft_pptx::Plain,
            1000,
            32,
        );
        assert!(matches!(decode, Err(craft_pptx::Error::Limit(_))));
    }

    #[test]
    fn normal_large_table_and_chart_frames_are_not_raw_rejected() {
        let base = sample_pptx();
        let pad = " ".repeat(5 * 1024 * 1024);

        let mut entries = unzip(&base);
        let table = format!(
            r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="910" name="BigTable"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblGrid><a:gridCol w="100"/></a:tblGrid><a:tr h="100"><a:tc><a:txBody><a:bodyPr/><a:p/></a:txBody><a:tcPr/></a:tc></a:tr>{pad}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#
        );
        insert_before(&mut entries, "ppt/slides/slide1.xml", "</p:spTree>", &table);
        assert!(import_preview_report(&rezip(&entries), &PreviewLimits::strict()).is_ok());

        let mut entries = unzip(&base);
        let chart = format!(
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:barChart><c:barDir val="col"/><c:ser><c:idx val="0"/><c:val><c:numLit><c:ptCount val="1"/><c:pt idx="0"><c:v>1</c:v></c:pt></c:numLit></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:barChart></c:plotArea></c:chart>{pad}</c:chartSpace>"#
        );
        add_chart_ref(
            &mut entries,
            "rIdChart",
            "../charts/chart1.xml",
            "ppt/charts/chart1.xml",
            chart.into_bytes(),
        );
        assert!(import_preview_report(&rezip(&entries), &PreviewLimits::strict()).is_ok());
    }

    #[test]
    fn repeated_chart_frames_hit_decode_budget_before_full_chart_parse() {
        let chart = format!(
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:barChart><c:barDir val="col"/><c:ser><c:idx val="0"/><c:val><c:numLit><c:ptCount val="1"/><c:pt idx="0"><c:v>1</c:v></c:pt></c:numLit></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:barChart></c:plotArea></c:chart>{}</c:chartSpace>"#,
            " ".repeat(128)
        );
        let mut entries = unzip(&sample_pptx());
        add_rel(
            &mut entries,
            "ppt/slides/_rels/slide1.xml.rels",
            "rIdChart",
            "chart",
            "../charts/chart1.xml",
            false,
        );
        entries.insert("ppt/charts/chart1.xml".into(), chart.into_bytes());
        let frames = chart_frame("rIdChart", 900).repeat(20_000);
        let slide = entries.get_mut("ppt/slides/slide1.xml").expect("slide1");
        let mut text = String::from_utf8(std::mem::take(slide)).expect("UTF-8 slide");
        let pos = text.rfind("</p:spTree>").expect("spTree close");
        text.insert_str(pos, &frames);
        *slide = text.into_bytes();

        // Round-7 requires 20k literal references; raise only shape caps for this fixture.
        // Strict shape-cap reachability is covered by the separate 900-frame chart test below.
        let mut limits = PreviewLimits::strict();
        limits.max_shapes_per_slide = 25_000;
        limits.max_shapes_total = 30_000;
        craft_drawingml::reset_preview_chart_parses();
        let result = import_preview_report(&rezip(&entries), &limits);
        assert_resource_limit(result);
        assert_eq!(
            craft_drawingml::preview_chart_parses(),
            0,
            "chart decode budgets must reject before the full chart parser runs"
        );
    }

    #[test]
    fn over_point_cap_chart_is_rejected_before_full_chart_parse() {
        let chart = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:barChart><c:barDir val="col"/><c:ser><c:idx val="0"/><c:val><c:numLit><c:ptCount val="50001"/></c:numLit></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:barChart></c:plotArea></c:chart></c:chartSpace>"#;
        let mut entries = unzip(&sample_pptx());
        add_chart_ref(
            &mut entries,
            "rIdChart",
            "../charts/chart1.xml",
            "ppt/charts/chart1.xml",
            chart.as_bytes().to_vec(),
        );
        craft_drawingml::reset_preview_chart_parses();
        let result = import_preview_report(&rezip(&entries), &PreviewLimits::strict());
        assert_resource_limit(result);
        assert_eq!(
            craft_drawingml::preview_chart_parses(),
            0,
            "chart point budget must reject before the full chart parser runs"
        );
    }

    #[test]
    fn normal_chart_frames_only_run_the_parser_per_frame() {
        let chart = r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:barChart><c:barDir val="col"/><c:ser><c:idx val="0"/><c:val><c:numLit><c:ptCount val="1"/><c:pt idx="0"><c:v>1</c:v></c:pt></c:numLit></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:barChart></c:plotArea></c:chart></c:chartSpace>"#;
        let mut entries = unzip(&sample_pptx());
        add_rel(
            &mut entries,
            "ppt/slides/_rels/slide1.xml.rels",
            "rIdChart",
            "chart",
            "../charts/chart1.xml",
            false,
        );
        entries.insert("ppt/charts/chart1.xml".into(), chart.as_bytes().to_vec());
        let frames = format!(
            "{}{}",
            chart_frame("rIdChart", 900),
            chart_frame("rIdChart", 901)
        );
        insert_before(
            &mut entries,
            "ppt/slides/slide1.xml",
            "</p:spTree>",
            &frames,
        );
        craft_drawingml::reset_preview_chart_parses();
        import_preview_report(&rezip(&entries), &PreviewLimits::strict())
            .expect("normal chart frames import");
        assert_eq!(
            craft_drawingml::preview_chart_parses(),
            2,
            "only the parser's two frame decodes may call the full chart parser"
        );
    }

    #[test]
    fn empty_alternate_content_diagram_stays_raw_opaque() {
        let drawings = [
            r#"<dsp:drawing xmlns:dsp="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><dsp:spTree><mc:AlternateContent><mc:Choice Requires="p14"/><mc:Fallback/></mc:AlternateContent></dsp:spTree></dsp:drawing>"#,
            r#"<dsp:drawing xmlns:dsp="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><dsp:spTree><mc:AlternateContent><mc:Choice Requires="unsupported"><dsp:sp/></mc:Choice><mc:Fallback/></mc:AlternateContent></dsp:spTree></dsp:drawing>"#,
        ];
        let big = "G".repeat(5 * 1024 * 1024);
        for drawing in drawings {
            let mut entries = unzip(&sample_pptx());
            add_rel(
                &mut entries,
                "ppt/slides/_rels/slide1.xml.rels",
                "rIdDiagData",
                "diagramData",
                "../diagrams/data1.xml",
                false,
            );
            add_rel(
                &mut entries,
                "ppt/slides/_rels/slide1.xml.rels",
                "rIdDiagDraw",
                "diagramDrawing",
                "../diagrams/drawing1.xml",
                false,
            );
            entries.insert(
                "ppt/diagrams/data1.xml".into(),
                br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:dataModelExt relId="rIdDiagDraw"/></dgm:dataModel>"#.to_vec(),
            );
            entries.insert(
                "ppt/diagrams/drawing1.xml".into(),
                drawing.as_bytes().to_vec(),
            );
            let frame = format!(
                r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="950" name="EmptySmartArt"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:relIds xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" r:dm="rIdDiagData"/><x:big xmlns:x="urn:x">{big}</x:big></a:graphicData></a:graphic></p:graphicFrame>"#
            );
            insert_before(&mut entries, "ppt/slides/slide1.xml", "</p:spTree>", &frame);
            assert_resource_limit(import_preview_report(
                &rezip(&entries),
                &PreviewLimits::strict(),
            ));
        }
    }

    #[test]
    fn repeated_chart_frames_hit_decode_budget_under_strict_shape_cap() {
        let chart = format!(
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:barChart><c:barDir val="col"/><c:ser><c:idx val="0"/><c:val><c:numLit><c:ptCount val="1"/><c:pt idx="0"><c:v>1</c:v></c:pt></c:numLit></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:barChart></c:plotArea></c:chart>{}</c:chartSpace>"#,
            " ".repeat(10 * 1024)
        );
        let mut entries = unzip(&sample_pptx());
        add_rel(
            &mut entries,
            "ppt/slides/_rels/slide1.xml.rels",
            "rIdChart",
            "chart",
            "../charts/chart1.xml",
            false,
        );
        entries.insert("ppt/charts/chart1.xml".into(), chart.into_bytes());
        let frames = chart_frame("rIdChart", 900).repeat(900);
        insert_before(
            &mut entries,
            "ppt/slides/slide1.xml",
            "</p:spTree>",
            &frames,
        );
        craft_drawingml::reset_preview_chart_parses();
        let result = import_preview_report(&rezip(&entries), &PreviewLimits::strict());
        assert!(matches!(
            &result,
            Err(PptxError::ResourceLimit(message)) if message.contains("chart decode bytes")
        ));
        assert_eq!(
            craft_drawingml::preview_chart_parses(),
            0,
            "strict shape cap must still reject chart decode budget before full parse"
        );
    }

    #[test]
    fn repeated_smartart_frames_hit_decode_budget_before_parsing_drawing() {
        let data = br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:dataModelExt relId="rIdDiagDraw"/></dgm:dataModel>"#;
        let mut drawing = String::from(
            r#"<dsp:drawing xmlns:dsp="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dsp:spTree><dsp:sp/></dsp:spTree>"#,
        );
        drawing.push_str(&" ".repeat(1024 * 1024));
        drawing.push_str("</dsp:drawing>");
        let mut entries = unzip(&sample_pptx());
        add_diagram_parts(&mut entries, data, drawing.as_bytes());
        let frames = diagram_frame("rIdDiagData", 900, "").repeat(990);
        insert_before(
            &mut entries,
            "ppt/slides/slide1.xml",
            "</p:spTree>",
            &frames,
        );
        craft_pptx::reset_preview_diagram_parses();
        let result = import_preview_report(&rezip(&entries), &PreviewLimits::strict());
        assert!(matches!(
            &result,
            Err(PptxError::ResourceLimit(message)) if message.contains("diagram decode bytes")
        ));
        assert_eq!(
            craft_pptx::preview_diagram_data_parses(),
            1,
            "data part is parsed at most once to resolve the drawing target"
        );
        assert_eq!(
            craft_pptx::preview_diagram_drawing_parses(),
            0,
            "diagram budget must reject before the drawing XML is parsed"
        );
    }

    #[test]
    fn oversized_smartart_drawing_is_rejected_before_drawing_parse() {
        let data = br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:dataModelExt relId="rIdDiagDraw"/></dgm:dataModel>"#;
        let mut drawing = String::from(
            r#"<dsp:drawing xmlns:dsp="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dsp:spTree><dsp:sp/></dsp:spTree>"#,
        );
        drawing.push_str(&" ".repeat(15 * 1024 * 1024));
        drawing.push_str("</dsp:drawing>");
        let mut entries = unzip(&sample_pptx());
        add_diagram_parts(&mut entries, data, drawing.as_bytes());
        let frame = diagram_frame("rIdDiagData", 900, "");
        insert_before(&mut entries, "ppt/slides/slide1.xml", "</p:spTree>", &frame);
        craft_pptx::reset_preview_diagram_parses();
        let result = import_preview_report(&rezip(&entries), &PreviewLimits::strict());
        assert!(matches!(
            &result,
            Err(PptxError::ResourceLimit(message)) if message.contains("diagram decode bytes")
        ));
        assert_eq!(craft_pptx::preview_diagram_drawing_parses(), 0);
    }

    #[test]
    fn diagram_parse_cache_is_reused_across_frames() {
        let data = br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:dataModelExt relId="rIdDiagDraw"/></dgm:dataModel>"#;
        let drawing = br#"<dsp:drawing xmlns:dsp="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dsp:spTree><dsp:sp/></dsp:spTree></dsp:drawing>"#;
        let mut entries = unzip(&sample_pptx());
        add_diagram_parts(&mut entries, data, drawing);
        let frames = format!(
            "{}{}",
            diagram_frame("rIdDiagData", 900, ""),
            diagram_frame("rIdDiagData", 901, "")
        );
        insert_before(
            &mut entries,
            "ppt/slides/slide1.xml",
            "</p:spTree>",
            &frames,
        );
        craft_pptx::reset_preview_diagram_parses();
        import_preview_report(&rezip(&entries), &PreviewLimits::strict())
            .expect("normal SmartArt frames import");
        assert_eq!(
            craft_pptx::preview_diagram_data_parses(),
            2,
            "audit (Role::Diagram reuses the cache) and parser each parse the shared data part once"
        );
        assert_eq!(
            craft_pptx::preview_diagram_drawing_parses(),
            2,
            "audit (Role::Diagram reuses the cache) and parser each parse the shared drawing part once"
        );
    }

    #[test]
    fn parser_diagram_budget_is_authoritative_and_caches_parts() {
        let data = br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:dataModelExt relId="rIdDiagDraw"/></dgm:dataModel>"#;
        let mut drawing = String::from(
            r#"<dsp:drawing xmlns:dsp="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dsp:spTree><dsp:sp/></dsp:spTree>"#,
        );
        drawing.push_str(&" ".repeat(4 * 1024));
        drawing.push_str("</dsp:drawing>");
        let mut entries = unzip(&sample_pptx());
        add_diagram_parts(&mut entries, data, drawing.as_bytes());
        let frames = format!(
            "{}{}",
            diagram_frame("rIdDiagData", 900, ""),
            diagram_frame("rIdDiagData", 901, "")
        );
        insert_before(
            &mut entries,
            "ppt/slides/slide1.xml",
            "</p:spTree>",
            &frames,
        );
        let bytes = rezip(&entries);
        let pkg = craft_pptx::Package::open(&bytes).expect("package");
        craft_pptx::reset_preview_diagram_parses();
        let result = craft_pptx::import_report_from_package_with_limits(
            pkg,
            &craft_pptx::Plain,
            1000,
            8 * 1024 * 1024,
            8 * 1024,
        );
        assert!(matches!(result, Err(craft_pptx::Error::Limit(_))));
        assert_eq!(craft_pptx::preview_diagram_data_parses(), 1);
        assert_eq!(craft_pptx::preview_diagram_drawing_parses(), 1);
    }

    #[test]
    fn deep_grouped_smartart_frame_stays_raw_opaque() {
        let data = br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:dataModelExt relId="rIdDiagDraw"/></dgm:dataModel>"#;
        let drawing = br#"<dsp:drawing xmlns:dsp="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dsp:spTree><dsp:sp/></dsp:spTree></dsp:drawing>"#;
        let mut entries = unzip(&sample_pptx());
        add_diagram_parts(&mut entries, data, drawing);
        let big = "H".repeat(5 * 1024 * 1024);
        let mut nested = diagram_frame(
            "rIdDiagData",
            950,
            &format!(r#"<x:big xmlns:x="urn:x">{big}</x:big>"#),
        );
        for i in 0..9 {
            nested = format!(
                r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="{id}" name="G{id}"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{nested}</p:grpSp>"#,
                id = 960 + i
            );
        }
        insert_before(
            &mut entries,
            "ppt/slides/slide1.xml",
            "</p:spTree>",
            &nested,
        );
        craft_pptx::reset_preview_diagram_parses();
        let result = import_preview_report(&rezip(&entries), &PreviewLimits::strict());
        assert!(matches!(
            &result,
            Err(PptxError::ResourceLimit(message)) if message.contains("raw model bytes")
        ));
        assert_eq!(craft_pptx::preview_diagram_data_parses(), 0);
        assert_eq!(craft_pptx::preview_diagram_drawing_parses(), 0);
    }

    #[test]
    fn unselected_mc_diagram_branch_is_not_budgeted() {
        let data = br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:dataModelExt relId="rIdDiagDraw"/></dgm:dataModel>"#;
        let mut drawing = String::from(
            r#"<dsp:drawing xmlns:dsp="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dsp:spTree><dsp:sp/></dsp:spTree>"#,
        );
        drawing.push_str(&" ".repeat(9 * 1024 * 1024));
        drawing.push_str("</dsp:drawing>");
        let mut entries = unzip(&sample_pptx());
        add_diagram_parts(&mut entries, data, drawing.as_bytes());
        let alt = format!(
            r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice Requires="unsupported">{}</mc:Choice><mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id="951" name="Fallback"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill/><p:spPr/></p:pic></mc:Fallback></mc:AlternateContent>"#,
            diagram_frame("rIdDiagData", 950, "")
        );
        insert_before(&mut entries, "ppt/slides/slide1.xml", "</p:spTree>", &alt);
        import_preview_report(&rezip(&entries), &PreviewLimits::strict())
            .expect("unselected MC branch must not be charged as a diagram");
    }

    #[test]
    fn table_priority_diagram_frame_is_not_budgeted() {
        let data = br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:dataModelExt relId="rIdDiagDraw"/></dgm:dataModel>"#;
        let mut drawing = String::from(
            r#"<dsp:drawing xmlns:dsp="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dsp:spTree><dsp:sp/></dsp:spTree>"#,
        );
        drawing.push_str(&" ".repeat(9 * 1024 * 1024));
        drawing.push_str("</dsp:drawing>");
        let mut entries = unzip(&sample_pptx());
        add_diagram_parts(&mut entries, data, drawing.as_bytes());
        let frame = r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="952" name="TableFirst"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/diagram"><a:tbl><a:tblGrid><a:gridCol w="100"/></a:tblGrid><a:tr h="100"><a:tc><a:txBody><a:bodyPr/><a:p/></a:txBody><a:tcPr/></a:tc></a:tr></a:tbl><dgm:relIds xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram" r:dm="rIdDiagData"/></a:graphicData></a:graphic></p:graphicFrame>"#;
        insert_before(&mut entries, "ppt/slides/slide1.xml", "</p:spTree>", frame);
        import_preview_report(&rezip(&entries), &PreviewLimits::strict())
            .expect("table priority must prevent diagram budgeting");
    }

    #[test]
    fn drawing_inner_smartart_at_parser_depth9_is_raw_opaque() {
        let data = br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:dataModelExt relId="rIdDiagDraw"/></dgm:dataModel>"#;
        let inner_data = br#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:dataModelExt relId="rIdInnerDraw"/></dgm:dataModel>"#;
        let inner_drawing = br#"<dsp:drawing xmlns:dsp="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dsp:spTree><dsp:sp/></dsp:spTree></dsp:drawing>"#;
        let big = "I".repeat(5 * 1024 * 1024);
        let inner_frame = diagram_frame(
            "rIdInnerData",
            950,
            &format!(r#"<x:big xmlns:x="urn:x">{big}</x:big>"#),
        );
        let outer_drawing = format!(
            r#"<dsp:drawing xmlns:dsp="http://schemas.openxmlformats.org/drawingml/2006/diagram" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dsp:spTree>{inner_frame}</dsp:spTree></dsp:drawing>"#
        );
        let mut entries = unzip(&sample_pptx());
        add_diagram_parts(&mut entries, data, outer_drawing.as_bytes());
        entries.insert(
            "ppt/diagrams/_rels/drawing1.xml.rels".into(),
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"></Relationships>"#.to_vec(),
        );
        add_rel(
            &mut entries,
            "ppt/diagrams/_rels/drawing1.xml.rels",
            "rIdInnerData",
            "diagramData",
            "data2.xml",
            false,
        );
        add_rel(
            &mut entries,
            "ppt/diagrams/_rels/drawing1.xml.rels",
            "rIdInnerDraw",
            "diagramDrawing",
            "drawing2.xml",
            false,
        );
        entries.insert("ppt/diagrams/data2.xml".into(), inner_data.to_vec());
        entries.insert("ppt/diagrams/drawing2.xml".into(), inner_drawing.to_vec());
        let mut nested = diagram_frame("rIdDiagData", 900, "");
        for i in 0..8 {
            nested = format!(
                r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="{id}" name="G{id}"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{nested}</p:grpSp>"#,
                id = 910 + i
            );
        }
        insert_before(
            &mut entries,
            "ppt/slides/slide1.xml",
            "</p:spTree>",
            &nested,
        );
        let result = import_preview_report(&rezip(&entries), &PreviewLimits::strict());
        assert!(
            matches!(
                &result,
                Err(PptxError::ResourceLimit(message)) if message.contains("raw model bytes")
            ),
            "inner SmartArt at parser depth 9 must count raw"
        );
    }

    #[test]
    fn near_total_limit_is_decompressed_once() {
        let mut entries = unzip(&sample_pptx());
        entries.insert("ppt/media/pad1.bin".into(), vec![0u8; 30 * 1024 * 1024]);
        entries.insert("ppt/media/pad2.bin".into(), vec![0u8; 30 * 1024 * 1024]);
        let bytes = rezip(&entries);
        drop(entries);
        assert!(bytes.len() < PreviewLimits::strict().max_input_bytes as usize);

        craft_opc::reset_preview_inflate_work();
        let report = import_preview_report(&bytes, &PreviewLimits::strict())
            .expect("package within total budget");
        assert!(!report.presentation.slides.is_empty());
        let work = craft_opc::preview_inflate_work();
        assert!(
            work >= 60 * 1024 * 1024,
            "counter recorded inflate work: {work}"
        );
        assert!(
            work <= PreviewLimits::strict().max_work_bytes,
            "single open must stay within max_work; observed {work} bytes"
        );
    }
}
