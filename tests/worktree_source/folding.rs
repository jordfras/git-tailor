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

//! What a fold of a working-tree row commits, and what it leaves behind.

use super::{mixed_state, row_paths, stash_count, workdir};
use crate::common;
use crate::common::prelude::*;
use git_tailor::repo::WorktreeSource;

/// The staged row becomes a commit of exactly the index, with the unstaged edit
/// set aside in the stash for the duration of the fold.
#[test]
fn staged_source_commits_the_index_and_parks_the_unstaged_changes() {
    let test = mixed_state();
    let mut git_repo = test.git_repo();
    let head_before = git_repo.head_oid().unwrap();

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .expect("the staged row has changes to fold in");

    assert_eq!(git_repo.head_oid().unwrap(), started.temp_oid);
    assert_eq!(started.tip_before, head_before);

    // The temp commit carries only the staged change.
    let diff = git_repo.commit_diff(&started.temp_oid, 3).unwrap();
    assert_eq!(
        diff.files
            .iter()
            .filter_map(|f| f.new_path.clone())
            .collect::<Vec<_>>(),
        vec!["a.txt".to_string()]
    );

    // Nothing is staged any more, and the unstaged edit is in the stash rather
    // than on disk — which is what lets the squash check out over the working
    // tree freely. `finish` puts it back.
    assert!(git_repo.staged_diff(3).unwrap().is_none());
    assert!(git_repo.unstaged_diff(3).unwrap().is_none());
    assert_eq!(workdir(&test, "b.txt"), "b1\n");
    assert_eq!(stash_count(test.repo.path()), 1);
}

/// The unstaged row becomes a commit of exactly the unstaged delta — the staged
/// change is set aside in the stash until the fold finishes.
#[test]
fn unstaged_source_commits_only_the_unstaged_delta() {
    let test = mixed_state();
    let mut git_repo = test.git_repo();

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged)
        .unwrap()
        .expect("the unstaged row has changes to fold in");

    let diff = git_repo.commit_diff(&started.temp_oid, 3).unwrap();
    assert_eq!(
        diff.files
            .iter()
            .filter_map(|f| f.new_path.clone())
            .collect::<Vec<_>>(),
        vec!["b.txt".to_string()]
    );

    // The staged change is parked, so both rows read empty and `a.txt` is back
    // to what the temporary commit holds. The unstaged edit it folded in is
    // committed, so `b.txt` keeps its new content.
    assert!(git_repo.staged_diff(3).unwrap().is_none());
    assert!(git_repo.unstaged_diff(3).unwrap().is_none());
    assert_eq!(workdir(&test, "a.txt"), "a1\n");
    assert_eq!(workdir(&test, "b.txt"), "b2\n");
    assert_eq!(stash_count(test.repo.path()), 1);
}

/// With nothing staged, the unstaged row needs no patch surgery — the whole
/// working tree becomes the temp commit.
#[test]
fn unstaged_source_without_staged_changes_commits_the_working_tree() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a1\n", "first");
    test.write_file("a.txt", "a2\n");
    let mut git_repo = test.git_repo();

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged)
        .unwrap()
        .expect("the unstaged row has changes to fold in");

    assert_eq!(
        test.tree_id(git2::Oid::from(&started.temp_oid)),
        git2::Oid::from(&started.worktree_tree)
    );
    assert!(git_repo.staged_diff(3).unwrap().is_none());
    assert!(git_repo.unstaged_diff(3).unwrap().is_none());
}

/// An untracked file belongs to neither row, so it survives both the temp
/// commit and the abort.
#[test]
fn untracked_files_are_left_alone() {
    let test = mixed_state();
    test.write_file("untracked.txt", "u1\n");
    let mut git_repo = test.git_repo();

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged)
        .unwrap()
        .unwrap();
    assert_eq!(workdir(&test, "untracked.txt"), "u1\n");

    git_repo.restore_lifted_row(&started).unwrap();
    assert_eq!(workdir(&test, "untracked.txt"), "u1\n");
}

/// An empty row has nothing to fold in and is reported as such rather than
/// producing an empty commit.
#[test]
fn an_empty_row_yields_nothing() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a1\n", "first");
    let mut git_repo = test.git_repo();

    assert!(
        common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
            .unwrap()
            .is_none()
    );
    assert!(
        common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged)
            .unwrap()
            .is_none()
    );
}

/// Separating the unstaged row from the staged one must not be limited to
/// changes that can be expressed as a text patch. A binary file the row rewrites
/// has no hunks to apply, and a staged submodule pointer none either.
#[test]
fn a_row_separates_from_staged_binary_and_submodule_changes() {
    let test = common::TestRepo::new();
    let first = test.commit_file("a.txt", "a1\n", "base");
    std::fs::write(
        test.repo.workdir().unwrap().join("bin.dat"),
        [0u8, 1, 2, 0, 3],
    )
    .unwrap();
    test.stage_file("bin.dat");
    test.commit("add binary");

    // Unstaged: rewrite the binary. Staged: a text edit and a submodule pointer.
    std::fs::write(
        test.repo.workdir().unwrap().join("bin.dat"),
        [0u8, 9, 9, 0, 7],
    )
    .unwrap();
    test.write_file("a.txt", "a2\n");
    test.stage_file("a.txt");
    test.stage_gitlink("sub", first);
    let mut git_repo = test.git_repo();

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged)
        .unwrap()
        .expect("the binary rewrite is the unstaged row");

    // Only the binary went into the temporary commit.
    let diff = git_repo.commit_diff(&started.temp_oid, 3).unwrap();
    assert_eq!(
        diff.files
            .iter()
            .filter_map(|f| f.new_path.clone())
            .collect::<Vec<_>>(),
        vec![std::path::PathBuf::from("bin.dat")]
    );
    // The staged text edit is parked in the stash; the submodule pointer is not,
    // because `git stash` leaves gitlinks alone. It stays staged across the fold
    // instead, which is the same answer the snapshot reached by carrying the
    // index's pointers through untouched.
    let staged = row_paths(git_repo.staged_diff(3).unwrap());
    assert_eq!(staged, ["sub"]);
    assert_eq!(
        std::fs::read(test.repo.workdir().unwrap().join("bin.dat")).unwrap(),
        [0u8, 9, 9, 0, 7]
    );
}

/// A staged submodule pointer must survive a fold of the staged row.
///
/// Submodule contents belong to neither row, so a fold has no business dropping
/// the pointer — nor tripping over the directory it points at.
#[test]
fn a_staged_submodule_pointer_survives_a_fold() {
    let test = common::TestRepo::new();
    let first = test.commit_file("a.txt", "a1\n", "base");
    test.commit_file("t.txt", "t\n", "second");
    test.write_file("a.txt", "a2\n");
    test.stage_file("a.txt");
    test.stage_gitlink("sub", first);
    let mut git_repo = test.git_repo();

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .expect("the staged row has changes to fold in");

    let recorded = test
        .repo
        .find_tree(git2::Oid::from(&started.worktree_tree))
        .unwrap()
        .get_path(std::path::Path::new("sub"))
        .expect("the recorded working tree must keep the submodule pointer");
    assert_eq!(
        recorded.id(),
        first,
        "and keep it pointing where it pointed"
    );
    git_repo.restore_lifted_row(&started).unwrap();
    assert!(
        test.repo.workdir().unwrap().join("sub").exists(),
        "unwinding must not trip over the submodule directory"
    );
    let mut staged = row_paths(git_repo.staged_diff(3).unwrap());
    staged.sort();
    assert_eq!(staged, ["a.txt", "sub"]);
}

/// A mode-only change carries no diff hunks, and is still a change the row must
/// be able to fold in.
#[cfg(unix)]
#[test]
fn a_mode_only_change_can_be_folded() {
    use std::os::unix::fs::PermissionsExt;

    let test = common::TestRepo::new();
    test.commit_file("script.sh", "echo hi\n", "base");
    let path = test.repo.workdir().unwrap().join("script.sh");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    test.stage_file("script.sh");
    let mut git_repo = test.git_repo();

    let unstaged_before = git_repo.unstaged_diff(3).unwrap();
    assert!(
        unstaged_before.is_none(),
        "the mode change was staged, so nothing is left unstaged"
    );
    let staged = git_repo.staged_diff(3).unwrap().expect("the row shows it");
    assert!(
        staged.files.iter().all(|f| f.hunks.is_empty()),
        "a mode-only change carries no hunks"
    );

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .expect("a mode-only change is something to fold in");

    let temp = test
        .repo
        .find_commit(git2::Oid::from(&started.temp_oid))
        .unwrap();
    let mode = temp
        .tree()
        .unwrap()
        .get_path(std::path::Path::new("script.sh"))
        .unwrap()
        .filemode();
    assert_eq!(mode, 0o100755, "the temporary commit carries the new mode");
}

/// A rename made on disk without staging it is a deletion plus an untracked
/// file, which is what the unstaged row shows and therefore all the row folds
/// in. Pinned because it is the one place `git add -u` semantics are surprising.
#[test]
fn an_unstaged_rename_folds_the_deletion_and_leaves_the_new_file() {
    let test = common::TestRepo::new();
    test.commit_file("old.txt", "content\n", "base");
    let workdir = test.repo.workdir().unwrap().to_path_buf();
    std::fs::rename(workdir.join("old.txt"), workdir.join("new.txt")).unwrap();
    let mut git_repo = test.git_repo();

    assert_eq!(
        row_paths(git_repo.unstaged_diff(3).unwrap()),
        ["old.txt"],
        "the row shows the deletion only — the new path is untracked"
    );

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged)
        .unwrap()
        .unwrap();

    let temp = test
        .repo
        .find_commit(git2::Oid::from(&started.temp_oid))
        .unwrap();
    let tree = temp.tree().unwrap();
    assert!(tree.get_path(std::path::Path::new("old.txt")).is_err());
    assert!(
        tree.get_path(std::path::Path::new("new.txt")).is_err(),
        "an untracked file is not the row's to fold in"
    );
    assert!(
        workdir.join("new.txt").exists(),
        "and it must still be on disk"
    );
}
