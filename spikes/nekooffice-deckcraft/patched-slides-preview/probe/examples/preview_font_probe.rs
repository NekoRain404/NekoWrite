//! One-shot font/render path used only for the strace read-only evidence.

use std::sync::Arc;

use deckcraft_model::defaults;
use deckcraft_model::text::TextBody;
use deckcraft_model::{LayoutType, Presentation};
use deckcraft_render::{RenderOpts, try_render_slide};

fn main() {
    let mut deck: Presentation = defaults::new_presentation(None);
    if let Some(layout) = defaults::layout_of_kind(&deck, LayoutType::TitleAndContent) {
        let mut slide = defaults::new_slide(&mut deck, layout).expect("slide");
        if let Some(shape) = slide.shapes.first_mut() {
            shape.text = Some(TextBody::from_text("Preview Font Probe"));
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
        deck.slides.push(Arc::new(slide));
    }
    let bytes = deckcraft_pptx::export(&deck).expect("export");
    let imported =
        deckcraft_pptx::import_preview_report(&bytes, &deckcraft_pptx::PreviewLimits::strict())
            .expect("import");
    let opts = RenderOpts {
        scale: 0.25,
        edit: false,
        threads: 0,
        ..Default::default()
    };
    let index = imported.presentation.slides.len().saturating_sub(1);
    let frame = try_render_slide(&imported.presentation, index, &opts).expect("render");
    let non_blank = frame.pixels.iter().any(|p| *p != 0);
    println!(
        "rendered slide {index}: {}x{} bytes={} non_blank={non_blank}",
        frame.width,
        frame.height,
        frame.pixels.len()
    );
}
