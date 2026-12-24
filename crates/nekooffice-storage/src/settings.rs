//! NKO-106 settings.json value model, single-writer queue and file port DTOs.
//!
//! This module is pure policy/format code: no filesystem IO, clock or global
//! state. The platform adapter implements [`SettingsFilePort`] over an
//! authorized root handle and the app orchestrates the queue.

use std::fmt;
use std::num::NonZeroU64;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

mod codec;
mod queue;
mod queue_preference;
mod queue_types;

pub use codec::{
    MAX_SETTINGS_BYTES, SettingsBytes, SettingsBytesError, SettingsDecodeError, SettingsDocument,
    SettingsEncodeError,
};
pub use nekooffice_appearance::{AppearancePreference, ColorSchemeChoice, ThemeId};
pub use nekooffice_localization::{LanguageTag, LocalePreference};
pub use queue::SettingsQueue;
pub use queue_types::{
    SettingsCompletion, SettingsConfirmed, SettingsField, SettingsQueueError, SettingsTransition,
    SettingsValue, SettingsWritePlan,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SettingsGeneration(NonZeroU64);

impl SettingsGeneration {
    pub fn new(value: u64) -> Option<Self> {
        NonZeroU64::new(value).map(Self)
    }

    pub fn get(self) -> u64 {
        self.0.get()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SettingsRootEpoch(u64);

impl SettingsRootEpoch {
    pub fn new(value: u64) -> Option<Self> {
        (value != 0).then_some(Self(value))
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Debug, Default)]
pub struct SettingsCancelFlag {
    flag: Arc<AtomicBool>,
}

impl SettingsCancelFlag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

/// Opaque stable observation of the existing settings leaf. No path, fd or
/// bytes are retained; Debug exposes only lengths/identifiers redacted.
#[derive(Clone, PartialEq, Eq)]
pub struct SettingsFileBaseline {
    dev: u64,
    ino: u64,
    uid: u32,
    mode: u32,
    nlink: u64,
    size: u64,
    stat_signature: String,
    sha256: [u8; 32],
}

impl SettingsFileBaseline {
    #[allow(clippy::too_many_arguments)]
    pub fn from_parts(
        dev: u64,
        ino: u64,
        uid: u32,
        mode: u32,
        nlink: u64,
        size: u64,
        stat_signature: String,
        sha256: [u8; 32],
    ) -> Self {
        Self {
            dev,
            ino,
            uid,
            mode,
            nlink,
            size,
            stat_signature,
            sha256,
        }
    }

    pub fn dev(&self) -> u64 {
        self.dev
    }

    pub fn ino(&self) -> u64 {
        self.ino
    }

    pub fn uid(&self) -> u32 {
        self.uid
    }

    pub fn mode(&self) -> u32 {
        self.mode
    }

    pub fn nlink(&self) -> u64 {
        self.nlink
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn stat_signature(&self) -> &str {
        &self.stat_signature
    }

    pub fn sha256(&self) -> &[u8; 32] {
        &self.sha256
    }
}

impl fmt::Debug for SettingsFileBaseline {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "SettingsFileBaseline(kind=file, has_content={}, signature_len={}, sha_len={})",
            self.size > 0,
            self.stat_signature.len(),
            self.sha256.len()
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingsWriteBaseline {
    Absent,
    Existing(SettingsFileBaseline),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsWriteRequest {
    pub root_epoch: SettingsRootEpoch,
    pub baseline: SettingsWriteBaseline,
    pub bytes: SettingsBytes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsFileRefusal {
    StaleRoot,
    UnsafeRoot,
    UnsafeTarget,
    TooLarge,
    Changed,
    Cancelled,
    Unavailable,
    Unsupported,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SettingsReadOutcome {
    Absent,
    Present {
        bytes: SettingsBytes,
        baseline: SettingsFileBaseline,
    },
    Refused(SettingsFileRefusal),
    Indeterminate,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SettingsWriteOutcome {
    Created { baseline: SettingsFileBaseline },
    Replaced { baseline: SettingsFileBaseline },
    Refused(SettingsFileRefusal),
    Unknown,
}

/// Single-purpose settings file adapter bound to one authorized root.
/// Unknown is never retried by the port; callers reconcile with a read.
pub trait SettingsFilePort: Send + Sync {
    fn read(&self, cancel: &SettingsCancelFlag) -> SettingsReadOutcome;

    fn write(
        &self,
        request: SettingsWriteRequest,
        cancel: &SettingsCancelFlag,
    ) -> SettingsWriteOutcome;
}
