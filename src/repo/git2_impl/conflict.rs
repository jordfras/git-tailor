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

//! Conflict-resolution operations: continuing or aborting an in-progress
//! rebase, reading the set of conflicting files, and writing a conflicted
//! merge to the working tree.

use anyhow::{Context, Result};
use bstr::ByteSlice;

use std::path::{Path, PathBuf};

use super::super::{
    ConflictSide, ConflictState, InProgress, RebaseOutcome, Resume, UndecidedConflict,
    UnmarkedCause,
};
use super::Git2Repo;
use super::cherry_pick::{ChainCtx, advance_and_finish};
use super::commit_write::NewCommit;
use crate::Oid;

pub(super) fn rebase_continue(repo: &mut Git2Repo, state: &ConflictState) -> Result<RebaseOutcome> {
    let tip_oid = git2::Oid::from(&state.new_tip_oid);
    let conflicting_oid = git2::Oid::from(&state.conflicting_commit_oid);

    // Re-read index from disk — the user (or another process) resolved
    // conflicts by editing the on-disk index.
    let mut index = repo.inner.index()?;
    index.read(true)?;
    if index.has_conflicts() {
        // The user pressed Enter but some files still have conflict
        // markers. Stay in RebaseConflict mode with a refreshed file
        // list so the dialog keeps the user informed rather than bailing
        // out and leaving the repo in a broken state.
        return Ok(RebaseOutcome::Conflict(Box::new(ConflictState {
            conflicting_files: collect_conflict_files(&repo.inner),
            still_unresolved: true,
            ..state.clone()
        })));
    }

    let new_tree_oid = index.write_tree()?;
    drop(index);

    // Squash-tree conflicts resume via squash_finalize, never here; a Squash
    // resume reaching this point is a routing bug, so fail loudly rather than
    // silently committing a plain chain.
    let Resume::Chain {
        remaining_oids,
        orphan_root,
        moved_commit_oid,
    } = &state.resume
    else {
        anyhow::bail!(
            "rebase_continue called for a squash-tree conflict; resume via squash_finalize"
        );
    };
    let orphan_root = *orphan_root;
    let moved_commit_oid = moved_commit_oid.as_ref();

    // Scoped: these handles borrow the repository, and replaying the rest of the
    // chain below needs it mutably.
    let new_tip = {
        let conflicting_commit = repo.inner.find_commit(conflicting_oid)?;
        let new_tree = repo.inner.find_tree(new_tree_oid)?;
        // An orphan root has no parents; every other commit keeps the tip it
        // conflicted onto.
        let parents: Vec<git2::Commit<'_>> = if orphan_root {
            Vec::new()
        } else {
            vec![repo.inner.find_commit(tip_oid)?]
        };
        repo.commit_preserving_message(NewCommit {
            author: &conflicting_commit.author(),
            message: conflicting_commit.message_bytes().as_bstr(),
            encoding: conflicting_commit.message_encoding().ok().flatten(),
            tree: &new_tree,
            parents: &parents.iter().collect::<Vec<_>>(),
        })?
    };

    // Continue cherry-picking remaining descendants.
    let remaining: Vec<git2::Oid> = remaining_oids.iter().map(git2::Oid::from).collect();

    let ctx = ChainCtx {
        label: &state.operation_label,
        original_branch_oid: &state.original_branch_oid,
        moved_commit_oid,
    };
    let result = repo.cherry_pick_chain(new_tip, &remaining, &ctx)?;
    let label = state.operation_label.to_lowercase();
    // The working tree holds the resolution, not the original tip: a path only
    // the conflict wrote, such as a file's name before a later rename, must be
    // removed from there.
    advance_and_finish(
        repo,
        result,
        &Oid::from(new_tip),
        &format!("git-tailor: {label} (continue)"),
    )
}

pub(super) fn rebase_abort(repo: &mut Git2Repo, state: &ConflictState) -> Result<()> {
    let original_oid = git2::Oid::from(&state.original_branch_oid);
    let label = state.operation_label.to_lowercase();

    // The conflict checkout wrote exactly the index `write_conflicts_to_workdir`
    // populated, and that index is still in place — so read the list of paths it
    // may have created off it now, before the reset below replaces it.
    let written = index_paths(repo)?;

    // Putting the original tip back is still a checkout: it reintroduces every
    // path the operation removed. Checked before the ref moves, so a refusal
    // leaves the conflict as it was and the user can abort again once the file
    // is out of the way.
    let head_tree_oid = repo
        .inner
        .find_commit(original_oid)?
        .tree()
        .context("failed to read the original tree")?
        .id();
    repo.refuse_tree_collisions(head_tree_oid)?;

    repo.advance_branch_ref(original_oid, &format!("git-tailor: {label} (abort)"))?;

    // Reset the index to HEAD's tree before checkout. write_conflicts_to_workdir
    // clears the index and repopulates it from the cherry-pick result (rooted in
    // the target commit's tree), so checkout_head alone cannot restore files that
    // exist in HEAD but were absent from that tree.
    repo.set_index_tree(head_tree_oid)?;

    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.force();
    repo.inner.checkout_head(Some(&mut checkout))?;

    remove_conflict_debris(repo, &written, head_tree_oid)
}

/// Delete what the conflict left in the working tree that checking out HEAD
/// does not take back: paths the operation introduced which HEAD does not
/// track, and which the checkout therefore has no opinion about.
///
/// `CheckoutBuilder::remove_untracked` would do this in one line, but libgit2
/// does not scope it to our own debris — it removes every untracked file under
/// the checkout, the ones the user wrote while the operation sat paused
/// included. Aborting must undo the operation, not clean the working tree.
fn remove_conflict_debris(
    repo: &mut Git2Repo,
    written: &[PathBuf],
    head_tree_oid: git2::Oid,
) -> Result<()> {
    let workdir = repo
        .inner
        .workdir()
        .ok_or_else(|| anyhow::anyhow!("repository has no working directory"))?
        .to_path_buf();
    let head_tree = repo.inner.find_tree(head_tree_oid)?;

    for path in written {
        // Tracked by HEAD: the checkout above already restored the right content.
        if head_tree.get_path(path).is_ok() {
            continue;
        }
        if super::worktree_write::remove_written_path(&workdir, path)? {
            remove_empty_parents(&workdir, workdir.join(path).parent());
        }
    }
    Ok(())
}

/// A directory the operation created only to hold a file it introduced would
/// otherwise stay behind, empty, once that file is gone.
fn remove_empty_parents(workdir: &Path, mut dir: Option<&Path>) {
    while let Some(d) = dir {
        if d == workdir || std::fs::remove_dir(d).is_err() {
            return;
        }
        dir = d.parent();
    }
}

/// Every path the index mentions, one entry per path regardless of how many
/// conflict stages it is recorded under.
fn index_paths(repo: &Git2Repo) -> Result<Vec<PathBuf>> {
    let mut index = repo.inner.index()?;
    // The user may have staged resolutions since we wrote it.
    index.read(false)?;
    // Not `String::from_utf8`: a path that is not UTF-8 would drop out of the
    // list and its debris file would be left behind after an abort.
    let mut paths: Vec<PathBuf> = index
        .iter()
        .map(|entry| crate::domain::bytes_to_path(&entry.path))
        .collect();
    paths.sort();
    paths.dedup();
    Ok(paths)
}

pub(super) fn read_conflicting_files(repo: &Git2Repo) -> Vec<PathBuf> {
    collect_conflict_files(&repo.inner)
}

pub(super) fn auto_stage_resolved_conflicts(repo: &mut Git2Repo, files: &[PathBuf]) -> Result<()> {
    let workdir = repo
        .inner
        .workdir()
        .ok_or_else(|| anyhow::anyhow!("repository has no working directory"))?
        .to_path_buf();

    let undecided = undecided_conflicts(repo)?;
    let is_undecided = |path: &PathBuf| undecided.iter().any(|file| file.path == *path);
    let unwritten = unwritten_conflicts(repo)?;
    // One file that cannot be read must not keep the others from being staged.
    let mut result = Ok(());
    for path in files.iter().filter(|path| !is_undecided(path)) {
        result = result.and(stage_if_resolved(repo, &workdir, path, &unwritten));
    }
    result
}

/// `unwritten` are the conflicts whose file is missing without anyone having
/// deleted it.
fn stage_if_resolved(
    repo: &mut Git2Repo,
    workdir: &Path,
    path: &Path,
    unwritten: &[PathBuf],
) -> Result<()> {
    let full_path = workdir.join(path);
    // Not `metadata`: a link is staged as itself, whatever it points at.
    let resolved = match std::fs::symlink_metadata(&full_path) {
        // Deleted, which staging records.
        Err(_) => !unwritten.iter().any(|missing| missing == path),
        Ok(on_disk) if on_disk.is_symlink() => true,
        // Neither a submodule nor a directory in the file's place says whether
        // anyone has looked at it. Only staging it by hand settles it.
        Ok(on_disk) if on_disk.is_dir() => false,
        Ok(_) => {
            let content = std::fs::read(&full_path).with_context(|| {
                format!("failed to read '{}' from working tree", path.display())
            })?;
            !has_conflict_markers(&content)
        }
    };
    if resolved {
        repo.stage_file(path)?;
    }
    Ok(())
}

pub(super) fn undecided_conflicts(repo: &Git2Repo) -> Result<Vec<UndecidedConflict>> {
    let mut index = repo.inner.index()?;
    index.read(true)?;
    let mut undecided = Vec::new();
    for conflict in index.conflicts()? {
        let conflict = conflict?;
        let Some((cause, on_disk)) = side_written_whole(repo, &conflict)? else {
            continue;
        };
        let written = match on_disk {
            ConflictSide::Ours => &conflict.our,
            ConflictSide::Theirs => &conflict.their,
        };
        if let Some(written) = written
            && is_on_disk_as_written(repo, written)?
        {
            undecided.push(UndecidedConflict {
                path: crate::domain::bytes_to_path(&written.path),
                cause,
                on_disk,
            });
        }
    }
    Ok(undecided)
}

pub(super) fn keep_undecided_conflicts(repo: &mut Git2Repo, files: &[PathBuf]) -> Result<()> {
    for undecided in undecided_conflicts(repo)? {
        if files.contains(&undecided.path) {
            repo.stage_file(&undecided.path)?;
        }
    }
    Ok(())
}

const LINK_MODE: u32 = 0o120000;
const SUBMODULE_MODE: u32 = 0o160000;

/// Whether libgit2 left the conflict out of the working tree, as it does when a
/// submodule is involved. A file only one side has is written all the same,
/// unless it is the submodule.
fn is_unwritten(conflict: &git2::IndexConflict) -> bool {
    let is_submodule =
        |side: &Option<git2::IndexEntry>| side.as_ref().is_some_and(|s| s.mode == SUBMODULE_MODE);
    is_submodule(&conflict.our)
        || is_submodule(&conflict.their)
        || (is_submodule(&conflict.ancestor) && conflict.our.is_some() && conflict.their.is_some())
}

/// The conflicted paths that were never written to the working tree.
fn unwritten_conflicts(repo: &Git2Repo) -> Result<Vec<PathBuf>> {
    let mut index = repo.inner.index()?;
    index.read(true)?;
    let mut unwritten = Vec::new();
    for conflict in index.conflicts()? {
        let conflict = conflict?;
        if is_unwritten(&conflict)
            && let Some(side) = conflict.our.or(conflict.their)
        {
            unwritten.push(crate::domain::bytes_to_path(&side.path));
        }
    }
    Ok(unwritten)
}

/// Why libgit2 could not mark a conflict in the file, and the side its checkout
/// wrote to the working tree instead. `None` when it wrote markers or nothing.
///
/// Follows `checkout_create_conflicts` in libgit2's `checkout.c`.
fn side_written_whole(
    repo: &Git2Repo,
    conflict: &git2::IndexConflict,
) -> Result<Option<(UnmarkedCause, ConflictSide)>> {
    use ConflictSide::{Ours, Theirs};
    use UnmarkedCause::{Binary, OneSided, Symlink};

    if is_unwritten(conflict) {
        return Ok(None);
    }
    let is = |side: &Option<git2::IndexEntry>, mode| side.as_ref().is_some_and(|s| s.mode == mode);
    let (ours, theirs) = (&conflict.our, &conflict.their);
    match (ours, theirs) {
        (None, None) => return Ok(None),
        (Some(_), None) => return Ok(Some((OneSided, Ours))),
        (None, Some(_)) => return Ok(Some((OneSided, Theirs))),
        (Some(_), Some(_)) => {}
    }
    match (is(ours, LINK_MODE), is(theirs, LINK_MODE)) {
        (true, false) => return Ok(Some((Symlink, Theirs))),
        (_, true) => return Ok(Some((Symlink, Ours))),
        (false, false) => {}
    }
    for side in [&conflict.ancestor, ours, theirs].into_iter().flatten() {
        if repo.inner.find_blob(side.id)?.is_binary() {
            return Ok(Some((Binary, Ours)));
        }
    }
    Ok(None)
}

fn is_on_disk_as_written(repo: &Git2Repo, written: &git2::IndexEntry) -> Result<bool> {
    let path = crate::domain::bytes_to_path(&written.path);
    let full_path = repo
        .inner
        .workdir()
        .ok_or_else(|| anyhow::anyhow!("repository has no working directory"))?
        .join(&path);
    let Ok(on_disk) = std::fs::symlink_metadata(&full_path) else {
        return Ok(false);
    };
    if on_disk.is_symlink() {
        let target = std::fs::read_link(&full_path)
            .with_context(|| format!("failed to read the link '{}'", path.display()))?;
        return Ok(written.mode == LINK_MODE
            && repo.inner.find_blob(written.id)?.content()
                == crate::domain::path_to_bytes(&target));
    }
    if !on_disk.is_file() {
        return Ok(false);
    }
    // Hashed as staging would, which undoes the line ending conversion and any
    // other filter the checkout applied. A file that cannot be read is left for
    // staging to report, so that it does not hide the other conflicts.
    Ok(repo
        .inner
        .blob_path(&full_path)
        .is_ok_and(|hashed| hashed == written.id))
}

/// Whether a line opens or closes a conflict. Only at the start of a line: a
/// file may mention a marker, in a string or in prose, and still be resolved.
fn has_conflict_markers(content: &[u8]) -> bool {
    content
        .split(|&byte| byte == b'\n')
        .any(|line| line.starts_with(b"<<<<<<<") || line.starts_with(b">>>>>>>"))
}

/// Read the on-disk index and return paths with conflict (non-zero) stages.
pub(super) fn collect_conflict_files(repo: &git2::Repository) -> Vec<PathBuf> {
    let mut index = match repo.index() {
        Ok(i) => i,
        Err(_) => return Vec::new(),
    };
    let _ = index.read(true);
    collect_conflict_files_from_index(&index)
}

/// Return paths with conflict (non-zero) stages from a specific index. Lets
/// callers read conflicts from an in-memory merge index before it is written
/// to the on-disk index.
///
/// Not `String::from_utf8`: dropping a non-UTF-8 path here means "no
/// conflicts" is reported while one is still on disk.
pub(super) fn collect_conflict_files_from_index(index: &git2::Index) -> Vec<PathBuf> {
    let mut paths: std::collections::BTreeSet<PathBuf> = std::collections::BTreeSet::new();
    for entry in index.iter() {
        // stage is encoded in the high bits of flags
        let stage = (entry.flags >> 12) & 0x3;
        if stage > 0 {
            paths.insert(crate::domain::bytes_to_path(&entry.path));
        }
    }
    paths.into_iter().collect()
}

/// Write a conflicted merge index to the repo index and working tree so
/// the user can resolve conflicts manually.
///
/// The `state` describing the operation is journaled **first**, before any
/// durable change, so that a crash anywhere in this function (advancing the
/// ref, writing the index, checking out) still leaves a recoverable journal
/// entry rather than a partially-rebased branch with no record of it.
pub(super) fn write_conflicts_to_workdir(
    repo: &mut Git2Repo,
    cherry_index: &git2::Index,
    onto_oid: git2::Oid,
    state: &mut ConflictState,
) -> Result<()> {
    // Recorded here because this is where the branch is chosen: whatever HEAD
    // resolves to now is what the ref moves below, and resuming or aborting has
    // to come back to the same one.
    state.branch_refname = repo.current_branch_refname().unwrap_or_default();
    // Before the write-ahead record and the ref move: a conflict is still a
    // checkout over the working tree, and refusing here leaves the branch, the
    // index and the files exactly as they were. The merge is recomputed on the
    // retry, which costs nothing anyone can measure.
    repo.refuse_index_collisions(cherry_index)?;

    // Write-ahead: record the in-progress operation before mutating anything.
    super::journal::set_in_progress(repo, &InProgress::Conflict(Box::new(state.clone())))?;

    // Point the branch at the onto commit so HEAD matches the partially
    // rebased chain.
    let label = state.operation_label.to_lowercase();
    repo.advance_branch_ref(onto_oid, &format!("git-tailor: {label} (conflict)"))?;

    // Write the conflicted index entries (including conflict markers) into
    // the repo's index so `git status` and the user's editor see them.
    let mut repo_index = repo.inner.index()?;

    // A cached handle: refresh, or a path staged outside git-tailor is missing.
    repo_index.read(true)?;

    // The index, not HEAD's tree: the ref is not advanced between steps of a
    // chain, so by the second conflict HEAD names a commit the tree moved past.
    let checked_out: std::collections::HashSet<Vec<u8>> =
        repo_index.iter().map(|e| e.path.clone()).collect();

    // Or leftovers from the previous index state end up in the trees
    // rebase_continue / squash_finalize build.
    repo_index.clear()?;
    for entry in cherry_index.iter() {
        repo_index.add(&entry)?;
    }
    repo_index.write()?;

    // Check out the index to the working tree. Force-checkout writes
    // conflict markers into the working-tree files.
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.force();
    checkout.allow_conflicts(true);
    repo.inner
        .checkout_index(Some(&mut repo_index), Some(&mut checkout))?;
    drop(repo_index);

    remove_paths_the_conflict_drops(repo, &checked_out, cherry_index);

    Ok(())
}

/// Delete working-tree files the conflict state does not account for.
///
/// A path added after the commit being replayed onto is absent from the
/// cherry-pick index, so `checkout_index` leaves it on disk — and the collision
/// guard later refuses a file this operation itself left there.
///
/// Scoped to paths that were in the index a moment ago, never
/// `remove_untracked`. Best-effort: a leftover costs a spurious refusal later,
/// failing here would cost the conflict pause.
fn remove_paths_the_conflict_drops(
    repo: &Git2Repo,
    checked_out: &std::collections::HashSet<Vec<u8>>,
    cherry_index: &git2::Index,
) {
    let Some(workdir) = repo.inner.workdir() else {
        return;
    };
    let keep: std::collections::HashSet<Vec<u8>> =
        cherry_index.iter().map(|e| e.path.clone()).collect();
    // Only where the filesystem actually folds case. There a case-only rename
    // gives the old and new names the same file, so removing `Foo.txt` would
    // delete the `foo.txt` the checkout just wrote. On a case-sensitive
    // filesystem they are two files, and skipping the removal would leave a
    // genuine leftover behind — the very thing this scan exists to prevent.
    let ignore_case = repo
        .inner
        .config()
        .and_then(|c| c.get_bool("core.ignorecase"))
        .unwrap_or(false);
    let keep_folded: std::collections::HashSet<Vec<u8>> = if ignore_case {
        keep.iter().map(|p| p.to_ascii_lowercase()).collect()
    } else {
        std::collections::HashSet::new()
    };
    for path in checked_out.difference(&keep) {
        if ignore_case && keep_folded.contains(&path.to_ascii_lowercase()) {
            continue;
        }
        let _ = super::worktree_write::remove_written_path(
            workdir,
            &crate::domain::bytes_to_path(path),
        );
    }
}
