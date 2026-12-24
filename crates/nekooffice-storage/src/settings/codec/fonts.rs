//! Tolerant top-level font-field accessors and non-destructive patches.

use nekooffice_fonts::{
    FontField, FontFieldMismatch, FontFieldValue, FontPreferenceState, PreferenceFields, WireValue,
    decode_preference,
};
use serde_json::Value;

use super::SettingsDocument;

impl SettingsDocument {
    fn font_wire(&self, field: FontField) -> WireValue {
        match self.root.get(field.json_key()) {
            None => WireValue::Missing,
            Some(Value::Null) => WireValue::Null,
            Some(Value::String(text)) => WireValue::Text(text.clone()),
            Some(_) => WireValue::Other,
        }
    }

    /// Font fields are decoded independently from other settings domains:
    /// invalid JSON anywhere is still rejected by `decode`, but a legal JSON
    /// document with a bad known font field keeps the raw value untouched.
    pub fn font_fields(&self) -> PreferenceFields {
        PreferenceFields {
            source: self.font_wire(FontField::Source),
            cjk_family: self.font_wire(FontField::CjkFamily),
            ui: self.font_wire(FontField::Ui),
            source_view: self.font_wire(FontField::SourceView),
            editor_view: self.font_wire(FontField::EditorView),
        }
    }

    pub fn font_preference_state(&self) -> (FontPreferenceState, nekooffice_fonts::FontPreference) {
        decode_preference(&self.font_fields())
    }

    pub fn with_font_field(
        &self,
        field: FontField,
        value: FontFieldValue,
    ) -> Result<Self, FontFieldMismatch> {
        if !value.accepts(field) {
            return Err(FontFieldMismatch);
        }
        let mut root = self.root.clone();
        match value {
            FontFieldValue::Source(source) => {
                root.insert(
                    field.json_key().to_owned(),
                    Value::String(source.as_str().to_owned()),
                );
            }
            FontFieldValue::Family(Some(family)) => {
                root.insert(
                    field.json_key().to_owned(),
                    Value::String(family.into_string()),
                );
            }
            FontFieldValue::Family(None) => {
                root.insert(field.json_key().to_owned(), Value::Null);
            }
        }
        Ok(Self { root })
    }

    pub fn font_field_matches(&self, field: FontField, value: &FontFieldValue) -> bool {
        let raw = self.font_wire(field);
        match value {
            FontFieldValue::Source(source) => {
                matches!(raw, WireValue::Text(text) if text == source.as_str())
            }
            FontFieldValue::Family(None) => {
                matches!(raw, WireValue::Missing | WireValue::Null)
            }
            FontFieldValue::Family(Some(family)) => {
                matches!(raw, WireValue::Text(text) if text.trim() == family.as_str())
            }
        }
    }
}
