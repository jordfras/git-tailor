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

//! What `--clean-journal` says about the operation it discards: which commits
//! to go back to, and how.

#[allow(dead_code)]
mod common;

use common::prelude::*;
use git_tailor::repo::{DiscardedOperation, RestoreAdvice, WorktreeSource};

fn journal_path(test: &common::TestRepo) -> std::path::PathBuf {
    test.repo.path().join("git-tailor").join("journal.json")
}

/// Left part-way on `branch`.
fn discarded(operation: &str, branch: &str, original_tip: git2::Oid) -> DiscardedOperation {
    DiscardedOperation {
        operation: operation.to_string(),
        branch: branch.to_string(),
        original_tip: Oid::from(original_tip),
        restore_advice: RestoreAdvice::ResetBranch,
    }
}

/// `base`, `first` and `second` on `main`, each changing `a.txt`.
fn three_commits() -> (common::TestRepo, [git2::Oid; 3]) {
    let test = common::TestRepo::new();
    let commits = ["base\n", "first\n", "second\n"].map(|v| test.commit_file("a.txt", v, v));
    (test, commits)
}

/// The branch is left on the edited commit, without those above it.
#[test]
fn clean_says_where_the_branch_was_before_an_interrupted_edit() {
    let (test, [_, first, second]) = three_commits();
    let mut git_repo = test.git_repo();
    git_repo
        .begin_edit(&Oid::from(first), &Oid::from(second))
        .unwrap();

    let summary = git_repo.clean_journal().unwrap();

    assert_eq!(
        summary.discarded_operation,
        Some(discarded("edit", "main", second))
    );
}

/// Cleaned from another branch, which is neither the one to name nor to compare.
#[test]
fn clean_says_where_the_branch_was_before_an_interrupted_drop() {
    let (test, [base, first, second]) = three_commits();
    let mut git_repo = test.git_repo();
    expect_rebase_conflict!(
        git_repo
            .drop_commit(&Oid::from(first), &Oid::from(second))
            .unwrap()
    );
    test.repo
        .reference("refs/heads/other", second, true, "elsewhere")
        .unwrap();
    test.repo.set_head("refs/heads/other").unwrap();

    let summary = git_repo.clean_journal().unwrap();

    assert_eq!(test.repo.refname_to_id("refs/heads/main").unwrap(), base);
    assert_eq!(
        summary.discarded_operation,
        Some(discarded("drop", "main", second))
    );
}

/// Not the temporary commit the conflict itself started from.
#[test]
fn clean_says_where_the_branch_was_before_an_interrupted_fold() {
    let (test, [_, _, second]) = three_commits();
    test.write_file("a.txt", "changed\n");
    let mut git_repo = test.git_repo();
    common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged).unwrap();

    let summary = git_repo.clean_journal().unwrap();

    assert_eq!(
        summary.discarded_operation,
        Some(discarded("squash of unstaged changes", "main", second))
    );
}

#[test]
fn clean_says_where_the_branch_was_when_the_journal_cannot_be_read() {
    let (test, [_, first, second]) = three_commits();
    let mut git_repo = test.git_repo();
    git_repo
        .begin_edit(&Oid::from(first), &Oid::from(second))
        .unwrap();
    std::fs::write(journal_path(&test), "not json").unwrap();

    let summary = git_repo.clean_journal().unwrap();

    assert_eq!(
        summary.discarded_operation,
        Some(DiscardedOperation {
            restore_advice: RestoreAdvice::CompareFirst,
            ..discarded("operation", "the branch", second)
        }),
        "nothing says whether the branch is as the operation left it"
    );
}

/// `git reset --hard` back to it, say, before cleaning up.
#[test]
fn clean_has_nothing_to_say_about_a_branch_already_back() {
    let (test, [_, first, second]) = three_commits();
    let mut git_repo = test.git_repo();
    git_repo
        .begin_edit(&Oid::from(first), &Oid::from(second))
        .unwrap();
    test.repo
        .reference("refs/heads/main", second, true, "back")
        .unwrap();

    assert_eq!(git_repo.clean_journal().unwrap().discarded_operation, None);
}

/// A drop of `first` paused in a conflict, which leaves `main` on `base`.
fn interrupted_drop() -> (common::TestRepo, [git2::Oid; 3]) {
    let (test, commits) = three_commits();
    let [_, first, second] = commits.map(Oid::from);
    expect_rebase_conflict!(test.git_repo().drop_commit(&first, &second).unwrap());
    (test, commits)
}

fn reset_hard(test: &common::TestRepo, to: git2::Oid) {
    let commit = test.repo.find_object(to, None).unwrap();
    test.repo
        .reset(&commit, git2::ResetType::Hard, None)
        .unwrap();
}

/// Resetting to it would lose what was committed since.
#[test]
fn clean_has_nothing_to_say_about_a_branch_restored_and_built_on() {
    let (test, [_, _, second]) = interrupted_drop();
    reset_hard(&test, second);
    test.commit_file("b.txt", "b\n", "newer");

    assert_eq!(
        test.git_repo().clean_journal().unwrap().discarded_operation,
        None
    );
}

#[test]
fn clean_tells_a_branch_that_moved_from_one_left_part_way() {
    let (test, [base, _, second]) = interrupted_drop();
    reset_hard(&test, base);
    test.commit_file("b.txt", "b\n", "newer");

    assert_eq!(
        test.git_repo().clean_journal().unwrap().discarded_operation,
        Some(DiscardedOperation {
            restore_advice: RestoreAdvice::CompareFirst,
            ..discarded("drop", "main", second)
        })
    );
}

#[test]
fn clean_tells_when_the_branch_is_gone() {
    let (test, [_, _, second]) = interrupted_drop();
    let head = test.repo.head().unwrap().target().unwrap();
    test.repo
        .reference("refs/heads/other", head, true, "elsewhere")
        .unwrap();
    test.repo.set_head("refs/heads/other").unwrap();
    test.repo
        .find_reference("refs/heads/main")
        .unwrap()
        .delete()
        .unwrap();

    assert_eq!(
        test.git_repo().clean_journal().unwrap().discarded_operation,
        Some(DiscardedOperation {
            restore_advice: RestoreAdvice::RecreateBranch,
            ..discarded("drop", "main", second)
        })
    );
}

/// A record whose rescue failed can outlive its fold.
#[test]
fn clean_does_not_take_an_older_folds_start_for_the_operations_own() {
    let (test, [_, _, second]) = three_commits();
    test.write_file("a.txt", "changed\n");
    let mut git_repo = test.git_repo();
    common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged).unwrap();
    reset_hard(&test, second);
    let [dropped, head] = ["third\n", "fourth\n"].map(|v| test.commit_file("a.txt", v, v));
    expect_rebase_conflict!(
        git_repo
            .drop_commit(&Oid::from(dropped), &Oid::from(head))
            .unwrap()
    );

    let summary = git_repo.clean_journal().unwrap();

    assert_eq!(
        summary.discarded_operation,
        Some(discarded("drop", "main", head))
    );
}

/// Those made in the edit's shell, which a reset would drop from the branch.
#[test]
fn clean_does_not_suggest_a_reset_over_commits_made_in_an_edit() {
    let (test, [_, first, second]) = three_commits();
    let mut git_repo = test.git_repo();
    git_repo
        .begin_edit(&Oid::from(first), &Oid::from(second))
        .unwrap();
    test.commit_file("b.txt", "b\n", "from the shell");

    assert_eq!(
        git_repo.clean_journal().unwrap().discarded_operation,
        Some(DiscardedOperation {
            restore_advice: RestoreAdvice::CompareFirst,
            ..discarded("edit", "main", second)
        })
    );
}
