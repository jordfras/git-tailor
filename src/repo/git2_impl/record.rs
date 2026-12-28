// Copyright 2026 Thomas Johannesson
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Recording what an operation did, so it can be undone and, if it stops
//! partway, recovered: an undo entry when it lands, the conflict when it
//! pauses, and what it left behind when it fails after moving the branch.

use anyhow::{Context, Result};

use super::{Git2Repo, journal, lift_op};
use crate::Oid;
use crate::repo::{InProgress, LandedPartway, LiftedRow, RebaseOutcome, RepoRead};

/// What the working tree held when a rewrite started.
#[derive(Clone, Copy)]
enum StartedFrom {
    /// Only the branch's own content: the operation refused or stashed
    /// anything else.
    Clean,
    /// Possibly changes of the user's own, which the operation works around.
    UserChanges,
}

/// The rewrite an outcome is recorded for: what undo calls it, the tip it
/// undoes back to, and the tip this call started on, which differs from
/// `tip_before` when it resumed a paused conflict.
#[derive(Clone, Copy)]
pub(super) struct Rewrite<'a> {
    pub label: &'a str,
    pub tip_before: &'a Oid,
    pub resumed_from: &'a Oid,
}

impl<'a> Rewrite<'a> {
    /// A rewrite starting fresh from `tip`.
    pub fn from_tip(label: &'a str, tip: &'a Oid) -> Self {
        Rewrite {
            label,
            tip_before: tip,
            resumed_from: tip,
        }
    }
}

impl Git2Repo {
    /// Persist or clear the crash-safety journal based on a rebase operation's
    /// outcome: record the conflict state on `Conflict` (so an interrupted
    /// resolution can be recovered), clear it on `Complete` and push an undo
    /// entry from `tip_before` to the resulting tip. An error goes through
    /// [`record_landed_partway`](Self::record_landed_partway).
    pub(super) fn journaled(
        &mut self,
        rewrite: Rewrite<'_>,
        outcome: Result<RebaseOutcome>,
    ) -> Result<RebaseOutcome> {
        match outcome {
            Err(e) => Err(self.record_landed_partway(&rewrite, StartedFrom::Clean, e)),
            Ok(RebaseOutcome::Conflict(state)) => {
                journal::set_in_progress(self, &InProgress::Conflict(state.clone()))?;
                Ok(RebaseOutcome::Conflict(state))
            }
            Ok(RebaseOutcome::Complete) => self.record_completed(&rewrite),
        }
    }

    fn record_completed(&mut self, rewrite: &Rewrite<'_>) -> Result<RebaseOutcome> {
        journal::clear_in_progress(self)?;
        // The snapshot belongs to this operation only if the operation started
        // from the temporary commit it made. Anything else is a record stranded
        // by an earlier run, and restoring its working tree over this result —
        // and calling that this operation's undo entry — would be wrong twice
        // over.
        match journal::worktree_source(self)? {
            Some(snapshot) if rewrite.tip_before == &snapshot.temp_oid => {
                self.complete_fold(rewrite.label, &snapshot)
            }
            _ => {
                self.record_undo_if_changed(rewrite.label, rewrite.tip_before)?;
                Ok(RebaseOutcome::Complete)
            }
        }
    }

    /// The rewrite of a fold landed, but the other row may have nowhere to
    /// land: that is a conflict of its own, and the operation is not complete
    /// until it is resolved.
    fn complete_fold(&mut self, label: &str, snapshot: &LiftedRow) -> Result<RebaseOutcome> {
        match self.finish_worktree_source(label, snapshot) {
            Ok(Some(state)) => Ok(RebaseOutcome::Conflict(Box::new(state))),
            Ok(None) => Ok(RebaseOutcome::Complete),
            // The branch has already moved. Propagating bare would report a
            // landed rewrite as a failure, with no undo entry and no reload —
            // so record the move first, then say which half failed.
            //
            // Not `record_undo_if_changed`: `tip_before` here is the temporary
            // commit the fold made, so undoing to it would leave the branch on
            // a synthetic commit. The fold's own snapshot names where the user
            // actually started.
            Err(e) => {
                self.record_failed_fold_undo(label, snapshot)?;
                Err(e).context(
                    "the rewrite landed, but putting your other uncommitted changes \
                     back failed",
                )
            }
        }
    }

    /// Make an operation that failed after moving the branch undoable.
    ///
    /// An error that left the branch where this call started changed nothing.
    /// Past it, the rewrite landed: record it from `tip_before`, drop the
    /// conflict it resumed, and mark the error [`LandedPartway`]. Two cases
    /// are left as they are: a conflict recorded on the tip the branch now
    /// holds is the one that failed to write, which recovery needs, and a fold
    /// is unwound from its snapshot by the caller.
    fn record_landed_partway(
        &mut self,
        rewrite: &Rewrite<'_>,
        started_from: StartedFrom,
        e: anyhow::Error,
    ) -> anyhow::Error {
        let Some(tip) = self.landed_tip(rewrite) else {
            return e;
        };
        let stale_conflict = match journal::in_progress(self) {
            Ok(Some(InProgress::Conflict(state))) if state.new_tip_oid == tip => return e,
            Ok(Some(InProgress::Conflict(_))) => true,
            _ => false,
        };
        // Undo first: a conflict cleared with nothing recorded in its place
        // would leave neither a way to resume nor a way back.
        let recorded = self
            .record_landed_undo(rewrite, &tip, started_from)
            .and_then(|()| {
                if stale_conflict {
                    journal::clear_in_progress(self)
                } else {
                    Ok(())
                }
            });
        match recorded {
            Ok(()) => e.context(LandedPartway {
                label: rewrite.label.to_string(),
            }),
            Err(journal_err) => e.context(format!(
                "the branch moved, and recording that for undo failed: {journal_err:#}"
            )),
        }
    }

    /// The tip a failed `rewrite` left the branch on, when that is something
    /// [`Self::record_landed_partway`] has to record: not when the branch is
    /// still where the call started, and not for a fold.
    fn landed_tip(&self, rewrite: &Rewrite<'_>) -> Option<Oid> {
        let tip = self.head_oid().ok()?;
        if &tip == rewrite.resumed_from {
            return None;
        }
        let is_fold = journal::worktree_source(self)
            .ok()
            .flatten()
            .is_some_and(|snapshot| rewrite.tip_before == &snapshot.temp_oid);
        (!is_fold).then_some(tip)
    }

    /// The undo entry for a rewrite that moved the branch to `tip` and then
    /// failed. A checkout cut short leaves files and index out of step with
    /// `tip`, which a hard reset back would refuse as uncommitted changes — so
    /// that case resets the index alone and leaves the files as they are.
    ///
    /// Only an operation that started clean can tell its own leftovers that
    /// way: anywhere else they may be the user's, and resetting the index would
    /// unstage them.
    fn record_landed_undo(
        &mut self,
        rewrite: &Rewrite<'_>,
        tip: &Oid,
        started_from: StartedFrom,
    ) -> Result<()> {
        let Rewrite {
            label, tip_before, ..
        } = *rewrite;
        if matches!(started_from, StartedFrom::UserChanges) || !self.is_worktree_dirty()? {
            return journal::record_undo(
                self,
                journal::UndoRecord::RefMove {
                    label: label.to_string(),
                    tip_before: tip_before.clone(),
                    tip_after: tip.clone(),
                },
            );
        }
        let index_tree = journal::current_index_tree(self)?;
        let tree_before = Oid::from(self.commit_tree_id(git2::Oid::from(tip_before))?);
        journal::record_undo(
            self,
            journal::UndoRecord::MixedReset {
                label: label.to_string(),
                tip_before: tip_before.clone(),
                tip_after: tip.clone(),
                index_tree_before: tree_before,
                index_tree_after: index_tree,
            },
        )
    }

    /// Record the undo entry for a fold whose carry-back failed.
    ///
    /// The rewrite has landed, so it has to be undoable — reporting a failure
    /// and recording nothing would leave the user with history they cannot get
    /// back from. The index tree is read as it stands rather than as the carry
    /// intended, because that is what undo would be putting back.
    fn record_failed_fold_undo(
        &mut self,
        label: &str,
        snapshot: &crate::repo::LiftedRow,
    ) -> Result<()> {
        let tip_after = self.head_oid()?;
        let index_tree_after = {
            let mut index = self.inner.index().context("failed to open index")?;
            index.read(true).context("failed to refresh index")?;
            Oid::from(index.write_tree().context("failed to write index tree")?)
        };
        journal::record_undo(
            self,
            journal::UndoRecord::MixedReset {
                label: label.to_string(),
                tip_before: snapshot.tip_before.clone(),
                tip_after,
                index_tree_before: snapshot.index_tree_before.clone(),
                index_tree_after,
            },
        )
    }

    /// Complete a squash whose source was a working-tree row: put the other
    /// row's changes back where they came from and record the operation as one
    /// undoable step.
    ///
    /// The undo has to restore the index alongside the branch — the row's
    /// changes were staged or unstaged before and are committed after — so this
    /// records a mixed reset rather than the plain ref move every other
    /// operation uses.
    ///
    /// Returns the conflict to resolve when the other row's changes cannot be
    /// carried onto what the user resolved the fold to. The rewrite stands
    /// either way; only the working tree is still in the air, and the record
    /// stays in the journal until it settles.
    fn finish_worktree_source(
        &mut self,
        label: &str,
        snapshot: &crate::repo::LiftedRow,
    ) -> Result<Option<crate::repo::ConflictState>> {
        let tip_after = self.head_oid()?;
        let index_tree_after = match lift_op::finish(self, snapshot)? {
            lift_op::Settled::Done(index_tree) => index_tree,
            lift_op::Settled::Clash(files) => {
                let state = crate::repo::ConflictState {
                    operation_label: label.to_string(),
                    // The lift is what an abort rewinds to, which unwinds the
                    // whole fold — the rewrite included.
                    original_branch_oid: snapshot.temp_oid.clone(),
                    new_tip_oid: tip_after.clone(),
                    conflicting_commit_oid: tip_after,
                    conflicting_files: files,
                    settled_files: Vec::new(),
                    still_unresolved: false,
                    resume: crate::repo::Resume::CarryRow(snapshot.clone()),
                    autofixup_context: None,
                    branch_refname: self.current_branch_refname().unwrap_or_default(),
                };
                // The reapply already wrote the markers, so this records why
                // they are there rather than getting ahead of them.
                journal::set_in_progress(
                    self,
                    &crate::repo::InProgress::Conflict(Box::new(state.clone())),
                )?;
                return Ok(Some(state));
            }
        };
        journal::record_undo(
            self,
            journal::UndoRecord::MixedReset {
                label: label.to_string(),
                tip_before: snapshot.tip_before.clone(),
                tip_after,
                index_tree_before: snapshot.index_tree_before.clone(),
                index_tree_after,
            },
        )?;
        journal::set_worktree_source(self, None)?;
        Ok(None)
    }

    /// Wrap a `Result<()>` operation (reword, split): on success, record an
    /// undo entry from `tip_before` to the resulting tip.
    pub(super) fn record_unit_undo(
        &mut self,
        label: &str,
        tip_before: &Oid,
        result: Result<()>,
    ) -> Result<()> {
        if let Err(e) = result {
            return Err(self.record_landed_partway(
                &Rewrite::from_tip(label, tip_before),
                StartedFrom::UserChanges,
                e,
            ));
        }
        self.record_undo_if_changed(label, tip_before)
    }

    /// Push an undo entry from `tip_before` to the current HEAD, unless the
    /// branch did not actually move.
    pub(super) fn record_undo_if_changed(&mut self, label: &str, tip_before: &Oid) -> Result<()> {
        if let Ok(after) = self.head_oid()
            && &after != tip_before
        {
            journal::record_undo(
                self,
                journal::UndoRecord::RefMove {
                    label: label.to_string(),
                    tip_before: tip_before.clone(),
                    tip_after: after,
                },
            )?;
        }
        Ok(())
    }

    /// Run an index-only operation (stage/unstage all), recording an undo entry
    /// from the before-tree to the after-tree. Reports `NoOp` when the index tree
    /// is unchanged, so nothing is journalled.
    pub(super) fn journaled_index_op(
        &mut self,
        label: &str,
        op: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<crate::repo::StageOutcome> {
        let head = self.head_oid()?;
        let before = journal::current_index_tree(self)?;
        op(self)?;
        let after = journal::current_index_tree(self)?;
        if before == after {
            return Ok(crate::repo::StageOutcome::NoOp);
        }
        journal::record_undo(
            self,
            journal::UndoRecord::IndexChange {
                label: label.to_string(),
                head,
                index_tree_before: before,
                index_tree_after: after,
            },
        )?;
        Ok(crate::repo::StageOutcome::Changed)
    }
}
