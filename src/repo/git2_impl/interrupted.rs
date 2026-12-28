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
    InProgress, Interrupted, LeftBranch, Standing, UnfinishedOperation, short_branch,
};

/// See [`crate::repo::RepoRead::interrupted`].
pub(super) fn interrupted(repo: &Git2Repo) -> Result<Option<Interrupted>> {
    let Some(record) = journal::interrupted(repo)? else {
        return Ok(None);
    };
    let standing = standing(repo, &record)?;
    Ok(Some(Interrupted { record, standing }))
}

fn standing(repo: &Git2Repo, record: &InProgress) -> Result<Standing> {
    let branch = record.branch_refname();
    let as_left = match record {
        // The user moves the branch in an edit's shell.
        InProgress::Edit(_) => true,
        InProgress::Conflict(state) => is_branch_at(repo, branch, &state.new_tip_oid),
        InProgress::WorktreeSquash(fold) => is_branch_at(repo, branch, &fold.temp_oid),
    };
    // They may also leave HEAD detached there, which is still the edit.
    let detached_edit = matches!(record, InProgress::Edit(_)) && repo.inner.head_detached()?;
    Ok(if !as_left {
        Standing::Outdated
    } else if detached_edit || repo.refuse_if_branch_switched(branch).is_ok() {
        Standing::Here
    } else {
        Standing::Elsewhere
    })
}

fn is_branch_at(repo: &Git2Repo, branch: &str, tip: &Oid) -> bool {
    tip_of(repo, branch).is_some_and(|at| Oid::from(at) == *tip)
}

/// Where `branch` is. An empty name, in a record from before it was tracked,
/// stands for whatever is checked out.
fn tip_of(repo: &Git2Repo, branch: &str) -> Option<git2::Oid> {
    let branch = if branch.is_empty() { "HEAD" } else { branch };
    repo.inner.refname_to_id(branch).ok()
}

/// The interrupted operation whose commits are not all back on its branch. Must
/// be read before [`journal::clean`] removes what says so.
pub(super) fn unfinished(repo: &Git2Repo) -> Option<UnfinishedOperation> {
    let Ok(record) = journal::interrupted(repo) else {
        return unfinished_by_pin(repo);
    };
    let record = record?;
    // The history is written by then; only the working tree is unsettled.
    if matches!(&record, InProgress::Conflict(state) if state.is_carry_conflict()) {
        return None;
    }
    let original_tip = original_tip(repo, &record);
    let left = left_branch(repo, &record, &original_tip)?;
    Some(UnfinishedOperation {
        operation: record.operation(),
        branch: match short_branch(record.branch_refname()) {
            "" => "the branch".to_string(),
            name => name.to_string(),
        },
        original_tip,
        left,
    })
}

/// What became of the branch, or `None` when every commit is back on it.
fn left_branch(repo: &Git2Repo, record: &InProgress, original_tip: &Oid) -> Option<LeftBranch> {
    let Some(tip) = tip_of(repo, record.branch_refname()) else {
        return Some(LeftBranch::Deleted);
    };
    // A fold's temporary commit is on top of the original tip.
    if !is_fold_at(record, tip) && contains(repo, tip, original_tip) {
        return None;
    }
    Some(match standing(repo, record).ok()? {
        Standing::Outdated => LeftBranch::Moved,
        Standing::Here | Standing::Elsewhere => LeftBranch::PartWay,
    })
}

fn is_fold_at(record: &InProgress, tip: git2::Oid) -> bool {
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

/// [`unfinished`] for a journal that cannot be read: the in-progress pin still
/// names the commit, but nothing says which operation or branch it was, or
/// whether the branch has moved since.
fn unfinished_by_pin(repo: &Git2Repo) -> Option<UnfinishedOperation> {
    let original_tip = journal::pinned_original_tip(repo)?;
    let head = tip_of(repo, "HEAD")?;
    (!contains(repo, head, &original_tip)).then(|| UnfinishedOperation {
        operation: "operation".to_string(),
        branch: "the branch".to_string(),
        original_tip,
        left: LeftBranch::Moved,
    })
}

fn contains(repo: &Git2Repo, tip: git2::Oid, commit: &Oid) -> bool {
    let commit = git2::Oid::from(commit);
    tip == commit || repo.inner.graph_descendant_of(tip, commit).unwrap_or(false)
}
