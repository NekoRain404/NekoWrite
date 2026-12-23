//! NKO-102 document session and write-queue state.
//!
//! Pure domain state: no filesystem, renderer, GTK or platform access. Callers
//! supply stable document identities and complete save tickets with their own
//! IO results. A `Saved` receipt is a caller claim, not proof that bytes
//! reached disk; this module never reports simulated success as persistence.

mod close_round;
mod document;
mod save_binding;
mod workspace;
mod write_queue;

pub use close_round::{CloseAnswer, CloseBlock, CloseDecision, CloseProgress, ClosePrompt};
pub use document::{
    ActiveView, DocumentFormat, DocumentId, DocumentKind, InputToken, NonWriterFormat, OpenId,
    OpenResult, Page, PromptToken, Refusal, Revision, TabSnapshot, WriterFormat, WriterMode,
};
pub use save_binding::{OwnerGeneration, SaveTargetId};
pub use workspace::Workspace;
pub use write_queue::{SaveCompletion, SaveOutcome, SaveResult, SaveTicket};

#[cfg(test)]
mod exhaustion_tests;
