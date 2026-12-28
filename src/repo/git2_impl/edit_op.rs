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

//! "Edit" a commit: rewind the branch to it and check it out (`begin_edit`) so
//! the user can rewrite it by hand in a shell, then splice the resulting
//! user-authored chain back in and replay descendants (`finish_edit`).
//!
//! Architecturally this is a Split whose pieces are user-authored rather than
//! computed: it reuses `checkout_head`, `replay_range`, and the
//! conflict-aware `cherry_pick_chain`. The shell itself is spawned by
//! `main.rs`; everything here is pure git so it is testable without a shell.

use anyhow::{Context, Result};

use super::super::{EditInProgress, EditOutcome, InProgress};
use super::Git2Repo;
use super::cherry_pick::{ChainCtx, CherryPickResult};
use super::journal;
use super::worktree_write::WorktreeReset;
use crate::Oid;

/// Rewind the current branch to `commit_oid` and check it out, after recording
/// a write-ahead journal entry so a crash mid-edit is recoverable.
pub(super) fn begin_edit(repo: &mut Git2Repo, commit_oid: &Oid, head_oid: &Oid) -> Result<()> {
    repo.check_no_dirty_state()?;

    let commit_git = git2::Oid::from(commit_oid);

    // HEAD must be on a branch here (the caller fetched head_oid, which fails on
    // a detached HEAD). Capture the branch name so finish/abort can restore it
    // by name even if the user detaches HEAD inside the shell.
    let branch_refname = current_branch_refname(repo)?;

    // Write-ahead: journal the in-progress edit BEFORE mutating the ref, so a
    // crash anywhere below still leaves a recoverable record.
    journal::set_in_progress(
        repo,
        &InProgress::Edit(EditInProgress {
            branch_refname,
            original_branch_oid: head_oid.clone(),
            edited_commit_oid: commit_oid.clone(),
        }),
    )?;

    // Rewind the branch to the edited commit and sync the working tree to it.
    repo.advance_and_checkout(commit_git, head_oid, "git-tailor: edit (begin)")?;
    Ok(())
}

/// Splice the user-authored chain (now on the branch) in place of the edited
/// commit and replay the original descendants onto it.
pub(super) fn finish_edit(repo: &mut Git2Repo, commit_oid: &Oid) -> Result<EditOutcome> {
    let edit = match journal::in_progress(repo)? {
        Some(InProgress::Edit(edit)) => edit,
        _ => anyhow::bail!("no edit in progress"),
    };
    let branch_refname = edit.branch_refname.clone();
    let original = edit.original_branch_oid.clone();

    let commit_git = git2::Oid::from(commit_oid);
    // `None` when editing the root commit — there is no parent to build on.
    // Scoped: the commit handle borrows the repository, which the replay below
    // needs mutably.
    let parent = {
        let commit = repo.inner.find_commit(commit_git)?;
        match commit.parent_count() {
            0 => None,
            _ => Some(commit.parent_id(0)?),
        }
    };

    let branch_tip = repo
        .inner
        .refname_to_id(&branch_refname)
        .with_context(|| format!("failed to resolve {branch_refname}"))?;

    // Uncommitted changes must NEVER be discarded. Check this *before* the
    // no-op and abort paths below — both restore the original tip with a force
    // checkout, which would silently lose the user's work. Bail without
    // restoring so the work stays on disk and the edit remains in progress; the
    // caller re-opens the shell so the user can commit or discard it.
    if repo.is_worktree_dirty()? {
        anyhow::bail!(
            "Edit not applied: the working tree has uncommitted changes — \
             commit or discard them, then finish the edit."
        );
    }

    // No-op / cancel: the user exited without changing the commit (tree is
    // clean here, so restoring the original tip loses nothing).
    if branch_tip == commit_git {
        restore_original(repo, &branch_refname, &original)?;
        journal::clear_in_progress(repo)?;
        return Ok(EditOutcome::Canceled);
    }

    // Validate the state the user left. On anything unexpected, restore the
    // branch to its original tip and error out rather than rewrite blindly.
    // `abort_edit_with` is a function rather than a closure capturing `repo`:
    // the checks between the calls need the repository too.
    if !head_on_branch(repo, &branch_refname) {
        return abort_edit_with(
            repo,
            &branch_refname,
            &original,
            "HEAD is no longer on the edited branch",
        );
    }
    // The new tip must not still contain the edited commit (or its old
    // descendants) — replaying descendants onto such a tip would duplicate
    // them. This also rejects a reset back onto the old history.
    if repo.inner.graph_descendant_of(branch_tip, commit_git)? {
        return abort_edit_with(
            repo,
            &branch_refname,
            &original,
            "the new commits still include the edited commit",
        );
    }
    // For a non-root commit, the new tip must build on the edited commit's
    // parent (== parent means the content was fully discarded — like a drop).
    // The root commit has no parent to check against.
    if let Some(parent) = parent {
        let built_on_parent =
            branch_tip == parent || repo.inner.graph_descendant_of(branch_tip, parent)?;
        if !built_on_parent {
            return abort_edit_with(
                repo,
                &branch_refname,
                &original,
                "the new commits do not build on the edited commit's parent",
            );
        }
    }
    if repo.first_merge(parent, branch_tip)?.is_some() {
        return abort_edit_with(
            repo,
            &branch_refname,
            &original,
            "a merge commit was created",
        );
    }

    // Replay the original descendants onto the user's chain. A conflict here
    // routes through the normal RebaseConflict flow (cherry_pick_chain journals
    // the conflict state, replacing this edit's in-progress record).
    let original_git = git2::Oid::from(&original);
    let descendants = match repo.replay_range(Some(commit_git), original_git) {
        Ok(descendants) => descendants,
        Err(e) => return abort_edit_with(repo, &branch_refname, &original, &format!("{e:#}")),
    };
    let ctx = ChainCtx {
        label: "Edit",
        original_branch_oid: &original,
        moved_commit_oid: None,
    };
    let replayed = match repo.cherry_pick_chain(branch_tip, &descendants, &ctx) {
        Ok(replayed) => replayed,
        Err(e) => return abort_edit_with(repo, &branch_refname, &original, &format!("{e:#}")),
    };
    match replayed {
        CherryPickResult::Complete(tip) => {
            // The working tree currently reflects the user's chain tip.
            repo.advance_and_checkout(tip, &Oid::from(branch_tip), "git-tailor: edit")?;
            journal::clear_in_progress(repo)?;
            Ok(EditOutcome::Complete)
        }
        CherryPickResult::Conflict(state) => Ok(EditOutcome::Conflict(state)),
    }
}

/// Restore the branch and give up on the edit, naming what was wrong with the
/// state the user left behind, and where the commits it drops off the branch
/// can still be found.
fn abort_edit_with(
    repo: &mut Git2Repo,
    branch_refname: &str,
    original: &Oid,
    reason: &str,
) -> Result<EditOutcome> {
    // Read before the restore moves the branch; a branch deleted in the shell
    // has nothing to name, and must not stop the restore.
    let abandoned = repo.inner.refname_to_id(branch_refname).ok().map(Oid::from);
    restore_original(repo, branch_refname, original)?;
    journal::clear_in_progress(repo)?;
    let restored = format!("Edit aborted: {reason}. Restored the branch to its previous state");
    match abandoned {
        Some(tip) => anyhow::bail!(
            "{restored}; the commits made during the edit end at {}.",
            tip.short()
        ),
        None => anyhow::bail!("{restored}."),
    }
}

/// Restore the branch to its original tip (abort / crash-recovery), using the
/// branch name + original tip recorded in the in-progress journal.
pub(super) fn abort_edit(repo: &mut Git2Repo) -> Result<Option<Oid>> {
    let Some(InProgress::Edit(edit)) = journal::in_progress(repo)? else {
        return Ok(None);
    };
    let stash = restore_original(repo, &edit.branch_refname, &edit.original_branch_oid)?;
    journal::clear_in_progress(repo)?;
    Ok(stash)
}

/// Force the named branch back to `original`, reattach HEAD to it (in case the
/// user detached HEAD or checked out elsewhere in the shell), and reset the
/// index + working tree to match. Returns the stash uncommitted changes went
/// to, if there were any.
///
/// The reset goes tree-to-tree rather than through `remove_untracked`. That
/// flag used to stand in for "clear what the edit left behind", but libgit2 does
/// not scope it that way — it removes every untracked file under the checkout,
/// the user's scratch files included. What is actually owed is narrower: a file
/// an in-shell commit added is tracked while the edit runs and untracked the
/// moment the branch rewinds past it, and `reset_worktree` already removes
/// exactly the paths the old tree has and the new one does not.
fn restore_original(
    repo: &mut Git2Repo,
    branch_refname: &str,
    original: &Oid,
) -> Result<Option<Oid>> {
    let original_git = git2::Oid::from(original);
    // Wherever the user left the branch — detached HEAD included — is what the
    // working tree reflects right now.
    let current_tree = repo
        .inner
        .head()
        .context("failed to resolve HEAD")?
        .peel_to_tree()
        .context("failed to read the current tree")?
        .id();
    let original_tree = repo
        .inner
        .find_commit(original_git)
        .context("failed to read the original branch tip")?
        .tree()
        .context("failed to read the original tree")?
        .id();

    // Before the ref moves, so a refusal leaves the edit in progress and
    // re-openable rather than half-unwound.
    repo.refuse_untracked_collisions(current_tree, original_tree)?;
    let stash = repo.stash_abandoned_edit()?;

    repo.inner.reference(
        branch_refname,
        original_git,
        true,
        "git-tailor: edit (abort)",
    )?;
    repo.inner.set_head(branch_refname)?;

    repo.reset_worktree(WorktreeReset {
        from_tree: current_tree,
        worktree_tree: original_tree,
        index_tree: original_tree,
    })?;
    Ok(stash)
}

/// Full ref name of the branch HEAD points at. Errors if HEAD is detached.
fn current_branch_refname(repo: &Git2Repo) -> Result<String> {
    repo.current_branch_refname()
}

/// Whether HEAD is currently a symbolic ref pointing at `branch_refname`.
fn head_on_branch(repo: &Git2Repo, branch_refname: &str) -> bool {
    if repo.inner.head_detached().unwrap_or(true) {
        return false;
    }
    let head = match repo.inner.find_reference("HEAD") {
        Ok(h) => h,
        Err(_) => return false,
    };
    matches!(head.symbolic_target(), Ok(Some(t)) if t == branch_refname)
}
