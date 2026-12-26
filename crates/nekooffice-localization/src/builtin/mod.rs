//! Built-in six-language catalog data grouped by feature slice.

use crate::catalog::{Catalog, CatalogError};
use crate::fallback::CatalogSet;
use crate::language_tag::LanguageTag;

mod data_location_check;
mod en;
mod engine_startup;
mod es;
mod ja;
mod ko;
mod note_actions;
mod note_home;
mod note_overlays;
mod note_save;
mod note_save_history;
mod startup_surfaces;
mod tex_copy;
mod tex_project;
mod tex_save;
mod writer;
mod zh_cn;
mod zh_tw;

pub fn builtin_catalogs() -> Result<CatalogSet, CatalogError> {
    let catalogs = vec![
        catalog("en", en::entries())?,
        catalog("zh-CN", zh_cn::entries())?,
        catalog("zh-TW", zh_tw::entries())?,
        catalog("ja", ja::entries())?,
        catalog("ko", ko::entries())?,
        catalog("es", es::entries())?,
    ];
    CatalogSet::from_catalogs(catalogs)
}

fn catalog(
    locale: &str,
    entries: Vec<crate::message::RawMessage>,
) -> Result<Catalog, CatalogError> {
    let tag = LanguageTag::parse(locale).expect("builtin locale tag");
    Catalog::new(tag, 1, &entries)
}
