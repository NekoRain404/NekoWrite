//! Tolerant top-level font-field decoding. Storage supplies raw JSON fields;
//! invalid known values do not invalidate other settings domains.

use crate::model::{FontFamilyName, FontRole, FontSource};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FontField {
    Source,
    CjkFamily,
    Ui,
    SourceView,
    EditorView,
}

impl FontField {
    pub const ALL: [Self; 5] = [
        Self::Source,
        Self::CjkFamily,
        Self::Ui,
        Self::SourceView,
        Self::EditorView,
    ];

    pub const fn json_key(self) -> &'static str {
        match self {
            Self::Source => "fontSource",
            Self::CjkFamily => "cjkFontFamily",
            Self::Ui => "uiFont",
            Self::SourceView => "sourceFont",
            Self::EditorView => "editorViewFont",
        }
    }

    pub const fn role(self) -> Option<FontRole> {
        match self {
            Self::Ui => Some(FontRole::Ui),
            Self::SourceView => Some(FontRole::SourceView),
            Self::EditorView => Some(FontRole::EditorView),
            Self::CjkFamily | Self::Source => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontFieldValue {
    Source(FontSource),
    Family(Option<FontFamilyName>),
}

impl FontFieldValue {
    pub const fn accepts(&self, field: FontField) -> bool {
        matches!(
            (self, field),
            (Self::Source(_), FontField::Source)
                | (
                    Self::Family(_),
                    FontField::CjkFamily
                        | FontField::Ui
                        | FontField::SourceView
                        | FontField::EditorView
                )
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontFieldMismatch;

impl std::fmt::Display for FontFieldMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("font field does not accept this value kind")
    }
}

impl std::error::Error for FontFieldMismatch {}

/// A field/value pair whose constructor enforces matching kinds. Storage and
/// queue APIs carry this value so a family cannot overwrite `fontSource` or a
/// source enum cannot overwrite a family field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFieldUpdate {
    field: FontField,
    value: FontFieldValue,
}

impl FontFieldUpdate {
    pub fn new(field: FontField, value: FontFieldValue) -> Result<Self, FontFieldMismatch> {
        value
            .accepts(field)
            .then_some(Self { field, value })
            .ok_or(FontFieldMismatch)
    }

    pub const fn field(&self) -> FontField {
        self.field
    }

    pub fn value(&self) -> &FontFieldValue {
        &self.value
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontPreferenceState {
    Valid,
    InvalidPreference,
    FutureSource,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontPreference {
    pub source: FontSource,
    pub cjk_family: Option<FontFamilyName>,
    pub ui: Option<FontFamilyName>,
    pub source_view: Option<FontFamilyName>,
    pub editor_view: Option<FontFamilyName>,
}

impl Default for FontPreference {
    fn default() -> Self {
        Self {
            source: FontSource::Bundled,
            cjk_family: None,
            ui: None,
            source_view: None,
            editor_view: None,
        }
    }
}

impl FontPreference {
    pub fn family(&self, role: FontRole) -> Option<&FontFamilyName> {
        match role {
            FontRole::Ui => self.ui.as_ref(),
            FontRole::SourceView => self.source_view.as_ref(),
            FontRole::EditorView => self.editor_view.as_ref(),
        }
    }

    pub fn with_field(
        &self,
        field: FontField,
        value: FontFieldValue,
    ) -> Result<Self, FontFieldMismatch> {
        if !value.accepts(field) {
            return Err(FontFieldMismatch);
        }
        let mut next = self.clone();
        match (field, value) {
            (FontField::Source, FontFieldValue::Source(source)) => next.source = source,
            (FontField::CjkFamily, FontFieldValue::Family(family)) => next.cjk_family = family,
            (FontField::Ui, FontFieldValue::Family(family)) => next.ui = family,
            (FontField::SourceView, FontFieldValue::Family(family)) => next.source_view = family,
            (FontField::EditorView, FontFieldValue::Family(family)) => next.editor_view = family,
            _ => return Err(FontFieldMismatch),
        }
        Ok(next)
    }
}

/// Raw top-level JSON values. `Missing` and `Null` both mean Default for
/// family fields; `fontSource` must be a string when present.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreferenceFields {
    pub source: WireValue,
    pub cjk_family: WireValue,
    pub ui: WireValue,
    pub source_view: WireValue,
    pub editor_view: WireValue,
}

impl PreferenceFields {
    pub fn get(&self, field: FontField) -> &WireValue {
        match field {
            FontField::Source => &self.source,
            FontField::CjkFamily => &self.cjk_family,
            FontField::Ui => &self.ui,
            FontField::SourceView => &self.source_view,
            FontField::EditorView => &self.editor_view,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum WireValue {
    #[default]
    Missing,
    Null,
    Text(String),
    Other,
}

fn decode_family(value: &WireValue) -> Result<Option<FontFamilyName>, ()> {
    match value {
        WireValue::Missing | WireValue::Null => Ok(None),
        WireValue::Text(text) => FontFamilyName::parse(text).map(Some).map_err(|_| ()),
        WireValue::Other => Err(()),
    }
}

/// Repair only invalid known font fields after an explicit legal control
/// action. Valid explicit values, unknown fields and future-source strings are
/// preserved; callers must never invoke this during passive decode/load.
pub fn repair_invalid_fields(fields: &PreferenceFields) -> Vec<FontFieldUpdate> {
    let mut updates = Vec::new();
    match &fields.source {
        WireValue::Missing => {}
        WireValue::Text(text) if FontSource::from_wire(text).is_some() => {}
        WireValue::Text(_) => return updates,
        WireValue::Null | WireValue::Other => {
            updates.push(
                FontFieldUpdate::new(
                    FontField::Source,
                    FontFieldValue::Source(FontSource::Bundled),
                )
                .expect("source update matches source field"),
            );
        }
    }
    for (field, value) in [
        (FontField::CjkFamily, &fields.cjk_family),
        (FontField::Ui, &fields.ui),
        (FontField::SourceView, &fields.source_view),
        (FontField::EditorView, &fields.editor_view),
    ] {
        let valid = match value {
            WireValue::Missing | WireValue::Null => true,
            WireValue::Text(text) => FontFamilyName::parse(text).is_ok(),
            WireValue::Other => false,
        };
        if !valid {
            updates.push(
                FontFieldUpdate::new(field, FontFieldValue::Family(None))
                    .expect("family update matches family field"),
            );
        }
    }
    updates
}

/// Decode the five fields atomically for the font domain. An unknown source
/// string belongs to a future format and makes only font edits read-only.
pub fn decode_preference(fields: &PreferenceFields) -> (FontPreferenceState, FontPreference) {
    let source = match &fields.source {
        WireValue::Missing => FontSource::Bundled,
        WireValue::Null => {
            return (
                FontPreferenceState::InvalidPreference,
                FontPreference::default(),
            );
        }
        WireValue::Text(text) => match FontSource::from_wire(text) {
            Some(source) => source,
            None => return (FontPreferenceState::FutureSource, FontPreference::default()),
        },
        WireValue::Other => {
            return (
                FontPreferenceState::InvalidPreference,
                FontPreference::default(),
            );
        }
    };
    let cjk_family = match decode_family(&fields.cjk_family) {
        Ok(value) => value,
        Err(()) => {
            return (
                FontPreferenceState::InvalidPreference,
                FontPreference::default(),
            );
        }
    };
    let ui = match decode_family(&fields.ui) {
        Ok(value) => value,
        Err(()) => {
            return (
                FontPreferenceState::InvalidPreference,
                FontPreference::default(),
            );
        }
    };
    let source_view = match decode_family(&fields.source_view) {
        Ok(value) => value,
        Err(()) => {
            return (
                FontPreferenceState::InvalidPreference,
                FontPreference::default(),
            );
        }
    };
    let editor_view = match decode_family(&fields.editor_view) {
        Ok(value) => value,
        Err(()) => {
            return (
                FontPreferenceState::InvalidPreference,
                FontPreference::default(),
            );
        }
    };
    (
        FontPreferenceState::Valid,
        FontPreference {
            source,
            cjk_family,
            ui,
            source_view,
            editor_view,
        },
    )
}
