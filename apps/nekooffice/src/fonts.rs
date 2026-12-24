//! NKO-114 display-font preview boundary. Preferences never reach document or
//! editor-style commands; the preview capability is an honest constant until a
//! controlled two-family backend probe passes.

pub mod service;
mod system;

pub use service::FontService;

pub(crate) fn bind_foreground(font: FontService) {
    system::bind_foreground(font);
}

/// NSH exposes `font_family` without a resolved-face query; Pango may silently
/// fall back. Until a controlled two-font test proves a difference this stays
/// false and the panel shows the blocked-preview copy. No register_font call is
/// made by this slice.
pub const SYSTEM_PREVIEW_VERIFIED: bool = false;
