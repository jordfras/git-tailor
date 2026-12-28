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
    EditInProgress, InProgress, Interrupted, JournalStatus, Standing, WorktreeSource,
};

/// The operation and its branch, if it is waiting on another one.
fn elsewhere(test: &common::TestRepo) -> Option<(String, String)> {
    let interrupted = test.git_repo().interrupted().unwrap()?;
    (interrupted.standing == Standing::Elsewhere).then(|| {
        (
            interrupted.record.operation(),
            interrupted.branch().to_string(),
        )
    })
}

fn on_feature(operation: &str) -> Option<(String, String)> {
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
fn an_edit_is_elsewhere_on_another_branch_only() {
    let (test, [edited, head]) = feature_past_main();
    test.git_repo().begin_edit(&edited, &head).unwrap();
    assert_eq!(elsewhere(&test), None);

    test.repo.set_head("refs/heads/main").unwrap();
    assert_eq!(elsewhere(&test), on_feature("edit"));
}

/// A rebase in the edit's shell detaches HEAD.
#[test]
fn an_edit_is_not_elsewhere_on_a_detached_head() {
    let (test, [edited, head]) = feature_past_main();
    test.git_repo().begin_edit(&edited, &head).unwrap();
    test.repo
        .set_head_detached(git2::Oid::from(&edited))
        .unwrap();
    assert_eq!(elsewhere(&test), None);
}

/// Dropping the first commit leaves `feature` on the very commit `main` is on.
#[test]
fn a_conflict_is_elsewhere_on_another_branch_on_the_same_commit() {
    let (test, [dropped, head]) = feature_past_main();
    expect_rebase_conflict!(test.git_repo().drop_commit(&dropped, &head).unwrap());
    assert_eq!(elsewhere(&test), None);

    test.repo.set_head("refs/heads/main").unwrap();
    assert_eq!(elsewhere(&test), on_feature("drop"));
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
    assert_eq!(elsewhere(&test), None);
}

#[test]
fn a_fold_is_elsewhere_on_another_branch() {
    let (test, _) = feature_past_main();
    test.write_file("a.txt", "changed\n");
    common::lift_at_head(&mut test.git_repo(), WorktreeSource::Unstaged).unwrap();
    assert_eq!(elsewhere(&test), None);

    test.repo.set_head("refs/heads/main").unwrap();
    assert_eq!(elsewhere(&test), on_feature("squash of unstaged changes"));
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
    assert_eq!(elsewhere(&test), on_feature("edit"));
}

/// Discarding the journal leaves the branch as the interruption did, without
/// the commits the operation had yet to put back.
#[test]
fn the_way_out_is_to_recover_not_to_discard() {
    let message = Interrupted {
        record: InProgress::Edit(EditInProgress::default()),
        standing: Standing::Elsewhere,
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

/// What startup does before it looks for something to recover.
fn standing_at_startup(test: &common::TestRepo) -> (Standing, String) {
    let mut git_repo = test.git_repo();
    git_repo.prune_stale_journal().unwrap();
    let interrupted = git_repo.interrupted().unwrap().unwrap();
    (interrupted.standing, interrupted.branch().to_string())
}

#[test]
fn a_conflict_follows_its_renamed_branch() {
    let (test, [dropped, head]) = feature_past_main();
    expect_rebase_conflict!(test.git_repo().drop_commit(&dropped, &head).unwrap());
    rename(&test, "feature", "topic");
    assert_eq!(
        standing_at_startup(&test),
        (Standing::Here, "topic".to_string())
    );

    let JournalStatus::Recovered(record) = test.git_repo().read_journal().unwrap() else {
        panic!("the conflict must still be recorded");
    };
    let InProgress::Conflict(state) = *record else {
        panic!("expected a conflict");
    };
    test.git_repo().rebase_abort(&state).unwrap();
    assert_eq!(test.git_repo().head_oid().unwrap(), head);
}

#[test]
fn an_edit_follows_its_renamed_branch() {
    let (test, [edited, head]) = feature_past_main();
    test.git_repo().begin_edit(&edited, &head).unwrap();
    rename(&test, "feature", "topic");
    assert_eq!(
        standing_at_startup(&test),
        (Standing::Here, "topic".to_string())
    );

    test.git_repo().abort_edit().unwrap();
    assert_eq!(test.git_repo().head_branch().unwrap(), "refs/heads/topic");
    assert_eq!(test.git_repo().head_oid().unwrap(), head);
}

/// Or there would be no branch to switch to, as the message asks.
#[test]
fn a_deleted_branch_with_an_edit_waiting_is_recreated() {
    let (test, [edited, head]) = feature_past_main();
    test.git_repo().begin_edit(&edited, &head).unwrap();
    test.repo.set_head("refs/heads/main").unwrap();
    test.repo
        .find_branch("feature", git2::BranchType::Local)
        .unwrap()
        .delete()
        .unwrap();
    assert_eq!(
        standing_at_startup(&test),
        (Standing::Elsewhere, "feature".to_string())
    );
    assert_eq!(
        test.repo.refname_to_id("refs/heads/feature").unwrap(),
        git2::Oid::from(&head)
    );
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
    assert!(test.git_repo().interrupted().unwrap().is_some());
}
