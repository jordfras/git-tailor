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

//! When a fold refuses to start, and what does not stop it.

use super::{mixed_state, row_paths, workdir};
use crate::common;
use crate::common::prelude::*;
use git_tailor::repo::{LiftedRow, WorktreeSource};

/// Start a fold of `source` as with `--no-stash`.
fn lift_with_no_stash(
    test: &common::TestRepo,
    source: WorktreeSource,
) -> anyhow::Result<Option<LiftedRow>> {
    let mut git_repo = test.git_repo();
    git_repo.set_autostash(false);
    common::lift_at_head(&mut git_repo, source)
}

/// The fold's lift acts on the tip the list was loaded from. A commit made since,
/// in another terminal, is refused before anything is lifted.
#[test]
fn a_lift_refuses_when_the_branch_moved_since_the_list_was_loaded() {
    let test = mixed_state();
    let mut git_repo = test.git_repo();
    let listed = git_repo.head_oid().unwrap();

    let head = test.repo.head().unwrap().peel_to_commit().unwrap();
    let sig = git2::Signature::now("Test User", "test@example.com").unwrap();
    let theirs = test
        .repo
        .commit(
            Some("HEAD"),
            &sig,
            &sig,
            "their commit",
            &head.tree().unwrap(),
            &[&head],
        )
        .unwrap();
    let index_before = test.repo.index().unwrap().write_tree().unwrap();

    let result = git_repo.lift_worktree_row(WorktreeSource::Staged, &listed, &listed);

    let error = format!("{:#}", result.expect_err("a moved branch must be refused"));
    assert!(error.contains("moved"), "{error}");
    assert_eq!(git_repo.head_oid().unwrap(), Oid::from(theirs));
    assert_eq!(
        test.repo.index().unwrap().write_tree().unwrap(),
        index_before
    );
}

/// Folding one row sets the other aside in the stash, so with --no-stash it
/// is refused — before anything is lifted — when the other row has changes.
#[test]
fn with_no_stash_a_fold_that_would_stash_the_other_row_is_refused() {
    let test = mixed_state();
    let mut git_repo = test.git_repo();
    git_repo.set_autostash(false);
    let head = git_repo.head_oid().unwrap();

    let result = common::lift_at_head(&mut git_repo, WorktreeSource::Staged);

    let error = format!(
        "{:#}",
        result.expect_err("the unstaged row would be stashed")
    );
    assert!(error.contains("--no-stash"), "{error}");
    assert_eq!(git_repo.head_oid().unwrap(), head, "nothing may be lifted");
}

/// With nothing in the other row, a fold stashes nothing, so auto-stash being
/// off is no reason to refuse it.
#[test]
fn with_no_stash_a_fold_with_nothing_to_set_aside_runs() {
    let test = mixed_state();
    let mut git_repo = test.git_repo();
    git_repo.set_autostash(false);
    test.write_file("b.txt", "b1\n");

    let lifted = common::lift_at_head(&mut git_repo, WorktreeSource::Staged).unwrap();

    assert!(lifted.is_some(), "the staged row has changes to fold in");
}

/// A staged edit the working tree has undone is in the staged row, but folding
/// the unstaged row takes the undo with it and leaves nothing to stash.
#[test]
fn with_no_stash_a_fold_that_takes_the_other_row_along_runs() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a1\n", "first");
    test.commit_file("b.txt", "b1\n", "second");
    test.write_file("a.txt", "a2\n");
    test.stage_file("a.txt");
    test.write_file("a.txt", "a1\n");
    test.write_file("b.txt", "b2\n");

    let lifted = lift_with_no_stash(&test, WorktreeSource::Unstaged).unwrap();

    assert!(lifted.is_some(), "the unstaged row has changes to fold in");
}

/// A fold already in flight is the reason a second one cannot start, so that is
/// what the refusal says, not that the other row would need stashing.
#[test]
fn with_no_stash_a_second_fold_is_refused_for_the_first() {
    let test = mixed_state();
    let mut git_repo = test.git_repo();
    common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .expect("the staged row has changes to fold in");
    git_repo.set_autostash(false);
    test.write_file("a.txt", "a3\n");
    test.stage_file("a.txt");
    test.write_file("b.txt", "b3\n");

    let result = common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged);

    let error = format!("{:#}", result.expect_err("a fold is in progress"));
    assert!(error.contains("already in progress"), "{error}");
}

/// A staged submodule pointer is not something the stash takes, so it is no
/// reason to refuse a fold with --no-stash either.
#[test]
fn with_no_stash_a_staged_gitlink_does_not_block_a_fold() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a1\n", "first");
    let pointer = test.commit_file("b.txt", "b1\n", "second");
    test.stage_gitlink("sub", pointer);
    test.write_file("a.txt", "a2\n");

    let lifted = lift_with_no_stash(&test, WorktreeSource::Unstaged).unwrap();

    assert!(lifted.is_some(), "the unstaged row has changes to fold in");
}

/// The unstaged row cannot be separated when its edits sit on the same lines as
/// the staged ones. That is refused outright, leaving the repository untouched.
#[test]
fn overlapping_staged_and_unstaged_edits_are_refused() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "one\ntwo\nthree\n", "first");
    test.write_file("a.txt", "one\nSTAGED\nthree\n");
    test.stage_file("a.txt");
    test.write_file("a.txt", "one\nUNSTAGED\nthree\n");
    let mut git_repo = test.git_repo();
    let head_before = git_repo.head_oid().unwrap();

    let err = common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged)
        .expect_err("overlapping edits cannot be separated");
    assert!(
        format!("{err:#}").contains("staged"),
        "the error must point at the staged changes, got: {err:#}"
    );

    assert_eq!(git_repo.head_oid().unwrap(), head_before);
    assert_eq!(row_paths(git_repo.staged_diff(3).unwrap()), ["a.txt"]);
    assert_eq!(workdir(&test, "a.txt"), "one\nUNSTAGED\nthree\n");
}

/// One fold at a time. The record is the only thing that unwinds one, so a
/// second lift must not overwrite it — the first fold's branch move and parked
/// row would be left with nothing to settle them, and the new record's
/// `tip_before` would be the previous fold's temporary commit, so unwinding
/// would rewind onto a synthetic commit.
#[test]
fn a_second_lift_is_refused_while_a_fold_is_in_progress() {
    let test = common::TestRepo::new();
    test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "base");
    test.write_file("a.txt", "STAGED\n");
    test.stage_file("a.txt");
    test.write_file("b.txt", "UNSTAGED\n");

    let mut git_repo = test.git_repo();
    let first = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .expect("the staged row has changes");

    test.write_file("b.txt", "MORE\n");
    let err = common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged)
        .expect_err("a second fold must be refused while one is in progress");
    assert!(
        format!("{err:#}").contains("already in progress"),
        "got: {err:#}"
    );

    // The first fold is untouched and still unwinds.
    assert_eq!(git_repo.head_oid().unwrap(), first.temp_oid);
    git_repo.restore_lifted_row(&first).unwrap();
    assert_eq!(git_repo.head_oid().unwrap(), first.tip_before);
}

/// A conflicted index has no single tree to snapshot, and folding half of one
/// would be worse than refusing. Matches what stage-all and commit-staged do.
#[test]
fn a_conflicted_index_is_refused() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a1\n", "base");
    test.write_file("a.txt", "a2\n");
    test.stage_file("a.txt");

    // Put the index into a conflicted state by hand: three stages for one path.
    let mut index = test.repo.index().unwrap();
    index.read(true).unwrap();
    let blob = test.repo.blob(b"conflicted\n").unwrap();
    let entry = |stage: u16| git2::IndexEntry {
        ctime: git2::IndexTime::new(0, 0),
        mtime: git2::IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode: 0o100644,
        uid: 0,
        gid: 0,
        file_size: 0,
        id: blob,
        flags: stage << 12,
        flags_extended: 0,
        path: b"a.txt".to_vec(),
    };
    index.remove_path(std::path::Path::new("a.txt")).unwrap();
    for stage in 1..=3 {
        index.add(&entry(stage)).unwrap();
    }
    index.write().unwrap();
    assert!(test.repo.index().unwrap().has_conflicts());

    let mut git_repo = test.git_repo();
    let error = common::lift_at_head(&mut git_repo, WorktreeSource::Staged).unwrap_err();

    assert!(format!("{error:#}").contains("conflicts"), "got {error:#}");
}

/// A repository with no commit has nothing to fold into, and the lift says so
/// rather than surfacing libgit2's own words. The UI blocks this earlier; the
/// API is what a future caller reaches.
#[test]
fn an_unborn_head_is_refused() {
    let test = common::TestRepo::new();
    test.write_file("a.txt", "a1\n");
    test.stage_file("a.txt");
    let mut git_repo = test.git_repo();

    // With no commit there is no tip to hand over either.
    let no_tip = Oid::from("0".repeat(40));
    let error = git_repo
        .lift_worktree_row(WorktreeSource::Staged, &no_tip, &no_tip)
        .unwrap_err();

    assert!(
        format!("{error:#}").contains("HEAD"),
        "the failure must name what is missing, got {error:#}"
    );
}
