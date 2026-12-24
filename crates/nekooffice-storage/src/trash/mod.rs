//! NKO-106 recycle-bin value model, journal and recovery policy. Pure code;
//! filesystem ordering lives in `nekooffice-platform::linux_trash`.

pub mod journal;
pub mod model;
pub mod policy;

pub use journal::{JournalError, decode_journal, encode_initial, encode_next, encode_record};
pub use model::{
    CreatedDir, Digest, DirectoryIdentity, PathBytes, RestoreIntentData, RootIdentity,
    SourceIdentity, TRASH_SCHEMA, TempIdentity, TrashMeta, TrashRecord, TrashState, TrashView,
    TrashXattr,
};
pub use policy::{Presence, RecoveryCase, RecoveryDecision, decide, is_actionable};
