//! Appearance runtime boundary. The platform port is the sole source of OS
//! color/motion values; NSH appearance is written only from snapshots.

pub mod service;
mod system;

pub use service::AppearanceService;

pub(crate) fn bind_foreground(appearance: AppearanceService) {
    system::bind_foreground(appearance);
}

use nekooffice_appearance::{ThemeSnapshot, TokenId};
use nsh_core::element::AdaptiveColor;

/// Resolve one concrete palette color from an immutable snapshot. Returning a
/// single RGB value prevents NSH adaptive colors from making a second light/
/// dark choice and keeps built-in values identical to the reviewed constants.
pub(crate) fn snapshot_color(snapshot: &ThemeSnapshot, token: TokenId) -> AdaptiveColor {
    let (r, g, b) = snapshot.tokens[&token].channels();
    let value = ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
    AdaptiveColor::rgb(value, value)
}
