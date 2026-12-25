//! Fail-closed resource validation and full pack check with fixed stage order.

use crate::compat::{CompatibilityQuery, check_compatibility};
use crate::manifest::EnginePackManifest;
use crate::port::{
    CancelFlag, DiscoveryOutcome, DiscoveryRequest, EnginePackDiscoveryPort,
    EnginePackResourceProbePort, PackCheckOutcome, ResourceProbeOutcome, ResourceProbeRequest,
    ResourceValidationFailure, ResourceValidationOutcome,
};

pub fn validate_resources(
    manifest: &EnginePackManifest,
    probe: &dyn EnginePackResourceProbePort,
    cancel: &CancelFlag,
) -> ResourceValidationOutcome {
    if cancel.is_cancelled() {
        return ResourceValidationOutcome::Cancelled;
    }
    let engine = manifest.engine();
    for resource in manifest.resources() {
        if cancel.is_cancelled() {
            return ResourceValidationOutcome::Cancelled;
        }
        let request = ResourceProbeRequest::new(engine.clone(), resource.clone());
        let outcome = probe.probe(&request, cancel);
        if cancel.is_cancelled() {
            return ResourceValidationOutcome::Cancelled;
        }
        let failure = match outcome {
            ResourceProbeOutcome::Match => continue,
            ResourceProbeOutcome::Missing => ResourceValidationFailure::Missing {
                engine: engine.clone(),
                resource: resource.id().clone(),
            },
            ResourceProbeOutcome::Unreadable => ResourceValidationFailure::Unreadable {
                engine: engine.clone(),
                resource: resource.id().clone(),
            },
            ResourceProbeOutcome::Rejected => ResourceValidationFailure::Rejected {
                engine: engine.clone(),
                resource: resource.id().clone(),
            },
            ResourceProbeOutcome::SizeMismatch { actual } => {
                ResourceValidationFailure::SizeMismatch {
                    engine: engine.clone(),
                    resource: resource.id().clone(),
                    expected: resource.size(),
                    actual,
                }
            }
            ResourceProbeOutcome::DigestMismatch { actual } => {
                ResourceValidationFailure::DigestMismatch {
                    engine: engine.clone(),
                    resource: resource.id().clone(),
                    expected: *resource.sha256(),
                    actual,
                }
            }
            ResourceProbeOutcome::Cancelled => return ResourceValidationOutcome::Cancelled,
        };
        return ResourceValidationOutcome::Invalid(failure);
    }
    if cancel.is_cancelled() {
        return ResourceValidationOutcome::Cancelled;
    }
    ResourceValidationOutcome::Valid
}

pub fn check_pack(
    discovery: &dyn EnginePackDiscoveryPort,
    probe: &dyn EnginePackResourceProbePort,
    request: &DiscoveryRequest,
    query: &CompatibilityQuery,
    cancel: &CancelFlag,
) -> PackCheckOutcome {
    if cancel.is_cancelled() {
        return PackCheckOutcome::Cancelled;
    }
    let discovered = discovery.discover(request, cancel);
    if cancel.is_cancelled() {
        return PackCheckOutcome::Cancelled;
    }
    let bytes = match discovered {
        DiscoveryOutcome::Found(bytes) => bytes,
        DiscoveryOutcome::Missing => return PackCheckOutcome::DiscoveryMissing,
        DiscoveryOutcome::Unreadable => return PackCheckOutcome::DiscoveryUnreadable,
        DiscoveryOutcome::TooLarge { limit } => {
            return PackCheckOutcome::DiscoveryTooLarge { limit };
        }
        DiscoveryOutcome::Cancelled => return PackCheckOutcome::Cancelled,
    };
    if cancel.is_cancelled() {
        return PackCheckOutcome::Cancelled;
    }
    let decoded = EnginePackManifest::decode(bytes.as_bytes());
    if cancel.is_cancelled() {
        return PackCheckOutcome::Cancelled;
    }
    let manifest = match decoded {
        Ok(manifest) => manifest,
        Err(error) => return PackCheckOutcome::ManifestInvalid(error),
    };
    if cancel.is_cancelled() {
        return PackCheckOutcome::Cancelled;
    }
    let compatibility = check_compatibility(&manifest, query);
    if cancel.is_cancelled() {
        return PackCheckOutcome::Cancelled;
    }
    if let Err(incompatibility) = compatibility {
        return PackCheckOutcome::Incompatible(incompatibility);
    }
    if cancel.is_cancelled() {
        return PackCheckOutcome::Cancelled;
    }
    match validate_resources(&manifest, probe, cancel) {
        ResourceValidationOutcome::Valid => {
            if cancel.is_cancelled() {
                return PackCheckOutcome::Cancelled;
            }
            PackCheckOutcome::Valid(manifest)
        }
        ResourceValidationOutcome::Invalid(failure) => PackCheckOutcome::ResourcesInvalid(failure),
        ResourceValidationOutcome::Cancelled => PackCheckOutcome::Cancelled,
    }
}
