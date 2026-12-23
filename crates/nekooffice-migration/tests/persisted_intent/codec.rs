use nekooffice_migration::persisted_intent::{
    IntentBinding, IntentCodecError, IntentField, MAX_BINDING_FIELD_BYTES, MAX_ENCODED_INTENT_BYTES,
};

#[test]
fn encoding_is_versioned_length_prefixed_and_preserves_opaque_bytes() {
    let binding =
        IntentBinding::new(b"a\0\xFF", b"../target", b"v\xFE", b"yes\n").expect("opaque binding");
    let mut expected = b"NKOI\x01".to_vec();
    for field in [b"a\0\xFF".as_slice(), b"../target", b"v\xFE", b"yes\n"] {
        expected.extend_from_slice(&(field.len() as u32).to_be_bytes());
        expected.extend_from_slice(field);
    }
    assert_eq!(binding.encode(), expected);
    assert_eq!(IntentBinding::decode(&expected), Ok(binding.clone()));
    assert_eq!(binding.source(), b"a\0\xFF");
    assert_eq!(binding.target(), b"../target");
    assert_eq!(binding.version(), b"v\xFE");
    assert_eq!(binding.confirmation(), b"yes\n");
}

#[test]
fn constructor_rejects_each_empty_or_oversized_field_without_exposing_content() {
    let too_long = vec![b's'; MAX_BINDING_FIELD_BYTES + 1];
    for (index, field) in [
        IntentField::Source,
        IntentField::Target,
        IntentField::Version,
        IntentField::Confirmation,
    ]
    .into_iter()
    .enumerate()
    {
        let mut fields = [b"private-sentinel".as_slice(); 4];
        fields[index] = b"";
        let error = IntentBinding::new(fields[0], fields[1], fields[2], fields[3])
            .expect_err("empty rejected");
        assert_eq!(error, IntentCodecError::EmptyField(field));
        assert!(!error.to_string().contains("private-sentinel"));
        fields[index] = &too_long;
        assert_eq!(
            IntentBinding::new(fields[0], fields[1], fields[2], fields[3]),
            Err(IntentCodecError::FieldTooLong(field))
        );
    }
    let binding = IntentBinding::new(b"private-sentinel", b"t", b"v", b"c").expect("valid binding");
    assert!(!format!("{binding:?}").contains("private-sentinel"));
}

#[test]
fn maximum_record_round_trips_and_byte_over_limit_is_rejected() {
    let max = vec![0xFF; MAX_BINDING_FIELD_BYTES];
    let binding = IntentBinding::new(&max, &max, &max, &max).expect("at the field bound");
    let record = binding.encode();
    assert_eq!(record.len(), MAX_ENCODED_INTENT_BYTES);
    assert_eq!(IntentBinding::decode(&record), Ok(binding));
    let mut oversized = record;
    oversized.push(1);
    assert_eq!(
        IntentBinding::decode(&oversized),
        Err(IntentCodecError::RecordTooLong)
    );
}

#[test]
fn decoder_rejects_every_truncation_and_trailing_bytes() {
    let record = IntentBinding::new(b"s", b"t", b"v", b"c")
        .expect("valid")
        .encode();
    for end in 0..record.len() {
        assert_eq!(
            IntentBinding::decode(&record[..end]),
            Err(IntentCodecError::Truncated),
            "truncation at {end}"
        );
    }
    let mut trailing = record;
    trailing.push(0);
    assert_eq!(
        IntentBinding::decode(&trailing),
        Err(IntentCodecError::TrailingBytes)
    );
}

#[test]
fn decoder_rejects_unknown_magic_version_and_invalid_field_lengths() {
    let original = IntentBinding::new(b"s", b"t", b"v", b"c")
        .expect("valid")
        .encode();
    let mut invalid = original.clone();
    invalid[0] = b'X';
    assert_eq!(
        IntentBinding::decode(&invalid),
        Err(IntentCodecError::InvalidMagic)
    );
    let mut invalid = original.clone();
    invalid[4] = 2;
    assert_eq!(
        IntentBinding::decode(&invalid),
        Err(IntentCodecError::UnsupportedVersion)
    );
    for (index, field) in [
        IntentField::Source,
        IntentField::Target,
        IntentField::Version,
        IntentField::Confirmation,
    ]
    .into_iter()
    .enumerate()
    {
        let offset = 5 + index * 5;
        let mut invalid = original.clone();
        invalid[offset..offset + 4].copy_from_slice(&0u32.to_be_bytes());
        assert_eq!(
            IntentBinding::decode(&invalid),
            Err(IntentCodecError::EmptyField(field))
        );
        for size in [MAX_BINDING_FIELD_BYTES as u32 + 1, u32::MAX] {
            let mut invalid = original.clone();
            invalid[offset..offset + 4].copy_from_slice(&size.to_be_bytes());
            assert_eq!(
                IntentBinding::decode(&invalid),
                Err(IntentCodecError::FieldTooLong(field))
            );
        }
    }
}
