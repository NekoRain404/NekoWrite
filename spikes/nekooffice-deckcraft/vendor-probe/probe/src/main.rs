//! NKO-401 HOLD Deckcraft patched-vendor probe.
//! Verifies the read-only preview import limits and fallible render APIs from the
//! four recorded patches compile and run in a self-contained vendor workspace.

use std::sync::Arc;

use deckcraft_model::defaults;
use deckcraft_model::text::TextBody;
use deckcraft_model::{LayoutType, Presentation};
use deckcraft_pptx::{PptxError, PreviewLimits, import_preview_report};
use deckcraft_render::{RenderOpts, inject_panic_for_test, try_render_slide};

fn main() {
    let mut deck: Presentation = defaults::new_presentation(None);
    if let Some(layout) = defaults::layout_of_kind(&deck, LayoutType::TitleAndContent) {
        let mut slide = defaults::new_slide(&mut deck, layout).expect("slide");
        if let Some(shape) = slide.shapes.first_mut() {
            shape.text = Some(TextBody::from_text("NKO-401 HOLD vendor probe"));
            if let Some(run) = shape
                .text
                .as_mut()
                .and_then(|t| t.paragraphs.first_mut())
                .and_then(|p| p.runs.first_mut())
            {
                run.props.font = Some("DejaVu Sans".into());
                run.props.size = Some(40.0);
            }
        }
        slide.notes = TextBody::from_text("Probe notes");
        deck.slides.push(Arc::new(slide));
    }
    let bytes = deckcraft_pptx::export(&deck).expect("export pptx");

    craft_opc::reset_preview_inflate_work();
    let imported = import_preview_report(&bytes, &PreviewLimits::strict()).expect("strict preview import");
    let inflate_work = craft_opc::preview_inflate_work();
    assert!(imported.lost_slides.is_empty(), "no lost slides");
    assert!(imported.warnings.is_empty(), "no warnings");
    assert!(inflate_work > 0, "strict preview inflated the package");

    let mut input_limit = PreviewLimits::strict();
    input_limit.max_input_bytes = (bytes.len() as u64).saturating_sub(1);
    assert!(matches!(
        import_preview_report(&bytes, &input_limit),
        Err(PptxError::ResourceLimit(_))
    ));
    let mut slide_limit = PreviewLimits::strict();
    slide_limit.max_slides = 0;
    assert!(matches!(
        import_preview_report(&bytes, &slide_limit),
        Err(PptxError::ResourceLimit(_))
    ));

    let opts = RenderOpts {
        scale: 0.25,
        edit: false,
        threads: 0,
        ..Default::default()
    };
    let index = imported.presentation.slides.len().saturating_sub(1);
    let frame = try_render_slide(&imported.presentation, index, &opts).expect("render");
    let non_blank = frame.pixels.iter().any(|p| *p != 0);
    assert!(non_blank, "rendered frame must not be blank");

    inject_panic_for_test();
    let err = try_render_slide(&imported.presentation, index, &opts).expect_err("injected panic must be Err");
    assert_eq!(err.slide_index, index);
    let recovered = try_render_slide(&imported.presentation, index, &opts).expect("render after injected panic");

    println!(
        "preview: bytes={} slides={} inflate_work={} limits=ok",
        bytes.len(),
        imported.presentation.slides.len(),
        inflate_work
    );
    println!(
        "render: slide={index} {}x{} pixels={} non_blank={non_blank} recovered={}",
        frame.width,
        frame.height,
        frame.pixels.len(),
        recovered.pixels.iter().any(|p| *p != 0)
    );
    println!("inject_panic: slide_index={} recovered=true", err.slide_index);
    println!("deckcraft vendor probe passed");
}
