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
use crate::repo::{InProgress, Interrupted, LeftBranch, Standing, UnfinishedOperation};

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

/// Whether `branch` is at `tip`. An empty name, in a record from before it was
/// tracked, stands for whatever is checked out.
fn is_branch_at(repo: &Git2Repo, branch: &str, tip: &Oid) -> bool {
    let branch = if branch.is_empty() { "HEAD" } else { branch };
    repo.inner
        .refname_to_id(branch)
        .is_ok_and(|at| Oid::from(at) == *tip)
}

/// The interrupted operation whose branch is not back where it started. Must be
/// read before [`journal::clean`] removes what says so.
pub(super) fn unfinished(repo: &Git2Repo) -> Option<UnfinishedOperation> {
    let Ok(record) = journal::interrupted(repo) else {
        return unfinished_by_pin(repo);
    };
    let record = record?;
    // A conflict's own starting point is the fold's temporary commit.
    let before_fold = journal::worktree_source(repo)
        .ok()
        .flatten()
        .map(|fold| fold.tip_before);
    // The history is written by then; only the working tree is unsettled.
    if matches!(&record, InProgress::Conflict(state) if state.is_carry_conflict()) {
        return None;
    }
    let original_tip = before_fold.unwrap_or_else(|| record.original_branch_oid().clone());
    let branch = match record.branch_refname() {
        "" => "HEAD",
        branch => branch,
    };
    (!is_branch_at(repo, branch, &original_tip)).then(|| UnfinishedOperation {
        operation: record.operation(),
        branch: branch.trim_start_matches("refs/heads/").to_string(),
        original_tip,
        left: LeftBranch::PartWay,
    })
}

/// [`unfinished`] for a journal that cannot be read: the in-progress pin still
/// names the commit, but nothing says which operation or branch it was.
fn unfinished_by_pin(repo: &Git2Repo) -> Option<UnfinishedOperation> {
    let original_tip = journal::pinned_original_tip(repo)?;
    (!is_branch_at(repo, "HEAD", &original_tip)).then(|| UnfinishedOperation {
        operation: "operation".to_string(),
        branch: "the branch".to_string(),
        original_tip,
        left: LeftBranch::PartWay,
    })
}
