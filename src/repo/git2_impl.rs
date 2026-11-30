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

use anyhow::{Context, Result};
use bstr::{BStr, BString};
use std::path::{Path, PathBuf};

use crate::fragmap::FragMapProgress;
use crate::{CommitDiff, CommitInfo, Oid, app::SquashMode};

use super::{RepoRead, RepoWrite};

/// Convert a libgit2 OID into our domain `Oid` type.
impl From<git2::Oid> for Oid {
    fn from(oid: git2::Oid) -> Self {
        Oid::new(oid.to_string())
    }
}

/// Convert our domain `Oid` back into a libgit2 OID.
impl From<&Oid> for git2::Oid {
    fn from(oid: &Oid) -> Self {
        git2::Oid::from_str(oid.long()).expect("Oid always holds a valid git OID hex string")
    }
}

mod autofixup_op;
mod cherry_pick;
mod commit_staged_op;
mod commit_write;
mod conflict;
mod drop_op;
mod edit_op;
mod guards;
mod hunks;
mod journal;
mod lift_op;
mod move_op;
mod reads;
mod record;
mod reword_op;
mod split_op;
mod squash_op;
mod stage_op;
mod stash;
mod worktree_write;

/// Whether [`Git2Repo::enable_flushing_writes_to_disk`] was called; process-wide,
/// as libgit2's own setting is.
static FLUSHING_WRITES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Concrete git repository backed by `libgit2` via the `git2` crate.
///
/// Construct with [`Git2Repo::open`]; then use through the [`GitRepo`] trait.
pub struct Git2Repo {
    inner: git2::Repository,
    /// When true, operations that need a clean working tree auto-stash dirty
    /// state instead of refusing (see [`RepoWrite::autostash_save`]), and a
    /// fold may set the other working-tree row aside in the stash.
    autostash: bool,
}

impl Git2Repo {
    /// Make libgit2 flush every object and ref it writes to disk, so that
    /// nothing the journal names can be lost to a power cut. It flushes
    /// nothing by default.
    ///
    /// Applies to the whole process. A repository decides whether to flush its
    /// refs when it first reads them, so call this before [`Self::open`].
    pub fn enable_flushing_writes_to_disk() -> Result<()> {
        libgit2_sys::init();
        // SAFETY: the option takes one `int` and sets a flag, as git2's own safe
        // `opts::enable_caching` does for its option.
        let code = unsafe {
            libgit2_sys::git_libgit2_opts(
                libgit2_sys::GIT_OPT_ENABLE_FSYNC_GITDIR as std::ffi::c_int,
                1 as std::ffi::c_int,
            )
        };
        if code < 0 {
            return Err(git2::Error::last_error(code))
                .context("failed to make libgit2 flush its writes");
        }
        FLUSHING_WRITES.store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    /// Try to open a git repository by iteratively trying the given path and
    /// its parents until a repository root is found.
    pub fn open(mut path: std::path::PathBuf) -> Result<Self> {
        loop {
            let result = git2::Repository::open(&path);
            if let Ok(repo) = result {
                return Ok(Git2Repo {
                    inner: repo,
                    autostash: true,
                });
            }
            if !path.pop() {
                anyhow::bail!("Could not find git repository root");
            }
        }
    }

    /// Enable or disable auto-stash for this session (off with `--no-stash`). On
    /// by default.
    pub fn set_autostash(&mut self, enabled: bool) {
        self.autostash = enabled;
    }

    /// List local/remote-tracking branch and tag names, for shell completion of
    /// the `base` argument.
    pub fn list_ref_names(&self) -> Result<Vec<String>> {
        reads::list_ref_names(self)
    }

    /// Path to the repository's git directory (the `.git` dir for a normal repo,
    /// `.git/worktrees/<name>` for a linked working tree).
    pub fn git_dir(&self) -> &std::path::Path {
        self.inner.path()
    }

    pub(super) fn stage_file(&mut self, path: &Path) -> Result<()> {
        let mut index = self.inner.index().context("failed to read index")?;
        index
            .read(true)
            .context("failed to refresh index from disk")?;

        let workdir = self
            .inner
            .workdir()
            .ok_or_else(|| anyhow::anyhow!("repository has no working directory"))?;

        if workdir.join(path).exists() {
            // File is present — add it to clear conflict stages and create a
            // normal stage-0 entry.
            index
                .add_path(path)
                .with_context(|| format!("failed to stage '{}'", path.display()))?;
        } else {
            // File was deleted — remove all index entries for this path
            // (stages 0, 1, 2, 3) so the deletion is staged and no phantom
            // conflict entries remain.
            index
                .remove_path(path)
                .with_context(|| format!("failed to remove '{}' from index", path.display()))?;
        }

        index
            .write()
            .context("failed to write index after staging")?;
        Ok(())
    }
}

impl RepoRead for Git2Repo {
    fn head_oid(&self) -> Result<Oid> {
        reads::head_oid(self)
    }

    fn head_branch(&self) -> Result<String> {
        self.current_branch_refname()
    }

    fn find_reference_point(&self, commit_ish: &str) -> Result<Oid> {
        reads::find_reference_point(self, commit_ish)
    }

    fn list_commits(&self, from_oid: &Oid, to_oid: &Oid) -> Result<Vec<CommitInfo>> {
        reads::list_commits(self, from_oid, to_oid)
    }

    fn commit_message_bytes(&self, commit_oid: &Oid) -> Result<BString> {
        Ok(self
            .inner
            .find_commit(git2::Oid::from(commit_oid))
            .context("failed to read the commit")?
            .message_bytes()
            .into())
    }

    fn commit_diff(&self, oid: &Oid, context_lines: u32) -> Result<CommitDiff> {
        reads::commit_diff(self, oid, context_lines)
    }

    fn commit_diff_for_fragmap(&self, oid: &Oid) -> Result<CommitDiff> {
        reads::commit_diff_for_fragmap(self, oid)
    }

    fn staged_diff(&self, context_lines: u32) -> Result<Option<CommitDiff>> {
        reads::staged_diff(self, context_lines)
    }

    fn staged_diff_for_fragmap(&self) -> Result<Option<CommitDiff>> {
        reads::staged_diff_for_fragmap(self)
    }

    fn unstaged_diff(&self, context_lines: u32) -> Result<Option<CommitDiff>> {
        reads::unstaged_diff(self, context_lines)
    }

    fn unstaged_diff_for_fragmap(&self) -> Result<Option<CommitDiff>> {
        reads::unstaged_diff_for_fragmap(self)
    }

    fn get_config_string(&self, key: &str) -> Result<Option<String>> {
        reads::get_config_string(self, key)
    }

    fn workdir(&self) -> Option<std::path::PathBuf> {
        reads::workdir(self)
    }

    fn is_worktree_dirty(&self) -> Result<bool> {
        // Calls the inherent `Git2Repo::is_worktree_dirty` (inherent methods
        // take resolution priority over trait methods), not itself.
        Git2Repo::is_worktree_dirty(self)
    }

    fn read_index_stage(&self, path: &Path, stage: i32) -> Result<Option<Vec<u8>>> {
        reads::read_index_stage(self, path, stage)
    }

    fn read_conflicting_files(&self) -> Vec<PathBuf> {
        conflict::read_conflicting_files(self)
    }

    fn root_commit_oid(&self) -> Result<Oid> {
        reads::root_commit_oid(self)
    }

    fn default_branch(&self) -> Result<Option<String>> {
        reads::default_branch(self)
    }

    fn has_reference(&self, full_name: &str) -> Result<bool> {
        reads::has_reference(self, full_name)
    }

    fn commit_walker<'a>(
        &'a self,
        from_oid: &Oid,
        to_oid: &Oid,
    ) -> Result<Box<dyn Iterator<Item = Result<CommitInfo>> + 'a>> {
        reads::commit_walker(self, from_oid, to_oid)
    }

    fn count_split_per_file(&self, commit_oid: &Oid) -> Result<usize> {
        split_op::count_split_per_file(self, commit_oid)
    }

    fn count_split_per_hunk(&self, commit_oid: &Oid) -> Result<usize> {
        split_op::count_split_per_hunk(self, commit_oid)
    }

    fn count_split_per_hunk_group(
        &self,
        commit_oid: &Oid,
        head_oid: &Oid,
        reference_oid: &Oid,
        progress: &mut dyn FnMut(FragMapProgress) -> bool,
    ) -> Result<usize> {
        split_op::count_split_per_hunk_group(self, commit_oid, head_oid, reference_oid, progress)
    }

    fn pending_undo_skips_autostash(&self) -> Result<bool> {
        journal::pending_undo_skips_autostash(self)
    }

    fn pending_redo_skips_autostash(&self) -> Result<bool> {
        journal::pending_redo_skips_autostash(self)
    }
}

// Every entry point below checks `refuse_if_cannot_start(head_oid)` as its
// first statement, before calling into the op module that does the rewrite.
// Keeping the check here rather than inside each op module means a new
// operation is written right next to the ones it is modeled on, where the
// check is the first line any of them would be copied from.
impl RepoWrite for Git2Repo {
    fn split_commit_per_file(&mut self, commit_oid: &Oid, head_oid: &Oid) -> Result<()> {
        self.refuse_if_cannot_start(head_oid)?;
        self.refuse_rewriting_from(commit_oid, head_oid)?;
        let outcome = split_op::split_commit_per_file(self, commit_oid, head_oid);
        self.record_unit_undo("Split", head_oid, outcome)
    }

    fn split_commit_per_hunk(&mut self, commit_oid: &Oid, head_oid: &Oid) -> Result<()> {
        self.refuse_if_cannot_start(head_oid)?;
        self.refuse_rewriting_from(commit_oid, head_oid)?;
        let outcome = split_op::split_commit_per_hunk(self, commit_oid, head_oid);
        self.record_unit_undo("Split", head_oid, outcome)
    }

    fn split_commit_per_hunk_group(
        &mut self,
        commit_oid: &Oid,
        head_oid: &Oid,
        reference_oid: &Oid,
        progress: &mut dyn FnMut(FragMapProgress) -> bool,
    ) -> Result<()> {
        self.refuse_if_cannot_start(head_oid)?;
        self.refuse_rewriting_from(commit_oid, head_oid)?;
        let outcome = split_op::split_commit_per_hunk_group(
            self,
            commit_oid,
            head_oid,
            reference_oid,
            progress,
        );
        self.record_unit_undo("Split", head_oid, outcome)
    }

    fn split_commit_out_files(
        &mut self,
        commit_oid: &Oid,
        file_paths: &[PathBuf],
        head_oid: &Oid,
    ) -> Result<()> {
        self.refuse_if_cannot_start(head_oid)?;
        self.refuse_rewriting_from(commit_oid, head_oid)?;
        let outcome = split_op::split_commit_out_files(self, commit_oid, file_paths, head_oid);
        self.record_unit_undo("Split", head_oid, outcome)
    }

    fn split_commit_out_hunks(
        &mut self,
        commit_oid: &Oid,
        hunks: &[(usize, usize)],
        head_oid: &Oid,
        context_lines: u32,
    ) -> Result<()> {
        self.refuse_if_cannot_start(head_oid)?;
        self.refuse_rewriting_from(commit_oid, head_oid)?;
        let outcome =
            split_op::split_commit_out_hunks(self, commit_oid, hunks, head_oid, context_lines);
        self.record_unit_undo("Split", head_oid, outcome)
    }

    fn reword_commit(
        &mut self,
        commit_oid: &Oid,
        new_message: &BStr,
        head_oid: &Oid,
    ) -> Result<()> {
        self.refuse_if_cannot_start(head_oid)?;
        self.refuse_rebuilding_in_place(commit_oid, head_oid)?;
        let outcome = reword_op::reword_commit(self, commit_oid, new_message, head_oid);
        self.record_unit_undo("Reword", head_oid, outcome)
    }

    fn drop_commit(&mut self, commit_oid: &Oid, head_oid: &Oid) -> Result<super::RebaseOutcome> {
        self.refuse_if_cannot_start(head_oid)?;
        self.refuse_dropping(commit_oid, head_oid)?;
        let outcome = drop_op::drop_commit(self, commit_oid, head_oid);
        self.journaled("Drop", head_oid, head_oid, outcome)
    }

    fn begin_edit(&mut self, commit_oid: &Oid, head_oid: &Oid) -> Result<()> {
        self.refuse_if_cannot_start(head_oid)?;
        self.refuse_rewriting_from(commit_oid, head_oid)?;
        edit_op::begin_edit(self, commit_oid, head_oid)
    }

    fn finish_edit(&mut self, commit_oid: &Oid) -> Result<super::EditOutcome> {
        // Capture the undo base (the original branch tip) before `finish_edit`
        // clears the in-progress record on completion.
        let original = journal::in_progress(self)?.map(|s| s.original_branch_oid().clone());
        let outcome = edit_op::finish_edit(self, commit_oid)?;
        if matches!(outcome, super::EditOutcome::Complete)
            && let Some(original) = original
        {
            self.record_undo_if_changed("Edit", &original)?;
        }
        Ok(outcome)
    }

    fn abort_edit(&mut self) -> Result<()> {
        edit_op::abort_edit(self)
    }

    fn rebase_continue(&mut self, state: &super::ConflictState) -> Result<super::RebaseOutcome> {
        // A paused conflict left a particular branch on a particular tip.
        // Either having changed means resuming would rewrite something nobody
        // asked it to.
        self.refuse_if_conflict_branch_moved(state)?;
        // A carry conflict is not a rebase step: the history it belongs to is
        // already written, and what is left settles the working tree and records
        // the fold's undo entry itself, so it does not go through `journaled`.
        if let super::Resume::CarryRow(lifted) = &state.resume {
            return lift_op::continue_carry(self, lifted, state);
        }
        if state.autofixup_context.is_some() {
            let outcome = autofixup_op::continue_autofixup(self, state);
            return self.journaled(
                autofixup_op::LABEL,
                &state.original_branch_oid,
                &state.new_tip_oid,
                outcome,
            );
        }
        let outcome = conflict::rebase_continue(self, state);
        self.journaled(
            &state.operation_label,
            &state.original_branch_oid,
            &state.new_tip_oid,
            outcome,
        )
    }

    fn rebase_abort(&mut self, state: &super::ConflictState) -> Result<()> {
        // Same as resuming: an abort writes the rewind to a branch, and it must
        // be the branch the conflict is on, still where it was left.
        self.refuse_if_conflict_branch_moved(state)?;
        // A squash sourced from a working-tree row has a temporary commit below
        // the conflict, holding changes the generic reset knows nothing about.
        // The snapshot rewinds past both, exactly — but only when the operation
        // being aborted is the one that made it. A record stranded by an earlier
        // run names a commit this abort has never heard of, and rewinding to it
        // would take the aborted operation's history with it.
        if let Some(snapshot) = journal::worktree_source(self)?
            && state.original_branch_oid == snapshot.temp_oid
        {
            return lift_op::restore(self, &snapshot);
        }
        conflict::rebase_abort(self, state)?;
        journal::clear_in_progress(self)
    }

    fn refuse_if_journal_unusable(&self) -> Result<()> {
        journal::refuse_if_unusable(self)
    }

    fn refuse_if_uncommittable(&self, authorship: super::Authorship) -> Result<()> {
        self.committer()?;
        if authorship == super::Authorship::New {
            self.author()?;
        }
        Ok(())
    }

    fn read_journal(&mut self) -> Result<super::JournalStatus> {
        Ok(journal::read(self))
    }

    fn clear_journal(&mut self) -> Result<()> {
        journal::discard_in_flight(self)
    }

    fn prune_stale_journal(&mut self) -> Result<()> {
        journal::prune_stale(self)
    }

    fn clean_journal(&mut self) -> Result<super::JournalCleanSummary> {
        // Both arms run before the sweep, which removes the only things naming
        // an in-flight fold's working tree. Neither is counted here — the sweep
        // counts what it leaves.
        //
        // Both refuse rather than carry on, because sweeping the pins after
        // failing to keep what they name is the destruction this exists to
        // prevent. That leaves the escape hatch refusing too, so the error says
        // what is still there to reach the work by.
        let still_pinned = "nothing was cleaned, so the objects are still \
                            pinned: `git for-each-ref refs/git-tailor` lists them";
        let trees_rescued = match journal::worktree_source(self) {
            Ok(Some(lifted)) => {
                lift_op::rescue(self, &lifted).context(still_pinned)?;
                None
            }
            Ok(None) => None,
            // No record to rescue from, so the pins stand in for it.
            Err(_) => Some(journal::rescue_pinned_trees(self).context(still_pinned)?),
        };

        Ok(super::JournalCleanSummary {
            trees_rescued,
            ..journal::clean(self)?
        })
    }

    fn rescued_trees(&self) -> Result<Vec<super::RescuedTree>> {
        journal::rescued_trees(self)
    }

    fn drop_rescued_trees(&mut self, refnames: &[String]) -> Result<usize> {
        journal::drop_rescued_trees(self, refnames)
    }

    fn undo(&mut self) -> Result<super::UndoOutcome> {
        journal::apply_undo(self)
    }

    fn redo(&mut self) -> Result<super::UndoOutcome> {
        journal::apply_redo(self)
    }

    fn stage_all(&mut self) -> Result<super::StageOutcome> {
        self.journaled_index_op("Stage all", stage_op::stage_all)
    }

    fn unstage_all(&mut self) -> Result<super::StageOutcome> {
        self.journaled_index_op("Unstage all", stage_op::unstage_all)
    }

    fn commit_staged(&mut self, message: &BStr) -> Result<super::CommitOutcome> {
        let before = reads::head_oid(self)?;
        match commit_staged_op::commit_staged(self, message)? {
            None => Ok(super::CommitOutcome::NothingStaged),
            Some(after) => {
                journal::record_commit_undo(self, "Commit", &before, &after)?;
                Ok(super::CommitOutcome::Committed)
            }
        }
    }

    fn lift_worktree_row(
        &mut self,
        source: super::WorktreeSource,
        target_oid: &Oid,
        head_oid: &Oid,
    ) -> Result<Option<super::LiftedRow>> {
        self.refuse_if_cannot_start(head_oid)?;
        lift_op::lift(self, source, target_oid, head_oid)
    }

    fn restore_lifted_row(&mut self, lifted: &super::LiftedRow) -> Result<()> {
        lift_op::restore(self, lifted)
    }

    fn recorded_lifted_row(&mut self) -> Result<Option<super::LiftedRow>> {
        journal::worktree_source(self)
    }

    fn rescue_lifted_row(&mut self, lifted: &super::LiftedRow) -> Result<Option<String>> {
        lift_op::rescue(self, lifted)
    }

    fn autostash_save(&mut self) -> Result<()> {
        self.save_autostash()
    }

    fn autostash_restore(&mut self) -> Result<crate::repo::AutostashRestore> {
        self.restore_autostash()
    }

    fn autostash_conflict_continue(&mut self) -> Result<crate::repo::AutostashContinue> {
        self.continue_autostash()
    }

    fn autostash_conflict_abort(&mut self) -> Result<()> {
        self.abort_autostash()
    }

    fn move_commit(
        &mut self,
        commit_oid: &Oid,
        insert_after_oid: Option<&Oid>,
        head_oid: &Oid,
    ) -> Result<super::RebaseOutcome> {
        self.refuse_if_cannot_start(head_oid)?;
        let outcome = move_op::move_commit(self, commit_oid, insert_after_oid, head_oid);
        self.journaled("Move", head_oid, head_oid, outcome)
    }

    fn squash_commits(
        &mut self,
        source_oid: &Oid,
        target_oid: &Oid,
        message: &BStr,
        head_oid: &Oid,
    ) -> Result<super::RebaseOutcome> {
        self.refuse_if_cannot_start(head_oid)?;
        let outcome = squash_op::squash_commits(self, source_oid, target_oid, message, head_oid);
        self.journaled("Squash", head_oid, head_oid, outcome)
    }

    fn stage_file(&mut self, path: &Path) -> Result<()> {
        // Qualified: with a `&mut self` receiver the trait method now matches
        // method resolution before the inherent one, so `self.stage_file(..)`
        // would call straight back into here.
        Git2Repo::stage_file(self, path)
    }

    fn auto_stage_resolved_conflicts(&mut self, files: &[PathBuf]) -> Result<()> {
        conflict::auto_stage_resolved_conflicts(self, files)
    }

    fn squash_try_combine(
        &mut self,
        source_oid: &Oid,
        target_oid: &Oid,
        combined_message: &BStr,
        squash_mode: SquashMode,
        head_oid: &Oid,
    ) -> Result<Option<super::ConflictState>> {
        self.refuse_if_cannot_start(head_oid)?;
        let result = squash_op::squash_try_combine(
            self,
            source_oid,
            target_oid,
            combined_message,
            squash_mode,
            head_oid,
        )?;
        // The squash-tree conflict path writes conflicts to the working tree and
        // returns the state directly (bypassing RebaseOutcome), so journal it here.
        if let Some(state) = &result {
            journal::set_in_progress(self, &super::InProgress::Conflict(Box::new(state.clone())))?;
        }
        Ok(result)
    }

    fn squash_finalize(
        &mut self,
        ctx: &super::SquashContext,
        message: &BStr,
        original_branch_oid: &Oid,
        autofixup_context: Option<&super::AutofixupContext>,
    ) -> Result<super::RebaseOutcome> {
        // Not handed a ConflictState like rebase_continue/rebase_abort are, so
        // the branch and tip this squash-tree conflict paused on come from the
        // journal's own record of it instead — set by squash_try_combine (or
        // squash_commits, on a descendant conflict) at the moment it paused.
        if let Some(super::InProgress::Conflict(state)) = journal::in_progress(self)? {
            self.refuse_if_conflict_branch_moved(&state)?;
        }
        let resumed_from = reads::head_oid(self)?;
        if let Some(autofixup_ctx) = autofixup_context {
            let outcome = autofixup_op::continue_autofixup_after_squash_finalize(
                self,
                ctx,
                message,
                original_branch_oid,
                autofixup_ctx,
            );
            return self.journaled(
                autofixup_op::LABEL,
                original_branch_oid,
                &resumed_from,
                outcome,
            );
        }
        // The mode's own word, not "Squash" for both: the dialog that sent the
        // user here was built from `ctx.squash_mode`, and a working-tree fold
        // can raise a second dialog from this very call.
        let outcome = squash_op::squash_finalize(self, ctx, message, original_branch_oid);
        self.journaled(
            ctx.squash_mode.label(),
            original_branch_oid,
            &resumed_from,
            outcome,
        )
    }

    fn autofixup(
        &mut self,
        head_oid: &Oid,
        reference_oid: &Oid,
        pairs: &[crate::autofixup::AutofixupPair],
        message_overrides: &crate::autofixup::MessageOverrides,
    ) -> Result<super::RebaseOutcome> {
        self.refuse_if_cannot_start(head_oid)?;
        let outcome =
            autofixup_op::autofixup(self, head_oid, reference_oid, pairs, message_overrides);
        self.journaled(autofixup_op::LABEL, head_oid, head_oid, outcome)
    }
}

impl Git2Repo {}
