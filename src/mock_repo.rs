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

//! A `GitRepo` stub shared by the terminal-free unit tests of the binary
//! crate's own modules — dispatch handlers and startup recovery. Everything it
//! answers is configurable per test; anything a test does not reach is left
//! `unimplemented!()` so a new caller shows up as a panic rather than as a
//! silently plausible default.

use bstr::BStr;
use git_tailor::Oid;
use git_tailor::app::SquashMode;
use git_tailor::repo::{
    BranchStatus, CommitRange, ConflictState, InProgress, InterruptedOperation, RebaseOutcome,
    RepoRead, RepoWrite, SquashContext,
};
use git_tailor::{CommitDiff, CommitInfo};

/// Minimal `GitRepo` stub for testing terminal-free binary-crate helpers.
pub(crate) struct MockRepo {
    pub(crate) head_ok: bool,
    /// What `head_branch` answers.
    pub(crate) branch: String,
    /// The tip the last rewrite was handed, so a test can tell it from the
    /// HEAD `head_oid` reports.
    pub(crate) handed_tip: Option<Oid>,
    pub(crate) drop_ok: bool,
    pub(crate) move_ok: bool,
    pub(crate) autofixup_ok: bool,
    pub(crate) autofixup_conflicts: bool,
    /// Marks the error of a failing autofixup or drop as having moved the
    /// branch first.
    pub(crate) failure_landed_partway: bool,
    pub(crate) abort_ok: bool,
    pub(crate) autostash_restore_ok: bool,
    /// Makes `autostash_restore` fail outright rather than report a conflict —
    /// the case where the user's work stays in the stash with nothing on disk
    /// to show for it.
    pub(crate) autostash_restore_errs: bool,
    pub(crate) count_per_file: usize,
    pub(crate) count_ok: bool,
    /// Whether `split_commit_per_file` succeeds.
    pub(crate) split_ok: bool,
    /// What `count_split_per_hunk_group` returns, after one progress report
    /// that can interrupt it.
    pub(crate) count_per_hunk_group: usize,
    pub(crate) stage_ok: bool,
    pub(crate) stage_changed: bool,
    pub(crate) undo_skips_autostash: bool,
    pub(crate) redo_skips_autostash: bool,
    /// Counts `autostash_save` invocations so tests can assert the working-tree-
    /// preserving undo/redo paths skip the stash dance.
    pub(crate) autostash_save_calls: std::cell::Cell<usize>,
    /// Counts `autostash_restore` invocations, so a test can assert it was
    /// *not* called when the branch was never rewound back to its base.
    pub(crate) autostash_restore_calls: std::cell::Cell<usize>,
    /// When set, `rebase_continue` fails — a resume that cannot finish while
    /// the conflict it belongs to is still paused.
    pub(crate) rebase_continue_err: bool,
    /// Configurable `commit_message_bytes` result, keyed by OID, so a test can
    /// give a commit a message that does not decode. Falls back to a fixed
    /// placeholder for any OID not listed.
    pub(crate) commit_messages: std::collections::HashMap<Oid, bstr::BString>,
    /// Configurable `commit_diff` result, for `handle_prepare_split_out_hunks` tests.
    pub(crate) commit_diff: Option<CommitDiff>,
    /// Files reported by `read_conflicting_files`, for the conflict-tool tests.
    pub(crate) conflicting_files: Vec<std::path::PathBuf>,
    /// What `undecided_conflicts` answers. While there are any of these or of
    /// `conflicting_files`, continuing an auto-stash conflict leaves it
    /// unresolved.
    pub(crate) undecided_files: Vec<git_tailor::repo::UndecidedConflict>,
    /// What `default_branch` answers: where `origin/HEAD` points.
    pub(crate) origin_head: Option<String>,
    /// The full reference names `has_reference` finds.
    pub(crate) references: Vec<String>,
    /// What `lift_worktree_row` answers: `Ok(None)` for an empty row, an
    /// error, or a lifted row to build the fold on.
    pub(crate) lift: LiftOutcome,
    /// Whether `restore_lifted_row` succeeds. A failed unwind leaves the
    /// temporary commit on the branch, which the caller has to report.
    pub(crate) restore_lifted_ok: bool,
    /// Counts `restore_lifted_row` invocations.
    pub(crate) restore_lifted_calls: std::cell::Cell<usize>,
    /// What `rescue_lifted_row` answers: the ref it kept the working tree under,
    /// or `None` for a record with nothing worth keeping.
    pub(crate) rescued_ref: Option<String>,
    /// What `recorded_lifted_row` answers: the fold the journal still records.
    pub(crate) recorded_lifted: Option<git_tailor::repo::LiftedRow>,
    /// Whether `rescue_lifted_row` succeeds.
    pub(crate) rescue_ok: bool,
    /// What `read_journal` answers, for the startup-recovery tests.
    pub(crate) journal: Option<git_tailor::repo::InProgress>,
    /// The status of the branch of the operation in `journal`, or `None` to compare
    /// it with `head_oid`.
    pub(crate) branch_status: Option<BranchStatus>,
    /// When set, the journal reads back as unreadable, with this as the reason.
    pub(crate) journal_corrupt: Option<String>,
    /// When set, the journal reads back as written by a newer format version.
    pub(crate) journal_newer_version: Option<u32>,
    /// When set, there is no identity to commit as.
    pub(crate) no_identity: bool,
    /// When set, the journal reads back as an operation, named this, that an
    /// older git-tailor left interrupted.
    pub(crate) journal_upgrade_interrupted: Option<String>,
    /// Counts `clear_journal` invocations, so a test can tell a discarded
    /// journal from a recovered one.
    pub(crate) clear_journal_calls: std::cell::Cell<usize>,
    /// Whether `abort_edit` succeeds.
    pub(crate) abort_edit_ok: bool,
    /// The stash `abort_edit` reports having made.
    pub(crate) abort_edit_stash: Option<Oid>,
    /// What `squash_try_combine` answers: no conflict, a conflict, or an error.
    pub(crate) squash_probe: SquashProbe,
    /// The message `squash_try_combine` was last given, so a test can check what
    /// a squash would seed its editor with.
    pub(crate) squash_probe_message: std::cell::RefCell<Option<String>>,
}

/// What [`MockRepo::lift_worktree_row`] answers.
#[derive(Default)]
pub(crate) enum LiftOutcome {
    /// The row has nothing to fold in.
    #[default]
    Empty,
    /// The row could not be lifted.
    Error,
    /// The row was lifted into a temporary commit.
    Lifted,
}

/// What [`MockRepo::squash_try_combine`] answers.
#[derive(Default)]
pub(crate) enum SquashProbe {
    #[default]
    Clean,
    Conflict,
    Error,
}

/// A conflict state for tests that need one.
pub(crate) fn make_conflict_state() -> ConflictState {
    ConflictState {
        operation_label: "Drop".to_string(),
        original_branch_oid: Oid::from("b".repeat(40)),
        new_tip_oid: Oid::from("c".repeat(40)),
        conflicting_commit_oid: Oid::from("d".repeat(40)),
        conflicting_files: vec![],
        ..Default::default()
    }
}

impl MockRepo {
    fn failure(&self, e: anyhow::Error, label: &str) -> anyhow::Error {
        if self.failure_landed_partway {
            e.context(git_tailor::repo::LandedPartway {
                label: label.to_string(),
            })
        } else {
            e
        }
    }
}

/// The temporary commit [`LiftOutcome::Lifted`] pretends to have made.
pub(crate) fn mock_temp_oid() -> Oid {
    Oid::from("c".repeat(40))
}

/// The lifted row [`LiftOutcome::Lifted`] hands back.
pub(crate) fn mock_lifted_row() -> git_tailor::repo::LiftedRow {
    git_tailor::repo::LiftedRow {
        source: git_tailor::repo::WorktreeSource::Staged,
        branch_refname: "refs/heads/main".to_string(),
        tip_before: Oid::from("a".repeat(40)),
        index_tree_before: Oid::from("d".repeat(40)),
        worktree_tree: Oid::from("e".repeat(40)),
        temp_oid: mock_temp_oid(),
    }
}

impl Default for MockRepo {
    fn default() -> Self {
        Self {
            head_ok: true,
            branch: "refs/heads/main".to_string(),
            handed_tip: Default::default(),
            drop_ok: true,
            move_ok: true,
            autofixup_ok: true,
            autofixup_conflicts: false,
            failure_landed_partway: false,
            abort_ok: true,
            autostash_restore_ok: true,
            autostash_restore_errs: false,
            count_per_file: 0,
            count_ok: true,
            split_ok: true,
            count_per_hunk_group: 0,
            stage_ok: true,
            stage_changed: true,
            undo_skips_autostash: false,
            redo_skips_autostash: false,
            autostash_save_calls: std::cell::Cell::new(0),
            autostash_restore_calls: std::cell::Cell::new(0),
            rebase_continue_err: false,
            commit_messages: std::collections::HashMap::new(),
            commit_diff: None,
            undecided_files: Vec::new(),
            conflicting_files: Vec::new(),
            origin_head: None,
            references: Vec::new(),
            lift: LiftOutcome::default(),
            restore_lifted_ok: true,
            restore_lifted_calls: std::cell::Cell::new(0),
            rescued_ref: None,
            recorded_lifted: None,
            rescue_ok: true,
            journal: None,
            branch_status: None,
            journal_corrupt: None,
            journal_newer_version: None,
            no_identity: false,
            journal_upgrade_interrupted: None,
            clear_journal_calls: std::cell::Cell::new(0),
            abort_edit_ok: true,
            abort_edit_stash: None,
            squash_probe: SquashProbe::default(),
            squash_probe_message: std::cell::RefCell::new(None),
        }
    }
}

pub(crate) fn mock_stage_outcome(
    ok: bool,
    changed: bool,
) -> anyhow::Result<git_tailor::repo::StageOutcome> {
    if !ok {
        // Mirrors the real `stage_op` shape: a libgit2 cause carrying the useful
        // detail, wrapped in an `anyhow` context that alone says nothing useful.
        return Err(
            anyhow::anyhow!("invalid path: 'nul'").context("failed to stage working-tree changes")
        );
    }
    Ok(if changed {
        git_tailor::repo::StageOutcome::Changed
    } else {
        git_tailor::repo::StageOutcome::NoOp
    })
}

impl RepoRead for MockRepo {
    fn head_oid(&self) -> anyhow::Result<Oid> {
        if self.head_ok {
            Ok(Oid::from("a".repeat(40)))
        } else {
            Err(anyhow::anyhow!("head error"))
        }
    }
    fn head_branch(&self) -> anyhow::Result<String> {
        Ok(self.branch.clone())
    }
    fn list_commits(&self, _: &Oid, _: &Oid) -> anyhow::Result<Vec<CommitInfo>> {
        Ok(vec![])
    }
    fn staged_diff(&self, _context_lines: u32) -> anyhow::Result<Option<CommitDiff>> {
        Ok(None)
    }
    fn staged_diff_for_fragmap(&self) -> anyhow::Result<Option<CommitDiff>> {
        Ok(None)
    }
    fn unstaged_diff(&self, _context_lines: u32) -> anyhow::Result<Option<CommitDiff>> {
        Ok(None)
    }
    fn unstaged_diff_for_fragmap(&self) -> anyhow::Result<Option<CommitDiff>> {
        Ok(None)
    }
    fn commit_diff_for_fragmap(&self, _: &Oid) -> anyhow::Result<CommitDiff> {
        unimplemented!()
    }
    fn find_reference_point(&self, _: &str) -> anyhow::Result<Oid> {
        unimplemented!()
    }
    fn commit_diff(&self, _: &Oid, _context_lines: u32) -> anyhow::Result<CommitDiff> {
        self.commit_diff
            .clone()
            .ok_or_else(|| anyhow::anyhow!("commit_diff not configured"))
    }
    fn get_config_string(&self, _: &str) -> anyhow::Result<Option<String>> {
        unimplemented!()
    }

    fn get_config_bool(&self, _: &str) -> anyhow::Result<Option<bool>> {
        unimplemented!()
    }
    fn workdir(&self) -> Option<std::path::PathBuf> {
        unimplemented!()
    }
    fn is_worktree_dirty(&self) -> anyhow::Result<bool> {
        Ok(false)
    }
    fn read_index_stage(&self, _: &std::path::Path, _: i32) -> anyhow::Result<Option<Vec<u8>>> {
        unimplemented!()
    }
    fn read_conflicting_files(&self) -> Vec<std::path::PathBuf> {
        self.conflicting_files.clone()
    }
    fn undecided_conflicts(&self) -> anyhow::Result<Vec<git_tailor::repo::UndecidedConflict>> {
        Ok(self.undecided_files.clone())
    }
    fn default_branch(&self) -> anyhow::Result<Option<String>> {
        Ok(self.origin_head.clone())
    }
    fn has_reference(&self, full_name: &str) -> anyhow::Result<bool> {
        Ok(self.references.iter().any(|name| name == full_name))
    }
    fn root_commit_oid(&self) -> anyhow::Result<Oid> {
        unimplemented!()
    }
    fn commit_walker<'a>(
        &'a self,
        _from_oid: &Oid,
        _to_oid: &Oid,
    ) -> anyhow::Result<Box<dyn Iterator<Item = anyhow::Result<CommitInfo>> + 'a>> {
        unimplemented!()
    }

    fn commit_message_bytes(&self, oid: &Oid) -> anyhow::Result<bstr::BString> {
        Ok(self
            .commit_messages
            .get(oid)
            .cloned()
            .unwrap_or_else(|| "mock message\n".into()))
    }
    fn count_split_per_file(&self, _: &Oid) -> anyhow::Result<usize> {
        if self.count_ok {
            Ok(self.count_per_file)
        } else {
            Err(anyhow::anyhow!("count failed"))
        }
    }

    fn count_split_per_hunk(&self, _: &Oid) -> anyhow::Result<usize> {
        unimplemented!()
    }

    fn count_split_per_hunk_group(
        &self,
        _: &Oid,
        _: CommitRange<'_>,
        progress: &mut dyn FnMut(git_tailor::fragmap::FragMapProgress) -> bool,
    ) -> anyhow::Result<usize> {
        let go_on = progress(git_tailor::fragmap::FragMapProgress::ClusteringFile {
            files_done: 0,
            files_total: 1,
        });
        if !go_on {
            return Err(git_tailor::fragmap::Interrupted.into());
        }
        Ok(self.count_per_hunk_group)
    }

    fn pending_undo_skips_autostash(&self) -> anyhow::Result<bool> {
        Ok(self.undo_skips_autostash)
    }

    fn pending_redo_skips_autostash(&self) -> anyhow::Result<bool> {
        Ok(self.redo_skips_autostash)
    }

    fn has_journal_entries(&self) -> anyhow::Result<bool> {
        unimplemented!()
    }

    fn interrupted_operation(&self) -> anyhow::Result<Option<InterruptedOperation>> {
        let Some(record) = self.journal.clone() else {
            return Ok(None);
        };
        let left_at = match &record {
            InProgress::Edit(_) => None,
            InProgress::Conflict(state) => Some(&state.new_tip_oid),
            InProgress::WorktreeSquash(fold) => Some(&fold.temp_oid),
        };
        let as_left = left_at.is_none_or(|tip| self.head_oid().is_ok_and(|head| head == *tip));
        let compared = if as_left {
            BranchStatus::CheckedOut
        } else {
            BranchStatus::MovedOn
        };
        let branch_status = self.branch_status.unwrap_or(compared);
        Ok(Some(InterruptedOperation {
            record,
            branch_status,
        }))
    }
}

impl RepoWrite for MockRepo {
    fn drop_commit(&mut self, _: &Oid, head: &Oid) -> anyhow::Result<RebaseOutcome> {
        self.handed_tip = Some(head.clone());
        if self.drop_ok {
            Ok(RebaseOutcome::Complete)
        } else {
            Err(self.failure(anyhow::anyhow!("drop failed"), "Drop"))
        }
    }
    fn move_commit(
        &mut self,
        _: &Oid,
        _: Option<&Oid>,
        head: &Oid,
    ) -> anyhow::Result<RebaseOutcome> {
        self.handed_tip = Some(head.clone());
        if self.move_ok {
            Ok(RebaseOutcome::Complete)
        } else {
            Err(anyhow::anyhow!("move failed"))
        }
    }
    fn begin_edit(&mut self, _: &Oid, _: &Oid) -> anyhow::Result<()> {
        unimplemented!()
    }
    fn finish_edit(&mut self, _: &Oid) -> anyhow::Result<git_tailor::repo::EditOutcome> {
        unimplemented!()
    }
    fn abort_edit(&mut self) -> anyhow::Result<Option<Oid>> {
        if self.abort_edit_ok {
            Ok(self.abort_edit_stash.clone())
        } else {
            Err(anyhow::anyhow!("abort edit failed"))
        }
    }
    fn rebase_abort(&mut self, _: &ConflictState) -> anyhow::Result<()> {
        if self.abort_ok {
            Ok(())
        } else {
            Err(anyhow::anyhow!("abort failed"))
        }
    }
    fn refuse_if_uncommittable(&self, _: git_tailor::repo::Authorship) -> anyhow::Result<()> {
        if self.no_identity {
            anyhow::bail!("failed to build commit signature (set user.name / user.email)");
        }
        Ok(())
    }
    fn refuse_if_journal_unusable(&self) -> anyhow::Result<()> {
        match (&self.journal_corrupt, self.journal_newer_version) {
            (Some(why), _) => anyhow::bail!("{why}"),
            (None, Some(version)) => anyhow::bail!("journal format v{version}"),
            (None, None) => Ok(()),
        }
    }
    fn read_journal(&mut self) -> anyhow::Result<git_tailor::repo::JournalStatus> {
        if let Some(why) = &self.journal_corrupt {
            return Ok(git_tailor::repo::JournalStatus::Corrupt(why.clone()));
        }
        if let Some(version) = self.journal_newer_version {
            return Ok(git_tailor::repo::JournalStatus::NewerVersion(version));
        }
        if let Some(op) = &self.journal_upgrade_interrupted {
            return Ok(git_tailor::repo::JournalStatus::UpgradeInterrupted { op: op.clone() });
        }
        Ok(match &self.journal {
            Some(record) => git_tailor::repo::JournalStatus::Recovered(Box::new(record.clone())),
            None => git_tailor::repo::JournalStatus::None,
        })
    }
    fn clear_journal(&mut self) -> anyhow::Result<()> {
        self.clear_journal_calls
            .set(self.clear_journal_calls.get() + 1);
        Ok(())
    }
    fn prune_stale_journal(&mut self) -> anyhow::Result<()> {
        Ok(())
    }
    fn clean_journal(&mut self) -> anyhow::Result<git_tailor::repo::JournalCleanSummary> {
        Ok(git_tailor::repo::JournalCleanSummary {
            refs_removed: 0,
            journal_removed: false,
            rescue_refs_kept: 0,
            trees_rescued: None,
            discarded_operation: None,
        })
    }
    fn rescued_trees(&self) -> anyhow::Result<Vec<git_tailor::repo::RescuedTree>> {
        Ok(Vec::new())
    }
    fn drop_rescued_trees(&mut self, _refnames: &[String]) -> anyhow::Result<usize> {
        Ok(0)
    }
    fn undo(&mut self) -> anyhow::Result<git_tailor::repo::UndoOutcome> {
        if self.undo_skips_autostash {
            Ok(git_tailor::repo::UndoOutcome::Done {
                label: "Stage all".to_string(),
            })
        } else {
            Ok(git_tailor::repo::UndoOutcome::Empty)
        }
    }
    fn redo(&mut self) -> anyhow::Result<git_tailor::repo::UndoOutcome> {
        if self.redo_skips_autostash {
            Ok(git_tailor::repo::UndoOutcome::Done {
                label: "Stage all".to_string(),
            })
        } else {
            Ok(git_tailor::repo::UndoOutcome::Empty)
        }
    }
    fn stage_all(&mut self) -> anyhow::Result<git_tailor::repo::StageOutcome> {
        mock_stage_outcome(self.stage_ok, self.stage_changed)
    }
    fn unstage_all(&mut self) -> anyhow::Result<git_tailor::repo::StageOutcome> {
        mock_stage_outcome(self.stage_ok, self.stage_changed)
    }
    fn commit_staged(&mut self, _: &BStr) -> anyhow::Result<git_tailor::repo::CommitOutcome> {
        if self.stage_ok {
            Ok(if self.stage_changed {
                git_tailor::repo::CommitOutcome::Committed
            } else {
                git_tailor::repo::CommitOutcome::NothingStaged
            })
        } else {
            Err(anyhow::anyhow!("commit failed"))
        }
    }
    fn lift_worktree_row(
        &mut self,
        _: git_tailor::repo::WorktreeSource,
        _: &Oid,
        head: &Oid,
    ) -> anyhow::Result<Option<git_tailor::repo::LiftedRow>> {
        self.handed_tip = Some(head.clone());
        match self.lift {
            LiftOutcome::Empty => Ok(None),
            // Mirrors the real shape: a libgit2 cause under an anyhow context.
            LiftOutcome::Error => Err(anyhow::anyhow!("the index has conflicts")
                .context("failed to lift the working-tree changes")),
            LiftOutcome::Lifted => Ok(Some(mock_lifted_row())),
        }
    }
    fn restore_lifted_row(&mut self, _: &git_tailor::repo::LiftedRow) -> anyhow::Result<()> {
        self.restore_lifted_calls
            .set(self.restore_lifted_calls.get() + 1);
        if self.restore_lifted_ok {
            Ok(())
        } else {
            Err(anyhow::anyhow!("ref is locked").context("failed to move the branch back"))
        }
    }
    fn recorded_lifted_row(&mut self) -> anyhow::Result<Option<git_tailor::repo::LiftedRow>> {
        Ok(self.recorded_lifted.clone())
    }

    fn rescue_lifted_row(
        &mut self,
        _: &git_tailor::repo::LiftedRow,
    ) -> anyhow::Result<Option<String>> {
        if !self.rescue_ok {
            anyhow::bail!("failed to keep the recorded working tree");
        }
        Ok(self.rescued_ref.clone())
    }
    fn autostash_save(&mut self) -> anyhow::Result<()> {
        self.autostash_save_calls
            .set(self.autostash_save_calls.get() + 1);
        Ok(())
    }
    fn autostash_restore(&mut self) -> anyhow::Result<git_tailor::repo::AutostashRestore> {
        self.autostash_restore_calls
            .set(self.autostash_restore_calls.get() + 1);
        if self.autostash_restore_errs {
            anyhow::bail!("stash apply failed");
        }
        if self.autostash_restore_ok {
            Ok(git_tailor::repo::AutostashRestore::Done)
        } else {
            Ok(git_tailor::repo::AutostashRestore::Conflict {
                files: vec![std::path::PathBuf::from("conflict.txt")],
            })
        }
    }
    fn autostash_conflict_continue(
        &mut self,
    ) -> anyhow::Result<git_tailor::repo::AutostashContinue> {
        let undecided = self.undecided_files.iter().map(|file| file.path.clone());
        let files: Vec<_> = self
            .conflicting_files
            .iter()
            .cloned()
            .chain(undecided)
            .collect();
        Ok(if files.is_empty() {
            git_tailor::repo::AutostashContinue::Resolved
        } else {
            git_tailor::repo::AutostashContinue::StillUnresolved { files }
        })
    }
    fn autostash_conflict_abort(&mut self) -> anyhow::Result<()> {
        Ok(())
    }
    fn split_commit_per_file(&mut self, _: &Oid, head: &Oid) -> anyhow::Result<()> {
        self.handed_tip = Some(head.clone());
        if self.split_ok {
            Ok(())
        } else {
            anyhow::bail!("split failed")
        }
    }
    fn split_commit_per_hunk(&mut self, _: &Oid, _: &Oid) -> anyhow::Result<()> {
        unimplemented!()
    }
    fn split_commit_per_hunk_group(
        &mut self,
        _: &Oid,
        _: CommitRange<'_>,
        _: &mut dyn FnMut(git_tailor::fragmap::FragMapProgress) -> bool,
    ) -> anyhow::Result<()> {
        unimplemented!()
    }
    fn split_commit_out_files(
        &mut self,
        _: &Oid,
        _: &[std::path::PathBuf],
        head: &Oid,
    ) -> anyhow::Result<()> {
        self.handed_tip = Some(head.clone());
        Ok(())
    }
    fn split_commit_out_hunks(
        &mut self,
        _: &Oid,
        _: &[(usize, usize)],
        head: &Oid,
        _: u32,
    ) -> anyhow::Result<()> {
        self.handed_tip = Some(head.clone());
        Ok(())
    }
    fn reword_commit(&mut self, _: &Oid, _: &BStr, _: &Oid) -> anyhow::Result<()> {
        unimplemented!()
    }
    fn rebase_continue(&mut self, _: &ConflictState) -> anyhow::Result<RebaseOutcome> {
        if self.rebase_continue_err {
            anyhow::bail!("This would overwrite untracked files: later.rs");
        }
        Ok(RebaseOutcome::Complete)
    }
    fn squash_commits(
        &mut self,
        _: &Oid,
        _: &Oid,
        _: &BStr,
        _: &Oid,
    ) -> anyhow::Result<RebaseOutcome> {
        unimplemented!()
    }
    fn squash_try_combine(
        &mut self,
        _: &Oid,
        _: &Oid,
        message: &BStr,
        _: SquashMode,
        head: &Oid,
    ) -> anyhow::Result<Option<ConflictState>> {
        self.handed_tip = Some(head.clone());
        *self.squash_probe_message.borrow_mut() =
            Some(String::from_utf8_lossy(message).into_owned());
        match self.squash_probe {
            SquashProbe::Clean => Ok(None),
            SquashProbe::Conflict => Ok(Some(make_conflict_state())),
            SquashProbe::Error => {
                Err(anyhow::anyhow!("tree is unmergeable")
                    .context("failed to combine the two commits"))
            }
        }
    }
    fn squash_finalize(
        &mut self,
        _: &SquashContext,
        _: &BStr,
        _: &Oid,
        _: Option<&git_tailor::repo::AutofixupContext>,
    ) -> anyhow::Result<RebaseOutcome> {
        unimplemented!()
    }
    fn autofixup(
        &mut self,
        range: CommitRange<'_>,
        _: &[git_tailor::autofixup::AutofixupPair],
        _: &git_tailor::autofixup::MessageOverrides,
    ) -> anyhow::Result<RebaseOutcome> {
        self.handed_tip = Some(range.head.clone());
        if self.autofixup_conflicts {
            return Ok(RebaseOutcome::Conflict(Box::new(ConflictState {
                operation_label: "Squash".to_string(),
                original_branch_oid: Oid::from("a".repeat(40)),
                new_tip_oid: Oid::from("b".repeat(40)),
                conflicting_commit_oid: Oid::from("c".repeat(40)),
                conflicting_files: vec![],
                autofixup_context: Some(git_tailor::repo::AutofixupContext {
                    reference_oid: Oid::from("d".repeat(40)),
                    ..Default::default()
                }),
                ..Default::default()
            })));
        }
        if self.autofixup_ok {
            Ok(RebaseOutcome::Complete)
        } else {
            Err(self.failure(anyhow::anyhow!("autofixup failed"), "Autofixup"))
        }
    }
    fn stage_file(&mut self, _: &std::path::Path) -> anyhow::Result<()> {
        unimplemented!()
    }
    fn auto_stage_resolved_conflicts(&mut self, _: &[std::path::PathBuf]) -> anyhow::Result<()> {
        unimplemented!()
    }
    fn keep_undecided_conflicts(&mut self, files: &[std::path::PathBuf]) -> anyhow::Result<()> {
        self.undecided_files
            .retain(|file| !files.contains(&file.path));
        Ok(())
    }
}
