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

//! Writing the working tree and the index, and the checks that run before
//! every such write so it never lands on untracked work the user has
//! nowhere else.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

use super::Git2Repo;
use crate::Oid;
use crate::domain::bytes_to_path;

/// The trees a [`Git2Repo::reset_worktree`] moves between.
///
/// Named fields because all three are tree OIDs: transposed positionally, a
/// reset would silently put the index's content on disk, or the other way
/// round, and still typecheck.
pub(super) struct WorktreeReset {
    /// The tree the working tree reflects on entry. Paths it has that
    /// `worktree_tree` does not are deleted from disk.
    pub from_tree: git2::Oid,
    /// The tree the files on disk must end up matching.
    pub worktree_tree: git2::Oid,
    /// The tree the index must end up holding — equal to `worktree_tree` when
    /// the reset leaves nothing staged.
    pub index_tree: git2::Oid,
}

/// Delete `path` under `workdir` if it exists and is not a directory.
/// Reports whether it actually removed a file, so a caller that only wants
/// to clean up now-empty parent directories knows whether anything changed.
///
/// Anything but a directory: a submodule's checkout is not this operation's
/// to delete, and neither is anything else that grew into one. Asking
/// `symlink_metadata` rather than `is_file` keeps a symlink in scope — git
/// tracked it as a file, and following it would judge the entry by whatever
/// it points at.
pub(super) fn remove_written_path(workdir: &Path, path: &Path) -> Result<bool> {
    let full = workdir.join(path);
    if full.symlink_metadata().is_ok_and(|meta| !meta.is_dir()) {
        std::fs::remove_file(&full)
            .with_context(|| format!("failed to remove leftover file {}", full.display()))?;
        return Ok(true);
    }
    Ok(false)
}

/// Whether `diff` changes anything but a gitlink: a stash leaves submodules
/// alone, so a pointer moving is no change it could set aside.
pub(super) fn has_real_changes(diff: &git2::Diff) -> bool {
    diff.deltas().any(|delta| {
        delta.old_file().mode() != git2::FileMode::Commit
            && delta.new_file().mode() != git2::FileMode::Commit
    })
}

impl Git2Repo {
    /// Whether the working tree or index has real (non-gitlink) staged or
    /// unstaged changes — the condition that makes the rebase operations refuse
    /// (and that auto-stash, when enabled, stashes away).
    pub(super) fn is_worktree_dirty(&self) -> Result<bool> {
        let mut opts = git2::DiffOptions::new();
        opts.context_lines(0);
        opts.interhunk_lines(0);

        let head_tree = match self.inner.head() {
            Ok(head) => Some(head.peel_to_tree()?),
            Err(err)
                if matches!(
                    err.code(),
                    git2::ErrorCode::NotFound | git2::ErrorCode::UnbornBranch
                ) =>
            {
                None
            }
            Err(err) => return Err(err.into()),
        };

        let has_staged = has_real_changes(&self.inner.diff_tree_to_index(
            head_tree.as_ref(),
            None,
            Some(&mut opts),
        )?);
        let has_unstaged =
            has_real_changes(&self.inner.diff_index_to_workdir(None, Some(&mut opts))?);

        Ok(has_staged || has_unstaged)
    }

    /// Fast-forward the branch ref that HEAD currently points to.
    pub(super) fn advance_branch_ref(&mut self, new_tip: git2::Oid, log_msg: &str) -> Result<()> {
        let repo = &self.inner;
        let head_ref = repo.head()?;
        let branch_refname = head_ref
            .resolve()
            .context("HEAD is not a symbolic ref")?
            .name()
            .context("Ref has no name")?
            .to_string();
        // libgit2 flushed the commits the ref names, but on Apple targets that
        // stops at the drive's cache, which could store the ref first.
        if super::FLUSHING_WRITES.load(std::sync::atomic::Ordering::Relaxed) {
            crate::durable_file::empty_drive_cache(repo.path())?;
        }
        repo.reference(&branch_refname, new_tip, true, log_msg)?;
        Ok(())
    }

    /// Reset the working tree to `reset.worktree_tree` and the index to
    /// `reset.index_tree`, deleting the paths `reset.from_tree` has that the
    /// target working tree does not.
    ///
    /// A force checkout alone leaves those paths behind: once the index holds
    /// the target tree, anything absent from it counts as untracked and is
    /// skipped. Deleting exactly the paths the target drops is what keeps the
    /// user's *own* untracked files, where `remove_untracked` would take them
    /// too.
    ///
    /// Going through the index rather than `checkout_head` also sidesteps a
    /// stale on-disk index: the cherry-pick chain builds its trees in memory
    /// (`apply_to_tree`, `merge_trees`), so the repository's singleton index may
    /// not describe the result yet, and libgit2 compares against whatever is on
    /// disk — leaving every file as a staged deletion with the real files
    /// untracked.
    pub(super) fn reset_worktree(&mut self, reset: WorktreeReset) -> Result<()> {
        // Every route to a working-tree checkout that goes through here is
        // checked, whether or not its caller remembered to. Callers that can
        // still back out cheaply check earlier as well, before moving the ref —
        // by then this one is a formality that passes.
        self.refuse_untracked_collisions(reset.from_tree, reset.worktree_tree)?;
        self.remove_dropped_files(reset.from_tree, reset.worktree_tree)?;

        self.set_index_tree(reset.worktree_tree)?;
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.force();
        self.inner
            .checkout_index(None, Some(&mut checkout))
            .context("failed to restore the working tree")?;
        if reset.index_tree != reset.worktree_tree {
            self.set_index_tree(reset.index_tree)?;
        }
        Ok(())
    }

    /// Delete working-tree files present in `from` but absent from `to`.
    fn remove_dropped_files(&mut self, from: git2::Oid, to: git2::Oid) -> Result<()> {
        let Some(workdir) = self.inner.workdir() else {
            return Ok(());
        };
        let from = self
            .inner
            .find_tree(from)
            .context("failed to find the current tree")?;
        let to = self
            .inner
            .find_tree(to)
            .context("failed to find the target working tree")?;
        let diff = self
            .inner
            .diff_tree_to_tree(Some(&from), Some(&to), None)
            .context("failed to diff for dropped files")?;
        for delta in diff.deltas() {
            if delta.status() == git2::Delta::Deleted
                && let Some(path) = delta.old_file().path()
            {
                remove_written_path(workdir, path)?;
            }
        }
        Ok(())
    }

    /// Move the branch to `new_tip` and bring the working tree with it.
    ///
    /// The only way to do both together, so a new caller cannot forget
    /// [`Self::refuse_untracked_collisions`]. That check runs before the ref
    /// moves, so a refusal leaves the branch, the index and the working tree
    /// exactly as they were rather than half-rewritten with the checkout still
    /// owed.
    ///
    /// `prev_tip` is the tip the working tree currently reflects;
    /// [`Self::checkout_head`] needs it to delete the files the new tip drops.
    pub(super) fn advance_and_checkout(
        &mut self,
        new_tip: git2::Oid,
        prev_tip: &Oid,
        log_msg: &str,
    ) -> Result<()> {
        let from_tree = self.commit_tree_id(git2::Oid::from(prev_tip))?;
        let to_tree = self.commit_tree_id(new_tip)?;
        self.refuse_untracked_collisions(from_tree, to_tree)?;

        self.advance_branch_ref(new_tip, log_msg)?;
        self.checkout_head(prev_tip)
    }

    /// Refuse the operation when checking out `to_tree` would overwrite an
    /// untracked file.
    ///
    /// A force checkout writes the target tree over whatever is on disk, so a
    /// path the operation *reintroduces* — dropping the commit that deleted it,
    /// say — lands on top of an untracked file of the same name and takes its
    /// contents with it. Those contents were never in git, so nothing can get
    /// them back: not undo, not the reflog, not `git stash list`.
    ///
    /// [`Self::check_no_dirty_state`] cannot catch this. It asks
    /// [`Self::is_worktree_dirty`], which diffs HEAD against the index and the
    /// index against the working tree — neither of which sees an untracked file.
    /// A working tree holding nothing else reads as perfectly clean.
    ///
    /// Called *before* the branch ref moves, so a refusal leaves the repository
    /// exactly as it was rather than half-rewritten.
    ///
    /// One known gap, on a case-insensitive filesystem: the index is consulted
    /// case-sensitively and the disk is not, so an untracked `NOTES.txt` where
    /// `notes.txt` returns reads as a collision on macOS and Windows and not on
    /// Linux. The refusal is the conservative half of that difference, so the
    /// gap costs a puzzling message rather than a file.
    pub(super) fn refuse_untracked_collisions(
        &self,
        from_tree: git2::Oid,
        to_tree: git2::Oid,
    ) -> Result<()> {
        Self::refuse(self.untracked_collisions(from_tree, to_tree)?)
    }

    /// Turn a collision list into the refusal the user sees.
    fn refuse(files: Vec<String>) -> Result<()> {
        if !files.is_empty() {
            anyhow::bail!(
                "This would overwrite untracked files: {}. \
                 Move, delete, or commit them first.",
                files.join(", ")
            );
        }
        Ok(())
    }

    /// Untracked working-tree files that checking out `to_tree` would overwrite.
    ///
    /// Only paths the target *adds* can collide — anything already tracked is
    /// the dirty guard's business, not this one's. A file whose contents already
    /// match the incoming blob is left out: overwriting it changes nothing.
    fn untracked_collisions(
        &self,
        from_tree: git2::Oid,
        to_tree: git2::Oid,
    ) -> Result<Vec<String>> {
        let from = self
            .inner
            .find_tree(from_tree)
            .context("failed to find the current tree")?;
        let to = self
            .inner
            .find_tree(to_tree)
            .context("failed to find the target tree")?;
        let diff = self
            .inner
            .diff_tree_to_tree(Some(&from), Some(&to), None)
            .context("failed to diff for untracked collisions")?;

        // Only what the target *adds* can land on an untracked file; anything
        // already tracked is the dirty guard's business.
        let incoming: Vec<(PathBuf, git2::Oid)> = diff
            .deltas()
            .filter(|delta| delta.status() == git2::Delta::Added)
            .filter_map(|delta| {
                delta
                    .new_file()
                    .path()
                    .map(|path| (path.to_path_buf(), delta.new_file().id()))
            })
            .collect();
        self.collisions_among(incoming)
    }

    /// Untracked working-tree content that checking `incoming` out would
    /// overwrite.
    ///
    /// The index form of [`Self::untracked_collisions`], for the conflict
    /// writes: a half-finished merge is an index, not a tree, so there is no
    /// target tree to diff against. Every path the index names is a candidate;
    /// the ones already in the current index drop out immediately, which leaves
    /// the handful the operation is reintroducing.
    pub(super) fn refuse_index_collisions(&self, incoming: &git2::Index) -> Result<()> {
        // An index entry's path is raw bytes; decoding with `String::from_utf8`
        // and dropping the failures would quietly exempt those paths from this
        // guard, which is the one place a missed path costs a file.
        let candidates: Vec<(PathBuf, git2::Oid)> = incoming
            .iter()
            .map(|entry| (bytes_to_path(&entry.path), entry.id))
            .collect();
        Self::refuse(self.collisions_among(candidates)?)
    }

    /// Refuse if checking `tree` out over the working tree would overwrite
    /// untracked work.
    ///
    /// The abort form. There is no "before" tree to diff against: an abort puts
    /// a whole tree back over a working tree holding a half-finished merge,
    /// which is not a tree at all. So every path the target names is a
    /// candidate, and the current index sorts them out.
    pub(super) fn refuse_tree_collisions(&self, tree: git2::Oid) -> Result<()> {
        let tree = self
            .inner
            .find_tree(tree)
            .context("failed to find the target tree")?;
        let mut incoming = git2::Index::new().context("failed to build a scratch index")?;
        incoming
            .read_tree(&tree)
            .context("failed to read the target tree")?;
        self.refuse_index_collisions(&incoming)
    }

    /// The shared body: of the paths a checkout is about to write, which ones
    /// have untracked work of the user's sitting at them.
    fn collisions_among(&self, incoming: Vec<(PathBuf, git2::Oid)>) -> Result<Vec<String>> {
        let Some(workdir) = self.inner.workdir() else {
            return Ok(Vec::new());
        };
        let mut index = self.inner.index().context("failed to open index")?;
        // Reloaded if it changed on disk: the user resolves conflicts and stages
        // with their own tools between our calls, and judging what is untracked
        // from a stale cache is how a tracked file gets mistaken for theirs — or
        // theirs for a tracked file.
        index.read(false).context("failed to refresh index")?;
        let mut collisions = Vec::new();
        for (path, blob) in incoming {
            let path = path.as_path();
            // Every stage, not just 0: mid-conflict the index holds the path at
            // stages 1-3 and nothing at 0, and a file git is in the middle of
            // merging is emphatically not untracked.
            if (0..=3).any(|stage| index.get_path(path, stage).is_some()) {
                continue;
            }
            let full = workdir.join(path);
            match full.symlink_metadata() {
                // A directory where a file returns: the checkout replaces the
                // whole thing. An empty one is nothing to lose; anything inside
                // is the user's. A real submodule never reaches this — its
                // gitlink is in the index, and the check above took it.
                Ok(meta) if meta.is_dir() => {
                    if std::fs::read_dir(&full).is_ok_and(|mut d| d.next().is_some()) {
                        collisions.push(path.display().to_string());
                    }
                }
                // A file or a symlink. A symlink counts deliberately: git
                // tracked the path as a file, and following the link would
                // judge it by whatever it points at.
                //
                // Identical content is not a collision — the checkout is a
                // no-op. Hashed without filters, so a checkout-filtered file
                // can read as different and be reported. Erring that way is the
                // safe one: the user is asked about a file, not silently
                // relieved of it.
                Ok(_) => {
                    if !git2::Oid::hash_file(git2::ObjectType::Blob, &full)
                        .is_ok_and(|oid| oid == blob)
                    {
                        collisions.push(path.display().to_string());
                    }
                }
                // Nothing there — the ordinary case, unless a *parent* of the
                // path is occupied by a file, which is why nothing can be there.
                // The checkout has to remove that file to make the directory.
                Err(_) => {
                    if let Some(blocked) = Self::blocking_ancestor(&index, workdir, path) {
                        collisions.push(blocked);
                    }
                }
            }
        }
        collisions.sort();
        collisions.dedup();
        Ok(collisions)
    }

    /// The untracked file standing where `path` needs a directory, if any.
    ///
    /// Reported instead of `path` itself: that is the file the user has to move
    /// out of the way, and the path git wants means nothing to them.
    fn blocking_ancestor(
        index: &git2::Index,
        workdir: &std::path::Path,
        path: &std::path::Path,
    ) -> Option<String> {
        let mut ancestor = path.parent()?;
        while !ancestor.as_os_str().is_empty() {
            if index.get_path(ancestor, 0).is_none()
                && workdir
                    .join(ancestor)
                    .symlink_metadata()
                    .is_ok_and(|meta| !meta.is_dir())
            {
                return Some(ancestor.display().to_string());
            }
            ancestor = ancestor.parent()?;
        }
        None
    }

    /// Re-examine the working tree so the index's cached stats describe what is
    /// actually on disk.
    ///
    /// libgit2 decides which tracked files are dirty from each index entry's
    /// cached stat — size and mtime — so a same-size edit whose mtime collides
    /// with that cache (an edit made within the filesystem's mtime tick of the
    /// last index write) reads as unchanged. Anything that then serializes the
    /// working tree, whether into a stash or into a tree object, silently uses
    /// the stale blob and the edit is lost.
    pub(super) fn refresh_index_stat_cache(&mut self) -> Result<()> {
        let mut opts = git2::StatusOptions::new();
        opts.include_untracked(true).update_index(true);
        self.inner
            .statuses(Some(&mut opts))
            .context("failed to refresh the index")?;
        Ok(())
    }

    /// Point the on-disk index at `tree`, clearing any conflict stages.
    pub(super) fn set_index_tree(&mut self, tree: git2::Oid) -> Result<()> {
        let tree = self
            .inner
            .find_tree(tree)
            .context("failed to find index tree")?;
        let mut index = self.inner.index().context("failed to open index")?;
        index.read_tree(&tree).context("failed to set index tree")?;
        index.write().context("failed to write index")?;
        Ok(())
    }

    /// Reset the working tree and index to match HEAD, removing files that the
    /// just-completed operation dropped.
    ///
    /// `prev_tip` is the branch tip the working tree currently reflects, before
    /// this operation advanced the ref.
    fn checkout_head(&mut self, prev_tip: &Oid) -> Result<()> {
        let new_tree = self.inner.head()?.peel_to_commit()?.tree()?.id();
        let prev_tree = self
            .inner
            .find_commit(git2::Oid::from(prev_tip))?
            .tree()?
            .id();
        self.reset_worktree(WorktreeReset {
            from_tree: prev_tree,
            worktree_tree: new_tree,
            index_tree: new_tree,
        })
    }
}
