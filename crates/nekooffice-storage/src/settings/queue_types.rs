//! Public pure queue transition/DTO types shared with the app service.

use super::{
    SettingsDocument, SettingsGeneration, SettingsRootEpoch, SettingsWriteBaseline,
    SettingsWriteRequest,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsConfirmed {
    pub document: SettingsDocument,
    pub baseline: SettingsWriteBaseline,
}

impl SettingsConfirmed {
    pub fn new(document: SettingsDocument, baseline: SettingsWriteBaseline) -> Self {
        Self { document, baseline }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsWritePlan {
    pub generation: SettingsGeneration,
    pub root_epoch: SettingsRootEpoch,
    pub document: SettingsDocument,
    pub request: SettingsWriteRequest,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsTransition {
    Start(SettingsWritePlan),
    Queued,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsQueueError {
    EncodeError,
    GenerationExhausted,
    StaleGeneration,
    BaselineStale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsCompletion {
    Saved,
    Failed,
    Uncertain,
    IgnoredStale,
}
