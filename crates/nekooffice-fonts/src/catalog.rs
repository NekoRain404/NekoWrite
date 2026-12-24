//! Immutable, bounded catalog values. Bundled resources are validated as one
//! unit (version, path, digest, declarations); system catalogs arrive from a
//! platform port and never expose source paths.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::model::{FontFamilyName, FontSource};

pub const LIMITS: FontconfigLimits = FontconfigLimits {
    max_scan_depth: 8,
    max_scan_entries: 10_000,
    max_font_bytes: 64 * 1024 * 1024,
    max_total_bytes: 512 * 1024 * 1024,
    max_faces: 40_000,
    max_config_depth: 8,
    max_config_files: 32,
    max_config_bytes: 1024 * 1024,
    max_fontconfig_entries: 10_000,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontconfigLimits {
    pub max_scan_depth: usize,
    pub max_scan_entries: usize,
    pub max_font_bytes: u64,
    pub max_total_bytes: u64,
    pub max_faces: usize,
    pub max_config_depth: usize,
    pub max_config_files: usize,
    pub max_config_bytes: u64,
    pub max_fontconfig_entries: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Monospace {
    Monospaced,
    Proportional,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontVariant {
    pub weight: u16,
    pub italic: bool,
    pub oblique: bool,
    pub stretch: u16,
    pub variable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Coverage {
    Unverified,
    Declared(Vec<(u32, u32)>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFamily {
    pub name: FontFamilyName,
    pub variants: Vec<FontVariant>,
    pub monospace: Monospace,
    pub coverage: Coverage,
}

pub type FontMetadata = FontFamily;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalog {
    families: BTreeMap<String, FontFamily>,
    locale_defaults: BTreeMap<String, String>,
    source: FontSource,
}

impl Catalog {
    pub fn from_system(families: impl IntoIterator<Item = FontFamily>) -> Self {
        Self {
            families: merge_families(families),
            locale_defaults: BTreeMap::new(),
            source: FontSource::System,
        }
    }

    pub fn families(&self) -> impl Iterator<Item = &FontFamily> {
        self.families.values()
    }

    pub fn family(&self, name: &FontFamilyName) -> Option<&FontFamily> {
        self.families.get(name.as_str())
    }

    pub fn contains(&self, name: &FontFamilyName) -> bool {
        self.families.contains_key(name.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.families.is_empty()
    }

    pub fn locale_default(&self, locale: &str) -> Option<&FontFamilyName> {
        let lower = locale.to_ascii_lowercase();
        let key = self.locale_defaults.get(&lower).or_else(|| {
            lower
                .split(['-', '_'])
                .next()
                .and_then(|primary| self.locale_defaults.get(primary))
        })?;
        self.families.get(key).map(|family| &family.name)
    }

    pub fn source(&self) -> FontSource {
        self.source
    }
}

fn merge_families(families: impl IntoIterator<Item = FontFamily>) -> BTreeMap<String, FontFamily> {
    let mut merged: BTreeMap<String, FontFamily> = BTreeMap::new();
    for family in families {
        match merged.get_mut(family.name.as_str()) {
            None => {
                let mut one = family;
                one.variants.sort_by_key(variant_key);
                one.variants.dedup();
                merged.insert(one.name.as_str().to_owned(), one);
            }
            Some(existing) => {
                existing.variants.extend(family.variants);
                existing.variants.sort_by_key(variant_key);
                existing.variants.dedup();
                if existing.monospace != family.monospace {
                    existing.monospace = Monospace::Unknown;
                }
                existing.coverage = merge_coverage(&existing.coverage, &family.coverage);
            }
        }
    }
    merged
}

fn merge_coverage(left: &Coverage, right: &Coverage) -> Coverage {
    match (left, right) {
        (Coverage::Unverified, other) => other.clone(),
        (_, Coverage::Unverified) => left.clone(),
        (Coverage::Declared(left), Coverage::Declared(right)) => {
            let mut ranges = left.clone();
            ranges.extend(right.iter().copied());
            ranges.sort();
            ranges.dedup();
            Coverage::Declared(ranges)
        }
    }
}

fn variant_key(variant: &FontVariant) -> (u16, bool, bool, u16, bool) {
    (
        variant.weight,
        variant.italic,
        variant.oblique,
        variant.stretch,
        variant.variable,
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundledResource {
    pub path: String,
    pub bytes: Vec<u8>,
    pub sha256: String,
    pub metadata: FontFamily,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundledManifest {
    pub version: u32,
    pub resources: Vec<BundledResource>,
    pub locale_defaults: BTreeMap<String, FontFamilyName>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundledError {
    UnsupportedVersion,
    EmptyCatalog,
    UnsafePath,
    DuplicatePath,
    DigestMismatch,
    InvalidFamily,
    MissingLocaleFamily,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BundledCatalogState {
    NotPackaged,
    Invalid(BundledError),
    Available(Catalog),
}

pub fn validate_bundled(manifest: BundledManifest) -> Result<Catalog, BundledError> {
    if manifest.version != 1 {
        return Err(BundledError::UnsupportedVersion);
    }
    if manifest.resources.is_empty() {
        return Err(BundledError::EmptyCatalog);
    }
    let mut paths = BTreeSet::new();
    let mut families = Vec::with_capacity(manifest.resources.len());
    for resource in manifest.resources {
        if resource.path.is_empty()
            || resource.path.starts_with('/')
            || resource.path.contains('\\')
            || resource
                .path
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return Err(BundledError::UnsafePath);
        }
        if !paths.insert(resource.path) {
            return Err(BundledError::DuplicatePath);
        }
        if resource.sha256.len() != 64
            || resource.sha256.to_ascii_lowercase() != sha256_hex(&resource.bytes)
        {
            return Err(BundledError::DigestMismatch);
        }
        if FontFamilyName::parse(resource.metadata.name.as_str())
            .ok()
            .as_ref()
            != Some(&resource.metadata.name)
        {
            return Err(BundledError::InvalidFamily);
        }
        families.push(resource.metadata);
    }
    let mut catalog = Catalog {
        families: merge_families(families),
        locale_defaults: BTreeMap::new(),
        source: FontSource::Bundled,
    };
    for (locale, family) in manifest.locale_defaults {
        if !catalog.contains(&family) {
            return Err(BundledError::MissingLocaleFamily);
        }
        catalog
            .locale_defaults
            .insert(locale.to_ascii_lowercase(), family.into_string());
    }
    Ok(catalog)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemCatalog {
    pub catalog: Catalog,
    pub skipped_files: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogFailure {
    ConfigMissing,
    ConfigUnreadable,
    ConfigInvalid,
    DirectoryUnreadable,
    LimitExceeded,
    Io,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogOutcome {
    Complete(SystemCatalog),
    Failed(CatalogFailure),
    Cancelled,
}

impl fmt::Display for CatalogFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

// Bounded SHA-256 for validating bundled resources without adding a new
// dependency version. Not used as a general security primitive.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut message = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in message.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let at = i * 4;
            *word = u32::from_be_bytes([chunk[at], chunk[at + 1], chunk[at + 2], chunk[at + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, value) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(value);
        }
    }
    h.iter().map(|word| format!("{word:08x}")).collect()
}
