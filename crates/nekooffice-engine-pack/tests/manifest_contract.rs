use nekooffice_engine_pack::{
    AbiContract, AbiId, AbiVersion, BuildId, BuildTime, CapabilityId, EngineId, EnginePackManifest,
    MAX_ABI_CONTRACTS, MAX_BUILD_ID_BYTES, MAX_CAPABILITIES, MAX_MANIFEST_BYTES, MAX_PATCHES,
    MAX_RESOURCE_PATH_BYTES, MAX_RESOURCES, MAX_STABLE_ID_BYTES, MAX_VERSION_BYTES, ManifestBytes,
    ManifestBytesError, ManifestError, ManifestParts, PatchId, ResourceEntry, ResourceId,
    ResourceKind, ResourcePath, Sha256Digest, SourceCommit, TargetId, VersionToken,
};

const DIGEST_HEX: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const COMMIT_HEX: &str = "0123456789abcdef0123456789abcdef01234567";

fn digest() -> Sha256Digest {
    Sha256Digest::parse(DIGEST_HEX).unwrap()
}

fn engine() -> EngineId {
    EngineId::parse("fixture-engine").unwrap()
}

fn version() -> VersionToken {
    VersionToken::parse("7.0.0-fixture").unwrap()
}

fn build_id() -> BuildId {
    BuildId::parse("fixture-build-7").unwrap()
}

fn source_commit() -> SourceCommit {
    SourceCommit::parse(COMMIT_HEX).unwrap()
}

fn build_time() -> BuildTime {
    BuildTime::parse("2026-01-02T03:04:05Z").unwrap()
}

fn target() -> TargetId {
    TargetId::parse("fixture-target").unwrap()
}

fn patch(id: &str) -> PatchId {
    PatchId::parse(id).unwrap()
}

fn capability(id: &str) -> CapabilityId {
    CapabilityId::parse(id).unwrap()
}

fn abi(id: &str) -> AbiContract {
    AbiContract::new(AbiId::parse(id).unwrap(), AbiVersion::new(7).unwrap())
}

fn resource(id: &str, path: &str) -> ResourceEntry {
    ResourceEntry::new(
        ResourceId::parse(id).unwrap(),
        ResourceKind::Data,
        ResourcePath::parse(path).unwrap(),
        1234,
        digest(),
    )
}

fn parts_with(
    patches: Vec<PatchId>,
    abi: Vec<AbiContract>,
    capabilities: Vec<CapabilityId>,
    resources: Vec<ResourceEntry>,
) -> ManifestParts {
    ManifestParts::new(
        engine(),
        version(),
        build_id(),
        source_commit(),
        build_time(),
        patches,
        target(),
        abi,
        capabilities,
        resources,
    )
}

fn base_parts() -> ManifestParts {
    parts_with(
        vec![patch("fixture-patch-1")],
        vec![abi("fixture-abi")],
        vec![capability("fixture.capability")],
        vec![resource("fixture-file", "share/nekooffice/café.txt")],
    )
}

fn base_manifest() -> EnginePackManifest {
    EnginePackManifest::new(base_parts()).expect("base manifest is valid")
}

fn numbered_resources(count: usize, long_path: bool) -> Vec<ResourceEntry> {
    (0..count)
        .map(|i| {
            let path = if long_path {
                format!("p{i:04}/{}/{}", "a".repeat(250), "b".repeat(255))
            } else {
                format!("f{i:04}")
            };
            ResourceEntry::new(
                ResourceId::parse(&format!("r{i:04}")).unwrap(),
                ResourceKind::Data,
                ResourcePath::parse(&path).unwrap(),
                1,
                digest(),
            )
        })
        .collect()
}

#[test]
fn stable_id_boundaries_and_error_variants() {
    for valid in [
        "a",
        "0",
        "fixture-engine",
        "a.b_c-d",
        "a_b",
        &"a".repeat(MAX_STABLE_ID_BYTES),
    ] {
        assert!(EngineId::parse(valid).is_ok(), "valid {valid}");
    }
    for invalid in [
        "",
        "A",
        "aB",
        "a b",
        "a/b",
        "a:b",
        ".a",
        "a.",
        "-a",
        "a-",
        "_a",
        "a_",
        "a..b",
        "a--b",
        "a.-b",
        "é",
        "a\nb",
        &"a".repeat(MAX_STABLE_ID_BYTES + 1),
    ] {
        assert_eq!(
            EngineId::parse(invalid),
            Err(ManifestError::InvalidEngineId),
            "invalid {invalid:?}"
        );
    }
    assert_eq!(TargetId::parse("Bad"), Err(ManifestError::InvalidTargetId));
    assert_eq!(AbiId::parse("Bad"), Err(ManifestError::InvalidAbiId));
    assert_eq!(
        CapabilityId::parse("Bad"),
        Err(ManifestError::InvalidCapabilityId)
    );
    assert_eq!(PatchId::parse("Bad"), Err(ManifestError::InvalidPatchId));
    assert_eq!(
        ResourceId::parse("Bad"),
        Err(ManifestError::InvalidResourceId)
    );
    assert_eq!(
        TargetId::parse(&"t".repeat(MAX_STABLE_ID_BYTES + 1)),
        Err(ManifestError::InvalidTargetId)
    );
    assert_eq!(ResourceId::parse("r.1").unwrap().as_str(), "r.1");
}

#[test]
fn token_source_commit_build_time_and_abi_version_boundaries() {
    for valid in [
        "7.0.0-fixture",
        "A",
        "0",
        "a._+:-b",
        &"v".repeat(MAX_VERSION_BYTES),
    ] {
        assert!(VersionToken::parse(valid).is_ok(), "valid {valid}");
    }
    for invalid in [
        "",
        "has space",
        "a/b",
        "a@b",
        "é",
        &"v".repeat(MAX_VERSION_BYTES + 1),
    ] {
        assert_eq!(
            VersionToken::parse(invalid),
            Err(ManifestError::InvalidVersionToken),
            "invalid {invalid:?}"
        );
    }
    assert!(BuildId::parse(&"b".repeat(MAX_BUILD_ID_BYTES)).is_ok());
    for invalid in ["", "has space", "a/b", &"b".repeat(MAX_BUILD_ID_BYTES + 1)] {
        assert_eq!(
            BuildId::parse(invalid),
            Err(ManifestError::InvalidBuildId),
            "invalid {invalid:?}"
        );
    }

    assert!(SourceCommit::parse(COMMIT_HEX).is_ok());
    assert!(SourceCommit::parse(&"a".repeat(64)).is_ok());
    for invalid in [
        "",
        "a".repeat(39).as_str(),
        "a".repeat(41).as_str(),
        "a".repeat(63).as_str(),
        "a".repeat(65).as_str(),
        "A".repeat(40).as_str(),
        "g".repeat(40).as_str(),
    ] {
        assert_eq!(
            SourceCommit::parse(invalid),
            Err(ManifestError::InvalidSourceCommit),
            "invalid {invalid:?}"
        );
    }

    for valid in [
        "2026-01-02T03:04:05Z",
        "2024-02-29T23:59:59Z",
        "2000-02-29T00:00:00Z",
        "2026-12-31T00:00:00Z",
    ] {
        assert!(BuildTime::parse(valid).is_ok(), "valid {valid}");
    }
    for invalid in [
        "",
        "2026-01-02T03:04:05",
        "2026-01-02t03:04:05z",
        "2026-01-02 03:04:05Z",
        "2026-00-02T03:04:05Z",
        "2026-13-02T03:04:05Z",
        "2026-01-00T03:04:05Z",
        "2026-01-32T03:04:05Z",
        "2026-04-31T00:00:00Z",
        "2025-02-29T00:00:00Z",
        "2026-01-02T24:00:00Z",
        "2026-01-02T03:60:00Z",
        "2026-01-02T03:04:60Z",
        "2026-01-02T03:04:05ZZ",
        "2026-1-02T03:04:05Z",
        "+026-01-02T03:04:05Z",
        "2026-01-02T03:04:05.0Z",
    ] {
        assert_eq!(
            BuildTime::parse(invalid),
            Err(ManifestError::InvalidBuildTime),
            "invalid {invalid}"
        );
    }

    assert_eq!(AbiVersion::new(0), Err(ManifestError::ZeroAbiVersion));
    assert_eq!(AbiVersion::new(1).unwrap().value(), 1);
    assert_eq!(AbiVersion::new(u32::MAX).unwrap().value(), u32::MAX);
    assert_eq!(AbiVersion::new(7).unwrap().to_string(), "7");
}

#[test]
fn sha256_digest_parse_and_format() {
    let parsed = Sha256Digest::parse(DIGEST_HEX).unwrap();
    assert_eq!(parsed.to_hex(), DIGEST_HEX);
    assert_eq!(parsed.to_string(), DIGEST_HEX);
    assert_eq!(parsed.as_bytes().len(), 32);

    let mut bytes = [0u8; 32];
    bytes[0] = 0x00;
    bytes[1] = 0x0f;
    bytes[31] = 0xff;
    let digest = Sha256Digest::from_bytes(bytes);
    assert_eq!(digest.as_bytes(), &bytes);
    assert_eq!(digest.to_hex(), format!("000f{}ff", "0".repeat(58)));
    for invalid in [
        "",
        "0".repeat(63).as_str(),
        "0".repeat(65).as_str(),
        "AB".repeat(32).as_str(),
        format!("{}g", "0".repeat(63)).as_str(),
        " 000000000000000000000000000000000000000000000000000000000000000",
    ] {
        assert_eq!(
            Sha256Digest::parse(invalid),
            Err(ManifestError::InvalidResourceDigest),
            "invalid {invalid:?}"
        );
    }
}

#[test]
fn resource_path_lexical_rules() {
    for valid in [
        "file",
        "share/nekooffice/café.txt",
        ".git/config",
        "a..b/c",
        "CONsole.txt",
        "com0",
        "lpt10.txt",
        &format!("{}/{}/{}", "a".repeat(255), "b".repeat(254), "c"),
    ] {
        assert!(ResourcePath::parse(valid).is_ok(), "valid {valid:?}");
    }
    assert_eq!(
        format!("{}/{}/{}", "a".repeat(255), "b".repeat(254), "c").len(),
        MAX_RESOURCE_PATH_BYTES
    );
    let mut invalid = vec![
        "".to_owned(),
        "/".to_owned(),
        "/a".to_owned(),
        "a/".to_owned(),
        "a//b".to_owned(),
        ".".to_owned(),
        "..".to_owned(),
        "a/./b".to_owned(),
        "a/../b".to_owned(),
        "a\\b".to_owned(),
        "a:b".to_owned(),
        "a*b".to_owned(),
        "a?b".to_owned(),
        "a\"b".to_owned(),
        "a<b".to_owned(),
        "a>b".to_owned(),
        "a|b".to_owned(),
        "a\tb".to_owned(),
        "a\nb".to_owned(),
        "a\0b".to_owned(),
        "a\u{7f}b".to_owned(),
        "a\u{85}b".to_owned(),
        "a./b".to_owned(),
        "a /b".to_owned(),
        "a./".to_owned(),
        "CON".to_owned(),
        "con.txt".to_owned(),
        "AUX".to_owned(),
        "nul".to_owned(),
        "NUL.tar.gz".to_owned(),
        "COM1".to_owned(),
        "com9.log".to_owned(),
        "LPT1".to_owned(),
        "lpt9.txt".to_owned(),
        "dir/CON.txt".to_owned(),
        "a".repeat(256),
        format!("{}/{}/{}", "a".repeat(255), "b".repeat(255), "c"),
        "a".repeat(MAX_RESOURCE_PATH_BYTES + 1),
    ];
    invalid.push(format!("a/{}", "b".repeat(256)));
    for path in invalid {
        assert_eq!(
            ResourcePath::parse(&path),
            Err(ManifestError::InvalidResourcePath),
            "invalid {path:?}"
        );
    }
}

#[test]
fn resource_kind_and_contract_getters() {
    for (text, kind) in [
        ("worker", ResourceKind::Worker),
        ("library", ResourceKind::Library),
        ("data", ResourceKind::Data),
        ("font", ResourceKind::Font),
        ("runtime", ResourceKind::Runtime),
        ("notice", ResourceKind::Notice),
    ] {
        assert_eq!(ResourceKind::parse(text), Ok(kind));
        assert_eq!(kind.as_str(), text);
        assert_eq!(kind.to_string(), text);
    }
    for invalid in ["", "Worker", "bin", "data "] {
        assert_eq!(
            ResourceKind::parse(invalid),
            Err(ManifestError::InvalidResourceKind)
        );
    }

    let contract = abi("fixture-abi");
    assert_eq!(contract.id().as_str(), "fixture-abi");
    assert_eq!(contract.version().value(), 7);

    let entry = ResourceEntry::new(
        ResourceId::parse("fixture-file").unwrap(),
        ResourceKind::Notice,
        ResourcePath::parse("notice/LICENSE.txt").unwrap(),
        99,
        digest(),
    );
    assert_eq!(entry.id().as_str(), "fixture-file");
    assert_eq!(entry.kind(), ResourceKind::Notice);
    assert_eq!(entry.path().as_str(), "notice/LICENSE.txt");
    assert_eq!(entry.size(), 99);
    assert_eq!(entry.sha256(), &digest());
}

#[test]
fn manifest_parts_is_a_draft_with_readonly_getters() {
    let draft = parts_with(
        vec![patch("p-b"), patch("p-a")],
        vec![abi("fixture-abi")],
        vec![capability("fixture.capability")],
        vec![resource("fixture-file", "share/nekooffice/café.txt")],
    );
    assert_eq!(draft.engine(), &engine());
    assert_eq!(draft.version(), &version());
    assert_eq!(draft.build_id(), &build_id());
    assert_eq!(draft.source_commit(), &source_commit());
    assert_eq!(draft.build_time(), &build_time());
    assert_eq!(draft.patches().len(), 2);
    assert_eq!(draft.target(), &target());
    assert_eq!(draft.abi(), &[abi("fixture-abi")]);
    assert_eq!(draft.capabilities(), &[capability("fixture.capability")]);
    assert_eq!(draft.resources().len(), 1);

    assert_eq!(
        EnginePackManifest::new(draft.clone()),
        Err(ManifestError::UnsortedPatch {
            previous: patch("p-b"),
            next: patch("p-a"),
        })
    );
    assert_eq!(
        draft,
        parts_with(
            vec![patch("p-b"), patch("p-a")],
            vec![abi("fixture-abi")],
            vec![capability("fixture.capability")],
            vec![resource("fixture-file", "share/nekooffice/café.txt")],
        )
    );
}

#[test]
fn patch_limits_duplicates_and_ordering() {
    let base = base_manifest();
    assert_eq!(base.patches().len(), 1);
    let empty = parts_with(
        vec![],
        vec![abi("fixture-abi")],
        vec![],
        vec![resource("r1", "f1")],
    );
    assert!(EnginePackManifest::new(empty).is_ok());

    let max_patches: Vec<PatchId> = (0..MAX_PATCHES)
        .map(|i| patch(&format!("p{i:03}")))
        .collect();
    assert!(
        EnginePackManifest::new(parts_with(
            max_patches,
            vec![abi("fixture-abi")],
            vec![],
            vec![resource("r1", "f1")],
        ))
        .is_ok()
    );

    let too_many: Vec<PatchId> = (0..MAX_PATCHES + 1)
        .map(|i| patch(&format!("p{i:03}")))
        .collect();
    assert_eq!(
        EnginePackManifest::new(parts_with(
            too_many,
            vec![abi("fixture-abi")],
            vec![],
            vec![resource("r1", "f1")],
        )),
        Err(ManifestError::TooManyPatches {
            actual: MAX_PATCHES + 1,
            limit: MAX_PATCHES,
        })
    );
    assert_eq!(
        EnginePackManifest::new(parts_with(
            vec![patch("p-a"), patch("p-a")],
            vec![abi("fixture-abi")],
            vec![],
            vec![resource("r1", "f1")],
        )),
        Err(ManifestError::DuplicatePatch { id: patch("p-a") })
    );
    assert_eq!(
        EnginePackManifest::new(parts_with(
            vec![patch("p-b"), patch("p-a")],
            vec![abi("fixture-abi")],
            vec![],
            vec![resource("r1", "f1")],
        )),
        Err(ManifestError::UnsortedPatch {
            previous: patch("p-b"),
            next: patch("p-a"),
        })
    );
}

#[test]
fn abi_contract_limits_duplicates_and_ordering() {
    assert_eq!(
        EnginePackManifest::new(parts_with(
            vec![],
            vec![],
            vec![],
            vec![resource("r1", "f1")]
        )),
        Err(ManifestError::NoAbiContract)
    );
    let max_abi: Vec<AbiContract> = (0..MAX_ABI_CONTRACTS)
        .map(|i| abi(&format!("a{i:02}")))
        .collect();
    assert!(
        EnginePackManifest::new(parts_with(
            vec![],
            max_abi,
            vec![],
            vec![resource("r1", "f1")],
        ))
        .is_ok()
    );
    let too_many: Vec<AbiContract> = (0..MAX_ABI_CONTRACTS + 1)
        .map(|i| abi(&format!("a{i:02}")))
        .collect();
    assert_eq!(
        EnginePackManifest::new(parts_with(
            vec![],
            too_many,
            vec![],
            vec![resource("r1", "f1")],
        )),
        Err(ManifestError::TooManyAbiContracts {
            actual: MAX_ABI_CONTRACTS + 1,
            limit: MAX_ABI_CONTRACTS,
        })
    );
    assert_eq!(
        EnginePackManifest::new(parts_with(
            vec![],
            vec![abi("a"), abi("a")],
            vec![],
            vec![resource("r1", "f1")],
        )),
        Err(ManifestError::DuplicateAbi {
            id: AbiId::parse("a").unwrap(),
        })
    );
    assert_eq!(
        EnginePackManifest::new(parts_with(
            vec![],
            vec![abi("b"), abi("a")],
            vec![],
            vec![resource("r1", "f1")],
        )),
        Err(ManifestError::UnsortedAbi {
            previous: AbiId::parse("b").unwrap(),
            next: AbiId::parse("a").unwrap(),
        })
    );
}

#[test]
fn capability_limits_duplicates_and_ordering() {
    let max_caps: Vec<CapabilityId> = (0..MAX_CAPABILITIES)
        .map(|i| capability(&format!("c{i:02}")))
        .collect();
    let base_abi = || vec![abi("fixture-abi")];
    assert!(
        EnginePackManifest::new(parts_with(
            vec![],
            base_abi(),
            max_caps,
            vec![resource("r1", "f1")],
        ))
        .is_ok()
    );
    let too_many: Vec<CapabilityId> = (0..MAX_CAPABILITIES + 1)
        .map(|i| capability(&format!("c{i:03}")))
        .collect();
    assert_eq!(
        EnginePackManifest::new(parts_with(
            vec![],
            base_abi(),
            too_many,
            vec![resource("r1", "f1")],
        )),
        Err(ManifestError::TooManyCapabilities {
            actual: MAX_CAPABILITIES + 1,
            limit: MAX_CAPABILITIES,
        })
    );
    assert_eq!(
        EnginePackManifest::new(parts_with(
            vec![],
            base_abi(),
            vec![capability("c"), capability("c")],
            vec![resource("r1", "f1")],
        )),
        Err(ManifestError::DuplicateCapability {
            id: capability("c"),
        })
    );
    assert_eq!(
        EnginePackManifest::new(parts_with(
            vec![],
            base_abi(),
            vec![capability("z"), capability("a")],
            vec![resource("r1", "f1")],
        )),
        Err(ManifestError::UnsortedCapability {
            previous: capability("z"),
            next: capability("a"),
        })
    );
}

#[test]
fn resource_limits_duplicates_ordering_and_large_encoding() {
    assert_eq!(
        EnginePackManifest::new(parts_with(vec![], vec![abi("fixture-abi")], vec![], vec![],)),
        Err(ManifestError::NoResource)
    );
    assert_eq!(
        EnginePackManifest::new(parts_with(
            vec![],
            vec![abi("fixture-abi")],
            vec![],
            numbered_resources(MAX_RESOURCES + 1, false),
        )),
        Err(ManifestError::TooManyResources {
            actual: MAX_RESOURCES + 1,
            limit: MAX_RESOURCES,
        })
    );
    assert_eq!(
        EnginePackManifest::new(parts_with(
            vec![],
            vec![abi("fixture-abi")],
            vec![],
            vec![resource("r1", "a"), resource("r1", "b")],
        )),
        Err(ManifestError::DuplicateResourceId {
            id: ResourceId::parse("r1").unwrap(),
        })
    );
    assert_eq!(
        EnginePackManifest::new(parts_with(
            vec![],
            vec![abi("fixture-abi")],
            vec![],
            vec![resource("r1", "same"), resource("r2", "same")],
        )),
        Err(ManifestError::DuplicateResourcePath {
            path: ResourcePath::parse("same").unwrap(),
        })
    );
    assert_eq!(
        EnginePackManifest::new(parts_with(
            vec![],
            vec![abi("fixture-abi")],
            vec![],
            vec![resource("r2", "a"), resource("r1", "b")],
        )),
        Err(ManifestError::UnsortedResources {
            previous: ResourceId::parse("r2").unwrap(),
            next: ResourceId::parse("r1").unwrap(),
        })
    );

    let short = EnginePackManifest::new(parts_with(
        vec![],
        vec![abi("fixture-abi")],
        vec![],
        numbered_resources(MAX_RESOURCES, false),
    ))
    .expect("4096 short resources are accepted");
    let encoded = short.encode_canonical();
    assert!(encoded.len() <= MAX_MANIFEST_BYTES);
    assert_eq!(EnginePackManifest::decode(&encoded).unwrap(), short);

    let long = EnginePackManifest::new(parts_with(
        vec![],
        vec![abi("fixture-abi")],
        vec![],
        numbered_resources(MAX_RESOURCES, true),
    ))
    .unwrap_err();
    match long {
        ManifestError::TooLargeEncoding { encoded_len, limit } => {
            assert!(encoded_len > limit);
            assert_eq!(limit, MAX_MANIFEST_BYTES);
        }
        other => panic!("unexpected error {other:?}"),
    }
}

#[test]
fn manifest_roundtrip_determinism_and_decode_byte_boundaries() {
    let manifest = base_manifest();
    let encoded = manifest.encode_canonical();
    assert_eq!(manifest.encode_canonical(), encoded);
    assert!(encoded.len() <= MAX_MANIFEST_BYTES);
    assert_eq!(EnginePackManifest::decode(&encoded).unwrap(), manifest);
    assert_eq!(
        EnginePackManifest::decode(&encoded)
            .unwrap()
            .schema_version(),
        1
    );

    let min_ok = MAX_MANIFEST_BYTES - 1 - encoded.len();
    let mut at_minus_one = vec![b' '; min_ok];
    at_minus_one.extend_from_slice(&encoded);
    assert_eq!(at_minus_one.len(), MAX_MANIFEST_BYTES - 1);
    assert!(EnginePackManifest::decode(&at_minus_one).is_ok());

    let mut at_limit = vec![b' '; MAX_MANIFEST_BYTES - encoded.len()];
    at_limit.extend_from_slice(&encoded);
    assert_eq!(at_limit.len(), MAX_MANIFEST_BYTES);
    assert!(EnginePackManifest::decode(&at_limit).is_ok());

    let mut over_limit = vec![b' '; MAX_MANIFEST_BYTES - encoded.len() + 1];
    over_limit.extend_from_slice(&encoded);
    assert_eq!(over_limit.len(), MAX_MANIFEST_BYTES + 1);
    assert_eq!(
        EnginePackManifest::decode(&over_limit),
        Err(nekooffice_engine_pack::ManifestDecodeError::TooLarge {
            actual: MAX_MANIFEST_BYTES + 1,
            limit: MAX_MANIFEST_BYTES,
        })
    );
}

#[test]
fn manifest_bytes_boundaries_and_display() {
    let empty = ManifestBytes::new(vec![]).unwrap();
    assert!(empty.is_empty());
    assert_eq!(empty.len(), 0);
    assert!(empty.as_bytes().is_empty());

    let exact = ManifestBytes::new(vec![7u8; MAX_MANIFEST_BYTES]).unwrap();
    assert_eq!(exact.len(), MAX_MANIFEST_BYTES);
    assert!(!exact.is_empty());
    assert_eq!(exact.as_bytes().len(), MAX_MANIFEST_BYTES);

    let error = ManifestBytes::new(vec![0u8; MAX_MANIFEST_BYTES + 1]).unwrap_err();
    assert_eq!(
        error,
        ManifestBytesError::TooLarge {
            actual: MAX_MANIFEST_BYTES + 1,
            limit: MAX_MANIFEST_BYTES,
        }
    );
    let text = error.to_string();
    assert!(text.contains(&(MAX_MANIFEST_BYTES + 1).to_string()));
    assert!(text.contains(&MAX_MANIFEST_BYTES.to_string()));
    fn assert_error<E: std::error::Error>() {}
    assert_error::<ManifestBytesError>();
    assert_error::<ManifestError>();
    assert_error::<nekooffice_engine_pack::ManifestDecodeError>();
    assert!(!ManifestError::InvalidResourcePath.to_string().is_empty());
    assert!(!ManifestError::InvalidEngineId.to_string().is_empty());
}
