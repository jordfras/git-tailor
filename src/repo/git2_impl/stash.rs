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

//! Auto-stash: stash dirty working-tree state around operations that need a
//! clean tree, then restore the exact staged/unstaged split afterwards.
//!
//! The stash and the pre-operation tip are recorded in the journal so the
//! restore can happen when the operation truly completes — even across a
//! conflict pause or a crash/restart — and so a conflicting reapply can be
//! aborted all the way back to the pre-operation state.

use anyhow::{Context, Result};
use git2::{Signature, StashApplyOptions};

use super::super::{AutostashContinue, AutostashRestore, LiftedRow};
use super::Git2Repo;
use super::conflict;
use super::journal;
use super::journal::{AutostashRecord, ParkedRow};
use crate::Oid;
use crate::repo::RepoRead;

impl Git2Repo {
    /// Stash dirty working-tree state (staged + unstaged) when auto-stash is
    /// enabled and the tree is dirty, recording the stash and the current
    /// branch tip in the journal.
    ///
    /// Tracked changes only. Untracked files used to be swept in as well, to
    /// stop a checkout landing on top of one, but that never worked: the stash
    /// is only taken when [`Self::is_worktree_dirty`] says so, and that ignores
    /// untracked files — so the one case it was meant to cover, a working tree
    /// holding nothing else, never triggered it. When it *did* fire it merely
    /// deferred the clash into the reapply, which merged the stashed copy onto
    /// the reintroduced file and left conflict markers behind without an
    /// unmerged index entry for [`Self::restore_autostash`] to notice.
    ///
    /// That case is now refused up front by
    /// [`Git2Repo::refuse_untracked_collisions`], which needs the file left
    /// where it is to see it. Leaving untracked files alone also matches what
    /// the working-tree fold has always done, so the two agree on what they
    /// touch.
    ///
    /// Idempotent: if a stash is already recorded for the in-flight operation
    /// (e.g. a multi-step squash), this is a no-op so the dirty state is stashed
    /// exactly once.
    pub(super) fn save_autostash(&mut self) -> Result<()> {
        if !self.autostash {
            return Ok(());
        }
        // Before the journal: a clean tree is not going to write it, so a
        // journal it cannot read must not be what refuses the operation.
        if !self.is_worktree_dirty()? {
            return Ok(());
        }
        if journal::autostash(self)?.is_some() {
            return Ok(());
        }

        // A fold parks with the branch already on its temporary commit, so a
        // stash taken now would record that as its `pre_op_tip`. The mirror of
        // [`Self::refuse_if_work_set_aside`].
        if let Some(parked) = journal::parked(self)? {
            anyhow::bail!(
                "A working-tree squash has set your other row aside in stash {0}. \
                 Finish or abort it before an operation that needs to stash. \
                 Recover the row with `git stash apply {0}` if it is stranded.",
                parked.stash
            );
        }

        // Captured before the operation advances the ref, so an aborted reapply
        // can rewind here — where the stash, whose base this tip is, re-applies
        // cleanly.
        let pre_op_tip = self.head_oid()?;
        let branch_refname = self.current_branch_refname().unwrap_or_default();

        let stash = self.take_stash("git-tailor: autostash")?;
        journal::set_autostash(
            self,
            Some(AutostashRecord {
                stash,
                pre_op_tip,
                applied_with_conflict: false,
                branch_refname,
            }),
        )?;
        Ok(())
    }

    /// Set the row `lifted` did not take aside for the duration of the fold.
    /// A no-op when that row is clean.
    pub(super) fn park_row(&mut self, lifted: &LiftedRow) -> Result<()> {
        if !self.is_worktree_dirty()? {
            return Ok(());
        }
        // The lift refuses this up front; should its prediction ever miss,
        // --no-stash still never stashes.
        if !self.autostash {
            anyhow::bail!(
                "Folding the {} would set the rest of your changes aside in the \
                 stash, and --no-stash is set.",
                lifted.source.label().to_lowercase()
            );
        }

        // Its own slot, but still one record. `lift` refuses a second fold, so
        // an occupant here belongs to a fold that is over — and overwriting it
        // would leave its stash named by nothing.
        if let Some(existing) = journal::parked(self)?
            && existing.temp_oid != lifted.temp_oid
        {
            anyhow::bail!(
                "A working-tree squash left changes set aside in stash {0}, and \
                 nothing has put them back. Recover them with \
                 `git stash apply {0}` before starting another.",
                existing.stash
            );
        }

        let stash = self.take_stash("git-tailor: working-tree changes")?;
        journal::set_parked(
            self,
            Some(ParkedRow {
                stash,
                temp_oid: lifted.temp_oid.clone(),
                applied_with_conflict: false,
            }),
        )
    }

    /// Refuse to start a fold while an auto-stash is still out.
    ///
    /// With both live the fold lands, the older auto-stash reapplies onto its
    /// result, and aborting that reapply rewinds to the older operation's tip —
    /// discarding the fold. Asked before the fold moves anything, so it holds
    /// whether or not the fold has a row of its own to park.
    pub(super) fn refuse_if_work_set_aside(&self) -> Result<()> {
        if let Some(existing) = journal::autostash(self)? {
            anyhow::bail!(
                "Work is already set aside in stash {0} and has not been put back. \
                 Recover it with `git stash apply {0}` — `git stash pop` would act \
                 on whatever is at stash@{{0}}, which may be something else.",
                existing.stash
            );
        }
        Ok(())
    }

    /// The row this fold parked, or `None` when it parked nothing.
    fn parked_row(&self, lifted: &LiftedRow) -> Result<Option<ParkedRow>> {
        Ok(journal::parked(self)?.filter(|p| p.temp_oid == lifted.temp_oid))
    }

    /// Whether this fold has a row parked. A fold whose counterpart was clean
    /// has none, and neither has one whose record was lost before it was
    /// written.
    pub(super) fn has_parked_row(&self, lifted: &LiftedRow) -> Result<bool> {
        Ok(self.parked_row(lifted)?.is_some())
    }

    /// Stash what an abandoned edit left uncommitted. No record names it, as it
    /// is the user's to put back: it was made on commits that are going away.
    pub(super) fn stash_abandoned_edit(&mut self) -> Result<Option<Oid>> {
        // Neither git nor libgit2 can stash an unmerged index.
        let conflicted = conflict::read_conflicting_files(self);
        if !conflicted.is_empty() {
            let files: Vec<_> = conflicted.iter().map(|f| f.display().to_string()).collect();
            anyhow::bail!(
                "unresolved conflicts in {}. Stage them resolved, or abort the rebase or \
                 cherry-pick that left them, and restart gt",
                files.join(", ")
            );
        }
        if !self.is_worktree_dirty()? {
            return Ok(None);
        }
        if !self.autostash {
            self.check_no_dirty_state()?;
        }
        self.take_stash("git-tailor: uncommitted changes from an interrupted edit")
            .context("could not stash the uncommitted changes")
            .map(Some)
    }

    /// Stash everything uncommitted under `message` and report where it went.
    ///
    /// The mechanics only — the caller has already established there is
    /// something to take, and owns whatever record names the result.
    fn take_stash(&mut self, message: &str) -> Result<Oid> {
        // Without this, `stash_save2` would serialize the stale blob for a
        // same-size edit and lose it.
        self.refresh_index_stat_cache()?;

        let sig = self
            .inner
            .signature()
            .or_else(|_| Signature::now("git-tailor", "git-tailor@localhost"))?;
        let oid = self.inner.stash_save2(&sig, Some(message), None)?;

        // The stash reset the working tree and index; refresh the cached index
        // so subsequent reads on this handle see the clean state.
        self.inner.index()?.read(true)?;
        Ok(Oid::from(oid))
    }

    /// Put work set aside back at `base`, the commit it was taken on, and drop
    /// it. The merge cannot conflict — a stash applied onto its own base is a
    /// no-op — but an untracked file sitting on one of its paths can still be in
    /// the way, which is refused by name before anything moves.
    ///
    /// The abort half of [`Self::park_row`], for a caller that will move the
    /// branch itself afterwards — the fold rewinds past `base` to the tip it
    /// started from, which [`Self::abort_autostash`] has no reason to do.
    pub(super) fn abort_work_aside(&mut self, lifted: &LiftedRow) -> Result<()> {
        // The reset below moves whatever branch HEAD resolves to now, so it has
        // to still be the one the fold started on.
        self.refuse_if_branch_switched(&lifted.branch_refname)?;

        // Read before the reset, but the reset happens either way: a row whose
        // counterpart was clean leaves nothing to set aside, and the working
        // tree still has to come back to `base` from wherever the operation
        // checked it out to.
        let mine = self.parked_row(lifted)?;

        let base = &lifted.temp_oid;
        let base_oid = git2::Oid::from(base);
        let base_tree = self.commit_tree_id(base_oid)?;

        // Both writes checked before either happens, so a refusal leaves the fold
        // re-abortable rather than half-unwound. The reapply needs its own check:
        // a file the parked row newly staged is in no commit at all, so `base`'s
        // tree cannot account for it.
        self.refuse_tree_collisions(base_tree)?;
        if let Some(record) = &mine {
            let stash_tree = self.commit_tree_id(git2::Oid::from(&record.stash))?;
            self.refuse_untracked_collisions(base_tree, stash_tree)?;
        }

        // Scoped so the commit's borrow ends before the stash mutations below.
        {
            let base_commit = self.inner.find_commit(base_oid)?;
            self.inner
                .reset(base_commit.as_object(), git2::ResetType::Hard, None)?;
        }

        let Some(record) = mine else {
            self.inner.index()?.read(true)?;
            return Ok(());
        };

        let git_oid = git2::Oid::from(&record.stash);
        if let Some(index) = self.stash_index_of(git_oid)? {
            let mut opts = StashApplyOptions::new();
            opts.reinstantiate_index();
            self.inner
                .stash_apply(index, Some(&mut opts))
                .context("failed to put the working-tree changes back")?;
            if let Some(index) = self.stash_index_of(git_oid)? {
                self.inner.stash_drop(index)?;
            }
        }
        self.inner.index()?.read(true)?;
        journal::set_parked(self, None)
    }

    /// Drop the row this fold parked without putting it back, and forget it.
    ///
    /// For a fold being abandoned rather than finished or unwound, where the
    /// content has already been preserved somewhere else. Nothing else may use
    /// this: a stash dropped without a copy elsewhere is work destroyed.
    pub(super) fn discard_work_aside(&mut self, lifted: &LiftedRow) -> Result<()> {
        let Some(record) = self.parked_row(lifted)? else {
            return Ok(());
        };
        if let Some(index) = self.stash_index_of(git2::Oid::from(&record.stash))? {
            self.inner
                .stash_drop(index)
                .context("failed to drop the set-aside changes")?;
        }
        journal::set_parked(self, None)
    }

    /// Put the row this fold parked back, reporting whether it landed clean.
    pub(super) fn restore_parked_row(&mut self, lifted: &LiftedRow) -> Result<AutostashRestore> {
        let Some(record) = self.parked_row(lifted)? else {
            return Ok(AutostashRestore::Done);
        };

        match self.reapply_stash(&record.stash, record.applied_with_conflict)? {
            AutostashRestore::Conflict { files } => {
                if !record.applied_with_conflict {
                    journal::set_parked(
                        self,
                        Some(ParkedRow {
                            applied_with_conflict: true,
                            ..record
                        }),
                    )?;
                }
                Ok(AutostashRestore::Conflict { files })
            }
            AutostashRestore::Done => {
                journal::set_parked(self, None)?;
                Ok(AutostashRestore::Done)
            }
        }
    }

    /// Finish putting a parked row back once the user has resolved its clash.
    pub(super) fn continue_parked_row(&mut self, lifted: &LiftedRow) -> Result<AutostashContinue> {
        let Some(record) = self.parked_row(lifted)? else {
            return Ok(AutostashContinue::Resolved);
        };

        let outcome = self.settle_resolved_stash(&record.stash)?;
        if matches!(outcome, AutostashContinue::Resolved) {
            journal::set_parked(self, None)?;
        }
        Ok(outcome)
    }

    /// Reapply and drop the recorded auto-stash, restoring the staged/unstaged
    /// split. Returns [`AutostashRestore::Done`] when nothing is recorded or it
    /// reapplies cleanly.
    ///
    /// A content clash is detected through the index rather than the return
    /// value: `stash_apply` writes conflict markers and leaves unmerged entries
    /// behind, reporting either `Ok` or `Conflict` depending on whether the
    /// staged/unstaged split could be reinstantiated. On conflict the stash is
    /// **kept** and the journal record is flagged `applied_with_conflict`, so the
    /// user's changes are never lost and startup recovery does not reapply it a
    /// second time.
    ///
    /// A path an untracked file occupies is refused first. It raises the same
    /// `Conflict` code as a content clash but has nothing to resolve: the
    /// checkout cannot land at all, so the fallback below would retry something
    /// that cannot succeed and report it as a generic failure.
    pub(super) fn restore_autostash(&mut self) -> Result<AutostashRestore> {
        let Some(record) = journal::autostash(self)? else {
            return Ok(AutostashRestore::Done);
        };

        match self.reapply_stash(&record.stash, record.applied_with_conflict)? {
            AutostashRestore::Conflict { files } => {
                // Keep the stash and flag the record so we don't reapply it again.
                if !record.applied_with_conflict {
                    journal::set_autostash(
                        self,
                        Some(AutostashRecord {
                            applied_with_conflict: true,
                            ..record
                        }),
                    )?;
                }
                Ok(AutostashRestore::Conflict { files })
            }
            AutostashRestore::Done => {
                journal::set_autostash(self, None)?;
                Ok(AutostashRestore::Done)
            }
        }
    }

    /// Reapply `stash`, reporting whether it landed clean. Drops it when it did.
    ///
    /// The mechanics only: the caller owns the record naming `stash` and is what
    /// persists the outcome.
    fn reapply_stash(&mut self, stash: &Oid, already_conflicted: bool) -> Result<AutostashRestore> {
        // Already reapplied with conflicts in an earlier run (or earlier this
        // session): the markers are in the tree, so just report the conflict.
        if already_conflicted {
            return Ok(AutostashRestore::Conflict {
                files: self.autostash_conflicting_files()?,
            });
        }

        let git_oid = git2::Oid::from(stash);
        let index = self.stash_index_of(git_oid)?.ok_or_else(|| {
            anyhow::anyhow!("auto-stash {} not found in the stash list", stash.short())
        })?;

        // The stash holds what was tracked when it was taken, which includes
        // paths that exist in no commit. Nothing else puts those back on disk,
        // so an untracked file can be sitting on one by the time the reapply
        // runs. Checked before the apply, where the stash is still intact and
        // the user can clear the path and retry.
        let stash_tree = self.commit_tree_id(git_oid)?;
        let current_tree = self.commit_tree_id(git2::Oid::from(&self.head_oid()?))?;
        self.refuse_untracked_collisions(current_tree, stash_tree)?;

        // `reinstantiate_index` asks libgit2 to restore the staged/unstaged
        // split as well as the contents. It cannot do both when the reapply
        // conflicts: a path cannot be staged and unmerged at once, so libgit2
        // refuses with `Conflict` rather than writing markers. Refusing would
        // strand the user — the rewrite is already done and their work is only
        // in the stash, with no dialog to resolve it — so fall back to a plain
        // apply, which does write markers. The split is what gives way, and it
        // is the lesser loss: the contents are on disk and resolvable.
        //
        // Retrying assumes the refused attempt applied nothing. libgit2 checks
        // for conflicts against the index before it writes, so it gives up
        // before touching the working tree — but it is its assumption to keep,
        // and a partial apply followed by this retry would apply twice.
        let mut opts = StashApplyOptions::new();
        opts.reinstantiate_index();
        if let Err(e) = self.inner.stash_apply(index, Some(&mut opts)) {
            if e.code() != git2::ErrorCode::Conflict {
                return Err(e).context(
                    "could not reapply auto-stashed changes — they may conflict \
                     with the result; your changes remain in `git stash list`",
                );
            }
            self.inner
                .stash_apply(index, Some(&mut StashApplyOptions::new()))
                .context(
                    "could not reapply auto-stashed changes — they may conflict \
                     with the result; your changes remain in `git stash list`",
                )?;
        }

        let files = self.autostash_conflicting_files()?;
        if !files.is_empty() {
            return Ok(AutostashRestore::Conflict { files });
        }

        // Re-resolved, not reused from before the apply: `refs/stash` is
        // repository-wide while the session lock is per working tree, so a push
        // from a linked worktree shifts every position.
        if let Some(index) = self.stash_index_of(git_oid)? {
            self.inner.stash_drop(index)?;
        }
        self.inner.index()?.read(true)?;
        Ok(AutostashRestore::Done)
    }

    /// Stage the files the user has resolved; if none remain conflicted, drop the
    /// stash and clear the journal record.
    pub(super) fn continue_autostash(&mut self) -> Result<AutostashContinue> {
        let Some(record) = journal::autostash(self)? else {
            return Ok(AutostashContinue::Resolved);
        };

        let outcome = self.settle_resolved_stash(&record.stash)?;
        if matches!(outcome, AutostashContinue::Resolved) {
            journal::set_autostash(self, None)?;
        }
        Ok(outcome)
    }

    /// Stage what the user resolved and drop `stash` if nothing is left
    /// conflicted.
    ///
    /// The mechanics only: the caller owns the record naming `stash`.
    fn settle_resolved_stash(&mut self, stash: &Oid) -> Result<AutostashContinue> {
        let resolved = self.autostash_conflicting_files()?;
        conflict::auto_stage_resolved_conflicts(self, &resolved)?;

        let files = self.autostash_conflicting_files()?;
        if !files.is_empty() {
            return Ok(AutostashContinue::StillUnresolved { files });
        }

        if let Some(index) = self.stash_index_of(git2::Oid::from(stash))? {
            self.inner.stash_drop(index)?;
        }
        self.inner.index()?.read(true)?;
        Ok(AutostashContinue::Resolved)
    }

    /// Rewind branch + working tree to the pre-operation tip (undoing the
    /// operation), re-apply the stash there (always conflict-free, since that
    /// tip is the stash's base), drop it, and forget the reverted operation.
    pub(super) fn abort_autostash(&mut self) -> Result<()> {
        let Some(record) = journal::autostash(self)? else {
            return Ok(());
        };
        // The hard reset below moves whatever branch HEAD resolves to now; that
        // has to still be the branch this stash was taken on.
        self.refuse_if_branch_switched(&record.branch_refname)?;
        let discarded_tip = self.head_oid()?;

        // Scoped: the commit's borrow of `self.inner` must end before the
        // stash mutations below, which need it mutably.
        {
            let pre = git2::Oid::from(&record.pre_op_tip);
            let pre_commit = self.inner.find_commit(pre)?;

            // A hard reset writes the whole tip's tree out, so it reintroduces
            // every path the operation removed — checked before anything moves.
            let pre_tree = pre_commit
                .tree()
                .context("failed to read the pre-operation tree")?
                .id();
            self.refuse_tree_collisions(pre_tree)?;

            // Hard-reset to the pre-operation tip, discarding the conflicted
            // reapply (and the operation's commits) in one step.
            self.inner
                .reset(pre_commit.as_object(), git2::ResetType::Hard, None)?;
        }

        // Re-apply the stash onto its own base — no conflict — and drop it.
        let git_oid = git2::Oid::from(&record.stash);
        if let Some(index) = self.stash_index_of(git_oid)? {
            let mut opts = StashApplyOptions::new();
            opts.reinstantiate_index();
            self.inner.stash_apply(index, Some(&mut opts)).context(
                "failed to restore auto-stashed changes while aborting; they \
                 remain in `git stash list`",
            )?;
            if let Some(index) = self.stash_index_of(git_oid)? {
                self.inner.stash_drop(index)?;
            }
        }
        self.inner.index()?.read(true)?;

        journal::set_autostash(self, None)?;
        journal::drop_reverted_undo_record(self, &record.pre_op_tip, &discarded_tip)
    }

    /// Conflicting paths (index stage > 0) from a fresh read of the index.
    fn autostash_conflicting_files(&self) -> Result<Vec<std::path::PathBuf>> {
        let mut index = self.inner.index()?;
        index.read(true)?;
        Ok(conflict::collect_conflict_files_from_index(&index))
    }

    /// Find the current index of the stash entry with the given OID, if present.
    fn stash_index_of(&mut self, oid: git2::Oid) -> Result<Option<usize>> {
        let mut found = None;
        self.inner.stash_foreach(|index, _message, stash_oid| {
            if *stash_oid == oid {
                found = Some(index);
                false // stop iterating
            } else {
                true
            }
        })?;
        Ok(found)
    }
}
