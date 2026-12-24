use nekooffice_storage::settings::{
    ColorSchemeChoice, SettingsBytes, SettingsDecodeError, SettingsDocument, SettingsEncodeError,
};

const MAX: usize = 65536;

fn doc_with_unknown(total: usize, include_color: bool) -> Vec<u8> {
    let prefix = if include_color {
        r#"{"schema":1,"colorScheme":"system","x":""#
    } else {
        r#"{"schema":1,"x":""#
    };
    let suffix = br#""}"#;
    let pad = total
        .checked_sub(prefix.len() + suffix.len())
        .expect("document size fits prefix");
    let mut bytes = prefix.as_bytes().to_vec();
    bytes.extend(std::iter::repeat_n(b'a', pad));
    bytes.extend_from_slice(suffix);
    assert_eq!(bytes.len(), total);
    bytes
}

#[test]
fn default_is_schema_one_system_and_encodes_compactly() {
    let doc = SettingsDocument::default();
    assert_eq!(doc.color_scheme(), ColorSchemeChoice::System);
    let bytes = doc.encode().expect("encode default");
    assert_eq!(bytes.as_bytes(), br#"{"colorScheme":"system","schema":1}"#);
    let decoded = SettingsDocument::decode(bytes.as_bytes()).expect("decode default");
    assert_eq!(decoded, doc);
}

#[test]
fn missing_color_scheme_defaults_to_system_and_invalid_values_are_rejected() {
    let decoded = SettingsDocument::decode(br#"{"schema":1}"#).expect("missing color");
    assert_eq!(decoded.color_scheme(), ColorSchemeChoice::System);
    for bad in [
        br#"{"schema":1,"colorScheme":"midnight"}"#.as_slice(),
        br#"{"schema":1,"colorScheme":1}"#.as_slice(),
        br#"{"schema":1,"colorScheme":null}"#.as_slice(),
    ] {
        assert_eq!(
            SettingsDocument::decode(bad),
            Err(SettingsDecodeError::InvalidColorScheme)
        );
    }
}

#[test]
fn schema_requires_exact_integer_one_and_accepts_future_as_unsupported() {
    for (input, expected) in [
        (br#"{}"#.as_slice(), SettingsDecodeError::InvalidSchema),
        (
            br#"{"schema":0}"#.as_slice(),
            SettingsDecodeError::InvalidSchema,
        ),
        (
            br#"{"schema":"1"}"#.as_slice(),
            SettingsDecodeError::InvalidSchema,
        ),
        (
            br#"{"schema":1.0}"#.as_slice(),
            SettingsDecodeError::InvalidSchema,
        ),
        (
            br#"{"schema":2}"#.as_slice(),
            SettingsDecodeError::UnsupportedSchema,
        ),
        (br#"[]"#.as_slice(), SettingsDecodeError::NotObject),
    ] {
        assert_eq!(SettingsDocument::decode(input), Err(expected), "{input:?}");
    }
}

#[test]
fn duplicate_keys_are_rejected_at_root_and_every_nested_level() {
    for input in [
        br#"{"schema":1,"schema":1}"#.as_slice(),
        br#"{"schema":1,"colorScheme":"system","x":1,"x":2}"#.as_slice(),
        br#"{"schema":1,"x":{"a":1,"a":2}}"#.as_slice(),
        br#"{"schema":1,"x":[{"a":1,"a":2}]}"#.as_slice(),
    ] {
        assert_eq!(
            SettingsDocument::decode(input),
            Err(SettingsDecodeError::DuplicateKey),
            "{input:?}"
        );
    }
}

#[test]
fn invalid_utf8_json_trailing_and_bom_are_rejected() {
    assert_eq!(
        SettingsDocument::decode(&[0xff, 0xfe]),
        Err(SettingsDecodeError::InvalidUtf8)
    );
    assert_eq!(
        SettingsDocument::decode(b"\xef\xbb\xbf{\"schema\":1}"),
        Err(SettingsDecodeError::InvalidJson)
    );
    assert_eq!(
        SettingsDocument::decode(b"{\"schema\":1} trailing"),
        Err(SettingsDecodeError::InvalidJson)
    );
    assert_eq!(
        SettingsDocument::decode(b"{\"schema\":1"),
        Err(SettingsDecodeError::InvalidJson)
    );
}

#[test]
fn size_limit_is_strict_at_65536_and_rejects_65537_without_panicking() {
    let exact = doc_with_unknown(MAX, true);
    assert_eq!(exact.len(), MAX);
    assert!(SettingsDocument::decode(&exact).is_ok());
    let over = doc_with_unknown(MAX + 1, true);
    assert_eq!(over.len(), MAX + 1);
    assert_eq!(
        SettingsDocument::decode(&over),
        Err(SettingsDecodeError::TooLarge)
    );
    assert!(SettingsBytes::new(vec![0; MAX]).is_ok());
    assert!(SettingsBytes::new(vec![0; MAX + 1]).is_err());
}

#[test]
fn unknown_fields_root_and_nested_are_preserved_semantically() {
    let input = br#"{"schema":1,"colorScheme":"dark","x":{"a":[1,true,null],"b":"q"},"n":false}"#;
    let decoded = SettingsDocument::decode(input).expect("decode unknown");
    let updated = decoded.with_color_scheme(ColorSchemeChoice::Light);
    let encoded = updated.encode().expect("encode");
    let value: serde_json::Value = serde_json::from_slice(encoded.as_bytes()).expect("json");
    assert_eq!(value["schema"], 1);
    assert_eq!(value["colorScheme"], "light");
    assert_eq!(value["x"], serde_json::json!({"a":[1,true,null],"b":"q"}));
    assert_eq!(value["n"], false);
    assert_eq!(updated.color_scheme(), ColorSchemeChoice::Light);
    assert_eq!(decoded.color_scheme(), ColorSchemeChoice::Dark);
}

#[test]
fn encoded_output_over_64k_is_rejected() {
    // No colorScheme means encoding adds it after decoding the max-size object.
    let input = doc_with_unknown(MAX, false);
    assert_eq!(input.len(), MAX);
    let doc = SettingsDocument::decode(&input).expect("decode near max");
    assert_eq!(doc.encode(), Err(SettingsEncodeError::TooLarge));
}

#[test]
fn bytes_debug_redacts_payload_and_choice_strings_are_stable() {
    let bytes = SettingsBytes::new(b"secret-settings".to_vec()).expect("bytes");
    assert!(!format!("{bytes:?}").contains("secret"));
    assert_eq!(ColorSchemeChoice::System.as_str(), "system");
    assert_eq!(ColorSchemeChoice::Light.as_str(), "light");
    assert_eq!(ColorSchemeChoice::Dark.as_str(), "dark");
}
