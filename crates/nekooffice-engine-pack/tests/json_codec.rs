use nekooffice_engine_pack::{
    EnginePackManifest, MAX_MANIFEST_BYTES, ManifestDecodeError, ManifestError, PatchId,
};

const FIXTURE_CANONICAL: &str = r#"{"schema_version":1,"engine":"fixture-engine","version":"7.0.0-fixture","build_id":"fixture-build-7","source_commit":"0123456789abcdef0123456789abcdef01234567","build_time":"2026-01-02T03:04:05Z","patches":["fixture-patch-1"],"target":"fixture-target","abi":[{"id":"fixture-abi","version":7}],"capabilities":["fixture.capability"],"resources":[{"id":"fixture-file","kind":"data","path":"share/nekooffice/café.txt","size":1234,"sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"}]}"#;

const FIXTURE_PRETTY: &str = r#"
{
  "schema_version": 1,
  "engine": "fixture\u002dengine",
  "version": "7.0.0-fixture",
  "build_id": "fixture-build-7",
  "source_commit": "0123456789abcdef0123456789abcdef01234567",
  "build_time": "2026-01-02T03:04:05Z",
  "patches": ["fixture-patch-1"],
  "target": "fixture-target",
  "abi": [
    { "id": "fixture-abi", "version": 7 }
  ],
  "capabilities": ["fixture.capability"],
  "resources": [
    {
      "id": "fixture-file",
      "kind": "data",
      "path": "share\/nekooffice\/caf\u00e9.txt",
      "size": 1234,
      "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    }
  ]
}
"#;

fn fixture() -> EnginePackManifest {
    EnginePackManifest::decode(FIXTURE_CANONICAL.as_bytes()).expect("fixture decodes")
}

fn decode(text: &str) -> Result<EnginePackManifest, ManifestDecodeError> {
    EnginePackManifest::decode(text.as_bytes())
}

fn replace_once(source: &str, from: &str, to: &str) -> String {
    assert!(source.contains(from), "needle {from:?} not found");
    source.replacen(from, to, 1)
}

#[test]
fn golden_decodes_and_encodes_exactly() {
    let manifest = fixture();
    assert_eq!(manifest.schema_version(), 1);
    assert_eq!(manifest.engine().as_str(), "fixture-engine");
    assert_eq!(manifest.version().as_str(), "7.0.0-fixture");
    assert_eq!(manifest.build_id().as_str(), "fixture-build-7");
    assert_eq!(
        manifest.source_commit().as_str(),
        "0123456789abcdef0123456789abcdef01234567"
    );
    assert_eq!(manifest.build_time().as_str(), "2026-01-02T03:04:05Z");
    assert_eq!(manifest.patches().len(), 1);
    assert_eq!(manifest.patches()[0].as_str(), "fixture-patch-1");
    assert_eq!(manifest.target().as_str(), "fixture-target");
    assert_eq!(manifest.abi().len(), 1);
    assert_eq!(manifest.abi()[0].id().as_str(), "fixture-abi");
    assert_eq!(manifest.abi()[0].version().value(), 7);
    assert_eq!(manifest.capabilities().len(), 1);
    assert_eq!(manifest.capabilities()[0].as_str(), "fixture.capability");
    assert_eq!(manifest.resources().len(), 1);
    let resource = &manifest.resources()[0];
    assert_eq!(resource.id().as_str(), "fixture-file");
    assert_eq!(resource.kind().as_str(), "data");
    assert_eq!(resource.path().as_str(), "share/nekooffice/café.txt");
    assert_eq!(resource.size(), 1234);
    assert_eq!(
        resource.sha256().to_hex(),
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    );

    let encoded = manifest.encode_canonical();
    assert_eq!(encoded, FIXTURE_CANONICAL.as_bytes());
    assert_eq!(manifest.encode_canonical(), encoded);
    assert!(!encoded.windows(2).any(|w| w == b"\r\n"));
    assert_eq!(
        EnginePackManifest::decode(&encoded).expect("roundtrip"),
        manifest
    );
}

#[test]
fn unicode_escapes_and_whitespace_match_canonical_output() {
    let manifest = decode(FIXTURE_PRETTY).expect("pretty fixture decodes");
    assert_eq!(manifest, fixture());
    assert_eq!(manifest.encode_canonical(), FIXTURE_CANONICAL.as_bytes());
    let encoded = manifest.encode_canonical();
    assert!(
        encoded
            .windows("café.txt".len())
            .any(|w| w == "café.txt".as_bytes())
    );
    assert!(!encoded.contains(&b'\\'));
}

#[test]
fn surrogate_pair_escape_decodes_to_raw_utf8() {
    let text = replace_once(
        FIXTURE_CANONICAL,
        "share/nekooffice/café.txt",
        "share/nekooffice/\\uD83D\\uDE00.txt",
    );
    let manifest = decode(&text).expect("surrogate pair decodes");
    let path = manifest.resources()[0].path().as_str();
    assert_eq!(path, "share/nekooffice/😀.txt");
    assert!(
        manifest
            .encode_canonical()
            .windows("😀".len())
            .any(|w| w == "😀".as_bytes())
    );
}

#[test]
fn schema_version_is_extracted_before_strict_schema_decoding() {
    assert_eq!(
        decode(&replace_once(
            FIXTURE_CANONICAL,
            "\"schema_version\":1",
            "\"schema_version\":0"
        )),
        Err(ManifestDecodeError::UnsupportedSchema { found: 0 })
    );
    assert_eq!(
        decode(&replace_once(
            FIXTURE_CANONICAL,
            "\"schema_version\":1",
            "\"schema_version\":2"
        )),
        Err(ManifestDecodeError::UnsupportedSchema { found: 2 })
    );
    assert_eq!(
        decode(r#"{"schema_version":2,"future":{"x":[true,null]}}"#),
        Err(ManifestDecodeError::UnsupportedSchema { found: 2 })
    );
    for bad in [
        "01",
        "+1",
        "-0",
        "-1",
        "1.0",
        "1e0",
        "18446744073709551616",
        "\"1\"",
        "true",
    ] {
        let text = replace_once(
            FIXTURE_CANONICAL,
            "\"schema_version\":1",
            &format!("\"schema_version\":{bad}"),
        );
        assert_eq!(
            decode(&text),
            Err(ManifestDecodeError::InvalidJson),
            "bad {bad}"
        );
    }
    assert_eq!(
        decode(r#"{"engine":"fixture-engine"}"#),
        Err(ManifestDecodeError::InvalidJson)
    );
    assert_eq!(
        decode(r#"{"schema_version":2,"schema_version":2}"#),
        Err(ManifestDecodeError::InvalidJson)
    );
}

#[test]
fn duplicate_keys_are_rejected_at_any_depth() {
    let top = replace_once(
        FIXTURE_CANONICAL,
        "\"engine\":\"fixture-engine\"",
        "\"engine\":\"fixture-engine\",\"engine\":\"fixture-engine\"",
    );
    assert_eq!(decode(&top), Err(ManifestDecodeError::InvalidJson));

    let escaped = r#"{"schema_version":2,"a":1,"\u0061":2}"#;
    assert_eq!(decode(escaped), Err(ManifestDecodeError::InvalidJson));

    let abi = replace_once(
        FIXTURE_CANONICAL,
        r#"{"id":"fixture-abi","version":7}"#,
        r#"{"id":"fixture-abi","id":"fixture-abi","version":7}"#,
    );
    assert_eq!(decode(&abi), Err(ManifestDecodeError::InvalidJson));

    let resource = replace_once(
        FIXTURE_CANONICAL,
        "\"size\":1234",
        "\"size\":1234,\"size\":1234",
    );
    assert_eq!(decode(&resource), Err(ManifestDecodeError::InvalidJson));
}

#[test]
fn strict_schema_rejects_unknown_missing_and_mistyped_fields() {
    let unknown_top = replace_once(
        FIXTURE_CANONICAL,
        "{\"schema_version\":1,",
        "{\"schema_version\":1,\"future\":null,",
    );
    assert_eq!(decode(&unknown_top), Err(ManifestDecodeError::InvalidJson));

    let unknown_abi = replace_once(
        FIXTURE_CANONICAL,
        r#"{"id":"fixture-abi","version":7}"#,
        r#"{"id":"fixture-abi","version":7,"extra":true}"#,
    );
    assert_eq!(decode(&unknown_abi), Err(ManifestDecodeError::InvalidJson));

    let unknown_resource = replace_once(
        FIXTURE_CANONICAL,
        "\"size\":1234",
        "\"size\":1234,\"extra\":0",
    );
    assert_eq!(
        decode(&unknown_resource),
        Err(ManifestDecodeError::InvalidJson)
    );

    let missing = replace_once(FIXTURE_CANONICAL, "\"target\":\"fixture-target\",", "");
    assert_eq!(decode(&missing), Err(ManifestDecodeError::InvalidJson));

    let substitutions = [
        ("\"engine\":\"fixture-engine\"", "\"engine\":7"),
        ("\"version\":\"7.0.0-fixture\"", "\"version\":[\"7\"]"),
        (
            "\"patches\":[\"fixture-patch-1\"]",
            "\"patches\":\"fixture-patch-1\"",
        ),
        ("\"patches\":[\"fixture-patch-1\"]", "\"patches\":[1]"),
        (
            "\"abi\":[{\"id\":\"fixture-abi\",\"version\":7}]",
            "\"abi\":{\"id\":\"fixture-abi\",\"version\":7}",
        ),
        (
            "\"abi\":[{\"id\":\"fixture-abi\",\"version\":7}]",
            "\"abi\":[{\"id\":\"fixture-abi\",\"version\":\"7\"}]",
        ),
        (
            "\"abi\":[{\"id\":\"fixture-abi\",\"version\":7}]",
            "\"abi\":[{\"id\":\"fixture-abi\"}]",
        ),
        (
            "\"capabilities\":[\"fixture.capability\"]",
            "\"capabilities\":[false]",
        ),
        ("\"size\":1234", "\"size\":\"1234\""),
        (
            "\"sha256\":\"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\"",
            "\"sha256\":7",
        ),
        (
            "\"abi\":[{\"id\":\"fixture-abi\",\"version\":7}]",
            "\"abi\":[{\"id\":\"fixture-abi\",\"version\":4294967296}]",
        ),
    ];
    for (from, to) in substitutions {
        let text = replace_once(FIXTURE_CANONICAL, from, to);
        assert_eq!(decode(&text), Err(ManifestDecodeError::InvalidJson), "{to}");
    }
}

#[test]
fn json_syntax_and_number_rules_are_strict() {
    let too_large = vec![b' '; MAX_MANIFEST_BYTES + 1];
    assert_eq!(
        EnginePackManifest::decode(&too_large),
        Err(ManifestDecodeError::TooLarge {
            actual: MAX_MANIFEST_BYTES + 1,
            limit: MAX_MANIFEST_BYTES,
        })
    );
    let too_large_bad_utf8 = {
        let mut bytes = vec![0xFF];
        bytes.resize(MAX_MANIFEST_BYTES + 1, b' ');
        bytes
    };
    assert_eq!(
        EnginePackManifest::decode(&too_large_bad_utf8),
        Err(ManifestDecodeError::TooLarge {
            actual: MAX_MANIFEST_BYTES + 1,
            limit: MAX_MANIFEST_BYTES,
        })
    );
    assert_eq!(
        EnginePackManifest::decode(&vec![b' '; MAX_MANIFEST_BYTES]),
        Err(ManifestDecodeError::InvalidJson)
    );

    assert_eq!(
        EnginePackManifest::decode(b"{\"schema_version\":1,\xFF}"),
        Err(ManifestDecodeError::InvalidUtf8)
    );
    assert_eq!(
        EnginePackManifest::decode(&[0xC3]),
        Err(ManifestDecodeError::InvalidUtf8)
    );

    let mut with_bom = vec![0xEF, 0xBB, 0xBF];
    with_bom.extend_from_slice(FIXTURE_CANONICAL.as_bytes());
    assert_eq!(
        EnginePackManifest::decode(&with_bom),
        Err(ManifestDecodeError::InvalidJson)
    );

    let mut raw_control = FIXTURE_CANONICAL.as_bytes().to_vec();
    let position = raw_control
        .windows(b"fixture-engine".len())
        .position(|w| w == b"fixture-engine")
        .unwrap();
    raw_control[position + 3] = 0x01;
    assert_eq!(
        EnginePackManifest::decode(&raw_control),
        Err(ManifestDecodeError::InvalidJson)
    );

    let mut trailing = FIXTURE_CANONICAL.as_bytes().to_vec();
    trailing.extend_from_slice(b"x");
    assert_eq!(
        EnginePackManifest::decode(&trailing),
        Err(ManifestDecodeError::InvalidJson)
    );
    let mut trailing_ws = FIXTURE_CANONICAL.as_bytes().to_vec();
    trailing_ws.extend_from_slice(b" \r\n\t");
    assert!(EnginePackManifest::decode(&trailing_ws).is_ok());
    assert_eq!(
        EnginePackManifest::decode(&FIXTURE_CANONICAL.as_bytes()[..FIXTURE_CANONICAL.len() - 1]),
        Err(ManifestDecodeError::InvalidJson)
    );

    for bad in [
        "\"caf\\x.txt\"",
        "\"caf\\u12G4.txt\"",
        "\"caf\\uD800.txt\"",
        "\"caf\\uDC00.txt\"",
        "\"caf\\uD800\\u0041.txt\"",
        "\"caf\\uD800\\uD800.txt\"",
    ] {
        let text = replace_once(FIXTURE_CANONICAL, "\"share/nekooffice/café.txt\"", bad);
        assert_eq!(
            decode(&text),
            Err(ManifestDecodeError::InvalidJson),
            "{bad}"
        );
    }

    for bad_number in ["01234", "1234.0", "1e3", "-1", "+1"] {
        let text = replace_once(
            FIXTURE_CANONICAL,
            "\"size\":1234",
            &format!("\"size\":{bad_number}"),
        );
        assert_eq!(
            decode(&text),
            Err(ManifestDecodeError::InvalidJson),
            "{bad_number}"
        );
    }
    let overflow = replace_once(
        FIXTURE_CANONICAL,
        "\"size\":1234",
        "\"size\":18446744073709551616",
    );
    assert_eq!(decode(&overflow), Err(ManifestDecodeError::InvalidJson));

    let max_u64 = replace_once(
        FIXTURE_CANONICAL,
        "\"size\":1234",
        "\"size\":18446744073709551615",
    );
    let manifest = decode(&max_u64).expect("u64 max size is accepted");
    assert_eq!(manifest.resources()[0].size(), u64::MAX);
    assert_eq!(manifest.encode_canonical(), max_u64.as_bytes());

    let deep = format!(
        "{{\"schema_version\":1,\"x\":{}0{}}}",
        "[".repeat(64),
        "]".repeat(64)
    );
    assert_eq!(decode(&deep), Err(ManifestDecodeError::InvalidJson));
    let too_deep = format!(
        "{{\"schema_version\":1,\"x\":{}0{}}}",
        "[".repeat(20),
        "]".repeat(20)
    );
    assert_eq!(decode(&too_deep), Err(ManifestDecodeError::InvalidJson));
}

#[test]
fn json_depth_accepts_sixteen_containers_and_rejects_seventeen() {
    // Schema 2 distinguishes parser acceptance (UnsupportedSchema) from depth
    // rejection (InvalidJson); the root object is container depth 1.
    let sixteen = format!(
        "{{\"schema_version\":2,\"x\":{}0{}}}",
        "[".repeat(15),
        "]".repeat(15)
    );
    assert_eq!(
        decode(&sixteen),
        Err(ManifestDecodeError::UnsupportedSchema { found: 2 })
    );
    let seventeen = format!(
        "{{\"schema_version\":2,\"x\":{}0{}}}",
        "[".repeat(16),
        "]".repeat(16)
    );
    assert_eq!(decode(&seventeen), Err(ManifestDecodeError::InvalidJson));
}

#[test]
fn semantic_failures_are_validation_not_invalid_json() {
    let cases: Vec<(String, ManifestError)> = vec![
        (
            replace_once(FIXTURE_CANONICAL, "fixture-engine", "Fixture-Engine"),
            ManifestError::InvalidEngineId,
        ),
        (
            replace_once(FIXTURE_CANONICAL, "\"version\":7", "\"version\":0"),
            ManifestError::ZeroAbiVersion,
        ),
        (
            replace_once(FIXTURE_CANONICAL, "\"kind\":\"data\"", "\"kind\":\"bogus\""),
            ManifestError::InvalidResourceKind,
        ),
        (
            replace_once(
                FIXTURE_CANONICAL,
                "share/nekooffice/café.txt",
                "../escape.txt",
            ),
            ManifestError::InvalidResourcePath,
        ),
        (
            replace_once(
                FIXTURE_CANONICAL,
                "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                "0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef",
            ),
            ManifestError::InvalidResourceDigest,
        ),
        (
            replace_once(
                FIXTURE_CANONICAL,
                "[\"fixture-patch-1\"]",
                "[\"fixture-patch-2\",\"fixture-patch-1\"]",
            ),
            ManifestError::UnsortedPatch {
                previous: PatchId::parse("fixture-patch-2").unwrap(),
                next: PatchId::parse("fixture-patch-1").unwrap(),
            },
        ),
        (
            replace_once(
                FIXTURE_CANONICAL,
                "[\"fixture.capability\"]",
                "[\"z.cap\",\"a.cap\"]",
            ),
            ManifestError::UnsortedCapability {
                previous: nekooffice_engine_pack::CapabilityId::parse("z.cap").unwrap(),
                next: nekooffice_engine_pack::CapabilityId::parse("a.cap").unwrap(),
            },
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(
            decode(&text),
            Err(ManifestDecodeError::Validation(expected)),
            "text {text}"
        );
    }
}
