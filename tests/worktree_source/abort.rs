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

//! Aborting and unwinding a fold, and what that puts back.

use super::{mixed_state, row_paths, stash_count, workdir};
use crate::common;
use crate::common::prelude::*;
use git_tailor::repo::WorktreeSource;

/// Aborting puts the branch, the index and the working tree back exactly as
/// they were — for either row.
#[test]
fn abort_restores_the_branch_index_and_working_tree() {
    for source in [WorktreeSource::Staged, WorktreeSource::Unstaged] {
        let test = mixed_state();
        let mut git_repo = test.git_repo();
        let head_before = git_repo.head_oid().unwrap();

        let started = common::lift_at_head(&mut git_repo, source)
            .unwrap()
            .unwrap();
        git_repo.restore_lifted_row(&started).unwrap();

        assert_eq!(git_repo.head_oid().unwrap(), head_before, "{source:?}");
        assert_eq!(row_paths(git_repo.staged_diff(3).unwrap()), ["a.txt"]);
        assert_eq!(row_paths(git_repo.unstaged_diff(3).unwrap()), ["b.txt"]);
        assert_eq!(workdir(&test, "a.txt"), "a2\n");
        assert_eq!(workdir(&test, "b.txt"), "b2\n");
    }
}

/// A file the unstaged row deletes must come back on abort, not linger as a
/// leftover of the temp commit's checkout.
#[test]
fn abort_restores_a_file_the_row_deleted() {
    let test = common::TestRepo::new();
    test.commit_files(&[("a.txt", "a1\n"), ("gone.txt", "g1\n")], "first");
    std::fs::remove_file(test.repo.workdir().unwrap().join("gone.txt")).unwrap();
    let mut git_repo = test.git_repo();

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged)
        .unwrap()
        .unwrap();
    git_repo.restore_lifted_row(&started).unwrap();

    assert!(
        !test.repo.workdir().unwrap().join("gone.txt").exists(),
        "the deletion is part of the row and must be restored as a deletion"
    );
    assert_eq!(row_paths(git_repo.unstaged_diff(3).unwrap()), ["gone.txt"]);
}

/// HEAD moved to another branch while a fold was in flight. Unwinding it
/// hard-resets whatever HEAD resolves to now, so it has to still be the branch
/// the fold started on.
///
/// The tip check `restore_lifted_row` already makes cannot see this: a branch
/// created while sitting on the temporary commit points at exactly the commit
/// the snapshot names, so it passes, and the rewind lands on the wrong branch
/// while the real one is left on the temporary commit.
#[test]
fn unwinding_a_fold_refuses_after_head_moved_to_another_branch() {
    let test = common::TestRepo::new();
    test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "base");
    test.write_file("a.txt", "STAGED\n");
    test.stage_file("a.txt");
    test.write_file("b.txt", "UNSTAGED\n");

    let mut git_repo = test.git_repo();
    let lifted = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .expect("the staged row has changes");

    // A branch made while sitting on the temporary commit: same tip, different
    // branch, which is exactly what the tip check cannot tell apart.
    let temp = test
        .repo
        .find_commit(git2::Oid::from(&lifted.temp_oid))
        .unwrap();
    test.repo.branch("side", &temp, false).unwrap();
    test.repo.set_head("refs/heads/side").unwrap();

    let result = git_repo.restore_lifted_row(&lifted);

    assert!(result.is_err(), "must be refused: {result:?}");
    let side_after = test
        .repo
        .find_branch("side", git2::BranchType::Local)
        .unwrap()
        .get()
        .target();
    assert_eq!(
        side_after,
        Some(git2::Oid::from(&lifted.temp_oid)),
        "the unrelated branch must not have been rewound"
    );
}

/// Unwinding a fold puts the parked row back, which writes every path that row
/// holds — including one that exists in no commit. If an untracked file is
/// sitting there, say so by name, and before anything moves.
///
/// Checking the temporary commit's tree cannot see this: by construction that
/// tree is the fold's own row, and a newly staged file belongs to the other one.
#[test]
fn unwinding_a_fold_names_an_untracked_file_in_the_parked_rows_way() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a1\n", "base");

    // Staged: a file in no commit, so only the reapply puts it back on disk.
    test.write_file("new.txt", "from the fold\n");
    test.stage_file("new.txt");
    // Unstaged: what the fold takes, leaving the staged file as the leftover.
    test.write_file("a.txt", "UNSTAGED\n");

    let mut git_repo = test.git_repo();
    let lifted = common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged)
        .unwrap()
        .expect("the unstaged row has changes");
    assert!(
        !test.repo.workdir().unwrap().join("new.txt").exists(),
        "the lift parked the staged file"
    );
    let head_before = git_repo.head_oid().unwrap();

    // The user writes their own file at that path while the fold is paused.
    test.write_file("new.txt", "my own scratch\n");

    let err = git_repo
        .restore_lifted_row(&lifted)
        .expect_err("a path an untracked file occupies must be refused");
    let message = format!("{err:#}");

    assert!(
        message.contains("new.txt"),
        "the refusal must name the file in the way, got: {message}"
    );
    assert_eq!(
        workdir(&test, "new.txt"),
        "my own scratch\n",
        "and must not have overwritten it"
    );
    assert_eq!(
        git_repo.head_oid().unwrap(),
        head_before,
        "a refusal must land before anything moves, leaving the fold re-abortable"
    );
}

/// `park_row` takes the stash and *then* records it, so a crash between the two
/// leaves the parked row in an unlabeled stash with nothing pointing at it.
/// Unwinding must still put that row back.
///
/// It can: the snapshot records the whole pre-fold working tree, which is the
/// same state the stash holds. Falling back to those trees restores the row to
/// disk, which beats both refusing (the branch is left on the temporary commit
/// with no way back) and keeping it under a ref (the user has to go and find
/// it). The orphaned stash is left alone rather than guessed at.
#[test]
fn unwinding_restores_a_parked_row_it_cannot_find() {
    let test = common::TestRepo::new();
    test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "base");
    test.write_file("a.txt", "STAGED\n");
    test.stage_file("a.txt");
    test.write_file("b.txt", "UNSTAGED\n");

    let mut git_repo = test.git_repo();
    let tip_before = git_repo.head_oid().unwrap();
    let lifted = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .expect("the staged row has changes");
    assert_eq!(stash_count(test.repo.path()), 1);

    // Exactly the crash window: the stash exists, the record naming it does not.
    let journal = test.repo.path().join("git-tailor").join("journal.json");
    let mut doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&journal).unwrap()).unwrap();
    doc["parked"] = serde_json::Value::Null;
    std::fs::write(&journal, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();

    git_repo
        .restore_lifted_row(&lifted)
        .expect("the unwind must finish rather than strand the branch");

    assert_eq!(
        workdir(&test, "b.txt"),
        "UNSTAGED\n",
        "the row must be back on disk, not left for the user to dig out"
    );
    assert_eq!(
        git_repo.head_oid().unwrap(),
        tip_before,
        "and the branch off the temporary commit"
    );
}

/// A lift that fails after moving the branch must unwind it. The branch is
/// already on the temporary commit at that point, and the write-ahead record is
/// the only thing that would ever bring it back — so the rollback cannot be
/// allowed to fail and then erase that record.
#[test]
fn a_lift_that_fails_after_moving_the_branch_puts_it_back() {
    let test = common::TestRepo::new();
    test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "base");

    // A parked row belonging to some other fold, which `park_row` refuses — and
    // it is asked *after* `place_temp_commit` has already moved the branch.
    // Written straight to the journal because no supported sequence leaves one
    // behind; that it is unreachable is what makes the rollback worth pinning.
    let journal = test.repo.path().join("git-tailor");
    std::fs::create_dir_all(&journal).unwrap();
    std::fs::write(
        journal.join("journal.json"),
        r#"{
            "version": 4,
            "parked": {
                "stash": "1111111111111111111111111111111111111111",
                "temp_oid": "2222222222222222222222222222222222222222",
                "applied_with_conflict": false
            }
        }"#,
    )
    .unwrap();

    let mut git_repo = test.git_repo();
    let tip_before = git_repo.head_oid().unwrap();
    test.write_file("b.txt", "STAGED\n");
    test.stage_file("b.txt");
    test.write_file("a.txt", "UNSTAGED\n");

    let err = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .expect_err("the occupied parked slot must fail the lift");
    assert!(format!("{err:#}").contains("set aside"), "got: {err:#}");

    assert_eq!(
        git_repo.head_oid().unwrap(),
        tip_before,
        "a failed lift must not leave the branch on its temporary commit"
    );
    // And the rollback must put the working tree back, not reset it to the
    // temporary commit's tree: the caller reports the original failure and has
    // nowhere to say where the user's edits went.
    assert_eq!(workdir(&test, "a.txt"), "UNSTAGED\n");
    assert_eq!(workdir(&test, "b.txt"), "STAGED\n");
}
