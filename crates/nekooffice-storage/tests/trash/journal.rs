use nekooffice_storage::trash::*;

fn meta() -> TrashMeta {
    TrashMeta {
        schema: TRASH_SCHEMA,
        entry_id: "a1".into(),
        data_root: RootIdentity { dev: 1, ino: 2 },
        euid: 1000,
        original_parent: vec![PathBytes::from_bytes(b"docs")],
        original_leaf: PathBytes::from_bytes(b"n.md"),
        parent_identity: Some(DirectoryIdentity { dev: 1, ino: 3 }),
        document_id: Some("d".into()),
        display_name: "n.md".into(),
        deleted_at_unix_secs: 10,
        source: SourceIdentity {
            dev: 1,
            ino: 4,
            size: 3,
            mtime_nanos: 5,
            mode: 0o600,
        },
        payload_len: 3,
        payload_sha256: Digest::from_bytes(&[7u8; 32]),
        xattrs: Vec::new(),
    }
}

#[test]
fn torn_tail_is_ignored_and_middle_damage_is_rejected() {
    let mut bytes = encode_initial(&meta()).unwrap().into_bytes();
    let view = decode_journal(&bytes).unwrap();
    assert_eq!(view.state, TrashState::Captured);
    assert!(encode_next(&view, 1, &TrashRecord::Retired).is_none());
    let intent = encode_next(
        &view,
        1,
        &TrashRecord::RetireIntent {
            quarantine_name: PathBytes::from_bytes(b"q"),
            source: meta().source,
            content_sha256: meta().payload_sha256,
        },
    )
    .unwrap();
    bytes.extend_from_slice(intent.as_bytes());
    bytes.extend_from_slice(b"{\"seq\":2,\"record\":");
    let view = decode_journal(&bytes).unwrap();
    assert_eq!(view.state, TrashState::RetireIntent);
    assert_eq!(view.quarantine.as_deref(), Some(&b"q"[..]));
    let mut middle = bytes[..bytes.len() - 2].to_vec();
    middle[10] ^= 1;
    assert!(decode_journal(&middle).is_err());
}

#[test]
fn xattrs_round_trip_and_invalid_names_are_rejected() {
    let mut value = meta();
    value.xattrs = vec![TrashXattr {
        name: PathBytes::from_bytes(b"user.note"),
        value: PathBytes::from_bytes(b"keep"),
    }];
    let bytes = encode_initial(&value).unwrap();
    let view = decode_journal(bytes.as_bytes()).unwrap();
    assert_eq!(view.meta.xattrs, value.xattrs);

    let mut bad = meta();
    bad.xattrs = vec![TrashXattr {
        name: PathBytes::from_bytes(b"bad/name"),
        value: PathBytes::from_bytes(b"v"),
    }];
    assert!(encode_initial(&bad).is_none());
}
