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

//! The refusals an operation makes before it rewrites anything: the branch
//! must still be where the caller saw it, every commit to rebuild must be
//! rebuildable faithfully, and uncommitted changes must not be in the way.

use anyhow::{Context, Result};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::{Git2Repo, journal, lift_op};
use crate::Oid;
use crate::repo::{InProgress, InterruptedElsewhere, RepoRead, RepoWrite};

/// Why a rewrite cannot go through `merge`.
pub(super) fn merge_refusal(merge: git2::Oid) -> anyhow::Error {
    anyhow::anyhow!(
        "This would rewrite merge commit {}, and git-tailor rewrites one line of \
         history",
        Oid::from(merge).short()
    )
}

fn leftover_fold_refusal(commit: git2::Oid) -> anyhow::Error {
    anyhow::anyhow!(
        "Commit {} is left over from an interrupted working-tree squash. Drop it \
         first; `gt --list-rescued` has your changes.",
        Oid::from(commit).short()
    )
}

/// What the operation does with the commit it targets. Every other commit on
/// the line is replayed, and a replay can neither keep a merge's second
/// parent nor tell a fold's leftover commit from the user's own work.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    /// Replayed like the rest.
    Replayed,
    /// Rebuilt where it stands with all its parents, so it may be a merge.
    RebuiltInPlace(git2::Oid),
    /// Removed from the history, so it may be a fold's leftover commit.
    Dropped(git2::Oid),
}

impl Git2Repo {
    /// Refuse if the working tree or index has any staged or unstaged changes,
    /// ignoring submodule pointer updates (consistent with `git rebase`).
    ///
    /// Gitlink entries (mode `0o160000`) are skipped because libgit2's
    /// `checkout_head` does not recurse into submodule directories, so a dirty
    /// submodule reference cannot be silently discarded.
    ///
    /// Called before operations that end with `checkout_head(force)`, which
    /// would silently discard any dirty state.
    pub(super) fn check_no_dirty_state(&mut self) -> Result<()> {
        // No exemption for a fold in flight: the lift sets the other row's
        // changes aside in the stash, so the working tree it leaves behind is
        // genuinely clean and there is nothing here to excuse.
        if self.is_worktree_dirty()? {
            self.refuse_if_work_set_aside()?;
            // Auto-stash can be on and still not have stashed, for an undo that
            // keeps the working tree.
            let why = if self.autostash {
                ""
            } else {
                ", and --no-stash is set"
            };
            anyhow::bail!("You have staged or unstaged changes{why}. Stash or commit them first.");
        }
        Ok(())
    }

    /// Refuse if any staged or unstaged change touches a file in `commit_paths`.
    pub(super) fn check_dirty_overlap(&self, commit_paths: &HashSet<PathBuf>) -> Result<()> {
        let mut overlapping: Vec<&Path> = Vec::new();
        // Context lines do not affect the file list this check inspects.
        let synthetic_diffs: Vec<_> = [
            self.staged_diff(crate::repo::DEFAULT_CONTEXT_LINES)?,
            self.unstaged_diff(crate::repo::DEFAULT_CONTEXT_LINES)?,
        ]
        .into_iter()
        .flatten()
        .collect();
        for synthetic_diff in &synthetic_diffs {
            // A rename takes its file away from the old path as well.
            let paths = synthetic_diff
                .files
                .iter()
                .flat_map(|file| [file.old_path.as_deref(), file.new_path.as_deref()])
                .flatten();
            for path in paths {
                if commit_paths.contains(path) && !overlapping.contains(&path) {
                    overlapping.push(path);
                }
            }
        }
        if !overlapping.is_empty() {
            overlapping.sort();
            let names: Vec<String> = overlapping
                .iter()
                .map(|p| p.display().to_string())
                .collect();
            anyhow::bail!(
                "Cannot split: staged/unstaged changes overlap with: {}",
                names.join(", ")
            );
        }
        Ok(())
    }

    /// Full name of the branch HEAD is on. Errors when HEAD is detached.
    pub(super) fn current_branch_refname(&self) -> Result<String> {
        Ok(self
            .inner
            .head()?
            .resolve()
            .context("HEAD is not on a branch")?
            .name()
            .context("branch ref has no name")?
            .to_string())
    }

    /// See [`RepoRead::interrupted_elsewhere`].
    pub(super) fn find_interrupted_elsewhere(&self) -> Result<Option<InterruptedElsewhere>> {
        let Some(record) = journal::interrupted(self)? else {
            return Ok(None);
        };
        let (operation, branch, left_at) = match &record {
            InProgress::Edit(edit) => ("edit".to_string(), &edit.branch_refname, None),
            InProgress::Conflict(state) => (
                state.operation_label.trim().to_lowercase(),
                &state.branch_refname,
                Some(&state.new_tip_oid),
            ),
            InProgress::WorktreeSquash(fold) => (
                format!("squash of {}", fold.source.label().to_lowercase()),
                &fold.branch_refname,
                Some(&fold.temp_oid),
            ),
        };
        // An edit's shell may leave HEAD detached, which is still the edit.
        let detached_edit = left_at.is_none() && self.inner.head_detached()?;
        if branch.is_empty()
            || detached_edit
            || *branch == self.current_branch_refname().unwrap_or_default()
        {
            return Ok(None);
        }
        // Once its branch has moved on there is nothing left to go back to.
        if let Some(left_at) = left_at
            && self
                .inner
                .refname_to_id(branch)
                .ok()
                .map(Oid::from)
                .as_ref()
                != Some(left_at)
        {
            return Ok(None);
        }
        Ok(Some(InterruptedElsewhere {
            operation,
            branch: branch.trim_start_matches("refs/heads/").to_string(),
        }))
    }

    /// Refuse when HEAD is no longer on the branch a paused operation belongs to.
    ///
    /// Resuming or aborting writes the result to a branch, and it has to be the
    /// one the conflict is on. The tip check alone cannot see this: a different
    /// branch sitting on the same commit passes it and is then rewritten to a
    /// history it never had.
    ///
    /// An empty `expected` means the state predates this being recorded, so
    /// there is nothing to compare and the check stands aside.
    pub(super) fn refuse_if_branch_switched(&self, expected: &str) -> Result<()> {
        let actual = self.current_branch_refname().unwrap_or_default();
        Self::check_branch_refname(&actual, expected)
    }

    /// The comparison [`Self::refuse_if_branch_switched`] makes, split out so
    /// [`Self::refuse_if_conflict_branch_moved`] can reuse it against a branch
    /// name it already resolved, instead of resolving HEAD a second time.
    fn check_branch_refname(actual: &str, expected: &str) -> Result<()> {
        if expected.is_empty() || actual == expected {
            return Ok(());
        }
        Err(crate::repo::BranchMoved(format!(
            "This operation belongs to {expected}, but HEAD is on {} now. \
             Switch back before continuing or aborting it.",
            if actual.is_empty() {
                "a detached HEAD"
            } else {
                actual
            }
        ))
        .into())
    }

    /// Refuse a rewrite that could not finish: the branch has moved, or there
    /// is no identity to commit it as. Checked up front because a conflict on
    /// the first pick pauses before any commit is made, so the missing identity
    /// would otherwise surface only once the user had resolved it.
    pub(super) fn refuse_if_cannot_start(&self, head_oid: &Oid) -> Result<()> {
        self.refuse_if_branch_moved(head_oid)?;
        // An unreadable journal is for `refuse_if_journal_unusable` to refuse.
        if let Ok(Some(waiting)) = self.interrupted_elsewhere() {
            anyhow::bail!("{waiting}");
        }
        self.refuse_if_uncommittable(crate::repo::Authorship::Kept)
    }

    /// Refuse when the branch no longer holds what the caller was told it did.
    ///
    /// Every operation is chosen against a commit list read at some earlier
    /// moment, and is handed the tip that list was built from. The session lock
    /// keeps a second git-tailor out; it does nothing about `git commit` in
    /// another terminal, an IDE's git integration, or a script. Without this the
    /// rewrite is computed from a view that is gone and then force-written over
    /// the real one, and a commit made elsewhere simply disappears.
    ///
    /// Comparing the tip also catches HEAD having moved to a *different branch*:
    /// what git-tailor would write to is no longer what it started on. A branch
    /// that happens to sit on the same commit is the one case this lets through,
    /// and writing the same history to it is what the user asked for anyway.
    ///
    /// A gap remains between this check and the write, which a compare-and-swap
    /// on the ref would close. It is not worth the plumbing: the window here is
    /// microseconds, where the one this closes is however long the commit list
    /// has been on screen.
    pub(super) fn refuse_if_branch_moved(&self, expected: &Oid) -> Result<()> {
        let actual = self.head_oid()?;
        Self::check_branch_tip(&actual, expected)
    }

    /// The comparison [`Self::refuse_if_branch_moved`] makes, split out so
    /// [`Self::refuse_if_conflict_branch_moved`] can reuse it against a tip it
    /// already resolved, instead of resolving HEAD a second time.
    fn check_branch_tip(actual: &Oid, expected: &Oid) -> Result<()> {
        if actual == expected {
            return Ok(());
        }
        Err(crate::repo::BranchMoved(format!(
            "The branch moved since this was loaded — it is at {} now, not {}. \
             Something else wrote to the repository, or HEAD was switched to \
             another branch. Reload and try again.",
            actual.short(),
            expected.short()
        ))
        .into())
    }

    /// Refuse to resume or abort a paused conflict when the branch it belongs
    /// to is no longer where it was left — switched away from, or moved on by
    /// something else. The two checks always travel together: a tip match on
    /// the wrong branch is coincidence, not permission.
    pub(super) fn refuse_if_conflict_branch_moved(
        &self,
        state: &crate::repo::ConflictState,
    ) -> Result<()> {
        // One `head()` resolution feeds both checks, rather than each of
        // refuse_if_branch_switched/refuse_if_branch_moved resolving it again.
        let head = self.inner.head();
        let actual_refname: String = match &head {
            Ok(h) => match h.resolve() {
                Ok(resolved) => resolved.name().unwrap_or_default().to_string(),
                Err(_) => String::new(),
            },
            Err(_) => String::new(),
        };
        Self::check_branch_refname(&actual_refname, &state.branch_refname)?;

        let actual_oid = head
            .context("Failed to get HEAD")?
            .target()
            .context("HEAD is not a direct reference")?;
        Self::check_branch_tip(&Oid::from(actual_oid), &state.new_tip_oid)
    }

    /// Refuse to rewrite the commits on `head`'s first-parent line down to
    /// where `kept` reaches — the whole line when `kept` is empty — if one
    /// cannot be rebuilt faithfully: it has parents other than the ones its
    /// object records, or it is a merge, unless it is [`Target::RebuiltInPlace`].
    /// Everything else is replayed, and a replay picks one parent: it flattens
    /// a merge or fails on it. Also refused is a fold's temporary commit that
    /// no fold in flight owns, which a rewrite would make part of the user's
    /// history — unless it is [`Target::Dropped`].
    ///
    /// A shallow clone's boundary reports no parents and `.git/info/grafts`
    /// substitutes others, while the object keeps its real ones. Rebuilding
    /// such a commit takes the reported parents and writes them for real: the
    /// boundary becomes a genuine root, severing the branch from the history
    /// behind it, and a graft is baked into the branch. Undoable locally;
    /// pushed, it rewrites the history everyone shares. Replace refs need no
    /// guard: libgit2 does not follow them.
    pub(super) fn refuse_unrewritable(
        &self,
        kept: impl IntoIterator<Item = git2::Oid>,
        head: git2::Oid,
        target: Target,
    ) -> Result<()> {
        for commit in self.first_parent_line(kept, head)? {
            let commit = commit?;
            let object = self.inner.find_commit(commit)?;
            let reported: Vec<git2::Oid> = object.parent_ids().collect();
            if reported != self.recorded_parents(commit)? {
                return Err(self.false_parents_error(commit, reported.is_empty()));
            }
            if reported.len() > 1 && target != Target::RebuiltInPlace(commit) {
                return Err(merge_refusal(commit));
            }
            if self.is_leftover_fold(&object, head, target) {
                return Err(leftover_fold_refusal(commit));
            }
        }
        Ok(())
    }

    /// Whether `object` is a fold's temporary commit that a rewrite from `head`
    /// would make part of the user's history.
    fn is_leftover_fold(&self, object: &git2::Commit<'_>, head: git2::Oid, target: Target) -> bool {
        if !lift_op::is_temp_commit(object) || target == Target::Dropped(object.id()) {
            return false;
        }
        !self.is_folding_from(object.id(), head)
    }

    /// Whether `temp` belongs to the fold an operation from `head` is part of: a
    /// fold squashes from its own temporary commit, so a record naming one the
    /// branch has moved past is stale, not in flight.
    ///
    /// An unreadable journal owns nothing, so the refusal names the commit
    /// rather than the parse error.
    fn is_folding_from(&self, temp: git2::Oid, head: git2::Oid) -> bool {
        // A branch made on the temporary commit has the same tip, so the
        // record's branch has to match as well.
        temp == head
            && journal::worktree_source(self)
                .ok()
                .flatten()
                .is_some_and(|lifted| {
                    git2::Oid::from(&lifted.temp_oid) == temp
                        && self.current_branch_refname().unwrap_or_default()
                            == lifted.branch_refname
                })
    }

    /// `head`'s first-parent line, newest first, down to where `kept` reaches.
    pub(super) fn first_parent_line(
        &self,
        kept: impl IntoIterator<Item = git2::Oid>,
        head: git2::Oid,
    ) -> Result<git2::Revwalk<'_>> {
        let mut walk = self.inner.revwalk()?;
        walk.simplify_first_parent()?;
        walk.push(head)?;
        for commit in kept {
            walk.hide(commit)?;
        }
        Ok(walk)
    }

    /// [`Self::refuse_unrewritable`] for rewriting `commit` and replaying
    /// everything above it up to `head`. All its parents stay put.
    pub(super) fn refuse_rewriting_from(&self, commit: &Oid, head: &Oid) -> Result<()> {
        let commit = git2::Oid::from(commit);
        self.refuse_unrewritable(
            self.parents_of(commit)?,
            git2::Oid::from(head),
            Target::Replayed,
        )
    }

    /// [`Self::refuse_rewriting_from`] for dropping `commit`, which may be a
    /// fold's leftover temporary commit: dropping is how one is removed.
    pub(super) fn refuse_dropping(&self, commit: &Oid, head: &Oid) -> Result<()> {
        let commit = git2::Oid::from(commit);
        self.refuse_unrewritable(
            self.parents_of(commit)?,
            git2::Oid::from(head),
            Target::Dropped(commit),
        )
    }

    /// [`Self::refuse_rewriting_from`] for an operation that rebuilds `commit`
    /// where it stands, a merge's second parent included, so `commit` may be a
    /// merge.
    pub(super) fn refuse_rebuilding_in_place(&self, commit: &Oid, head: &Oid) -> Result<()> {
        let commit = git2::Oid::from(commit);
        self.refuse_unrewritable(
            self.parents_of(commit)?,
            git2::Oid::from(head),
            Target::RebuiltInPlace(commit),
        )
    }

    fn parents_of(&self, commit: git2::Oid) -> Result<Vec<git2::Oid>> {
        Ok(self.inner.find_commit(commit)?.parent_ids().collect())
    }

    /// The parents `commit`'s object names, whatever a graft says.
    fn recorded_parents(&self, commit: git2::Oid) -> Result<Vec<git2::Oid>> {
        let odb = self.inner.odb()?;
        let object = odb.read(commit)?;
        let header = object
            .data()
            .split(|&b| b == b'\n')
            .take_while(|line| !line.is_empty());
        header
            .filter_map(|line| line.strip_prefix(b"parent "))
            .map(|hex| Ok(git2::Oid::from_str(std::str::from_utf8(hex)?)?))
            .collect()
    }

    fn false_parents_error(&self, commit: git2::Oid, reports_none: bool) -> anyhow::Error {
        let short = Oid::from(commit).short().to_string();
        if reports_none && self.inner.is_shallow() {
            anyhow::anyhow!(
                "Cannot rewrite {short}: this is a shallow clone, so it only looks \
                 like the root — upstream it has history behind it that was never \
                 fetched. Rewriting it here would cut the branch off from that \
                 history. Run `git fetch --unshallow` first."
            )
        } else {
            anyhow::anyhow!(
                "Cannot rewrite {short}: a graft in .git/info/grafts gives it \
                 parents other than its own, and rewriting it would make them \
                 permanent. Remove the graft first, or turn it into a replace ref \
                 with `git replace --convert-graft-file`."
            )
        }
    }
}
