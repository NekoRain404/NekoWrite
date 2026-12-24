//! Save tickets, edit revisions and IME input safety (NKO-102).
//!
//! A save receipt is supplied by the caller: this module never performs IO and
//! never claims bytes reached disk. One ticket per open identity is in flight;
//! success records only the captured revision, so edits made during the write
//! keep the tab dirty.

use crate::close_round::CloseProgress;
use crate::document::{InputToken, OpenId, Refusal, Revision};
use crate::save_binding::{OwnerGeneration, SaveTargetId};
use crate::workspace::Workspace;

/// One in-flight save: open identity, unique ticket number, captured revision
/// and the exact target/owner binding the attempt was started under.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SaveTicket {
    pub open: OpenId,
    pub number: u64,
    pub revision: Revision,
    pub target: SaveTargetId,
    pub owner: OwnerGeneration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    Failed,
    Cancelled,
    /// The publish result is unknown: keep the captured revision and
    /// saved_revision, do not force dirty; the fail-closed reconcile lock
    /// independently blocks saving and closing instead of reporting success.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveResult {
    Stale,
    Clean,
    StillDirty,
    Failed,
    Cancelled,
    /// Terminal for this attempt: the tab is reconcile-locked and never
    /// reports success or accepts another save attempt.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveCompletion {
    pub result: SaveResult,
    pub close: Option<CloseProgress>,
}

impl Workspace {
    /// First binding of a tab's opaque save target. Repeating the same target
    /// is idempotent; a different target is refused because Save As/rebind is
    /// outside this slice. A reconcile-locked tab cannot be rebound. While a
    /// first-save ticket is in flight the target is still unbound, so any
    /// external bind is refused instead of racing that provisional attempt.
    pub fn bind_save_target(
        &mut self,
        open: OpenId,
        target: impl Into<SaveTargetId>,
    ) -> Result<(), Refusal> {
        let target = target.into();
        let Some(index) = self.tab_index(open) else {
            return Err(Refusal::NoSuchTab(open));
        };
        let tab = &mut self.tabs[index];
        if tab.reconcile.is_some() {
            return Err(Refusal::Reconciling(open));
        }
        if tab.target.is_none()
            && let Some(ticket) = &tab.in_flight
        {
            return Err(Refusal::AlreadySaving(ticket.clone()));
        }
        match &tab.target {
            Some(bound) if bound == &target => Ok(()),
            Some(_) => Err(Refusal::SaveTargetMismatch(open)),
            None => {
                tab.target = Some(target);
                Ok(())
            }
        }
    }

    /// Advance a tab's owner generation only when the tab is clean, bound,
    /// idle and unlocked. The checked increment is computed before any write
    /// so exhaustion leaves every field unchanged.
    pub fn advance_owner_generation(&mut self, open: OpenId) -> Result<OwnerGeneration, Refusal> {
        let Some(index) = self.tab_index(open) else {
            return Err(Refusal::NoSuchTab(open));
        };
        let tab = &self.tabs[index];
        if tab.reconcile.is_some() {
            return Err(Refusal::Reconciling(open));
        }
        if tab.input.is_some() {
            return Err(Refusal::InputPending(open));
        }
        if let Some(ticket) = &tab.in_flight {
            return Err(Refusal::AlreadySaving(ticket.clone()));
        }
        if tab.dirty() {
            return Err(Refusal::NotClean(open));
        }
        if tab.target.is_none() {
            return Err(Refusal::NoSaveTarget(open));
        }
        let Some(next) = tab.owner.checked_incremented() else {
            return Err(Refusal::OwnerGenerationExhausted(open));
        };
        self.tabs[index].owner = next;
        Ok(next)
    }

    /// A body change immediately advances the revision (and therefore dirty).
    pub fn edit(&mut self, open: OpenId) -> Result<Revision, Refusal> {
        let Some(index) = self.tab_index(open) else {
            return Err(Refusal::NoSuchTab(open));
        };
        if self.tabs[index].input.is_some() {
            return Err(Refusal::InputPending(open));
        }
        let Some(revision) = self.tabs[index].revision.checked_incremented() else {
            return Err(Refusal::RevisionExhausted(open));
        };
        self.tabs[index].revision = revision;
        Ok(revision)
    }

    /// Start an IME composition. Preedit is not body text: dirty and revision
    /// stay untouched until `commit_input`.
    pub fn begin_input(&mut self, open: OpenId) -> Result<InputToken, Refusal> {
        let Some(index) = self.tab_index(open) else {
            return Err(Refusal::NoSuchTab(open));
        };
        if self.tabs[index].input.is_some() {
            return Err(Refusal::AlreadyPending(open));
        }
        let Some(raw) = self.allocate() else {
            return Err(Refusal::IdentityExhausted);
        };
        let token = InputToken(raw);
        self.tabs[index].input = Some(token);
        Ok(token)
    }

    /// The IME commit publishes body text once: revision++, dirty, pending off.
    /// A stale token is refused without touching the composition. Revision
    /// exhaustion keeps the composition pending rather than dropping preedit
    /// without publishing body text.
    pub fn commit_input(&mut self, open: OpenId, token: InputToken) -> Result<Revision, Refusal> {
        let Some(index) = self.tab_index(open) else {
            return Err(Refusal::NoSuchTab(open));
        };
        if self.tabs[index].input != Some(token) {
            return Err(Refusal::StaleInput(open));
        }
        let Some(revision) = self.tabs[index].revision.checked_incremented() else {
            return Err(Refusal::RevisionExhausted(open));
        };
        self.tabs[index].input = None;
        self.tabs[index].revision = revision;
        Ok(revision)
    }

    /// Escape/IME cancel clears only the preedit.
    pub fn cancel_input(&mut self, open: OpenId, token: InputToken) -> bool {
        let Some(index) = self.tab_index(open) else {
            return false;
        };
        if self.tabs[index].input != Some(token) {
            return false;
        }
        self.tabs[index].input = None;
        true
    }

    /// Start the one in-flight save ticket for an already-bound open identity.
    pub fn begin_save(&mut self, open: OpenId) -> Result<SaveTicket, Refusal> {
        let Some(index) = self.tab_index(open) else {
            return Err(Refusal::NoSuchTab(open));
        };
        if self.tabs[index].reconcile.is_some() {
            return Err(Refusal::Reconciling(open));
        }
        if self.tabs[index].input.is_some() {
            return Err(Refusal::InputPending(open));
        }
        if let Some(ticket) = &self.tabs[index].in_flight {
            return Err(Refusal::AlreadySaving(ticket.clone()));
        }
        if !self.tabs[index].dirty() {
            return Err(Refusal::NotDirty(open));
        }
        let Some(target) = self.tabs[index].target.clone() else {
            return Err(Refusal::NoSaveTarget(open));
        };
        let revision = self.tabs[index].revision;
        let owner = self.tabs[index].owner;
        let Some(number) = self.allocate() else {
            return Err(Refusal::IdentityExhausted);
        };
        let ticket = SaveTicket {
            open,
            number,
            revision,
            target,
            owner,
        };
        self.tabs[index].in_flight = Some(ticket.clone());
        Ok(ticket)
    }

    /// Start a first-save ticket for a targetless tab. The chosen target stays
    /// provisional until a matching `Saved` or `Unknown` receipt; a proven
    /// pre-publish failure or cancellation leaves the tab unbound so the user
    /// may pick another path. Clean revision zero is allowed because a new
    /// document has never been saved even when it has no edits yet.
    pub fn begin_save_to_new_target(
        &mut self,
        open: OpenId,
        target: impl Into<SaveTargetId>,
    ) -> Result<SaveTicket, Refusal> {
        let target = target.into();
        let Some(index) = self.tab_index(open) else {
            return Err(Refusal::NoSuchTab(open));
        };
        if self.tabs[index].reconcile.is_some() {
            return Err(Refusal::Reconciling(open));
        }
        if self.tabs[index].input.is_some() {
            return Err(Refusal::InputPending(open));
        }
        if let Some(ticket) = &self.tabs[index].in_flight {
            return Err(Refusal::AlreadySaving(ticket.clone()));
        }
        if self.tabs[index].target.is_some() {
            return Err(Refusal::SaveTargetMismatch(open));
        }
        let revision = self.tabs[index].revision;
        let owner = self.tabs[index].owner;
        let Some(number) = self.allocate() else {
            return Err(Refusal::IdentityExhausted);
        };
        let ticket = SaveTicket {
            open,
            number,
            revision,
            target,
            owner,
        };
        self.tabs[index].in_flight = Some(ticket.clone());
        Ok(ticket)
    }

    /// Settle the matching in-flight ticket. Late, duplicate, cancelled or
    /// failed receipts never clear dirty; success records the captured revision,
    /// so edits made during the write keep the tab dirty. An unknown result
    /// enters the tab's fail-closed reconcile lock instead of reporting success.
    /// A first-save target is committed only for Saved/Unknown; Failed and
    /// Cancelled leave it unbound so a different path can be chosen on retry.
    pub fn complete_save(&mut self, ticket: SaveTicket, outcome: SaveOutcome) -> SaveCompletion {
        let stale = SaveCompletion {
            result: SaveResult::Stale,
            close: None,
        };
        let Some(index) = self.tab_index(ticket.open) else {
            return stale;
        };
        if self.tabs[index].in_flight.as_ref() != Some(&ticket) {
            return stale;
        }
        // A bound tab must keep settling only receipts for its own binding;
        // mismatch is stale without consuming the live in-flight ticket.
        if let Some(bound) = &self.tabs[index].target
            && bound != &ticket.target
        {
            return stale;
        }
        self.tabs[index].in_flight = None;
        let first_save = self.tabs[index].target.is_none();
        let result = match outcome {
            SaveOutcome::Saved => {
                if first_save {
                    self.tabs[index].target = Some(ticket.target.clone());
                }
                self.tabs[index].saved_revision = ticket.revision;
                if self.tabs[index].dirty() {
                    SaveResult::StillDirty
                } else {
                    SaveResult::Clean
                }
            }
            SaveOutcome::Failed => SaveResult::Failed,
            SaveOutcome::Cancelled => SaveResult::Cancelled,
            SaveOutcome::Unknown => {
                // Fail closed: the publish result may have reached the target.
                // Keep revision and saved_revision; do not force dirty. The
                // irreversible reconcile lock independently blocks saving and
                // closing. A first-save target becomes bound here because the
                // new file may exist at that exact target; it must never be
                // rebound.
                if first_save {
                    self.tabs[index].target = Some(ticket.target.clone());
                }
                self.tabs[index].reconcile = Some(ticket.clone());
                SaveResult::Unknown
            }
        };
        let close = self.settle_close_save(ticket, result);
        SaveCompletion { result, close }
    }

    pub fn cancel_save(&mut self, ticket: SaveTicket) -> SaveCompletion {
        self.complete_save(ticket, SaveOutcome::Cancelled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{OpenResult, WriterFormat};

    #[test]
    fn bound_target_mismatch_is_stale_without_consuming_the_live_ticket() {
        let mut w = Workspace::new();
        let a = match w.open_document("a", "a", WriterFormat::Md) {
            OpenResult::Opened(open) => open,
            other => panic!("expected opened tab, got {other:?}"),
        };
        w.bind_save_target(a, "bound-target").expect("bound");
        w.edit(a).expect("edit");
        let ticket = w.begin_save(a).expect("ticket");
        // This state is unreachable through the public API, but a legacy or
        // external target change must not let a receipt settle against the
        // wrong binding.
        w.tabs[0].target = Some(SaveTargetId::new("changed-target"));
        let before = w.snapshot(a).expect("tab");
        for outcome in [
            SaveOutcome::Saved,
            SaveOutcome::Failed,
            SaveOutcome::Cancelled,
            SaveOutcome::Unknown,
        ] {
            let completion = w.complete_save(ticket.clone(), outcome);
            assert_eq!(completion.result, SaveResult::Stale);
            assert!(completion.close.is_none());
            assert_eq!(w.snapshot(a).expect("tab"), before);
            assert!(before.saving);
        }
        w.tabs[0].target = Some(SaveTargetId::new("bound-target"));
        assert_eq!(
            w.complete_save(ticket, SaveOutcome::Saved).result,
            SaveResult::Clean
        );
    }
}
