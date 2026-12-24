//! Strict data-driven theme tokens and deterministic same-scheme fallback.

use std::collections::BTreeMap;

use crate::snapshot::EffectiveScheme;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TokenId {
    Canvas,
    Panel,
    Selected,
    Border,
    Text,
    Muted,
}

impl TokenId {
    pub const ALL: [Self; 6] = [
        Self::Canvas,
        Self::Panel,
        Self::Selected,
        Self::Border,
        Self::Text,
        Self::Muted,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Canvas => "canvas",
            Self::Panel => "panel",
            Self::Selected => "selected",
            Self::Border => "border",
            Self::Text => "text",
            Self::Muted => "muted",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|token| token.as_str() == value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Rgb {
    r: u8,
    g: u8,
    b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Lowercase `#rrggbb` only; CSS names, functions and mixed case reject.
    pub fn parse_lower_hex(value: &str) -> Option<Self> {
        let bytes = value.as_bytes();
        if bytes.len() != 7 || bytes[0] != b'#' {
            return None;
        }
        let component = |offset: usize| -> Option<u8> {
            let high = lower_nibble(bytes[offset])?;
            let low = lower_nibble(bytes[offset + 1])?;
            Some((high << 4) | low)
        };
        Some(Self {
            r: component(1)?,
            g: component(3)?,
            b: component(5)?,
        })
    }

    pub const fn channels(self) -> (u8, u8, u8) {
        (self.r, self.g, self.b)
    }

    /// Value accepted by the existing NSH color constructor.
    pub const fn as_u32(self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | self.b as u32
    }
}

fn lower_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

/// Immutable reviewed base palette. Missing tokens resolve here for the same
/// effective scheme, never from another theme or lookup order.
pub fn base_tokens(scheme: EffectiveScheme) -> BTreeMap<TokenId, Rgb> {
    let values: [(TokenId, [Rgb; 2]); 6] = [
        (
            TokenId::Canvas,
            [Rgb::new(0xfb, 0xfa, 0xf6), Rgb::new(0x17, 0x17, 0x14)],
        ),
        (
            TokenId::Panel,
            [Rgb::new(0xff, 0xfe, 0xfb), Rgb::new(0x24, 0x24, 0x1f)],
        ),
        (
            TokenId::Selected,
            [Rgb::new(0xe7, 0xe5, 0xdf), Rgb::new(0x39, 0x38, 0x32)],
        ),
        (
            TokenId::Border,
            [Rgb::new(0xe7, 0xe3, 0xdb), Rgb::new(0x37, 0x36, 0x2f)],
        ),
        (
            TokenId::Text,
            [Rgb::new(0x29, 0x2a, 0x27), Rgb::new(0xf0, 0xee, 0xe8)],
        ),
        (
            TokenId::Muted,
            [Rgb::new(0x70, 0x6d, 0x68), Rgb::new(0xa5, 0xa1, 0x98)],
        ),
    ];
    let index = match scheme {
        EffectiveScheme::Light => 0,
        EffectiveScheme::Dark => 1,
    };
    values
        .into_iter()
        .map(|(token, rgb)| (token, rgb[index]))
        .collect()
}

/// WCAG relative luminance contrast ratio for catalog readability checks.
pub fn contrast_ratio(first: Rgb, second: Rgb) -> f64 {
    let luminance = |color: Rgb| {
        let channel = |value: u8| {
            let normalized = f64::from(value) / 255.0;
            if normalized <= 0.04045 {
                normalized / 12.92
            } else {
                ((normalized + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
    };
    let first = luminance(first);
    let second = luminance(second);
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}
