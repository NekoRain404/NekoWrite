//! Frozen close targets, prompts and the window's final whole-set review
//! (NKO-102, continued from audited NKO-013).
//!
//! Every close flow works on a frozen list of targets (open identity and
//! revision). Answers carry a prompt token minted for that round, so an answer
//! from an older prompt can never decide a new round even at the same revision.
//! Dirty targets are confirmed one by one; cancel or failure stops and leaves
//! unprocessed tabs open. A window close closes nothing until the final review
//! confirms every open identity and revision still match the frozen list.

use crate::document::{ActiveView, OpenId, Page, PromptToken, Refusal, Revision};
use crate::workspace::Workspace;
use crate::write_queue::{SaveResult, SaveTicket};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseDecision {
    Save,
    Discard,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseBlock {
    NoSuchTab,
    InputPending(OpenId),
    SaveInFlight(OpenId),
    ReconcileLocked(OpenId),
    NoSaveTarget(OpenId),
    SaveFailed(OpenId),
    SaveCancelled(OpenId),
    StillDirty(OpenId),
    Changed(OpenId),
    WindowRecheckFailed,
    IdentityExhausted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosePrompt {
    pub token: PromptToken,
    pub target: OpenId,
    pub title: String,
    pub revision: Revision,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloseProgress {
    Done(Vec<OpenId>),
    Prompt(ClosePrompt),
    Saving(SaveTicket, OpenId),
    Cancelled(Vec<OpenId>),
    Blocked(CloseBlock, Vec<OpenId>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloseAnswer {
    Progress(CloseProgress),
    StaleAnswer,
}

#[derive(Clone, Copy)]
struct FrozenTarget {
    open: OpenId,
    revision: Revision,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CloseKind {
    Single,
    Others,
    Right,
    Window,
}

pub(crate) struct CloseRound {
    kind: CloseKind,
    frozen: Vec<FrozenTarget>,
    next: usize,
    closed: Vec<OpenId>,
    prompt: Option<ClosePrompt>,
    saving: Option<(SaveTicket, OpenId)>,
}

impl Workspace {
    pub fn begin_close(&mut self, open: OpenId) -> CloseProgress {
        // Validate the target before replacing the current round so a stale
        // open identity cannot invalidate an already-issued prompt.
        let Some(index) = self.tab_index(open) else {
            return Self::blocked_raw(CloseBlock::NoSuchTab);
        };
        let frozen = vec![FrozenTarget {
            open,
            revision: self.tabs[index].revision,
        }];
        self.start_round(CloseKind::Single, frozen)
    }

    pub fn begin_close_others(&mut self, anchor: OpenId) -> CloseProgress {
        if self.tab_index(anchor).is_none() {
            return Self::blocked_raw(CloseBlock::NoSuchTab);
        }
        let frozen = self
            .tabs
            .iter()
            .filter(|tab| tab.open != anchor)
            .map(|tab| FrozenTarget {
                open: tab.open,
                revision: tab.revision,
            })
            .collect();
        self.start_round(CloseKind::Others, frozen)
    }

    pub fn begin_close_right(&mut self, anchor: OpenId) -> CloseProgress {
        let Some(index) = self.tab_index(anchor) else {
            return Self::blocked_raw(CloseBlock::NoSuchTab);
        };
        let frozen = self.tabs[index + 1..]
            .iter()
            .map(|tab| FrozenTarget {
                open: tab.open,
                revision: tab.revision,
            })
            .collect();
        self.start_round(CloseKind::Right, frozen)
    }

    pub fn begin_close_window(&mut self) -> CloseProgress {
        let frozen = self
            .tabs
            .iter()
            .map(|tab| FrozenTarget {
                open: tab.open,
                revision: tab.revision,
            })
            .collect();
        self.start_round(CloseKind::Window, frozen)
    }

    fn start_round(&mut self, kind: CloseKind, frozen: Vec<FrozenTarget>) -> CloseProgress {
        if let Some(active) = self.active_pending() {
            return CloseProgress::Blocked(CloseBlock::InputPending(active), Vec::new());
        }
        // Preflight every frozen target before superseding the live round:
        // otherwise a request that immediately blocks (pending input, in-flight
        // save, changed revision or an exhausted token sequence) would drop an
        // already-issued prompt. Exhaustion only blocks a round that actually
        // needs to mint dirty-target prompts, and the whole round's prompt
        // count is checked atomically before any target is processed.
        let mut prompt_tokens: u64 = 0;
        for target in &frozen {
            let Some(tab) = self.tabs.iter().find(|tab| tab.open == target.open) else {
                return Self::blocked_raw(CloseBlock::Changed(target.open));
            };
            if tab.reconcile.is_some() {
                return Self::blocked_raw(CloseBlock::ReconcileLocked(target.open));
            }
            if tab.revision != target.revision {
                return Self::blocked_raw(CloseBlock::Changed(target.open));
            }
            if tab.input.is_some() {
                return Self::blocked_raw(CloseBlock::InputPending(target.open));
            }
            if tab.in_flight.is_some() {
                return Self::blocked_raw(CloseBlock::SaveInFlight(target.open));
            }
            if tab.dirty() {
                let Some(next) = prompt_tokens.checked_add(1) else {
                    return Self::blocked_raw(CloseBlock::IdentityExhausted);
                };
                prompt_tokens = next;
            }
        }
        if self.seq.checked_add(prompt_tokens).is_none() {
            return Self::blocked_raw(CloseBlock::IdentityExhausted);
        }
        // Only a startable request may supersede the previous round; invalid
        // targets and blocked attempts leave the live prompt intact.
        self.round = None;
        let round = CloseRound {
            kind,
            frozen,
            next: 0,
            closed: Vec::new(),
            prompt: None,
            saving: None,
        };
        self.advance(round)
    }

    fn blocked_raw(reason: CloseBlock) -> CloseProgress {
        CloseProgress::Blocked(reason, Vec::new())
    }

    fn blocked(round: CloseRound, reason: CloseBlock) -> CloseProgress {
        CloseProgress::Blocked(reason, round.closed)
    }

    /// Reconcile lock is a whole-set gate: every frozen target is rescanned
    /// before the round removes or marks any target closed, so a lock that
    /// appeared while a prompt was live stops the rest of the round. Targets
    /// already closed have left `tabs`, so they stay closed and unlocked.
    fn locked_frozen(&self, frozen: &[FrozenTarget]) -> Option<CloseBlock> {
        frozen.iter().find_map(|target| {
            self.tabs
                .iter()
                .any(|tab| tab.open == target.open && tab.reconcile.is_some())
                .then_some(CloseBlock::ReconcileLocked(target.open))
        })
    }

    /// A save that cannot even mint a ticket does not answer the live prompt:
    /// restore the prompt and round so the user can still choose Discard or
    /// Cancel, while returning the concrete blocker without touching dirtiness.
    fn block_keeping_prompt(
        &mut self,
        mut round: CloseRound,
        prompt: ClosePrompt,
        reason: CloseBlock,
    ) -> CloseAnswer {
        let closed = round.closed.clone();
        round.prompt = Some(prompt);
        self.round = Some(round);
        CloseAnswer::Progress(CloseProgress::Blocked(reason, closed))
    }

    /// Reject an answer whose target changed since the prompt was issued. A
    /// different token never reaches this check: it is stale before validation.
    fn prompt_block(&self, prompt: &ClosePrompt) -> Option<CloseBlock> {
        let Some(tab) = self.tabs.iter().find(|tab| tab.open == prompt.target) else {
            return Some(CloseBlock::Changed(prompt.target));
        };
        if tab.reconcile.is_some() {
            return Some(CloseBlock::ReconcileLocked(prompt.target));
        }
        if tab.revision != prompt.revision {
            Some(CloseBlock::Changed(prompt.target))
        } else if tab.input.is_some() {
            Some(CloseBlock::InputPending(prompt.target))
        } else if tab.in_flight.is_some() {
            Some(CloseBlock::SaveInFlight(prompt.target))
        } else {
            None
        }
    }

    /// Answer the live prompt. A token from an older prompt/round is stale and
    /// leaves the live round untouched, even when target and revision match.
    pub fn answer_close(&mut self, token: PromptToken, decision: CloseDecision) -> CloseAnswer {
        let Some(mut round) = self.round.take() else {
            return CloseAnswer::StaleAnswer;
        };
        let Some(prompt) = round.prompt.clone() else {
            self.round = Some(round);
            return CloseAnswer::StaleAnswer;
        };
        if prompt.token != token {
            self.round = Some(round);
            return CloseAnswer::StaleAnswer;
        }
        let target = prompt.target;
        round.prompt = None;
        if matches!(decision, CloseDecision::Cancel) {
            return CloseAnswer::Progress(CloseProgress::Cancelled(round.closed));
        }
        if let Some(reason) = self.locked_frozen(&round.frozen) {
            return CloseAnswer::Progress(Self::blocked(round, reason));
        }
        if let Some(reason) = self.prompt_block(&prompt) {
            return CloseAnswer::Progress(Self::blocked(round, reason));
        }
        match decision {
            CloseDecision::Discard => {
                if round.kind == CloseKind::Window {
                    round.next += 1;
                } else {
                    self.remove_tab(target);
                    round.closed.push(target);
                    round.next += 1;
                }
                CloseAnswer::Progress(self.advance(round))
            }
            CloseDecision::Save => match self.begin_save(target) {
                Ok(ticket) => {
                    round.saving = Some((ticket.clone(), target));
                    self.round = Some(round);
                    CloseAnswer::Progress(CloseProgress::Saving(ticket, target))
                }
                Err(Refusal::InputPending(_)) => {
                    self.block_keeping_prompt(round, prompt, CloseBlock::InputPending(target))
                }
                Err(Refusal::AlreadySaving(_)) => {
                    self.block_keeping_prompt(round, prompt, CloseBlock::SaveInFlight(target))
                }
                Err(Refusal::IdentityExhausted) => {
                    self.block_keeping_prompt(round, prompt, CloseBlock::IdentityExhausted)
                }
                Err(Refusal::NoSaveTarget(_)) => {
                    self.block_keeping_prompt(round, prompt, CloseBlock::NoSaveTarget(target))
                }
                Err(Refusal::Reconciling(_)) => {
                    self.block_keeping_prompt(round, prompt, CloseBlock::ReconcileLocked(target))
                }
                Err(Refusal::NotDirty(_)) => {
                    // An independent save made the target clean while this
                    // prompt was live; it is already saved, so close or
                    // advance exactly like a successful close save.
                    if round.kind == CloseKind::Window {
                        round.next += 1;
                    } else {
                        self.remove_tab(target);
                        round.closed.push(target);
                        round.next += 1;
                    }
                    CloseAnswer::Progress(self.advance(round))
                }
                Err(_) => self.block_keeping_prompt(round, prompt, CloseBlock::Changed(target)),
            },
            CloseDecision::Cancel => CloseAnswer::Progress(CloseProgress::Cancelled(round.closed)),
        }
    }

    fn advance(&mut self, mut round: CloseRound) -> CloseProgress {
        loop {
            if let Some(prompt) = round.prompt.clone() {
                self.round = Some(round);
                return CloseProgress::Prompt(prompt);
            }
            if round.next >= round.frozen.len() {
                return self.finish_round(round);
            }
            let FrozenTarget { open, revision } = round.frozen[round.next];
            let Some(index) = self.tab_index(open) else {
                return Self::blocked(round, CloseBlock::Changed(open));
            };
            let tab = &self.tabs[index];
            let block = if tab.reconcile.is_some() {
                Some(CloseBlock::ReconcileLocked(open))
            } else if tab.revision != revision {
                Some(CloseBlock::Changed(open))
            } else if tab.input.is_some() {
                Some(CloseBlock::InputPending(open))
            } else if tab.in_flight.is_some() {
                Some(CloseBlock::SaveInFlight(open))
            } else {
                None
            };
            if let Some(reason) = block {
                return Self::blocked(round, reason);
            }
            if tab.dirty() {
                let title = tab.title.clone();
                let Some(raw) = self.allocate() else {
                    return Self::blocked(round, CloseBlock::IdentityExhausted);
                };
                let token = PromptToken(raw);
                round.prompt = Some(ClosePrompt {
                    token,
                    target: open,
                    title,
                    revision,
                });
                continue;
            }
            if let Some(reason) = self.locked_frozen(&round.frozen) {
                return Self::blocked(round, reason);
            }
            if round.kind != CloseKind::Window {
                self.remove_tab(open);
                round.closed.push(open);
            }
            round.next += 1;
        }
    }

    fn finish_round(&mut self, round: CloseRound) -> CloseProgress {
        if round.kind == CloseKind::Window {
            if let Err(reason) = self.final_review(&round.frozen) {
                return Self::blocked(round, reason);
            }
            let closed: Vec<OpenId> = round.frozen.iter().map(|target| target.open).collect();
            self.tabs.clear();
            self.active = ActiveView::Page(Page::Home);
            return CloseProgress::Done(closed);
        }
        CloseProgress::Done(round.closed)
    }

    /// The window close's last whole-set review: every open identity and
    /// revision must still match, with no composition or save pending.
    fn final_review(&self, frozen: &[FrozenTarget]) -> Result<(), CloseBlock> {
        if self.tabs.len() != frozen.len() {
            return Err(CloseBlock::WindowRecheckFailed);
        }
        for (tab, target) in self.tabs.iter().zip(frozen) {
            if tab.open != target.open {
                return Err(CloseBlock::WindowRecheckFailed);
            }
            if tab.reconcile.is_some() {
                return Err(CloseBlock::ReconcileLocked(tab.open));
            }
            if tab.revision != target.revision {
                return Err(CloseBlock::WindowRecheckFailed);
            }
            if tab.input.is_some() {
                return Err(CloseBlock::InputPending(tab.open));
            }
            if tab.in_flight.is_some() {
                return Err(CloseBlock::SaveInFlight(tab.open));
            }
        }
        Ok(())
    }

    /// Advance a close round waiting on a save ticket. The save module calls
    /// this after settling the ticket; a still-dirty target stops the round.
    pub(crate) fn settle_close_save(
        &mut self,
        ticket: SaveTicket,
        result: SaveResult,
    ) -> Option<CloseProgress> {
        let mut round = self.round.take()?;
        let Some((active, target)) = round.saving.take() else {
            self.round = Some(round);
            return None;
        };
        if active != ticket {
            round.saving = Some((active, target));
            self.round = Some(round);
            return None;
        }
        match result {
            SaveResult::Clean => {
                if let Some(reason) = self.locked_frozen(&round.frozen) {
                    return Some(Self::blocked(round, reason));
                }
                let pending = self
                    .tabs
                    .iter()
                    .find(|tab| tab.open == target)
                    .is_some_and(|tab| tab.input.is_some());
                if pending {
                    // A composition began while the ticket was in flight: the
                    // save landed, but the preedit still belongs to this tab.
                    return Some(Self::blocked(round, CloseBlock::InputPending(target)));
                }
                if round.kind == CloseKind::Window {
                    round.next += 1;
                    Some(self.advance(round))
                } else if self.tab_index(target).is_some() {
                    self.remove_tab(target);
                    round.closed.push(target);
                    round.next += 1;
                    Some(self.advance(round))
                } else {
                    Some(Self::blocked(round, CloseBlock::Changed(target)))
                }
            }
            SaveResult::StillDirty => Some(Self::blocked(round, CloseBlock::StillDirty(target))),
            SaveResult::Failed => Some(Self::blocked(round, CloseBlock::SaveFailed(target))),
            SaveResult::Cancelled => Some(Self::blocked(round, CloseBlock::SaveCancelled(target))),
            SaveResult::Unknown => Some(Self::blocked(round, CloseBlock::ReconcileLocked(target))),
            SaveResult::Stale => {
                self.round = Some(round);
                None
            }
        }
    }
}
