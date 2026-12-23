use nekooffice_migration::fresh_root::{
    MAX_ROOT_RECORD_BYTES, MAX_ROOT_RECORD_TARGET_BYTES, ROOT_RECORD_KIND_FRESH_EMPTY,
    ROOT_RECORD_MAGIC, ROOT_RECORD_SCHEMA_VERSION, RootRecord, RootRecordError as RE,
};
fn max_target() -> Vec<u8> {
    let mut target = vec![b'/'];
    target.resize(MAX_ROOT_RECORD_TARGET_BYTES, b'a');
    target
}
fn decode_err(bytes: &[u8]) -> RE {
    RootRecord::decode(bytes).expect_err("invalid")
}
#[test]
fn record_layout_is_fixed_and_maximum_round_trips() {
    assert_eq!(&ROOT_RECORD_MAGIC, b"NKOROOT\0");
    assert_eq!(
        (ROOT_RECORD_SCHEMA_VERSION, ROOT_RECORD_KIND_FRESH_EMPTY),
        (1, 1)
    );
    let target = b"/a/nekooffice";
    let record = RootRecord::fresh_empty(target).expect("valid");
    let mut expected = b"NKOROOT\0".to_vec();
    expected.extend_from_slice(&1u16.to_be_bytes());
    expected.extend_from_slice(&[1, 0]);
    expected.extend_from_slice(&(target.len() as u32).to_be_bytes());
    expected.extend_from_slice(target);
    assert_eq!(record.encode(), expected);
    let decoded = RootRecord::decode(&expected).expect("decodes");
    assert_eq!(decoded.target_raw(), target);
    assert_eq!(decoded.schema_version(), 1);
    let longest = max_target();
    let max_record = RootRecord::fresh_empty(&longest).expect("max").encode();
    assert_eq!((max_record.len(), MAX_ROOT_RECORD_BYTES), (4112, 4112));
    let decoded = RootRecord::decode(&max_record).expect("max");
    assert_eq!(decoded.target_raw(), longest.as_slice());
}
#[test]
fn record_boundaries_reject_4113_and_out_of_range_targets() {
    let max_record = RootRecord::fresh_empty(max_target()).expect("max").encode();
    let mut over = max_record.clone();
    over.push(0);
    assert_eq!(over.len(), 4113);
    assert_eq!(decode_err(&over), RE::RecordTooLong);
    let mut huge = max_record;
    huge.extend_from_slice(&[0; 64]);
    assert_eq!(decode_err(&huge), RE::RecordTooLong);
    assert_eq!(RootRecord::fresh_empty(b"").unwrap_err(), RE::EmptyTarget);
    let mut long = vec![b'/'];
    long.resize(MAX_ROOT_RECORD_TARGET_BYTES + 1, b'a');
    assert_eq!(
        RootRecord::fresh_empty(&long).unwrap_err(),
        RE::TargetTooLong
    );
    for invalid in [
        b"/".as_slice(),
        b"relative",
        b"/a/",
        b"/a//b",
        b"/a/./b",
        b"/a/../b",
        b"/a\0b",
    ] {
        let result = RootRecord::fresh_empty(invalid);
        assert_eq!(result, Err(RE::InvalidTarget), "{invalid:?}");
    }
    let valid = RootRecord::fresh_empty(b"/a/b").expect("valid").encode();
    for length in [0u32, 4097, u32::MAX] {
        let mut bad = valid.clone();
        bad[12..16].copy_from_slice(&length.to_be_bytes());
        let expected = if length == 0 {
            RE::EmptyTarget
        } else {
            RE::TargetTooLong
        };
        assert_eq!(decode_err(&bad), expected, "len {length}");
    }
}
#[test]
fn decoder_rejects_magic_version_kind_flags_invalid_target_and_trailing() {
    let original = RootRecord::fresh_empty(b"/a/nekooffice")
        .expect("valid")
        .encode();
    for index in 0..8 {
        let mut bad = original.clone();
        bad[index] ^= 1;
        assert_eq!(decode_err(&bad), RE::InvalidMagic, "magic {index}");
    }
    for version in [0u16, 2, u16::MAX] {
        let mut bad = original.clone();
        bad[8..10].copy_from_slice(&version.to_be_bytes());
        assert_eq!(decode_err(&bad), RE::UnsupportedVersion);
    }
    for kind in [0u8, 2, 255] {
        let mut bad = original.clone();
        bad[10] = kind;
        assert_eq!(decode_err(&bad), RE::UnsupportedKind);
    }
    for flags in [1u8, 0x80, 255] {
        let mut bad = original.clone();
        bad[11] = flags;
        assert_eq!(decode_err(&bad), RE::UnsupportedFlags);
    }
    let mut relative = original.clone();
    relative[16] = b'a';
    assert_eq!(decode_err(&relative), RE::InvalidTarget);
    let mut nul = original.clone();
    *nul.last_mut().expect("target") = 0;
    assert_eq!(decode_err(&nul), RE::InvalidTarget);
    let mut trailing = original.clone();
    trailing.push(0);
    assert_eq!(decode_err(&trailing), RE::TrailingBytes);
    for end in 0..original.len() {
        assert_eq!(decode_err(&original[..end]), RE::Truncated, "cut {end}");
    }
}
#[test]
fn record_debug_and_errors_never_include_target_bytes() {
    let record = RootRecord::fresh_empty(b"/fixture-secret-target/nekooffice").expect("valid");
    let encoded = record.encode();
    assert!(!format!("{record:?}").contains("fixture-secret-target"));
    let mut bad = encoded.clone();
    bad[0] = b'X';
    for error in [decode_err(&bad), decode_err(&encoded[..20])] {
        assert!(!format!("{error:?}").contains("fixture-secret-target"));
        assert!(!error.to_string().contains("fixture-secret-target"));
    }
}
