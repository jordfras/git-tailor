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

//! What the journal says was interrupted, set against where the branches are
//! now.

use anyhow::Result;

use super::{Git2Repo, journal};
use crate::Oid;
use crate::repo::{
    BranchStatus, DiscardedOperation, InProgress, InterruptedOperation, RestoreAdvice, short_branch,
};

/// See [`crate::repo::RepoRead::interrupted_operation`].
pub(super) fn find_interrupted_operation(repo: &Git2Repo) -> Result<Option<InterruptedOperation>> {
    let Some(record) = journal::interrupted_record(repo)? else {
        return Ok(None);
    };
    let branch_status = branch_status(repo, &record)?;
    Ok(Some(InterruptedOperation {
        record,
        branch_status,
    }))
}

fn branch_status(repo: &Git2Repo, record: &InProgress) -> Result<BranchStatus> {
    let branch = record.branch_refname();
    let Some(tip) = branch_tip(repo, branch) else {
        return Ok(BranchStatus::Missing);
    };
    let tip = Oid::from(tip);
    let moved_on = match record {
        // The user moves the branch in an edit's shell.
        InProgress::Edit(_) => false,
        InProgress::Conflict(state) => tip != state.new_tip_oid,
        InProgress::WorktreeSquash(fold) => tip != fold.temp_oid,
    };
    // They may also leave HEAD detached there, which is still the edit.
    let detached_edit = matches!(record, InProgress::Edit(_)) && repo.inner.head_detached()?;
    Ok(if moved_on {
        BranchStatus::MovedOn
    } else if detached_edit || repo.refuse_if_branch_switched(branch).is_ok() {
        BranchStatus::CheckedOut
    } else {
        BranchStatus::NotCheckedOut
    })
}

/// Where `branch` is. An empty name, in a record from before it was tracked,
/// stands for whatever is checked out.
fn branch_tip(repo: &Git2Repo, branch: &str) -> Option<git2::Oid> {
    let branch = if branch.is_empty() { "HEAD" } else { branch };
    repo.inner.refname_to_id(branch).ok()
}

/// The interrupted operation whose commits are not all back on its branch. Must
/// be read before [`journal::clean`] removes what says so.
pub(super) fn describe_discarded_operation(repo: &Git2Repo) -> Option<DiscardedOperation> {
    let Ok(record) = journal::interrupted_record(repo) else {
        return describe_discarded_operation_from_pin(repo);
    };
    let record = record?;
    // The history is written by then; only the working tree is unsettled.
    if matches!(&record, InProgress::Conflict(state) if state.is_carry_conflict()) {
        return None;
    }
    let original_tip = original_tip(repo, &record);
    let restore_advice = restore_advice(repo, &record, &original_tip)?;
    Some(DiscardedOperation {
        operation: record.operation(),
        branch: match short_branch(record.branch_refname()) {
            "" => "the branch".to_string(),
            name => name.to_string(),
        },
        original_tip,
        restore_advice,
    })
}

/// How to get the commits back on the branch, or `None` when they all are.
fn restore_advice(
    repo: &Git2Repo,
    record: &InProgress,
    original_tip: &Oid,
) -> Option<RestoreAdvice> {
    let Some(tip) = branch_tip(repo, record.branch_refname()) else {
        return Some(RestoreAdvice::RecreateBranch);
    };
    // A fold's temporary commit is on top of the original tip.
    if !is_on_fold_commit(record, tip) && contains_commit(repo, tip, original_tip) {
        return None;
    }
    let as_left = match record {
        // Anything else is commits made in its shell.
        InProgress::Edit(edit) => Oid::from(tip) == edit.edited_commit_oid,
        _ => branch_status(repo, record).ok()? != BranchStatus::MovedOn,
    };
    Some(if as_left {
        RestoreAdvice::ResetBranch
    } else {
        RestoreAdvice::CompareFirst
    })
}

fn is_on_fold_commit(record: &InProgress, tip: git2::Oid) -> bool {
    matches!(record, InProgress::WorktreeSquash(fold) if fold.temp_oid == Oid::from(tip))
}

/// Where the branch was before the operation. An operation that folds a
/// working-tree row starts from the row's temporary commit, which is not the
/// user's. A fold recorded by an earlier one is no part of it.
fn original_tip(repo: &Git2Repo, record: &InProgress) -> Oid {
    let started_from = record.original_branch_oid();
    match journal::worktree_source(repo) {
        Ok(Some(fold)) if fold.temp_oid == *started_from => fold.tip_before,
        _ => started_from.clone(),
    }
}

/// [`describe_discarded_operation`] for a journal that cannot be read: the
/// in-progress pin still names the commit, but nothing says which operation or
/// branch it was, or whether the branch has moved since.
fn describe_discarded_operation_from_pin(repo: &Git2Repo) -> Option<DiscardedOperation> {
    let original_tip = journal::pinned_original_tip(repo)?;
    let head = branch_tip(repo, "HEAD")?;
    (!contains_commit(repo, head, &original_tip)).then(|| DiscardedOperation {
        operation: "operation".to_string(),
        branch: "the branch".to_string(),
        original_tip,
        restore_advice: RestoreAdvice::CompareFirst,
    })
}

fn contains_commit(repo: &Git2Repo, tip: git2::Oid, commit: &Oid) -> bool {
    let commit = git2::Oid::from(commit);
    tip == commit || repo.inner.graph_descendant_of(tip, commit).unwrap_or(false)
}
