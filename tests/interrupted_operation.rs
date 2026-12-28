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

//! Finding an interrupted operation that belongs to another branch than the one
//! checked out.

#[allow(dead_code)]
mod common;

use common::prelude::*;
use git_tailor::repo::{
    BranchStatus, EditInProgress, InProgress, InterruptedOperation, WorktreeSource,
};

/// The operation and its branch, if it is waiting on another one.
fn waiting_on_other_branch(test: &common::TestRepo) -> Option<(String, String)> {
    let interrupted = test.git_repo().interrupted_operation().unwrap()?;
    (interrupted.branch_status == BranchStatus::NotCheckedOut).then(|| {
        (
            interrupted.record.operation(),
            interrupted.branch().to_string(),
        )
    })
}

fn waiting_on_feature(operation: &str) -> Option<(String, String)> {
    Some((operation.to_string(), "feature".to_string()))
}

/// `feature`, checked out, with two commits to `a.txt` past `main`.
fn feature_past_main() -> (common::TestRepo, [Oid; 2]) {
    let test = common::TestRepo::new();
    let base = test.commit_file("a.txt", "base\n", "base");
    test.repo
        .branch("feature", &test.repo.find_commit(base).unwrap(), true)
        .unwrap();
    test.repo.set_head("refs/heads/feature").unwrap();
    let commits = ["one\n", "two\n"].map(|v| Oid::from(test.commit_file("a.txt", v, v)));
    (test, commits)
}

#[test]
fn an_edit_waits_when_another_branch_is_checked_out() {
    let (test, [edited, head]) = feature_past_main();
    test.git_repo().begin_edit(&edited, &head).unwrap();
    assert_eq!(waiting_on_other_branch(&test), None);

    test.repo.set_head("refs/heads/main").unwrap();
    assert_eq!(waiting_on_other_branch(&test), waiting_on_feature("edit"));
}

/// A rebase in the edit's shell detaches HEAD.
#[test]
fn an_edit_does_not_wait_on_a_detached_head() {
    let (test, [edited, head]) = feature_past_main();
    test.git_repo().begin_edit(&edited, &head).unwrap();
    test.repo
        .set_head_detached(git2::Oid::from(&edited))
        .unwrap();
    assert_eq!(waiting_on_other_branch(&test), None);
}

/// Dropping the first commit leaves `feature` on the very commit `main` is on.
#[test]
fn a_conflict_waits_when_another_branch_on_the_same_commit_is_checked_out() {
    let (test, [dropped, head]) = feature_past_main();
    expect_rebase_conflict!(test.git_repo().drop_commit(&dropped, &head).unwrap());
    assert_eq!(waiting_on_other_branch(&test), None);

    test.repo.set_head("refs/heads/main").unwrap();
    assert_eq!(waiting_on_other_branch(&test), waiting_on_feature("drop"));
}

/// Recovery discards such a record, whichever branch it is found from.
#[test]
fn a_conflict_whose_branch_has_moved_on_is_not_waiting() {
    let (test, [dropped, head]) = feature_past_main();
    expect_rebase_conflict!(test.git_repo().drop_commit(&dropped, &head).unwrap());
    test.repo.set_head("refs/heads/main").unwrap();
    test.repo
        .reference(
            "refs/heads/feature",
            git2::Oid::from(&head),
            true,
            "moved on",
        )
        .unwrap();
    assert_eq!(waiting_on_other_branch(&test), None);
}

#[test]
fn a_fold_waits_when_another_branch_is_checked_out() {
    let (test, _) = feature_past_main();
    test.write_file("a.txt", "changed\n");
    common::lift_at_head(&mut test.git_repo(), WorktreeSource::Unstaged).unwrap();
    assert_eq!(waiting_on_other_branch(&test), None);

    test.repo.set_head("refs/heads/main").unwrap();
    assert_eq!(
        waiting_on_other_branch(&test),
        waiting_on_feature("squash of unstaged changes")
    );
}

/// Recording a second operation would lose the first.
#[test]
fn no_operation_starts_while_another_branch_waits() {
    let (test, [edited, head]) = feature_past_main();
    test.git_repo().begin_edit(&edited, &head).unwrap();
    test.repo.set_head("refs/heads/main").unwrap();
    let tip = Oid::from(test.commit_file("b.txt", "b\n", "on main"));

    let refused = test.git_repo().drop_commit(&tip, &tip).unwrap_err();

    assert!(refused.to_string().contains("feature"), "{refused:#}");
    assert_eq!(test.git_repo().head_oid().unwrap(), tip);
    assert_eq!(waiting_on_other_branch(&test), waiting_on_feature("edit"));
}

/// Discarding the journal leaves the branch as the interruption did, without
/// the commits the operation had yet to put back.
#[test]
fn the_way_out_is_to_recover_not_to_discard() {
    let message = InterruptedOperation {
        record: InProgress::Edit(EditInProgress::default()),
        branch_status: BranchStatus::NotCheckedOut,
    }
    .to_string();
    assert!(message.contains("switch there and run gt"), "{message}");
    assert!(!message.contains("--clean-journal"), "{message}");
}

fn rename(test: &common::TestRepo, from: &str, to: &str) {
    test.repo
        .find_branch(from, git2::BranchType::Local)
        .unwrap()
        .rename(to, false)
        .unwrap();
}

fn delete(test: &common::TestRepo, branch: &str) {
    test.repo
        .find_branch(branch, git2::BranchType::Local)
        .unwrap()
        .delete()
        .unwrap();
}

/// After what startup does before it looks for something to recover.
fn branch_status_at_startup(test: &common::TestRepo) -> BranchStatus {
    let mut git_repo = test.git_repo();
    git_repo.prune_stale_journal().unwrap();
    git_repo
        .interrupted_operation()
        .unwrap()
        .expect("the operation must still be recorded")
        .branch_status
}

#[test]
fn a_conflict_is_kept_while_its_branch_has_another_name() {
    let (test, [dropped, head]) = feature_past_main();
    expect_rebase_conflict!(test.git_repo().drop_commit(&dropped, &head).unwrap());
    rename(&test, "feature", "topic");
    assert_eq!(branch_status_at_startup(&test), BranchStatus::Missing);

    rename(&test, "topic", "feature");
    assert_eq!(branch_status_at_startup(&test), BranchStatus::CheckedOut);
}

#[test]
fn an_edit_is_kept_while_its_branch_has_another_name() {
    let (test, [edited, head]) = feature_past_main();
    test.git_repo().begin_edit(&edited, &head).unwrap();
    rename(&test, "feature", "topic");
    assert_eq!(branch_status_at_startup(&test), BranchStatus::Missing);

    rename(&test, "topic", "feature");
    test.git_repo().abort_edit().unwrap();
    assert_eq!(test.git_repo().head_oid().unwrap(), head);
}

#[test]
fn a_deleted_branch_stays_deleted() {
    let (test, [edited, head]) = feature_past_main();
    test.git_repo().begin_edit(&edited, &head).unwrap();
    test.repo.set_head("refs/heads/main").unwrap();
    delete(&test, "feature");
    assert_eq!(branch_status_at_startup(&test), BranchStatus::Missing);
    assert!(test.repo.refname_to_id("refs/heads/feature").is_err());
}

/// Its reflog says it was once called `feature`, which another branch was later.
#[test]
fn a_branch_that_had_the_name_before_is_left_alone() {
    let (test, [_, own_tip]) = feature_past_main();
    rename(&test, "feature", "older");
    test.repo.set_head("refs/heads/main").unwrap();
    let main = test.repo.refname_to_id("refs/heads/main").unwrap();
    test.repo
        .branch("feature", &test.repo.find_commit(main).unwrap(), true)
        .unwrap();
    test.repo.set_head("refs/heads/feature").unwrap();
    let [edited, head] = ["x\n", "y\n"].map(|v| Oid::from(test.commit_file("x.txt", v, v)));
    test.git_repo().begin_edit(&edited, &head).unwrap();
    test.repo.set_head("refs/heads/older").unwrap();
    delete(&test, "feature");

    assert_eq!(branch_status_at_startup(&test), BranchStatus::Missing);
    assert_eq!(
        test.repo.refname_to_id("refs/heads/older").unwrap(),
        git2::Oid::from(&own_tip)
    );
}

#[test]
fn no_operation_starts_while_the_branch_of_another_is_missing() {
    let (test, [dropped, head]) = feature_past_main();
    expect_rebase_conflict!(test.git_repo().drop_commit(&dropped, &head).unwrap());
    test.repo.set_head("refs/heads/main").unwrap();
    let main = test.repo.revparse_single("main").unwrap();
    test.repo.reset(&main, git2::ResetType::Hard, None).unwrap();
    rename(&test, "feature", "topic");
    let tip = Oid::from(test.commit_file("b.txt", "b\n", "on main"));

    let refused = test.git_repo().drop_commit(&tip, &tip).unwrap_err();

    assert!(
        refused.to_string().contains("rename it back"),
        "{refused:#}"
    );
    assert!(test.git_repo().interrupted_operation().unwrap().is_some());
}

/// Recovery only runs at startup, and the user may switch to the branch later.
#[test]
fn no_operation_replaces_a_conflict_on_its_own_branch() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "base\n", "base");
    let kept = Oid::from(test.commit_file("b.txt", "b\n", "kept"));
    let [dropped, head] = ["one\n", "two\n"].map(|v| Oid::from(test.commit_file("a.txt", v, v)));
    expect_rebase_conflict!(test.git_repo().drop_commit(&dropped, &head).unwrap());
    let at = git2::Oid::from(&kept);
    let commit = test.repo.find_object(at, None).unwrap();
    test.repo
        .reset(&commit, git2::ResetType::Hard, None)
        .unwrap();

    let refused = test.git_repo().drop_commit(&kept, &kept).unwrap_err();

    assert!(refused.to_string().contains("restart gt"), "{refused:#}");
    assert!(test.git_repo().interrupted_operation().unwrap().is_some());
}
