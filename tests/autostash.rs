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

//! Integration tests for auto-stash. These exercise the
//! `autostash_save` / `autostash_restore` primitives around real operations,
//! the way `main.rs` orchestrates them.

#[allow(dead_code)]
mod common;

use common::prelude::*;
use git_tailor::repo::{AutostashContinue, AutostashRestore, UndoOutcome};
use std::path::Path;

/// Open a fresh handle and return `(staged, unstaged)` file paths, so the read
/// isn't affected by the operating handle's cached index.
fn staged_and_unstaged(gitdir: &Path) -> (Vec<String>, Vec<String>) {
    let repo = git2::Repository::open(gitdir).unwrap();
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true);
    let statuses = repo.statuses(Some(&mut opts)).unwrap();

    let staged_mask = git2::Status::INDEX_NEW
        | git2::Status::INDEX_MODIFIED
        | git2::Status::INDEX_DELETED
        | git2::Status::INDEX_RENAMED
        | git2::Status::INDEX_TYPECHANGE;
    let unstaged_mask = git2::Status::WT_NEW
        | git2::Status::WT_MODIFIED
        | git2::Status::WT_DELETED
        | git2::Status::WT_RENAMED
        | git2::Status::WT_TYPECHANGE;

    let mut staged = Vec::new();
    let mut unstaged = Vec::new();
    for entry in statuses.iter() {
        let path = entry.path().unwrap_or_default().to_string();
        if entry.status().intersects(staged_mask) {
            staged.push(path.clone());
        }
        if entry.status().intersects(unstaged_mask) {
            unstaged.push(path);
        }
    }
    staged.sort();
    unstaged.sort();
    (staged, unstaged)
}

fn read_workdir(test: &common::TestRepo, path: &str) -> String {
    std::fs::read_to_string(test.repo.workdir().unwrap().join(path)).unwrap()
}

fn stash_count(gitdir: &Path) -> usize {
    let mut repo = git2::Repository::open(gitdir).unwrap();
    let mut n = 0;
    repo.stash_foreach(|_, _, _| {
        n += 1;
        true
    })
    .unwrap();
    n
}

/// Three independent-file commits on `work`, plus a staged change to `s.txt`
/// and an unstaged change to `u.txt`. Returns `(base, c1, c2)`.
fn setup_dirty_repo(test: &common::TestRepo) -> (git2::Oid, git2::Oid, git2::Oid) {
    let base = test.commit_files(
        &[("a.txt", "a\n"), ("s.txt", "s0\n"), ("u.txt", "u0\n")],
        "base",
    );
    let c1 = test.commit_file("b.txt", "b\n", "add b");
    let c2 = test.commit_file("c.txt", "c\n", "add c");

    // Staged change to s.txt, unstaged change to u.txt.
    test.write_file("s.txt", "s1\n");
    test.stage_file("s.txt");
    test.write_file("u.txt", "u1\n");

    (base, c1, c2)
}

#[test]
fn autostash_restores_mixed_state_after_drop() {
    let test = common::TestRepo::new();
    let (base, c1, c2) = setup_dirty_repo(&test);
    let gitdir = test.repo.path().to_path_buf();

    let (staged_before, unstaged_before) = staged_and_unstaged(&gitdir);
    assert_eq!(staged_before, vec!["s.txt"]);
    assert_eq!(unstaged_before, vec!["u.txt"]);

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);

    git_repo.autostash_save().unwrap();
    // The working tree is clean while the operation runs.
    let (s, u) = staged_and_unstaged(&gitdir);
    assert!(
        s.is_empty() && u.is_empty(),
        "tree should be clean after stash"
    );

    // Drop an independent commit (no conflict).
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c2))
            .unwrap()
    );
    git_repo.autostash_restore().unwrap();

    // The exact staged/unstaged split is back.
    let (staged_after, unstaged_after) = staged_and_unstaged(&gitdir);
    assert_eq!(staged_after, staged_before);
    assert_eq!(unstaged_after, unstaged_before);
    assert_eq!(read_workdir(&test, "s.txt"), "s1\n");
    assert_eq!(read_workdir(&test, "u.txt"), "u1\n");
    // The drop actually happened.
    assert_eq!(test.commits_from_head(base).len(), 1);
}

#[test]
fn autostash_leaves_untracked_files_alone() {
    let test = common::TestRepo::new();
    let (_base, c1, c2) = setup_dirty_repo(&test);
    test.write_file("untracked.txt", "keep me\n");
    let gitdir = test.repo.path().to_path_buf();

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);

    git_repo.autostash_save().unwrap();
    assert_eq!(
        read_workdir(&test, "untracked.txt"),
        "keep me\n",
        "an untracked file stays where the user put it"
    );

    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c2))
            .unwrap()
    );
    git_repo.autostash_restore().unwrap();

    assert_eq!(read_workdir(&test, "untracked.txt"), "keep me\n");
    let (staged, unstaged) = staged_and_unstaged(&gitdir);
    assert_eq!(staged, vec!["s.txt"]);
    assert!(unstaged.contains(&"u.txt".to_string()));
    assert!(unstaged.contains(&"untracked.txt".to_string()));
}

#[test]
fn autostash_restored_after_conflict_resolved_and_continued() {
    let test = common::TestRepo::new();
    // c2 depends on c1's line, so dropping c1 conflicts.
    let base = test.commit_files(&[("a.txt", "0\n"), ("s.txt", "s0\n")], "base");
    let c1 = test.commit_file("a.txt", "0\n1\n", "add 1");
    let c2 = test.commit_file("a.txt", "0\n1\n2\n", "add 2");
    test.write_file("s.txt", "s1\n");
    test.stage_file("s.txt");
    let gitdir = test.repo.path().to_path_buf();

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();

    let state = expect_rebase_conflict!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c2))
            .unwrap()
    );

    // Resolve the conflict in a.txt, then continue. Re-read the index from disk
    // first: auto-stash reset the on-disk index via a different handle, so this
    // handle's cached index is stale.
    test.write_file("a.txt", "0\n2\n");
    let mut index = test.repo.index().unwrap();
    index.read(true).unwrap();
    index.conflict_remove(Path::new("a.txt")).unwrap();
    index.add_path(Path::new("a.txt")).unwrap();
    index.write().unwrap();

    assert_rebase_complete!(git_repo.rebase_continue(&state).unwrap());
    git_repo.autostash_restore().unwrap();

    // Staged s.txt is restored, and the conflict resolution stuck.
    let (staged, _unstaged) = staged_and_unstaged(&gitdir);
    assert!(staged.contains(&"s.txt".to_string()));
    assert_eq!(read_workdir(&test, "s.txt"), "s1\n");
    assert_eq!(test.commits_from_head(base).len(), 1);
}

#[test]
fn autostash_restored_after_conflict_aborted() {
    let test = common::TestRepo::new();
    let base = test.commit_files(&[("a.txt", "0\n"), ("s.txt", "s0\n")], "base");
    let c1 = test.commit_file("a.txt", "0\n1\n", "add 1");
    let c2 = test.commit_file("a.txt", "0\n1\n2\n", "add 2");
    test.write_file("s.txt", "s1\n");
    test.stage_file("s.txt");
    let gitdir = test.repo.path().to_path_buf();

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();

    let state = expect_rebase_conflict!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c2))
            .unwrap()
    );
    git_repo.rebase_abort(&state).unwrap();
    git_repo.autostash_restore().unwrap();

    // Branch restored to the original tip, and the staged change is back.
    assert_eq!(
        Oid::from(test.repo.head().unwrap().target().unwrap()),
        Oid::from(c2)
    );
    let (staged, _unstaged) = staged_and_unstaged(&gitdir);
    assert!(staged.contains(&"s.txt".to_string()));
    assert_eq!(read_workdir(&test, "s.txt"), "s1\n");
    let _ = base;
}

#[test]
fn autostash_disabled_still_refuses_dirty_operation() {
    let test = common::TestRepo::new();
    let (_base, c1, c2) = setup_dirty_repo(&test);

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(false);
    git_repo.autostash_save().unwrap(); // no-op when disabled

    let err = git_repo
        .drop_commit(&Oid::from(c1), &Oid::from(c2))
        .unwrap_err();
    assert!(
        err.to_string().contains("staged or unstaged"),
        "should still refuse: {err}"
    );
}

/// A stash still waiting to be put back is why a dirty tree was not stashed, so
/// the refusal names it rather than inviting another `git stash` on top.
#[test]
fn a_dirty_tree_over_a_pending_autostash_names_the_stash() {
    let test = common::TestRepo::new();
    let (_base, c1, c2) = setup_dirty_repo(&test);
    let mut git_repo = test.git_repo();
    git_repo.autostash_save().unwrap();
    test.write_file("a.txt", "a1\n");

    git_repo.autostash_save().unwrap();
    let err = git_repo
        .drop_commit(&Oid::from(c1), &Oid::from(c2))
        .unwrap_err();

    assert!(err.to_string().contains("git stash apply"), "{err}");
}

#[test]
fn autostash_around_undo_with_dirty_tree() {
    let test = common::TestRepo::new();
    let base = test.commit_files(&[("a.txt", "a\n"), ("s.txt", "s0\n")], "base");
    let c1 = test.commit_file("b.txt", "b\n", "add b");
    test.commit_file("c.txt", "c\n", "add c");
    let gitdir = test.repo.path().to_path_buf();

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);

    // Clean drop, which records an undo entry.
    let head = test.repo.head().unwrap().target().unwrap();
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(head))
            .unwrap()
    );
    assert_eq!(test.commits_from_head(base).len(), 1);

    // Now dirty the tree, then undo with auto-stash around it.
    test.write_file("s.txt", "s1\n");
    test.stage_file("s.txt");

    git_repo.autostash_save().unwrap();
    assert!(matches!(git_repo.undo().unwrap(), UndoOutcome::Done { .. }));
    git_repo.autostash_restore().unwrap();

    // Undo restored the dropped commit, and the staged change survived.
    assert_eq!(test.commits_from_head(base).len(), 2);
    let (staged, _unstaged) = staged_and_unstaged(&gitdir);
    assert!(staged.contains(&"s.txt".to_string()));
    assert_eq!(read_workdir(&test, "s.txt"), "s1\n");
}

/// Build a repo where reapplying the auto-stash after dropping `c1` conflicts:
/// `c1` changes line 2 and the user edits the same line differently (unstaged).
/// The edit changes the file size, sidestepping git's racy "stat-clean"
/// shortcut so the change is reliably captured. Returns `(base, c1)`.
fn setup_restore_conflict(test: &common::TestRepo) -> (git2::Oid, git2::Oid) {
    let base = test.commit_files(&[("f.txt", "AAAA\nBBBB\nCCCC\n")], "base");
    let c1 = test.commit_file("f.txt", "AAAA\nYYYY\nCCCC\n", "c1");
    test.write_file("f.txt", "AAAA\nZZZZZZZZ\nCCCC\n");
    (base, c1)
}

#[test]
fn autostash_restore_conflict_reports_and_keeps_stash() {
    let test = common::TestRepo::new();
    let (_base, c1) = setup_restore_conflict(&test);
    let gitdir = test.repo.path().to_path_buf();

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c1))
            .unwrap()
    );

    // libgit2's stash_apply does not report a content conflict as an error, so
    // the restore detects it via the index and reports a Conflict — keeping the
    // stash rather than silently dropping it and reporting success.
    let files = match git_repo.autostash_restore().unwrap() {
        AutostashRestore::Conflict { files } => files,
        AutostashRestore::Done => panic!("expected a conflict"),
    };
    assert_eq!(files, vec!["f.txt".to_string()]);
    assert!(
        read_workdir(&test, "f.txt").contains("<<<<<<<"),
        "conflict markers should be left in the working tree"
    );
    assert_eq!(stash_count(&gitdir), 1, "the stash must be kept");

    // The record is flagged applied, so a second restore re-reports the conflict
    // without reapplying onto the already-markered tree.
    assert!(matches!(
        git_repo.autostash_restore().unwrap(),
        AutostashRestore::Conflict { .. }
    ));
    assert_eq!(stash_count(&gitdir), 1);
}

#[test]
fn autostash_conflict_continue_resolves_and_drops_stash() {
    let test = common::TestRepo::new();
    let (base, c1) = setup_restore_conflict(&test);
    let gitdir = test.repo.path().to_path_buf();

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c1))
            .unwrap()
    );
    assert!(matches!(
        git_repo.autostash_restore().unwrap(),
        AutostashRestore::Conflict { .. }
    ));

    // The user resolves the markers in the working tree, then continues.
    test.write_file("f.txt", "AAAA\nRESOLVED\nCCCC\n");
    assert!(matches!(
        git_repo.autostash_conflict_continue().unwrap(),
        AutostashContinue::Resolved
    ));

    // The drop stuck (HEAD is base), the resolution is in the tree, and the
    // stash is gone.
    assert_eq!(test.commits_from_head(base).len(), 0);
    assert_eq!(read_workdir(&test, "f.txt"), "AAAA\nRESOLVED\nCCCC\n");
    assert_eq!(stash_count(&gitdir), 0);
}

/// A binary file gets no markers, so an untouched one looks resolved.
#[test]
fn autostash_conflict_continue_stays_on_an_untouched_binary_file() {
    let test = common::TestRepo::new();
    test.commit_file("f.bin", "\0base", "base");
    let c1 = test.commit_file("f.bin", "\0committed", "c1");
    test.write_file("f.bin", "\0dirty");
    let gitdir = test.repo.path().to_path_buf();

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c1))
            .unwrap()
    );
    assert!(matches!(
        git_repo.autostash_restore().unwrap(),
        AutostashRestore::Conflict { .. }
    ));

    assert!(matches!(
        git_repo.autostash_conflict_continue().unwrap(),
        AutostashContinue::StillUnresolved { .. }
    ));
    assert_eq!(stash_count(&gitdir), 1, "the stash must be kept");

    // The dialog says the rewritten commits' version is the one on disk.
    let undecided = git_repo.undecided_conflicts().unwrap();
    assert_eq!(undecided[0].on_disk, git_tailor::repo::ConflictSide::Ours);
    assert_eq!(read_workdir(&test, "f.bin"), "\0base");
}

#[test]
fn autostash_conflict_continue_stays_when_unresolved() {
    let test = common::TestRepo::new();
    let (_base, c1) = setup_restore_conflict(&test);

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c1))
            .unwrap()
    );
    assert!(matches!(
        git_repo.autostash_restore().unwrap(),
        AutostashRestore::Conflict { .. }
    ));

    // Markers still present: continue must report the files as unresolved.
    match git_repo.autostash_conflict_continue().unwrap() {
        AutostashContinue::StillUnresolved { files } => {
            assert_eq!(files, vec!["f.txt".to_string()])
        }
        AutostashContinue::Resolved => panic!("should still be unresolved"),
    }
}

/// Same shape as [`setup_restore_conflict`], but the conflicting file's name
/// is not valid UTF-8. Bypasses the `&str`-based test helpers (`commit_file`,
/// `stage_file`) since a non-UTF-8 path cannot be spelled as one.
#[cfg(all(unix, not(target_os = "macos")))]
fn setup_restore_conflict_non_utf8(test: &common::TestRepo, path: &std::path::Path) -> git2::Oid {
    test.write_file(path, "AAAA\nBBBB\nCCCC\n");
    let mut index = test.repo.index().unwrap();
    index.add_path(path).unwrap();
    index.write().unwrap();
    let _base = test.commit("base");

    test.write_file(path, "AAAA\nYYYY\nCCCC\n");
    let mut index = test.repo.index().unwrap();
    index.add_path(path).unwrap();
    index.write().unwrap();
    let c1 = test.commit("c1");

    test.write_file(path, "AAAA\nZZZZZZZZ\nCCCC\n");
    c1
}

/// A non-UTF-8 conflicting path must not be invisible to the "is everything
/// resolved?" check, or an unresolved conflict reads as clean and the stash
/// holding the user's only copy of their work gets dropped.
#[test]
#[cfg(all(unix, not(target_os = "macos")))]
fn autostash_conflict_continue_stays_when_unresolved_with_a_non_utf8_path() {
    let test = common::TestRepo::new();
    let path = common::non_utf8_path("bad", ".txt");
    let c1 = setup_restore_conflict_non_utf8(&test, &path);
    let gitdir = test.repo.path().to_path_buf();

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c1))
            .unwrap()
    );
    assert!(matches!(
        git_repo.autostash_restore().unwrap(),
        AutostashRestore::Conflict { .. }
    ));

    // Conflict markers are still in the working tree — untouched, so this must
    // report the file as still conflicted rather than silently dropping the
    // stash.
    match git_repo.autostash_conflict_continue().unwrap() {
        AutostashContinue::StillUnresolved { files } => {
            assert_eq!(files, vec![path.clone()]);
        }
        AutostashContinue::Resolved => panic!(
            "must not report resolved: the non-UTF-8 conflict is still on disk, \
             unresolved, and dropping the stash here would destroy the user's \
             only copy of their work"
        ),
    }
    assert_eq!(
        stash_count(&gitdir),
        1,
        "the stash must survive an unresolved (non-UTF-8) conflict"
    );
    let on_disk = std::fs::read_to_string(test.repo.workdir().unwrap().join(&path)).unwrap();
    assert!(
        on_disk.contains("<<<<<<<"),
        "conflict markers should remain: {on_disk:?}"
    );
}

#[test]
fn split_refuses_overlapping_dirty_without_autostash() {
    // Documents the guard that auto-stash sidesteps: split on its own refuses
    // when a dirty change overlaps a file the commit touches.
    let test = common::TestRepo::new();
    let _base = test.commit_files(&[("a.txt", "a0\n"), ("b.txt", "b0\n")], "base");
    let to_split = test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "big change");
    test.write_file("a.txt", "a1-dirty\n");

    let mut git_repo = test.git_repo();
    let head_oid = git_repo.head_oid().unwrap();
    let err = git_repo
        .split_commit_per_file(&Oid::from(to_split), &head_oid)
        .unwrap_err();
    assert!(
        err.to_string().contains("overlap"),
        "expected an overlap refusal, got: {err}"
    );
}

#[test]
fn autostash_lets_split_proceed_with_overlapping_unstaged() {
    // A split reproduces the same final tree, so stashing the overlapping edit,
    // splitting, then reapplying is always conflict-free — exactly the case the
    // bare overlap guard rejects.
    let test = common::TestRepo::new();
    let base = test.commit_files(&[("a.txt", "a0\n"), ("b.txt", "b0\n")], "base");
    let to_split = test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "big change");

    // Unstaged edit to a.txt, which the split touches (overlap).
    test.write_file("a.txt", "a1-dirty\n");
    let gitdir = test.repo.path().to_path_buf();

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    let head_oid = git_repo.head_oid().unwrap();

    git_repo.autostash_save().unwrap();
    git_repo
        .split_commit_per_file(&Oid::from(to_split), &head_oid)
        .unwrap();
    git_repo.autostash_restore().unwrap();

    // The split happened (base → two commits) and the overlapping edit is back.
    assert_eq!(test.commits_from_head(base).len(), 2);
    assert_eq!(read_workdir(&test, "a.txt"), "a1-dirty\n");
    let (_staged, unstaged) = staged_and_unstaged(&gitdir);
    assert_eq!(unstaged, vec!["a.txt"]);
}

#[test]
fn autostash_lets_split_proceed_with_overlapping_staged() {
    let test = common::TestRepo::new();
    let base = test.commit_files(&[("a.txt", "a0\n"), ("b.txt", "b0\n")], "base");
    let to_split = test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "big change");

    // Staged edit to a.txt, overlapping the split.
    test.write_file("a.txt", "a1-staged\n");
    test.stage_file("a.txt");
    let gitdir = test.repo.path().to_path_buf();

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    let head_oid = git_repo.head_oid().unwrap();

    git_repo.autostash_save().unwrap();
    git_repo
        .split_commit_per_file(&Oid::from(to_split), &head_oid)
        .unwrap();
    git_repo.autostash_restore().unwrap();

    assert_eq!(test.commits_from_head(base).len(), 2);
    assert_eq!(read_workdir(&test, "a.txt"), "a1-staged\n");
    let (staged, _unstaged) = staged_and_unstaged(&gitdir);
    assert_eq!(staged, vec!["a.txt"]);
}

#[test]
fn autostash_conflict_abort_rewinds_whole_operation() {
    let test = common::TestRepo::new();
    let (base, c1) = setup_restore_conflict(&test);
    let gitdir = test.repo.path().to_path_buf();

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();
    // A clean drop of an unrelated earlier commit would record undo; here we drop
    // c1, recording an undo entry that the abort must also remove.
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c1))
            .unwrap()
    );
    assert!(matches!(
        git_repo.autostash_restore().unwrap(),
        AutostashRestore::Conflict { .. }
    ));

    git_repo.autostash_conflict_abort().unwrap();

    // Back to exactly before the drop: c1 is restored as HEAD, the user's
    // original unstaged edit is back (no markers), and the stash is gone.
    assert_eq!(
        Oid::from(test.repo.head().unwrap().target().unwrap()),
        Oid::from(c1)
    );
    assert_eq!(test.commits_from_head(base).len(), 1);
    assert_eq!(read_workdir(&test, "f.txt"), "AAAA\nZZZZZZZZ\nCCCC\n");
    assert_eq!(stash_count(&gitdir), 0);
    // The reverted drop no longer lingers in the undo history.
    assert!(matches!(
        git_repo.undo().unwrap(),
        UndoOutcome::Empty | UndoOutcome::Stale
    ));
}

/// HEAD moved to another branch while an autostash reapply sat conflicted.
/// Aborting used to hard-reset whatever branch HEAD now pointed at back to
/// the pre-operation tip, discarding anything on that unrelated branch.
#[test]
fn autostash_conflict_abort_refuses_after_head_moved_to_another_branch() {
    let test = common::TestRepo::new();
    let (base, c1) = setup_restore_conflict(&test);

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c1))
            .unwrap()
    );
    assert!(matches!(
        git_repo.autostash_restore().unwrap(),
        AutostashRestore::Conflict { .. }
    ));

    // A different branch, pointing somewhere else entirely.
    let elsewhere = test.repo.find_commit(base).unwrap();
    test.repo.branch("side", &elsewhere, false).unwrap();
    let side_before = test
        .repo
        .find_branch("side", git2::BranchType::Local)
        .unwrap()
        .get()
        .target();
    test.repo.set_head("refs/heads/side").unwrap();

    let result = git_repo.autostash_conflict_abort();

    assert!(result.is_err(), "must be refused: {result:?}");
    let side_after = test
        .repo
        .find_branch("side", git2::BranchType::Local)
        .unwrap()
        .get()
        .target();
    assert_eq!(
        side_before, side_after,
        "the unrelated branch must not be rewritten"
    );
}

/// Regression: a *same-size* unstaged edit must survive an autostash round-trip.
///
/// `setup_dirty_repo` edits `u.txt` from "u0\n" to "u1\n" — both 3 bytes. When
/// such an edit's mtime collides with the index entry's cached stat, libgit2's
/// stash dirty-detection can treat the file as unmodified and serialize the
/// stale blob, silently dropping the edit (see `save_autostash`, which now
/// forces a content-level index refresh before stashing). Unlike the sibling
/// tests this performs no intermediate status reads — those perturb the timing
/// and hide the bug — so it triggers the collision reliably.
#[test]
fn autostash_preserves_same_size_unstaged_edit() {
    for _ in 0..10 {
        let test = common::TestRepo::new();
        let (_base, c1, c2) = setup_dirty_repo(&test);

        let mut git_repo = test.git_repo();
        git_repo.set_autostash(true);
        git_repo.autostash_save().unwrap();
        assert_rebase_complete!(
            git_repo
                .drop_commit(&Oid::from(c1), &Oid::from(c2))
                .unwrap()
        );
        git_repo.autostash_restore().unwrap();

        assert_eq!(
            read_workdir(&test, "u.txt"),
            "u1\n",
            "same-size unstaged edit was silently dropped by autostash"
        );
    }
}

/// The staged content itself clashes when the stash is put back.
///
/// The existing conflict test stages a *different* file from the one the drop
/// rewrites, so the reapply is clean and only the rebase conflicts. Here the
/// staged change is to the very file the resolution rewrote, so putting it back
/// is itself a conflict — and it is staged, which is the combination git cannot
/// represent: a file cannot be both "staged" and "conflicted" at once.
#[test]
fn autostash_reapply_conflicts_on_the_staged_file_itself() {
    let test = common::TestRepo::new();
    let base = test.commit_file("a.txt", "0\n", "base");
    let c1 = test.commit_file("a.txt", "0\n1\n", "add 1");
    let c2 = test.commit_file("a.txt", "0\n1\n2\n", "add 2");

    // Staged edit to the same file, on the same lines the resolution will touch.
    test.write_file("a.txt", "0\n1\nSTAGED\n");
    test.stage_file("a.txt");

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();

    let state = expect_rebase_conflict!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c2))
            .unwrap()
    );

    // Resolve the rebase conflict to something that clashes with the staged edit.
    test.write_file("a.txt", "0\nRESOLVED\n");
    let mut index = test.repo.index().unwrap();
    index.read(true).unwrap();
    index.conflict_remove(Path::new("a.txt")).unwrap();
    index.add_path(Path::new("a.txt")).unwrap();
    index.write().unwrap();
    assert_rebase_complete!(git_repo.rebase_continue(&state).unwrap());

    // Reportable, not a hard error: the rewrite is already done, so refusing
    // here would strand the user with their work only in the stash and no way
    // to resolve it.
    match git_repo.autostash_restore() {
        Ok(AutostashRestore::Conflict { files }) => {
            assert_eq!(files, vec![std::path::PathBuf::from("a.txt")])
        }
        other => panic!("expected a reportable conflict, got {other:?}"),
    }

    // Both sides are on disk to choose between, the staged edit included.
    let on_disk = read_workdir(&test, "a.txt");
    assert!(on_disk.contains("RESOLVED"), "{on_disk:?}");
    assert!(on_disk.contains("STAGED"), "{on_disk:?}");
    let _ = base;
}

/// Aborting a clashing reapply hard-resets the working tree back to the
/// pre-operation tip, which reintroduces every path the operation removed.
#[test]
fn autostash_abort_does_not_clobber_a_colliding_untracked_file() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "0\n", "base");
    // Present at the pre-operation tip; the user replaces it while paused.
    test.commit_file("notes.txt", "from history\n", "add notes");
    let c1 = test.commit_file("a.txt", "0\n1\n", "add 1");
    let c2 = test.commit_file("a.txt", "0\n1\n2\n", "add 2");

    test.write_file("a.txt", "0\n1\nSTAGED\n");
    test.stage_file("a.txt");

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();
    let state = expect_rebase_conflict!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c2))
            .unwrap()
    );

    test.write_file("a.txt", "0\nRESOLVED\n");
    let mut index = test.repo.index().unwrap();
    index.read(true).unwrap();
    index.conflict_remove(Path::new("a.txt")).unwrap();
    index.add_path(Path::new("a.txt")).unwrap();
    index.write().unwrap();
    assert_rebase_complete!(git_repo.rebase_continue(&state).unwrap());

    match git_repo.autostash_restore() {
        Ok(AutostashRestore::Conflict { .. }) => {}
        other => panic!("expected a reportable conflict, got {other:?}"),
    }

    // On the stash-conflict dialog, the user drops the tracked notes.txt and
    // writes their own at that path.
    let workdir = test.repo.workdir().unwrap().to_path_buf();
    std::fs::remove_file(workdir.join("notes.txt")).unwrap();
    let mut index = test.repo.index().unwrap();
    index.read(true).unwrap();
    index.remove_path(Path::new("notes.txt")).unwrap();
    index.write().unwrap();
    test.write_file("notes.txt", "my local scratch\n");

    let result = git_repo.autostash_conflict_abort();

    assert_eq!(
        read_workdir(&test, "notes.txt"),
        "my local scratch\n",
        "the abort's hard reset must refuse rather than overwrite (result: {result:?})"
    );
}

/// The reapply refuses a path an untracked file is sitting on, and names it.
///
/// A newly staged file is in no commit, so only the reapply puts it back — and
/// the user can recreate one by hand while the operation sits paused.
#[test]
fn autostash_restore_refuses_a_colliding_untracked_file_by_name() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "0\n", "base");
    let c1 = test.commit_file("a.txt", "0\n1\n", "add 1");
    let c2 = test.commit_file("a.txt", "0\n1\n2\n", "add 2");

    // Staged, so the stash takes it; in no commit, so only the reapply brings
    // it back.
    test.write_file("scratch.txt", "from the stash\n");
    test.stage_file("scratch.txt");
    test.write_file("a.txt", "0\n1\nSTAGED\n");
    test.stage_file("a.txt");

    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();
    assert!(
        !test.repo.workdir().unwrap().join("scratch.txt").exists(),
        "the stash must have taken the staged file off disk"
    );

    let state = expect_rebase_conflict!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(c2))
            .unwrap()
    );

    // Paused on the conflict, the user writes their own file at that path.
    test.write_file("scratch.txt", "my local scratch\n");

    test.write_file("a.txt", "0\nRESOLVED\n");
    let mut index = test.repo.index().unwrap();
    index.read(true).unwrap();
    index.conflict_remove(Path::new("a.txt")).unwrap();
    index.add_path(Path::new("a.txt")).unwrap();
    index.write().unwrap();
    assert_rebase_complete!(git_repo.rebase_continue(&state).unwrap());

    let err = git_repo
        .autostash_restore()
        .expect_err("a path an untracked file occupies must be refused");
    let message = format!("{err:#}");

    assert!(
        message.contains("scratch.txt"),
        "the refusal must name the file in the way, got: {message}"
    );
    assert!(
        message.contains("untracked"),
        "and say why it is in the way, got: {message}"
    );

    // Nothing was lost on either side of the refusal.
    assert_eq!(read_workdir(&test, "scratch.txt"), "my local scratch\n");
    assert_eq!(
        stash_count(test.repo.path()),
        1,
        "the stash is kept so the user can retry once the path is clear"
    );
}

/// A clean working tree has nothing to stash, so whether the journal can be read
/// is beside the point. Asking it first meant an operation on a clean tree
/// failed with "Auto-stash failed" over a journal it was never going to write.
#[test]
fn a_clean_tree_does_not_need_the_journal_to_skip_stashing() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a\n", "base");
    let journal = test.repo.path().join("git-tailor");
    std::fs::create_dir_all(&journal).unwrap();
    std::fs::write(journal.join("journal.json"), "{ this is not valid json").unwrap();

    let mut git_repo = test.git_repo();

    git_repo
        .autostash_save()
        .expect("there is nothing to stash, so there is nothing to record");
}

/// A dirty one does need it: the stash has to be recorded to be put back, and an
/// idempotence check that cannot read the journal cannot tell whether one is
/// already waiting.
#[test]
fn a_dirty_tree_still_refuses_when_the_journal_cannot_be_read() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a\n", "base");
    test.write_file("a.txt", "DIRTY\n");
    let journal = test.repo.path().join("git-tailor");
    std::fs::create_dir_all(&journal).unwrap();
    std::fs::write(journal.join("journal.json"), "{ this is not valid json").unwrap();

    let mut git_repo = test.git_repo();

    assert!(git_repo.autostash_save().is_err());
    assert_eq!(
        stash_count(test.repo.path()),
        0,
        "and nothing may be stashed that nothing records"
    );
}
