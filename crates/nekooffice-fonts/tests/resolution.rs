use std::collections::BTreeMap;

use nekooffice_fonts::*;

fn fam(name: &str) -> FontFamilyName {
    FontFamilyName::parse(name).unwrap()
}
fn family(name: &str) -> FontFamily {
    FontFamily {
        name: fam(name),
        variants: vec![FontVariant {
            weight: 400,
            italic: false,
            oblique: false,
            stretch: 5,
            variable: false,
        }],
        monospace: Monospace::Proportional,
        coverage: Coverage::Unverified,
    }
}
fn bundled() -> BundledCatalogState {
    BundledCatalogState::Available(
        validate_bundled(BundledManifest {
            version: 1,
            resources: vec![BundledResource {
                path: "NotoSans.ttf".into(),
                bytes: b"font".to_vec(),
                sha256: "795ea3efa43d0872b63bf0067be97553b46983e4f075097669391e9d15388ecc".into(),
                metadata: family("Bundled Sans"),
            }],
            locale_defaults: BTreeMap::from([("zh-cn".into(), fam("Bundled Sans"))]),
        })
        .unwrap(),
    )
}
fn system() -> SystemResolutionState {
    SystemResolutionState {
        scan: ScanState::Loaded,
        catalog: Some(Catalog::from_system([
            family("System Sans"),
            family("System Mono"),
        ])),
        verifications: BTreeMap::from([
            ("System Sans".into(), VerificationState::Verified),
            ("System Mono".into(), VerificationState::Verified),
            ("Gone".into(), VerificationState::Missing),
        ]),
    }
}
fn pref(source: FontSource, cjk: Option<&str>, ui: Option<&str>) -> FontPreference {
    FontPreference {
        source,
        cjk_family: cjk.map(fam),
        ui: ui.map(fam),
        source_view: None,
        editor_view: None,
    }
}
fn run(
    preference: &FontPreference,
    locale: &str,
    bundled: &BundledCatalogState,
    system: &SystemResolutionState,
) -> FontSnapshot {
    FontSnapshot::assemble(
        FontGeneration::default(),
        FontDiagnosticsRevision::default(),
        &FontResolverInputs {
            preference,
            preference_state: FontPreferenceState::Valid,
            locale,
            bundled,
            system,
            previous: None,
        },
    )
}
fn applied(snapshot: &FontSnapshot, role: FontRole) -> AppliedFont {
    snapshot.role(role).applied.clone()
}

#[test]
fn bundled_matrix_default_explicit_missing_and_unpackaged() {
    let b = bundled();
    let s = SystemResolutionState::default();
    let p = pref(FontSource::Bundled, None, None);
    let snap = run(&p, "zh-CN", &b, &s);
    assert_eq!(
        applied(&snap, FontRole::Ui),
        AppliedFont::Default {
            source: FontSource::Bundled,
            family: fam("Bundled Sans")
        }
    );
    assert_eq!(snap.cjk.kind, FontKind::Default);

    let available = pref(
        FontSource::Bundled,
        Some("Bundled Sans"),
        Some("Bundled Sans"),
    );
    let snap = run(&available, "ja", &b, &s);
    assert_eq!(
        applied(&snap, FontRole::Ui),
        AppliedFont::Selected {
            source: FontSource::Bundled,
            family: fam("Bundled Sans")
        }
    );
    assert_eq!(snap.cjk.kind, FontKind::Selected);

    let missing = pref(FontSource::Bundled, Some("Old CJK"), Some("Old Sans"));
    let snap = run(&missing, "zh-CN", &b, &s);
    assert_eq!(
        applied(&snap, FontRole::Ui),
        AppliedFont::Default {
            source: FontSource::Bundled,
            family: fam("Bundled Sans")
        }
    );
    assert_eq!(snap.role(FontRole::Ui).kind, FontKind::FallbackBundled);
    assert!(snap.notices.iter().any(|n| matches!(n, FontNotice::FallbackBundled { requested, .. } if requested == &fam("Old Sans"))));

    let snap = run(&p, "zh-CN", &BundledCatalogState::NotPackaged, &s);
    assert_eq!(applied(&snap, FontRole::Ui), AppliedFont::PlatformDefault);
    assert!(snap.notices.contains(&FontNotice::BundledNotPackaged));
    assert!(
        snap.system_families.is_empty(),
        "bundled path must not enumerate system fonts"
    );
}

#[test]
fn system_matrix_explicit_verified_missing_falls_back_to_bundled_or_platform() {
    let b = bundled();
    let s = system();
    // Default role and default CJK are PlatformDefault under System.
    let defaults = pref(FontSource::System, None, None);
    let snap = run(&defaults, "zh-CN", &b, &s);
    assert_eq!(applied(&snap, FontRole::Ui), AppliedFont::PlatformDefault);
    assert_eq!(snap.cjk.applied, AppliedFont::PlatformDefault);
    assert!(snap.bundled_families.len() == 1);

    let verified = pref(FontSource::System, Some("System Sans"), Some("System Mono"));
    let snap = run(&verified, "zh-CN", &b, &s);
    assert_eq!(
        applied(&snap, FontRole::Ui),
        AppliedFont::Selected {
            source: FontSource::System,
            family: fam("System Mono")
        }
    );
    assert_eq!(
        snap.cjk.applied,
        AppliedFont::Selected {
            source: FontSource::System,
            family: fam("System Sans")
        }
    );

    // A missing explicit family/cjk falls back to bundled CjkDefault first.
    let missing = pref(FontSource::System, Some("Gone"), Some("Gone"));
    let snap = run(&missing, "zh-CN", &b, &s);
    assert_eq!(
        applied(&snap, FontRole::Ui),
        AppliedFont::Default {
            source: FontSource::Bundled,
            family: fam("Bundled Sans")
        }
    );
    assert_eq!(snap.role(FontRole::Ui).kind, FontKind::FallbackBundled);
    assert_eq!(snap.role(FontRole::Ui).requested, Some(fam("Gone")));
    assert!(
        snap.notices
            .iter()
            .any(|n| matches!(n, FontNotice::FallbackBundled { .. }))
    );

    // Only without bundled resources does system missing use platform fallback.
    let snap = run(&missing, "zh-CN", &BundledCatalogState::NotPackaged, &s);
    assert_eq!(applied(&snap, FontRole::Ui), AppliedFont::PlatformDefault);
    assert_eq!(snap.role(FontRole::Ui).kind, FontKind::FallbackPlatform);
    assert!(
        snap.notices
            .iter()
            .any(|n| matches!(n, FontNotice::FallbackPlatform { .. }))
    );
}

#[test]
fn unloaded_checking_failed_are_not_reported_as_missing() {
    let pending = SystemResolutionState {
        scan: ScanState::Loading,
        catalog: None,
        verifications: BTreeMap::new(),
    };
    let p = pref(FontSource::System, None, Some("Wanted"));
    let snap = run(&p, "zh-CN", &bundled(), &pending);
    assert_eq!(snap.role(FontRole::Ui).kind, FontKind::Pending);
    assert!(!snap.notices.iter().any(|n| matches!(
        n,
        FontNotice::FallbackBundled { .. } | FontNotice::FallbackPlatform { .. }
    )));

    let failed = SystemResolutionState {
        scan: ScanState::Loaded,
        catalog: Some(Catalog::from_system([family("Wanted")])),
        verifications: BTreeMap::from([("Wanted".into(), VerificationState::Failed)]),
    };
    let snap = run(&p, "zh-CN", &bundled(), &failed);
    assert_eq!(snap.role(FontRole::Ui).kind, FontKind::Unverifiable);
    assert!(snap.notices.contains(&FontNotice::VerificationFailed));
    assert!(!snap.notices.iter().any(|n| matches!(
        n,
        FontNotice::FallbackBundled { .. } | FontNotice::FallbackPlatform { .. }
    )));

    let checking = SystemResolutionState {
        scan: ScanState::Loaded,
        catalog: Some(Catalog::from_system([family("Wanted")])),
        verifications: BTreeMap::from([("Wanted".into(), VerificationState::Checking)]),
    };
    let snap = run(&p, "zh-CN", &bundled(), &checking);
    assert_eq!(snap.role(FontRole::Ui).kind, FontKind::Pending);
    assert_eq!(snap.checking_families, vec![fam("Wanted")]);
}

#[test]
fn locale_changes_only_cjk_default_and_editor_follows_default_not_document() {
    let cjk = pref(FontSource::Bundled, None, None);
    let mut locales = BTreeMap::from([("zh-cn".into(), fam("Bundled Sans"))]);
    locales.insert("ja".into(), fam("Bundled JP"));
    let catalog = validate_bundled(BundledManifest {
        version: 1,
        resources: vec![
            BundledResource {
                path: "a.ttf".into(),
                bytes: b"font".to_vec(),
                sha256: "795ea3efa43d0872b63bf0067be97553b46983e4f075097669391e9d15388ecc".into(),
                metadata: family("Bundled Sans"),
            },
            BundledResource {
                path: "b.ttf".into(),
                bytes: b"other".to_vec(),
                sha256: "d9298a10d1b0735837dc4bd85dac641b0f3cef27a47e5d53a54f2f3f5b2fcffa".into(),
                metadata: family("Bundled JP"),
            },
        ],
        locale_defaults: locales,
    })
    .unwrap();
    let b = BundledCatalogState::Available(catalog);
    let zh = run(&cjk, "zh-CN", &b, &SystemResolutionState::default());
    let ja = run(&cjk, "ja", &b, &SystemResolutionState::default());
    assert_eq!(
        zh.cjk.applied,
        AppliedFont::Default {
            source: FontSource::Bundled,
            family: fam("Bundled Sans")
        }
    );
    assert_eq!(
        ja.cjk.applied,
        AppliedFont::Default {
            source: FontSource::Bundled,
            family: fam("Bundled JP")
        }
    );
    assert_eq!(applied(&ja, FontRole::EditorView), ja.cjk.applied);
    assert!(!zh.effective_eq(&ja), "applied default changed");
}

#[test]
fn pending_diagnostics_do_not_advance_effective_generation_equality() {
    let old = run(
        &pref(FontSource::System, None, None),
        "zh-CN",
        &bundled(),
        &SystemResolutionState::default(),
    );
    let pending = FontSnapshot::assemble(
        FontGeneration::default(),
        FontDiagnosticsRevision::default(),
        &FontResolverInputs {
            preference: &pref(FontSource::System, None, Some("Wanted")),
            preference_state: FontPreferenceState::Valid,
            locale: "zh-CN",
            bundled: &bundled(),
            system: &SystemResolutionState {
                scan: ScanState::Loading,
                catalog: None,
                verifications: BTreeMap::new(),
            },
            previous: Some(&old),
        },
    );
    assert!(
        old.effective_eq(&pending),
        "pending checks are diagnostics, not applied changes"
    );
}

#[test]
fn bundled_catalog_rejects_one_bad_digest_path_or_version_atomically() {
    let good = b"font";
    let digest = "795ea3efa43d0872b63bf0067be97553b46983e4f075097669391e9d15388ecc";
    let resource = || BundledResource {
        path: "x.ttf".into(),
        bytes: good.to_vec(),
        sha256: digest.into(),
        metadata: family("X"),
    };
    let base = || BundledManifest {
        version: 1,
        resources: vec![resource()],
        locale_defaults: BTreeMap::new(),
    };
    assert!(validate_bundled(base()).is_ok());
    let mut bad = base();
    bad.resources[0].sha256 = "0".repeat(64);
    assert_eq!(validate_bundled(bad), Err(BundledError::DigestMismatch));
    let mut bad = base();
    bad.resources[0].path = "../x.ttf".into();
    assert_eq!(validate_bundled(bad), Err(BundledError::UnsafePath));
    let mut bad = base();
    bad.version = 2;
    assert_eq!(validate_bundled(bad), Err(BundledError::UnsupportedVersion));
    let mut bad = base();
    bad.locale_defaults.insert("zh".into(), fam("Missing"));
    assert_eq!(
        validate_bundled(bad),
        Err(BundledError::MissingLocaleFamily)
    );
}

#[test]
fn failed_scan_without_catalog_uses_v22_bundled_or_platform_fallback() {
    let failed = SystemResolutionState {
        scan: ScanState::Failed {
            kept_last_verified: false,
        },
        catalog: None,
        verifications: BTreeMap::new(),
    };
    let explicit = pref(FontSource::System, Some("Gone CJK"), Some("Gone UI"));
    let with_bundled = run(&explicit, "zh-CN", &bundled(), &failed);
    assert_eq!(
        applied(&with_bundled, FontRole::Ui),
        AppliedFont::Default {
            source: FontSource::Bundled,
            family: fam("Bundled Sans")
        }
    );
    assert_eq!(
        with_bundled.role(FontRole::Ui).kind,
        FontKind::FallbackBundled
    );
    assert_eq!(
        with_bundled.cjk.applied,
        AppliedFont::Default {
            source: FontSource::Bundled,
            family: fam("Bundled Sans")
        }
    );
    assert!(
        with_bundled
            .notices
            .iter()
            .any(|n| matches!(n, FontNotice::FallbackBundled { .. }))
    );
    assert!(with_bundled.notices.iter().any(|n| matches!(
        n,
        FontNotice::SystemScanFailed {
            kept_last_verified: false
        }
    )));

    let without_bundled = run(
        &explicit,
        "zh-CN",
        &BundledCatalogState::NotPackaged,
        &failed,
    );
    assert_eq!(
        applied(&without_bundled, FontRole::Ui),
        AppliedFont::PlatformDefault
    );
    assert_eq!(
        without_bundled.role(FontRole::Ui).kind,
        FontKind::FallbackPlatform
    );
    assert!(
        without_bundled
            .notices
            .iter()
            .any(|n| matches!(n, FontNotice::FallbackPlatform { .. }))
    );
    assert!(without_bundled.notices.iter().any(|n| matches!(
        n,
        FontNotice::SystemScanFailed {
            kept_last_verified: false
        }
    )));

    let loading = SystemResolutionState {
        scan: ScanState::Loading,
        catalog: None,
        verifications: BTreeMap::new(),
    };
    let pending = run(&explicit, "zh-CN", &bundled(), &loading);
    assert_eq!(pending.role(FontRole::Ui).kind, FontKind::Pending);
    assert_eq!(pending.cjk.kind, FontKind::Pending);
    assert!(!pending.notices.iter().any(|n| matches!(
        n,
        FontNotice::FallbackBundled { .. } | FontNotice::FallbackPlatform { .. }
    )));
}

#[test]
fn pending_b_with_previous_a_keeps_applied_and_generation_until_b_is_verified() {
    let p_a = pref(FontSource::System, None, Some("A"));
    let p_b = pref(FontSource::System, None, Some("B"));
    let mut system = SystemResolutionState {
        scan: ScanState::Loaded,
        catalog: Some(Catalog::from_system([family("A"), family("B")])),
        verifications: BTreeMap::from([("A".into(), VerificationState::Verified)]),
    };
    let a = FontSnapshot::assemble(
        FontGeneration::default().next().unwrap(),
        FontDiagnosticsRevision::default(),
        &FontResolverInputs {
            preference: &p_a,
            preference_state: FontPreferenceState::Valid,
            locale: "zh-CN",
            bundled: &bundled(),
            system: &system,
            previous: None,
        },
    );
    assert_eq!(
        a.role(FontRole::Ui).applied,
        AppliedFont::Selected {
            source: FontSource::System,
            family: fam("A")
        }
    );

    system.verifications = BTreeMap::from([("B".into(), VerificationState::Checking)]);
    let checking = FontSnapshot::assemble(
        a.generation,
        a.diagnostics_revision.next().unwrap(),
        &FontResolverInputs {
            preference: &p_b,
            preference_state: FontPreferenceState::Valid,
            locale: "zh-CN",
            bundled: &bundled(),
            system: &system,
            previous: Some(&a),
        },
    );
    assert_eq!(checking.role(FontRole::Ui).requested, Some(fam("B")));
    assert_eq!(
        checking.role(FontRole::Ui).applied,
        a.role(FontRole::Ui).applied,
        "applied stays A while B is pending"
    );
    assert_eq!(checking.checking_families, vec![fam("B")]);
    assert!(a.effective_eq(&checking));
    assert_eq!(
        checking.generation, a.generation,
        "pending must not advance generation"
    );

    system.verifications = BTreeMap::from([("B".into(), VerificationState::Verified)]);
    let verified = FontSnapshot::assemble(
        a.generation,
        checking.diagnostics_revision.next().unwrap(),
        &FontResolverInputs {
            preference: &p_b,
            preference_state: FontPreferenceState::Valid,
            locale: "zh-CN",
            bundled: &bundled(),
            system: &system,
            previous: Some(&checking),
        },
    );
    assert_eq!(
        verified.role(FontRole::Ui).applied,
        AppliedFont::Selected {
            source: FontSource::System,
            family: fam("B")
        }
    );
    assert!(
        !a.effective_eq(&verified),
        "verified B is a true applied change"
    );
    assert_eq!(
        verified.generation, a.generation,
        "assembly does not assign a generation"
    );
    assert_eq!(
        a.generation.next().unwrap().get(),
        2,
        "service advances once when B is committed"
    );
}
