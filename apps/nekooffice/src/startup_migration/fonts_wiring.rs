//! Font composition helpers kept separate from the shared wiring file.

use std::sync::Arc;

use nekooffice_platform::linux_fonts::LinuxFontCatalog;
use nsh_core::prelude::*;

use crate::fonts::FontService;
use crate::localization::LocaleService;

pub(super) fn system_font_port(
    props: &crate::AppProps,
) -> Arc<dyn nekooffice_fonts::FontCatalogPort> {
    props
        .font_catalog
        .clone()
        .unwrap_or_else(|| Arc::new(LinuxFontCatalog::environment()))
}

pub(super) fn bind_locale(font: FontService, locale: LocaleService) {
    let snapshot = locale.snapshot_signal();
    effect(move || {
        let tag = snapshot.get().resolved_tag().as_str().to_owned();
        font.set_locale(tag);
    });
}
