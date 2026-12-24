//! Bounded scan/verify workers and panic/cancel settlement, split from the
//! runtime state machine to keep both files below the review threshold.

use super::*;

impl FontService {
    pub(super) fn trigger_scan(&self) {
        let setup = self.runtime.with(|runtime| {
            if runtime.disposed || runtime.preference.source != FontSource::System {
                return None;
            }
            runtime.scan_ticket = runtime.scan_ticket.wrapping_add(1);
            runtime.verify_ticket = runtime.verify_ticket.wrapping_add(1);
            let old_scan = runtime.scan_cancel.take();
            let old_verify = runtime.verify_cancel.take();
            runtime.system.scan = ScanState::Loading;
            let cancel = CancelFlag::new();
            runtime.scan_cancel = Some(cancel.clone());
            Some((
                runtime.port.clone(),
                runtime.scan_ticket,
                cancel,
                old_scan,
                old_verify,
            ))
        });
        let Some((port, ticket, cancel, old_scan, old_verify)) = setup else {
            return;
        };
        cancel_pair((old_scan, old_verify));
        self.publish();
        let service = *self;
        let worker_cancel = cancel.clone();
        let worker = blocking(move || {
            port.scan(
                &SystemCatalogRequest {
                    explicit_refresh: true,
                },
                &worker_cancel,
            )
        });
        self.owner.run(move || {
            spawn(async move {
                let outcome = match worker.await {
                    Ok(outcome) => outcome,
                    // A worker panic is an unreadable scan, never a legal
                    // cancellation or an indefinite Loading state.
                    Err(_) => CatalogOutcome::Failed(CatalogFailure::Io),
                };
                service.finish_scan(ticket, outcome);
            });
        });
    }

    fn finish_scan(&self, ticket: u64, outcome: CatalogOutcome) {
        let current = self.runtime.with(|runtime| {
            !runtime.disposed
                && runtime.scan_ticket == ticket
                && runtime.preference.source == FontSource::System
        });
        if !current {
            return;
        }
        let scan_finished = match outcome {
            // An authorized cancel changed the ticket or source and was
            // rejected above. A Cancelled outcome on the current ticket is
            // therefore not a legal cancel: fail visibly instead of leaving
            // Loading forever.
            CatalogOutcome::Cancelled | CatalogOutcome::Failed(_) => {
                let kept = self.runtime.with(|runtime| {
                    let kept = runtime.system.catalog.is_some();
                    runtime.system.scan = ScanState::Failed {
                        kept_last_verified: kept,
                    };
                    runtime.scan_cancel = None;
                    runtime.verify_cancel = None;
                    // A failed refresh cannot leave a family in Checking; only
                    // previously verified faces may be presented as last-known.
                    runtime
                        .system
                        .verifications
                        .retain(|_, state| !matches!(state, VerificationState::Checking));
                    kept
                });
                let _ = kept;
                self.publish();
                false
            }
            CatalogOutcome::Complete(catalog) => {
                self.runtime.with(|runtime| {
                    runtime.system.catalog = Some(catalog.catalog);
                    runtime.system.scan = ScanState::Loaded;
                    runtime.system.verifications.clear();
                    runtime.scan_cancel = None;
                });
                true
            }
        };
        if scan_finished {
            self.publish();
            self.start_verify();
        }
    }

    pub(super) fn start_verify(&self) {
        let setup = self.runtime.with(|runtime| {
            if runtime.disposed
                || runtime.preference.source != FontSource::System
                || runtime.system.scan != ScanState::Loaded
            {
                return None;
            }
            let catalog = runtime.system.catalog.as_ref()?;
            let mut needed: Vec<FontFamilyName> = Vec::new();
            for family in needed_families(&runtime.preference) {
                if catalog.contains(&family) && !needed.contains(&family) {
                    needed.push(family);
                }
            }
            runtime.verify_ticket = runtime.verify_ticket.wrapping_add(1);
            let old = runtime.verify_cancel.take();
            runtime.system.verifications.clear();
            for family in &needed {
                runtime
                    .system
                    .verifications
                    .insert(family.as_str().to_owned(), VerificationState::Checking);
            }
            if needed.is_empty() {
                return Some((runtime.verify_ticket, Vec::new(), old, None));
            }
            let cancel = CancelFlag::new();
            runtime.verify_cancel = Some(cancel.clone());
            Some((
                runtime.verify_ticket,
                needed,
                old,
                Some((runtime.port.clone(), cancel)),
            ))
        });
        let Some((ticket, needed, old, job)) = setup else {
            return;
        };
        if let Some(old) = old {
            old.cancel();
        }
        self.publish();
        let Some((port, cancel)) = job else {
            return;
        };
        let service = *self;
        let worker_cancel = cancel.clone();
        let worker = blocking(move || {
            let mut results = Vec::with_capacity(needed.len());
            for family in needed {
                if worker_cancel.is_cancelled() {
                    break;
                }
                let result = port.verify_family(FontSource::System, &family, &worker_cancel);
                results.push((family, result));
            }
            results
        });
        self.owner.run(move || {
            spawn(async move {
                // A verification panic/JoinError becomes an empty result set;
                // finish_verify fails every still-checking family and clears
                // the cancel slot.
                let results = worker.await.unwrap_or_default();
                service.finish_verify(ticket, results);
            });
        });
    }

    fn finish_verify(&self, ticket: u64, results: Vec<(FontFamilyName, FamilyVerification)>) {
        let current = self.runtime.with(|runtime| {
            if runtime.disposed
                || runtime.verify_ticket != ticket
                || runtime.preference.source != FontSource::System
            {
                return false;
            }
            let checking: Vec<String> = runtime
                .system
                .verifications
                .iter()
                .filter(|(_, state)| **state == VerificationState::Checking)
                .map(|(family, _)| family.clone())
                .collect();
            runtime.system.verifications.clear();
            let mut completed = std::collections::BTreeSet::new();
            for (family, result) in results {
                let state = match result {
                    FamilyVerification::Verified => VerificationState::Verified,
                    FamilyVerification::Missing => VerificationState::Missing,
                    FamilyVerification::Unavailable => VerificationState::Failed,
                    // A current ticket must never be observed as a legal
                    // cancellation; fail closed instead of leaving Checking.
                    FamilyVerification::Cancelled => VerificationState::Failed,
                };
                completed.insert(family.as_str().to_owned());
                runtime
                    .system
                    .verifications
                    .insert(family.into_string(), state);
            }
            for family in checking {
                if !completed.contains(&family) {
                    runtime
                        .system
                        .verifications
                        .insert(family, VerificationState::Failed);
                }
            }
            runtime.verify_cancel = None;
            true
        });
        if current {
            self.publish();
        }
    }
}

pub(super) enum SourceAction {
    Bundled((Option<CancelFlag>, Option<CancelFlag>)),
    Scan,
    Verify,
    Publish,
}

pub(super) fn cancel_pair(pair: (Option<CancelFlag>, Option<CancelFlag>)) {
    if let Some(cancel) = pair.0 {
        cancel.cancel();
    }
    if let Some(cancel) = pair.1 {
        cancel.cancel();
    }
}

fn needed_families(preference: &FontPreference) -> Vec<FontFamilyName> {
    let mut needed = Vec::new();
    for family in [
        preference.cjk_family.as_ref(),
        preference.family(FontRole::Ui),
        preference.family(FontRole::SourceView),
        preference.family(FontRole::EditorView),
    ]
    .into_iter()
    .flatten()
    {
        needed.push(family.clone());
    }
    needed
}
