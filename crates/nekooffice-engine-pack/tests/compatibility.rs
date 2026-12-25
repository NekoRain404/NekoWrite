use nekooffice_engine_pack::{
    AbiContract, AbiId, AbiVersion, BuildId, BuildTime, CapabilityId, CompatibilityQuery, EngineId,
    EnginePackManifest, Incompatibility, ManifestDecodeError, ManifestParts, QueryError,
    ResolveError, ResourceEntry, ResourceId, ResourceKind, ResourcePath, Sha256Digest,
    SourceCommit, TargetId, VersionToken, check_compatibility, resolve_compatible,
};

const DIGEST_HEX: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn manifest() -> EnginePackManifest {
    let parts = ManifestParts::new(
        EngineId::parse("fixture-engine").unwrap(),
        VersionToken::parse("7.0.0-fixture").unwrap(),
        BuildId::parse("fixture-build-7").unwrap(),
        SourceCommit::parse("0123456789abcdef0123456789abcdef01234567").unwrap(),
        BuildTime::parse("2026-01-02T03:04:05Z").unwrap(),
        vec![],
        TargetId::parse("fixture-target").unwrap(),
        vec![
            AbiContract::new(
                AbiId::parse("fixture-abi").unwrap(),
                AbiVersion::new(7).unwrap(),
            ),
            AbiContract::new(
                AbiId::parse("other-abi").unwrap(),
                AbiVersion::new(2).unwrap(),
            ),
        ],
        vec![
            CapabilityId::parse("fixture.capability").unwrap(),
            CapabilityId::parse("other.capability").unwrap(),
        ],
        vec![ResourceEntry::new(
            ResourceId::parse("fixture-file").unwrap(),
            ResourceKind::Data,
            ResourcePath::parse("share/nekooffice/café.txt").unwrap(),
            1234,
            Sha256Digest::parse(DIGEST_HEX).unwrap(),
        )],
    );
    EnginePackManifest::new(parts).unwrap()
}

fn contract(id: &str, version: u32) -> AbiContract {
    AbiContract::new(AbiId::parse(id).unwrap(), AbiVersion::new(version).unwrap())
}

fn query(
    engine: &str,
    target: &str,
    abi: Vec<(&str, u32)>,
    caps: &[&str],
) -> Result<CompatibilityQuery, QueryError> {
    CompatibilityQuery::new(
        EngineId::parse(engine).unwrap(),
        TargetId::parse(target).unwrap(),
        abi.into_iter().map(|(id, v)| contract(id, v)).collect(),
        caps.iter()
            .map(|id| CapabilityId::parse(id).unwrap())
            .collect(),
    )
}

#[test]
fn exact_and_subset_queries_match_while_manifest_extras_are_allowed() {
    let manifest = manifest();
    let exact = query(
        "fixture-engine",
        "fixture-target",
        vec![("fixture-abi", 7), ("other-abi", 2)],
        &["fixture.capability", "other.capability"],
    )
    .unwrap();
    assert_eq!(exact.engine(), &EngineId::parse("fixture-engine").unwrap());
    assert_eq!(exact.target(), &TargetId::parse("fixture-target").unwrap());
    assert_eq!(exact.abi().len(), 2);
    assert_eq!(exact.required_capabilities().len(), 2);
    assert_eq!(check_compatibility(&manifest, &exact), Ok(()));

    let subset = query(
        "fixture-engine",
        "fixture-target",
        vec![("fixture-abi", 7)],
        &["fixture.capability"],
    )
    .unwrap();
    assert_eq!(check_compatibility(&manifest, &subset), Ok(()));

    let no_caps = query(
        "fixture-engine",
        "fixture-target",
        vec![("other-abi", 2)],
        &[],
    )
    .unwrap();
    assert_eq!(check_compatibility(&manifest, &no_caps), Ok(()));
}

#[test]
fn incompatibility_payloads_and_display() {
    let manifest = manifest();

    let wrong_engine = query(
        "other-engine",
        "fixture-target",
        vec![("fixture-abi", 7)],
        &[],
    )
    .unwrap();
    let error = check_compatibility(&manifest, &wrong_engine).unwrap_err();
    let expected_engine = EngineId::parse("other-engine").unwrap();
    let found_engine = EngineId::parse("fixture-engine").unwrap();
    assert_eq!(
        error,
        Incompatibility::EngineMismatch {
            expected: expected_engine.clone(),
            found: found_engine.clone(),
        }
    );
    let text = error.to_string();
    assert!(text.contains("fixture-engine") && text.contains("other-engine"));

    let wrong_target = query(
        "fixture-engine",
        "other-target",
        vec![("fixture-abi", 7)],
        &[],
    )
    .unwrap();
    let error = check_compatibility(&manifest, &wrong_target).unwrap_err();
    assert_eq!(
        error,
        Incompatibility::TargetMismatch {
            expected: TargetId::parse("other-target").unwrap(),
            found: TargetId::parse("fixture-target").unwrap(),
        }
    );
    let text = error.to_string();
    assert!(text.contains("fixture-target") && text.contains("other-target"));

    let missing_abi = query(
        "fixture-engine",
        "fixture-target",
        vec![("missing-abi", 1)],
        &[],
    )
    .unwrap();
    let error = check_compatibility(&manifest, &missing_abi).unwrap_err();
    assert_eq!(
        error,
        Incompatibility::AbiMissing {
            required: AbiId::parse("missing-abi").unwrap(),
        }
    );
    assert!(error.to_string().contains("missing-abi"));

    let wrong_abi = query(
        "fixture-engine",
        "fixture-target",
        vec![("fixture-abi", 8)],
        &[],
    )
    .unwrap();
    let error = check_compatibility(&manifest, &wrong_abi).unwrap_err();
    assert_eq!(
        error,
        Incompatibility::AbiVersionMismatch {
            abi: AbiId::parse("fixture-abi").unwrap(),
            expected: AbiVersion::new(8).unwrap(),
            found: AbiVersion::new(7).unwrap(),
        }
    );
    let text = error.to_string();
    assert!(text.contains("fixture-abi") && text.contains('8') && text.contains('7'));

    let missing_cap = query(
        "fixture-engine",
        "fixture-target",
        vec![("fixture-abi", 7)],
        &["missing.cap"],
    )
    .unwrap();
    let error = check_compatibility(&manifest, &missing_cap).unwrap_err();
    assert_eq!(
        error,
        Incompatibility::CapabilityMissing {
            required: CapabilityId::parse("missing.cap").unwrap(),
        }
    );
    assert!(error.to_string().contains("missing.cap"));
}

#[test]
fn two_pass_ordering_is_deterministic() {
    let manifest = manifest();

    let engine_and_target =
        query("bad-engine", "bad-target", vec![("zzz", 1)], &["bad.cap"]).unwrap();
    assert!(matches!(
        check_compatibility(&manifest, &engine_and_target),
        Err(Incompatibility::EngineMismatch { .. })
    ));

    let target_over_abi = query(
        "fixture-engine",
        "bad-target",
        vec![("zzz", 1)],
        &["bad.cap"],
    )
    .unwrap();
    assert!(matches!(
        check_compatibility(&manifest, &target_over_abi),
        Err(Incompatibility::TargetMismatch { .. })
    ));

    let missing_over_version = query(
        "fixture-engine",
        "fixture-target",
        vec![("fixture-abi", 8), ("zzz", 1)],
        &["missing.cap"],
    )
    .unwrap();
    assert_eq!(
        check_compatibility(&manifest, &missing_over_version),
        Err(Incompatibility::AbiMissing {
            required: AbiId::parse("zzz").unwrap(),
        })
    );

    let first_missing = query(
        "fixture-engine",
        "fixture-target",
        vec![("aaa", 1), ("bbb", 1)],
        &[],
    )
    .unwrap();
    assert_eq!(
        check_compatibility(&manifest, &first_missing),
        Err(Incompatibility::AbiMissing {
            required: AbiId::parse("aaa").unwrap(),
        })
    );

    let first_version = query(
        "fixture-engine",
        "fixture-target",
        vec![("fixture-abi", 8), ("other-abi", 3)],
        &[],
    )
    .unwrap();
    assert_eq!(
        check_compatibility(&manifest, &first_version),
        Err(Incompatibility::AbiVersionMismatch {
            abi: AbiId::parse("fixture-abi").unwrap(),
            expected: AbiVersion::new(8).unwrap(),
            found: AbiVersion::new(7).unwrap(),
        })
    );

    let abi_over_cap = query(
        "fixture-engine",
        "fixture-target",
        vec![("fixture-abi", 8)],
        &["missing.cap"],
    )
    .unwrap();
    assert!(matches!(
        check_compatibility(&manifest, &abi_over_cap),
        Err(Incompatibility::AbiVersionMismatch { .. })
    ));

    let missing_abi_over_cap = query(
        "fixture-engine",
        "fixture-target",
        vec![("aaa", 1)],
        &["missing.cap"],
    )
    .unwrap();
    assert!(matches!(
        check_compatibility(&manifest, &missing_abi_over_cap),
        Err(Incompatibility::AbiMissing { .. })
    ));
}

#[test]
fn query_validation_errors_have_exact_payloads() {
    assert_eq!(
        query("fixture-engine", "fixture-target", vec![], &[]),
        Err(QueryError::NoAbiContract)
    );

    let many_ids: Vec<String> = (0..17).map(|i| format!("a{i:02}")).collect();
    let many_abi: Vec<(&str, u32)> = many_ids.iter().map(|id| (id.as_str(), 1)).collect();
    assert_eq!(
        query("fixture-engine", "fixture-target", many_abi, &[]),
        Err(QueryError::TooManyAbiContracts {
            actual: 17,
            limit: 16,
        })
    );
    assert_eq!(
        query(
            "fixture-engine",
            "fixture-target",
            vec![("a", 1), ("a", 1)],
            &[]
        ),
        Err(QueryError::DuplicateAbi {
            id: AbiId::parse("a").unwrap(),
        })
    );
    assert_eq!(
        query(
            "fixture-engine",
            "fixture-target",
            vec![("b", 1), ("a", 1)],
            &[]
        ),
        Err(QueryError::UnsortedAbi {
            previous: AbiId::parse("b").unwrap(),
            next: AbiId::parse("a").unwrap(),
        })
    );

    let many_caps: Vec<String> = (0..65).map(|i| format!("c{i:03}")).collect();
    let many_caps_ref: Vec<&str> = many_caps.iter().map(String::as_str).collect();
    assert_eq!(
        query(
            "fixture-engine",
            "fixture-target",
            vec![("a", 1)],
            &many_caps_ref
        ),
        Err(QueryError::TooManyCapabilities {
            actual: 65,
            limit: 64,
        })
    );
    assert_eq!(
        query(
            "fixture-engine",
            "fixture-target",
            vec![("a", 1)],
            &["c", "c"]
        ),
        Err(QueryError::DuplicateCapability {
            id: CapabilityId::parse("c").unwrap(),
        })
    );
    assert_eq!(
        query(
            "fixture-engine",
            "fixture-target",
            vec![("a", 1)],
            &["z", "a"]
        ),
        Err(QueryError::UnsortedCapability {
            previous: CapabilityId::parse("z").unwrap(),
            next: CapabilityId::parse("a").unwrap(),
        })
    );
    for error in [
        QueryError::NoAbiContract,
        QueryError::DuplicateAbi {
            id: AbiId::parse("a").unwrap(),
        },
        QueryError::UnsortedAbi {
            previous: AbiId::parse("b").unwrap(),
            next: AbiId::parse("a").unwrap(),
        },
    ] {
        assert!(!error.to_string().is_empty());
        fn assert_error<E: std::error::Error>() {}
        assert_error::<QueryError>();
    }
}

#[test]
fn resolve_compatible_distinguishes_decode_and_incompatibility() {
    let manifest = manifest();
    let bytes = manifest.encode_canonical();
    let matching = query(
        "fixture-engine",
        "fixture-target",
        vec![("fixture-abi", 7)],
        &["fixture.capability"],
    )
    .unwrap();
    assert_eq!(resolve_compatible(&bytes, &matching), Ok(manifest));

    assert_eq!(
        resolve_compatible(b"{", &matching),
        Err(ResolveError::Decode(ManifestDecodeError::InvalidJson))
    );
    assert_eq!(
        resolve_compatible(&[0xFF], &matching),
        Err(ResolveError::Decode(ManifestDecodeError::InvalidUtf8))
    );

    let incompatible = query(
        "other-engine",
        "fixture-target",
        vec![("fixture-abi", 7)],
        &[],
    )
    .unwrap();
    assert_eq!(
        resolve_compatible(&bytes, &incompatible),
        Err(ResolveError::Incompatible(
            Incompatibility::EngineMismatch {
                expected: EngineId::parse("other-engine").unwrap(),
                found: EngineId::parse("fixture-engine").unwrap(),
            }
        ))
    );
    let error = resolve_compatible(&bytes, &incompatible).unwrap_err();
    assert!(error.to_string().contains("other-engine"));
    let decode_error = resolve_compatible(b"{", &matching).unwrap_err();
    assert!(decode_error.to_string().contains("decode"));
    fn assert_error<E: std::error::Error>() {}
    assert_error::<ResolveError>();
}

#[test]
fn query_errors_order_duplicate_before_unsorted() {
    assert_eq!(
        query(
            "fixture-engine",
            "fixture-target",
            vec![("b", 1), ("a", 1), ("b", 1)],
            &[]
        ),
        Err(QueryError::DuplicateAbi {
            id: AbiId::parse("b").unwrap(),
        })
    );
    assert_eq!(
        query(
            "fixture-engine",
            "fixture-target",
            vec![("a", 1)],
            &["b", "a", "b"]
        ),
        Err(QueryError::DuplicateCapability {
            id: CapabilityId::parse("b").unwrap(),
        })
    );
}
