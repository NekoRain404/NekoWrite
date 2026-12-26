//! EMU/Xfrm geometry and text layout hit-testing probe.

use std::sync::Arc;

use deckcraft_geom::{Point, Rect, Xfrm, emu_to_pt, pt_to_emu};
use deckcraft_model::resolve::Ctx;
use deckcraft_model::text::TextBody;
use deckcraft_model::{LayoutType, defaults};
use deckcraft_text::{NoFields, Opts, layout};

use crate::report::Report;

pub fn probe_geometry(report: &mut Report) {
    let emus = [
        0_i64,
        1,
        12_699,
        12_700,
        914_400,
        12_192_000,
        -5,
        123_456_789,
    ];
    let emu_ok = emus.iter().all(|&e| pt_to_emu(emu_to_pt(e)) == e);
    let pt_ok = pt_to_emu(72.0) == 914_400;
    report.check(
        "geometry.emu-roundtrip",
        emu_ok && pt_ok,
        &format!("checked={} 72pt_emu={}", emus.len(), pt_to_emu(72.0)),
    );

    let mut rotated = Xfrm::new(12.5, 34.25, 200.125, 90.5);
    rotated.rot = 15.0;
    rotated.flip_h = true;
    let center = rotated.center();
    let mapped_center = rotated.affine() * Point::new(rotated.w / 2.0, rotated.h / 2.0);
    let center_ok =
        (mapped_center.x - center.x).abs() < 1e-9 && (mapped_center.y - center.y).abs() < 1e-9;
    let bounds = rotated.bounds();
    let bounds_ok = bounds.x0 <= center.x
        && center.x <= bounds.x1
        && bounds.y0 <= center.y
        && center.y <= bounds.y1;
    report.check(
        "geometry.xfrm",
        center_ok && bounds_ok,
        &format!(
            "center=({:.3},{:.3}) bounds=({:.3},{:.3},{:.3},{:.3})",
            center.x, center.y, bounds.x0, bounds.y0, bounds.x1, bounds.y1
        ),
    );

    let mut deck = defaults::new_presentation(None);
    let shape_id;
    {
        let slide = Arc::make_mut(&mut deck.slides[0]);
        let shape = &mut slide.shapes[0];
        shape_id = shape.id;
        let mut xfrm = Xfrm::new(12.5, 34.25, 200.125, 90.5);
        xfrm.rot = 15.0;
        xfrm.flip_h = true;
        shape.xfrm = Some(xfrm);
        shape.text = Some(TextBody::from_text("Geometry probe"));
    }
    let bytes = deckcraft_pptx::export(&deck).expect("export geometry");
    let imported = deckcraft_pptx::import(&bytes).expect("import geometry");
    let (xfrm_ok, max_diff, text_ok) = match imported.slides[0].shape(shape_id) {
        Some(shape) => {
            let text_ok =
                shape.text.as_ref().map(|t| t.text()) == Some("Geometry probe".to_string());
            match shape.xfrm {
                Some(x) => {
                    let diff = (x.x - 12.5_f64)
                        .abs()
                        .max((x.y - 34.25).abs())
                        .max((x.w - 200.125).abs())
                        .max((x.h - 90.5).abs())
                        .max((x.rot - 15.0).abs());
                    (diff < 0.002 && x.flip_h && !x.flip_v, diff, text_ok)
                }
                None => (false, f64::INFINITY, text_ok),
            }
        }
        None => (false, f64::INFINITY, false),
    };
    report.check(
        "geometry.shape-pptx-roundtrip",
        xfrm_ok && text_ok,
        &format!("max_diff={max_diff:.6}pt text={text_ok}"),
    );

    let mut deck = defaults::new_presentation(None);
    let layout_id = defaults::layout_of_kind(&deck, LayoutType::TitleAndContent).expect("layout");
    let mut slide = defaults::new_slide(&mut deck, layout_id).expect("slide");
    let mut body = slide.shapes.remove(1);
    body.xfrm = Some(Xfrm::new(0.0, 0.0, 200.0, 400.0));
    body.text = Some(TextBody::from_text(
        "The quick brown fox jumps over the lazy dog and keeps on running far away",
    ));
    slide.shapes = vec![body];
    deck.slides = vec![Arc::new(slide)];

    let ctx = Ctx::for_slide(&deck, deck.slides[0].as_ref()).expect("ctx");
    let shape = &deck.slides[0].shapes[0];
    let text = shape.text.as_ref().expect("text");
    let laid = layout(
        &ctx,
        shape,
        text,
        &Opts {
            rect: Rect::new(0.0, 0.0, 200.0, 400.0),
            fields: &NoFields,
            prompt_color: None,
            no_shrink: false,
        },
    );
    let glyphs: usize = laid.runs.iter().map(|r| r.glyphs.len()).sum();
    let lines_ok = laid.lines.len() >= 2
        && laid.lines.iter().all(|l| {
            l.top.is_finite()
                && l.bottom.is_finite()
                && l.bottom > l.top
                && l.caret_x.len() == l.end - l.start + 1
                && l.extent.0.is_finite()
                && l.extent.1.is_finite()
        });
    let hit_ok = if let Some(first) = laid.lines.first() {
        let x = (first.extent.0 + first.extent.1) / 2.0;
        let y = (first.top + first.bottom) / 2.0;
        let pos = laid.hit(Point::new(x, y));
        let caret = laid.caret(pos);
        pos.para == first.para
            && pos.ch >= first.start
            && pos.ch <= first.end
            && caret.is_some_and(|(cx, top, bottom)| {
                cx.is_finite() && top.is_finite() && bottom.is_finite() && bottom > top
            })
    } else {
        false
    };
    report.check(
        "geometry.text-layout",
        lines_ok && glyphs > 0 && hit_ok,
        &format!(
            "lines={} runs={} glyphs={} width={:.2} height={:.2} overflow={} hit_ok={}",
            laid.lines.len(),
            laid.runs.len(),
            glyphs,
            laid.content_width,
            laid.content_height,
            laid.overflow,
            hit_ok
        ),
    );
}
