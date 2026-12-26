//! Strict preview import limits for the read-only PPTX viewer.

use craft_opc::{Limits as OpcLimits, Oversized};

use crate::{PptxError, convert};

/// Hard limits applied before and during a read-only preview import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewLimits {
    pub max_input_bytes: u64,
    pub max_entries: usize,
    pub max_part_bytes: u64,
    pub max_total_bytes: u64,
    pub max_work_bytes: u64,
    pub max_slides: usize,
    pub max_shapes_per_slide: usize,
    pub max_shapes_total: usize,
    pub max_text_bytes_per_slide: usize,
    pub max_text_bytes_total: usize,
    pub max_media_bytes: u64,
    pub max_chart_points: usize,
    pub max_chart_decode_bytes: usize,
    pub max_diagram_decode_bytes: usize,
    pub max_kept_parts: usize,
    pub max_kept_total_bytes: usize,
    pub max_tag_bytes: usize,
    pub max_embedded_fonts: usize,
    pub max_embedded_font_bytes: usize,
    pub max_raw_bytes: usize,
}

impl PreviewLimits {
    /// The frozen narrow-preview limits.
    pub const fn strict() -> Self {
        Self {
            max_input_bytes: 16 * 1024 * 1024,
            max_entries: 2048,
            max_part_bytes: 32 * 1024 * 1024,
            max_total_bytes: 64 * 1024 * 1024,
            max_work_bytes: 64 * 1024 * 1024,
            max_slides: 1000,
            max_shapes_per_slide: 1000,
            max_shapes_total: 20_000,
            max_text_bytes_per_slide: 256 * 1024,
            max_text_bytes_total: 2 * 1024 * 1024,
            max_media_bytes: 16 * 1024 * 1024,
            max_chart_points: 50_000,
            max_chart_decode_bytes: 8 * 1024 * 1024,
            max_diagram_decode_bytes: 8 * 1024 * 1024,
            max_kept_parts: 128,
            max_kept_total_bytes: 2 * 1024 * 1024,
            max_tag_bytes: 256 * 1024,
            max_embedded_fonts: 8,
            max_embedded_font_bytes: 8 * 1024 * 1024,
            max_raw_bytes: 4 * 1024 * 1024,
        }
    }

    fn opc_limits(self) -> OpcLimits {
        OpcLimits {
            max_entries: self.max_entries,
            max_part: self.max_part_bytes,
            max_total: self.max_total_bytes,
            max_work: self.max_work_bytes,
            oversized: Oversized::Refuse,
        }
    }

    fn model_limits(self) -> craft_pptx::ModelLimits {
        craft_pptx::ModelLimits {
            max_slides: self.max_slides,
            max_shapes_per_slide: self.max_shapes_per_slide,
            max_shapes_total: self.max_shapes_total,
            max_text_bytes_per_slide: self.max_text_bytes_per_slide,
            max_text_bytes_total: self.max_text_bytes_total,
            max_media_bytes: self.max_media_bytes,
            max_chart_points: self.max_chart_points,
            max_chart_decode_bytes: self.max_chart_decode_bytes,
            max_diagram_decode_bytes: self.max_diagram_decode_bytes,
            max_kept_parts: self.max_kept_parts,
            max_kept_total_bytes: self.max_kept_total_bytes,
            max_tag_bytes: self.max_tag_bytes,
            max_embedded_fonts: self.max_embedded_fonts,
            max_embedded_font_bytes: self.max_embedded_font_bytes,
            max_raw_bytes: self.max_raw_bytes,
        }
    }
}

impl Default for PreviewLimits {
    fn default() -> Self {
        Self::strict()
    }
}

/// Result of a strict preview import. A caller must treat non-empty `lost_slides` as
/// `Malformed` and non-empty `warnings` as `Unsupported` instead of showing a partial deck.
pub struct PreviewImport {
    pub presentation: deckcraft_model::Presentation,
    pub lost_slides: Vec<String>,
    pub warnings: Vec<String>,
}

fn open_error(e: craft_pptx::Error) -> PptxError {
    match e {
        craft_pptx::Error::Limit(m) => PptxError::ResourceLimit(m),
        craft_pptx::Error::Unsupported(m) => PptxError::Unsupported(m),
        other => PptxError::Malformed(other.to_string()),
    }
}

/// Strict read-only preview import. It opens and inflates the package exactly once, audits the
/// actual relationship graph against the model budgets before model construction, then parses
/// that same package and reports lost slides/warnings instead of accepting a partial deck.
pub fn import_preview_report(bytes: &[u8], limits: &PreviewLimits) -> Result<PreviewImport, PptxError> {
    if bytes.len() as u64 > limits.max_input_bytes {
        return Err(PptxError::ResourceLimit(format!("input exceeds {} bytes", limits.max_input_bytes)));
    }
    let pkg = craft_pptx::Package::open_with_limits(bytes, &limits.opc_limits()).map_err(open_error)?;
    let (p, lost_slides, warnings) = craft_pptx::import_preview_from_package(pkg, &super::DeckDefaults, &limits.model_limits())?;
    let presentation = convert::pres_from_craft(p);
    Ok(PreviewImport { presentation, lost_slides, warnings })
}
