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

//! Conflicts libgit2 cannot mark in the file, so it writes one side whole.
//! Nothing in the file says whether anyone has looked at it.

#[allow(dead_code)]
mod common;

use common::prelude::*;
use git_tailor::repo::{ConflictSide, ConflictState, UndecidedConflict, UnmarkedCause};

/// Drop the middle of three versions of `a.bin`, `None` being its absence, into
/// a conflict between the first and the last.
fn conflict_over(versions: [Option<&str>; 3]) -> (common::TestRepo, ConflictState) {
    let test = common::TestRepo::new();
    test.commit_file("keep.txt", "keep\n", "root");
    let [_, to_drop, head] = versions.map(|version| match version {
        Some(content) => test.commit_file("a.bin", content, "write a.bin"),
        None if test.repo.workdir().unwrap().join("a.bin").exists() => {
            test.delete_file("a.bin", "delete a.bin")
        }
        None => test.commit("without a.bin"),
    });
    let state = expect_rebase_conflict!(
        test.git_repo()
            .drop_commit(&Oid::from(to_drop), &Oid::from(head))
            .unwrap()
    );
    (test, state)
}

const BINARY: [Option<&str>; 3] = [Some("\0one"), Some("\0two"), Some("\0three")];
const DELETED_BELOW: [Option<&str>; 3] = [None, Some("two\n"), Some("three\n")];
const DELETED_ABOVE: [Option<&str>; 3] = [Some("one\n"), Some("two\n"), None];
const TEXT: [Option<&str>; 3] = [Some("one\n"), Some("two\n"), Some("three\n")];

/// Whether `a.bin` is still conflicted once the resolved files are staged.
fn still_conflicted(test: &common::TestRepo, state: &ConflictState) -> bool {
    let mut git_repo = test.git_repo();
    git_repo
        .auto_stage_resolved_conflicts(&state.conflicting_files)
        .unwrap();
    !git_repo.read_conflicting_files().is_empty()
}

#[test]
fn an_untouched_binary_file_stays_conflicted() {
    let (test, state) = conflict_over(BINARY);
    assert!(still_conflicted(&test, &state));
}

#[test]
fn an_untouched_file_one_side_deleted_stays_conflicted() {
    for versions in [DELETED_BELOW, DELETED_ABOVE] {
        let (test, state) = conflict_over(versions);
        assert!(still_conflicted(&test, &state), "{versions:?}");
    }
}

#[test]
fn an_undecided_file_tells_why_and_whose_version_is_on_disk() {
    for (versions, cause, on_disk, content) in [
        (BINARY, UnmarkedCause::Binary, ConflictSide::Ours, "\0one"),
        (
            DELETED_BELOW,
            UnmarkedCause::OneSided,
            ConflictSide::Theirs,
            "three\n",
        ),
        (
            DELETED_ABOVE,
            UnmarkedCause::OneSided,
            ConflictSide::Ours,
            "one\n",
        ),
    ] {
        let (test, _) = conflict_over(versions);
        let file = UndecidedConflict {
            path: "a.bin".into(),
            cause,
            on_disk,
        };
        assert_eq!(test.git_repo().undecided_conflicts().unwrap(), [file]);
        let workdir = test.repo.workdir().unwrap();
        assert_eq!(
            std::fs::read_to_string(workdir.join("a.bin")).unwrap(),
            content
        );
    }
}

#[test]
fn changing_or_deleting_the_file_resolves_it() {
    for versions in [BINARY, DELETED_BELOW, DELETED_ABOVE] {
        let (test, state) = conflict_over(versions);
        test.write_file("a.bin", "\0merged");
        assert!(!still_conflicted(&test, &state), "changed: {versions:?}");

        let (test, state) = conflict_over(versions);
        std::fs::remove_file(test.repo.workdir().unwrap().join("a.bin")).unwrap();
        assert!(!still_conflicted(&test, &state), "deleted: {versions:?}");
    }
}

/// A text conflict does get markers, so a file without them was edited, even
/// when it now matches one of the sides.
#[test]
fn choosing_one_side_of_a_text_conflict_resolves_it() {
    for side in ["one\n", "three\n"] {
        let (test, state) = conflict_over(TEXT);
        test.write_file("a.bin", side);
        assert!(!still_conflicted(&test, &state), "{side:?}");
    }
}

#[test]
fn keeping_an_untouched_file_finishes_the_operation_with_it() {
    let (test, state) = conflict_over(BINARY);
    let mut git_repo = test.git_repo();
    git_repo
        .keep_undecided_conflicts(&state.conflicting_files)
        .unwrap();

    assert_rebase_complete!(git_repo.rebase_continue(&state).unwrap());
    assert_file_contents_at_head!(&test.repo, "a.bin", "\0one");
}

#[test]
fn keeping_leaves_a_file_with_markers_conflicted() {
    let (test, state) = conflict_over(TEXT);
    let mut git_repo = test.git_repo();
    git_repo
        .keep_undecided_conflicts(&state.conflicting_files)
        .unwrap();
    assert_eq!(git_repo.read_conflicting_files(), state.conflicting_files);
}

/// The checkout converted the line endings, so the file on disk is not byte for
/// byte the side it came from.
#[test]
fn an_untouched_file_stays_conflicted_under_autocrlf() {
    let test = common::TestRepo::new();
    test.set_config("core.autocrlf", "true");
    test.commit_file("a.txt", "one\n", "base");
    let to_drop = test.commit_file("a.txt", "two\n", "two");
    let head = test.delete_file("a.txt", "delete");
    let state = expect_rebase_conflict!(
        test.git_repo()
            .drop_commit(&Oid::from(to_drop), &Oid::from(head))
            .unwrap()
    );
    assert_eq!(
        std::fs::read(test.repo.workdir().unwrap().join("a.txt")).unwrap(),
        b"one\r\n"
    );
    assert!(still_conflicted(&test, &state));
}

#[cfg(unix)]
fn point_link_at(test: &common::TestRepo, target: &str) {
    let link = test.repo.workdir().unwrap().join("link");
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(target, &link).unwrap();
}

/// A conflict between `link` pointing at `one` and at `three`.
#[cfg(unix)]
fn conflict_over_a_link(test: &common::TestRepo) -> ConflictState {
    let [_, to_drop, head] = ["one", "two", "three"].map(|target| {
        point_link_at(test, target);
        test.commit_path("link", target)
    });
    expect_rebase_conflict!(
        test.git_repo()
            .drop_commit(&Oid::from(to_drop), &Oid::from(head))
            .unwrap()
    )
}

/// Dangling, as a link into a build directory may well be.
#[test]
#[cfg(unix)]
fn an_untouched_symlink_stays_conflicted() {
    let test = common::TestRepo::new();
    let state = conflict_over_a_link(&test);
    assert!(still_conflicted(&test, &state));

    let mut git_repo = test.git_repo();
    git_repo
        .keep_undecided_conflicts(&state.conflicting_files)
        .unwrap();
    assert_rebase_complete!(git_repo.rebase_continue(&state).unwrap());
    let tree = test.repo.head().unwrap().peel_to_tree().unwrap();
    assert!(tree.get_name("link").is_some(), "kept, not deleted");
}

#[test]
#[cfg(unix)]
fn pointing_a_link_at_another_directory_resolves_it() {
    let test = common::TestRepo::new();
    for dir in ["one", "two", "three"] {
        test.commit_file(&format!("{dir}/file"), "content\n", dir);
    }
    let state = conflict_over_a_link(&test);
    point_link_at(&test, "three");
    assert!(!still_conflicted(&test, &state));
}

#[test]
#[cfg(unix)]
fn an_unreadable_file_does_not_keep_the_others_from_being_staged() {
    use std::os::unix::fs::PermissionsExt;

    let test = common::TestRepo::new();
    let [_, to_drop, head] = ["one\n", "two\n", "three\n"]
        .map(|content| test.commit_files(&[("a.txt", content), ("b.txt", content)], "both"));
    let state = expect_rebase_conflict!(
        test.git_repo()
            .drop_commit(&Oid::from(to_drop), &Oid::from(head))
            .unwrap()
    );
    let unreadable = test.repo.workdir().unwrap().join("a.txt");
    std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&unreadable).is_ok() {
        return; // Root reads it anyway.
    }
    test.write_file("b.txt", "merged\n");

    let mut git_repo = test.git_repo();
    assert!(
        git_repo
            .auto_stage_resolved_conflicts(&state.conflicting_files)
            .is_err()
    );
    assert_eq!(
        git_repo.read_conflicting_files(),
        [std::path::PathBuf::from("a.txt")]
    );
}

/// Two files that replaced the submodule `lib` in different ways. The checkout
/// writes neither. `b.txt` conflicts as well.
fn conflict_over_a_former_submodule() -> (common::TestRepo, ConflictState) {
    let test = common::TestRepo::new();
    let lib = test.repo.workdir().unwrap().join("lib");
    let root = test.commit_files(&[("lib", "one\n"), ("b.txt", "one\n")], "one");
    std::fs::remove_file(&lib).unwrap();
    test.stage_gitlink("lib", root);
    test.write_file("b.txt", "two\n");
    test.stage_file("b.txt");
    let to_drop = test.commit("a submodule");
    let head = test.commit_files(&[("lib", "three\n"), ("b.txt", "three\n")], "three");
    let state = expect_rebase_conflict!(
        test.git_repo()
            .drop_commit(&Oid::from(to_drop), &Oid::from(head))
            .unwrap()
    );
    assert!(!lib.exists());
    (test, state)
}

#[test]
fn a_former_submodule_does_not_keep_the_others_from_being_staged() {
    let (test, state) = conflict_over_a_former_submodule();
    test.write_file("lib", "merged\n");
    test.write_file("b.txt", "merged\n");
    assert!(!still_conflicted(&test, &state));
}

/// Nobody deleted it: it was never written.
#[test]
fn a_former_submodule_missing_on_disk_is_not_staged_as_deleted() {
    let (test, state) = conflict_over_a_former_submodule();
    test.write_file("b.txt", "merged\n");
    let mut git_repo = test.git_repo();
    let _ = git_repo.auto_stage_resolved_conflicts(&state.conflicting_files);
    assert_eq!(
        git_repo.read_conflicting_files(),
        [std::path::PathBuf::from("lib")]
    );
}

/// Continuing stages `b.txt` and comes back for `a.txt`, but `b.txt` is still
/// the user's to change until the operation goes on.
#[test]
fn a_file_changed_after_it_was_staged_is_committed_as_changed() {
    let test = common::TestRepo::new();
    let [_, to_drop, head] = ["one\n", "two\n", "three\n"]
        .map(|content| test.commit_files(&[("a.txt", content), ("b.txt", content)], "both"));
    let mut git_repo = test.git_repo();
    let state = expect_rebase_conflict!(
        git_repo
            .drop_commit(&Oid::from(to_drop), &Oid::from(head))
            .unwrap()
    );
    let mut continue_with = |state: &ConflictState| {
        git_repo
            .auto_stage_resolved_conflicts(&state.files_to_stage())
            .unwrap();
        git_repo.rebase_continue(state).unwrap()
    };

    test.write_file("b.txt", "first try\n");
    let state = expect_rebase_conflict!(continue_with(&state));
    assert_eq!(state.conflicting_files, [std::path::PathBuf::from("a.txt")]);

    test.write_file("b.txt", "second try\n");
    test.write_file("a.txt", "merged\n");
    assert_rebase_complete!(continue_with(&state));
    assert_file_contents_at_head!(&test.repo, "b.txt", "second try\n");
}
