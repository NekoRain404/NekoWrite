//! Pure resolution matrix kept separate from snapshot identity/diagnostics.

use crate::catalog::Catalog;
use crate::model::{AppliedFont, FontFamilyName, FontRole, FontSource};
use crate::snapshot::{
    CjkResolution, FontKind, FontNotice, FontResolverInputs, FontRoleResolution, FontSnapshot,
    ScanState, VerificationState,
};

pub(super) fn resolve(
    inputs: &FontResolverInputs<'_>,
    bundled: Option<&Catalog>,
    notices: &mut Vec<FontNotice>,
) -> (CjkResolution, [FontRoleResolution; 3]) {
    let cjk = resolve_cjk(inputs, bundled, notices);
    let roles = [
        resolve_role(FontRole::Ui, inputs, &cjk, bundled, notices),
        resolve_role(FontRole::SourceView, inputs, &cjk, bundled, notices),
        resolve_role(FontRole::EditorView, inputs, &cjk, bundled, notices),
    ];
    (cjk, roles)
}

fn bundled_default(bundled: Option<&Catalog>, locale: &str) -> Option<FontFamilyName> {
    bundled
        .and_then(|catalog| catalog.locale_default(locale))
        .cloned()
}

fn fallback(
    requested: FontFamilyName,
    bundled: Option<&Catalog>,
    locale: &str,
    notices: &mut Vec<FontNotice>,
) -> (AppliedFont, FontKind) {
    if let Some(fallback) = bundled_default(bundled, locale) {
        notices.push(FontNotice::FallbackBundled {
            requested: requested.clone(),
            fallback: fallback.clone(),
        });
        (
            AppliedFont::Default {
                source: FontSource::Bundled,
                family: fallback,
            },
            FontKind::FallbackBundled,
        )
    } else {
        notices.push(FontNotice::FallbackPlatform { requested });
        (AppliedFont::PlatformDefault, FontKind::FallbackPlatform)
    }
}

fn system_verification(
    inputs: &FontResolverInputs<'_>,
    family: &FontFamilyName,
) -> Option<VerificationState> {
    let scan = inputs.system.scan;
    let Some(catalog) = inputs.system.catalog.as_ref() else {
        return matches!(scan, ScanState::Unloaded | ScanState::Loading)
            .then_some(VerificationState::Checking);
    };
    if !catalog.contains(family) {
        return Some(VerificationState::Missing);
    }
    match inputs.system.verifications.get(family.as_str()).copied() {
        Some(state) => Some(state),
        // A failed refresh can only keep already verified faces. A family
        // without a verification record is unavailable, not still checking.
        None if matches!(scan, ScanState::Failed { .. }) => None,
        None => Some(VerificationState::Checking),
    }
}

fn failed_scan(inputs: &FontResolverInputs<'_>) -> bool {
    matches!(inputs.system.scan, ScanState::Failed { .. })
}

fn resolve_cjk(
    inputs: &FontResolverInputs<'_>,
    bundled: Option<&Catalog>,
    notices: &mut Vec<FontNotice>,
) -> CjkResolution {
    let requested = inputs.preference.cjk_family.clone();
    match inputs.preference.source {
        FontSource::Bundled => {
            if let Some(family) = &requested {
                if bundled.is_some_and(|catalog| catalog.contains(family)) {
                    return CjkResolution {
                        requested: requested.clone(),
                        applied: AppliedFont::Selected {
                            source: FontSource::Bundled,
                            family: family.clone(),
                        },
                        kind: FontKind::Selected,
                    };
                }
                let (applied, kind) = fallback(family.clone(), bundled, inputs.locale, notices);
                return CjkResolution {
                    requested: requested.clone(),
                    applied,
                    kind,
                };
            }
            if let Some(family) = bundled_default(bundled, inputs.locale) {
                CjkResolution {
                    requested: None,
                    applied: AppliedFont::Default {
                        source: FontSource::Bundled,
                        family,
                    },
                    kind: FontKind::Default,
                }
            } else {
                CjkResolution {
                    requested: None,
                    applied: AppliedFont::PlatformDefault,
                    kind: FontKind::PlatformDefault,
                }
            }
        }
        FontSource::System => {
            let Some(family) = &requested else {
                return CjkResolution {
                    requested: None,
                    applied: AppliedFont::PlatformDefault,
                    kind: FontKind::PlatformDefault,
                };
            };
            match system_verification(inputs, family) {
                Some(VerificationState::Verified) => CjkResolution {
                    requested: requested.clone(),
                    applied: AppliedFont::Selected {
                        source: FontSource::System,
                        family: family.clone(),
                    },
                    kind: FontKind::Selected,
                },
                Some(VerificationState::Missing) => {
                    let (applied, kind) = fallback(family.clone(), bundled, inputs.locale, notices);
                    CjkResolution {
                        requested: requested.clone(),
                        applied,
                        kind,
                    }
                }
                Some(VerificationState::Failed) if failed_scan(inputs) => {
                    // Verification records are cleared when a refresh fails;
                    // an unverified family obeys the v2.2 unreadable fallback.
                    let (applied, kind) = fallback(family.clone(), bundled, inputs.locale, notices);
                    CjkResolution {
                        requested: requested.clone(),
                        applied,
                        kind,
                    }
                }
                Some(VerificationState::Failed) => {
                    notices.push(FontNotice::VerificationFailed);
                    previous_cjk(inputs.previous, family).unwrap_or(CjkResolution {
                        requested: requested.clone(),
                        applied: AppliedFont::PlatformDefault,
                        kind: FontKind::Unverifiable,
                    })
                }
                Some(VerificationState::Checking) | None => previous_cjk(inputs.previous, family)
                    .unwrap_or_else(|| {
                        if failed_scan(inputs) {
                            let (applied, kind) =
                                fallback(family.clone(), bundled, inputs.locale, notices);
                            CjkResolution {
                                requested: requested.clone(),
                                applied,
                                kind,
                            }
                        } else {
                            CjkResolution {
                                requested: requested.clone(),
                                applied: AppliedFont::PlatformDefault,
                                kind: FontKind::Pending,
                            }
                        }
                    }),
            }
        }
    }
}

fn resolve_role(
    role: FontRole,
    inputs: &FontResolverInputs<'_>,
    cjk: &CjkResolution,
    bundled: Option<&Catalog>,
    notices: &mut Vec<FontNotice>,
) -> FontRoleResolution {
    let requested = inputs.preference.family(role).cloned();
    let Some(family) = &requested else {
        return follow_cjk(cjk);
    };
    match inputs.preference.source {
        FontSource::Bundled => {
            if bundled.is_some_and(|catalog| catalog.contains(family)) {
                FontRoleResolution {
                    requested: requested.clone(),
                    applied: AppliedFont::Selected {
                        source: FontSource::Bundled,
                        family: family.clone(),
                    },
                    kind: FontKind::Selected,
                }
            } else {
                let (applied, kind) = fallback(family.clone(), bundled, inputs.locale, notices);
                FontRoleResolution {
                    requested: requested.clone(),
                    applied,
                    kind,
                }
            }
        }
        FontSource::System => match system_verification(inputs, family) {
            Some(VerificationState::Verified) => FontRoleResolution {
                requested: requested.clone(),
                applied: AppliedFont::Selected {
                    source: FontSource::System,
                    family: family.clone(),
                },
                kind: FontKind::Selected,
            },
            Some(VerificationState::Missing) => {
                let (applied, kind) = fallback(family.clone(), bundled, inputs.locale, notices);
                FontRoleResolution {
                    requested: requested.clone(),
                    applied,
                    kind,
                }
            }
            Some(VerificationState::Failed) if failed_scan(inputs) => {
                let (applied, kind) = fallback(family.clone(), bundled, inputs.locale, notices);
                FontRoleResolution {
                    requested: requested.clone(),
                    applied,
                    kind,
                }
            }
            Some(VerificationState::Failed) => {
                notices.push(FontNotice::VerificationFailed);
                previous_role(inputs.previous, role, family).unwrap_or(FontRoleResolution {
                    requested: requested.clone(),
                    applied: AppliedFont::PlatformDefault,
                    kind: FontKind::Unverifiable,
                })
            }
            Some(VerificationState::Checking) | None => {
                previous_role(inputs.previous, role, family).unwrap_or_else(|| {
                    if failed_scan(inputs) {
                        let (applied, kind) =
                            fallback(family.clone(), bundled, inputs.locale, notices);
                        FontRoleResolution {
                            requested: requested.clone(),
                            applied,
                            kind,
                        }
                    } else {
                        FontRoleResolution {
                            requested: requested.clone(),
                            applied: AppliedFont::PlatformDefault,
                            kind: FontKind::Pending,
                        }
                    }
                })
            }
        },
    }
}

fn committed_kind(kind: FontKind) -> Option<FontKind> {
    match kind {
        FontKind::Selected => Some(FontKind::Selected),
        FontKind::Default | FontKind::FallbackBundled => Some(FontKind::Default),
        FontKind::FallbackPlatform | FontKind::PlatformDefault => Some(FontKind::PlatformDefault),
        FontKind::Pending | FontKind::Unverifiable => None,
    }
}

fn previous_cjk(
    previous: Option<&FontSnapshot>,
    requested: &FontFamilyName,
) -> Option<CjkResolution> {
    let previous = previous?;
    Some(CjkResolution {
        requested: Some(requested.clone()),
        applied: previous.cjk.applied.clone(),
        kind: committed_kind(previous.cjk.kind)?,
    })
}

fn previous_role(
    previous: Option<&FontSnapshot>,
    role: FontRole,
    requested: &FontFamilyName,
) -> Option<FontRoleResolution> {
    let previous = previous?;
    let resolved = previous.role(role);
    Some(FontRoleResolution {
        requested: Some(requested.clone()),
        applied: resolved.applied.clone(),
        kind: committed_kind(resolved.kind)?,
    })
}

fn follow_cjk(cjk: &CjkResolution) -> FontRoleResolution {
    let kind = match cjk.kind {
        FontKind::Selected
        | FontKind::Default
        | FontKind::FallbackBundled
        | FontKind::FallbackPlatform => FontKind::Default,
        FontKind::PlatformDefault => FontKind::PlatformDefault,
        FontKind::Pending => FontKind::Pending,
        FontKind::Unverifiable => FontKind::Unverifiable,
    };
    FontRoleResolution {
        requested: None,
        applied: match &cjk.applied {
            AppliedFont::Selected { source, family } | AppliedFont::Default { source, family } => {
                AppliedFont::Default {
                    source: *source,
                    family: family.clone(),
                }
            }
            AppliedFont::PlatformDefault => AppliedFont::PlatformDefault,
        },
        kind,
    }
}
