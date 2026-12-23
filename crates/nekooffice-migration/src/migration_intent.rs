//! NKO-118/129 create-only pending migration intent marker protocol.
//!
//! [`MigrationIntentBinding`] re-validates a complete unique legacy-only
//! check and binds the three raw paths to the checked snapshot generation and
//! epoch. It encodes a bounded versioned intent record that can only be
//! written through the shared create-only commit state machine and an injected
//! [`MarkerSlotPort`]. Nothing here verifies or selects a root, copies data,
//! authorizes migration or invokes filesystem access directly.

pub use crate::persisted_intent::AttemptId;
pub use nekooffice_storage::fresh_root::CancelFlag;
pub use nekooffice_storage::migration_marker::{
    MIGRATION_MARKER_LEAF, MIGRATION_MARKER_MAX_FILE_BYTES, MarkerFileBytes, MarkerFileBytesError,
    MarkerInspectOutcome, MarkerSlotFailure, MarkerSlotPort, MarkerSlotRequest,
    MarkerSlotRequestError,
};

pub(crate) mod binding;
mod codec;
mod outcome;
mod service;

pub use binding::{MigrationIntentBinding, MigrationIntentBindingError};
pub use codec::{
    MAX_MIGRATION_INTENT_CONFIRMATION_BYTES, MAX_MIGRATION_INTENT_PATH_BYTES,
    MIGRATION_INTENT_FLAGS, MIGRATION_INTENT_HEADER_BYTES, MIGRATION_INTENT_KIND_PENDING,
    MIGRATION_INTENT_MAGIC, MIGRATION_INTENT_SCHEMA_VERSION, MigrationIntentRecord,
    MigrationIntentRecordError,
};
pub use outcome::MigrationIntentOutcome;
pub use service::record_migration_intent;

/// Fixed intent version field used when reconstructing the shared
/// `IntentBinding` for a pending migration intent marker.
pub const MIGRATION_INTENT_VERSION: &str = "nko129-pending-migration-intent-v1";
/// Fixed confirmation version recorded in the intent marker and checked by the
/// confirmation surface before any write starts.
pub const MIGRATION_INTENT_CONFIRMATION_VERSION: &str = "nko129-record-migration-intent-v1";
