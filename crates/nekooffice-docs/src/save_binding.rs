//! Save binding value types (NKO-102 save-binding slice).
//!
//! These are opaque values, not a second state machine. Target identity is
//! caller-supplied and never interpreted as a path; owner generation is
//! advanced only by the workspace through a checked increment.

/// Caller-supplied opaque save target identity. It is compared for equality
/// only: no path parsing, filename policy or IO lives in this crate.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SaveTargetId(String);

impl SaveTargetId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

impl From<&str> for SaveTargetId {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl From<String> for SaveTargetId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

/// Per-open owner generation. A new or reopened tab starts at 1; only a clean,
/// bound, idle tab may advance it through the workspace's checked increment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OwnerGeneration(pub(crate) u64);

impl OwnerGeneration {
    pub(crate) const FIRST: Self = Self(1);

    pub fn get(self) -> u64 {
        self.0
    }

    /// Checked so exhaustion refuses the change instead of wrapping into an
    /// already-used owner generation.
    pub(crate) fn checked_incremented(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}
