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

//! Integration tests for undo/redo of history-rewriting operations.

#[allow(dead_code)]
mod common;

use common::prelude::*;
use git_tailor::repo::UndoOutcome;

fn head_oid(test: &common::TestRepo) -> git2::Oid {
    test.repo.head().unwrap().target().unwrap()
}

fn expect_done(outcome: UndoOutcome) -> String {
    match outcome {
        UndoOutcome::Done { label } => label,
        other => panic!("expected Done, got {other:?}"),
    }
}

fn summaries(test: &common::TestRepo, base: git2::Oid) -> Vec<String> {
    test.commits_from_head(base)
        .iter()
        .map(|oid| {
            let commit = test.repo.find_commit(*oid).unwrap();
            commit.summary().unwrap().unwrap_or("").to_string()
        })
        .collect()
}

fn undo_pin_count(test: &common::TestRepo) -> usize {
    test.repo
        .references_glob("refs/git-tailor/wt/main/undo/*")
        .unwrap()
        .count()
}

#[test]
fn undo_restores_history_and_redo_reapplies() {
    let test = common::TestRepo::new();
    let base = test.commit_file("a.txt", "a\n", "base");
    let c1 = test.commit_file("b.txt", "b\n", "add b");
    test.commit_file("c.txt", "c\n", "add c");

    let mut git_repo = test.git_repo();

    // Drop the middle commit (independent file — no conflict).
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(head_oid(&test)))
            .unwrap()
    );
    assert_eq!(test.commits_from_head(base).len(), 1);
    assert!(
        undo_pin_count(&test) >= 1,
        "tips should be pinned after a recorded op"
    );

    // Undo restores the dropped commit and its file.
    assert_eq!(expect_done(git_repo.undo().unwrap()), "Drop");
    assert_eq!(test.commits_from_head(base).len(), 2);
    assert_file_contents_at_head!(&test.repo, "b.txt", "b\n");

    // Redo drops it again.
    assert_eq!(expect_done(git_repo.redo().unwrap()), "Drop");
    assert_eq!(test.commits_from_head(base).len(), 1);
}

#[test]
fn multi_level_undo_redo() {
    let test = common::TestRepo::new();
    let base = test.commit_file("a.txt", "a\n", "base");
    let c1 = test.commit_file("b.txt", "b\n", "add b");
    let c2 = test.commit_file("c.txt", "c\n", "add c");

    let mut git_repo = test.git_repo();

    git_repo
        .reword_commit(
            &Oid::from(c2),
            "c reworded".into(),
            &Oid::from(head_oid(&test)),
        )
        .unwrap();
    git_repo
        .reword_commit(
            &Oid::from(c1),
            "b reworded".into(),
            &Oid::from(head_oid(&test)),
        )
        .unwrap();

    // Undo both rewords back to the original summaries.
    assert_eq!(expect_done(git_repo.undo().unwrap()), "Reword");
    assert_eq!(expect_done(git_repo.undo().unwrap()), "Reword");
    let msgs = summaries(&test, base);
    assert!(
        msgs.iter().any(|m| m == "add b") && msgs.iter().any(|m| m == "add c"),
        "expected original summaries, got {msgs:?}"
    );

    // Redo both.
    assert_eq!(expect_done(git_repo.redo().unwrap()), "Reword");
    assert_eq!(expect_done(git_repo.redo().unwrap()), "Reword");
    let msgs = summaries(&test, base);
    assert!(
        msgs.iter().any(|m| m == "b reworded") && msgs.iter().any(|m| m == "c reworded"),
        "expected reworded summaries, got {msgs:?}"
    );
}

#[test]
fn new_operation_clears_redo() {
    let test = common::TestRepo::new();
    let base = test.commit_file("a.txt", "a\n", "base");
    let c1 = test.commit_file("b.txt", "b\n", "add b");
    let c2 = test.commit_file("c.txt", "c\n", "add c");

    let mut git_repo = test.git_repo();

    git_repo
        .drop_commit(&Oid::from(c1), &Oid::from(head_oid(&test)))
        .unwrap();
    expect_done(git_repo.undo().unwrap()); // redo now holds the drop

    // A fresh operation must clear the redo stack.
    git_repo
        .drop_commit(&Oid::from(c2), &Oid::from(head_oid(&test)))
        .unwrap();
    assert!(
        matches!(git_repo.redo().unwrap(), UndoOutcome::Empty),
        "a new operation should clear redo"
    );
    let _ = base;
}

#[test]
fn external_history_change_invalidates_stack() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a\n", "base");
    let c1 = test.commit_file("b.txt", "b\n", "add b");
    test.commit_file("c.txt", "c\n", "add c");

    let mut git_repo = test.git_repo();
    git_repo
        .drop_commit(&Oid::from(c1), &Oid::from(head_oid(&test)))
        .unwrap();

    // Simulate the user committing outside git-tailor.
    test.commit_file("d.txt", "d\n", "external commit");

    assert!(matches!(git_repo.undo().unwrap(), UndoOutcome::Stale));
    // Stack discarded: a second undo finds nothing, and pins are gone.
    assert!(matches!(git_repo.undo().unwrap(), UndoOutcome::Empty));
    assert_eq!(
        undo_pin_count(&test),
        0,
        "stale invalidation should drop pins"
    );
}

#[test]
fn undo_persists_across_reopen() {
    let test = common::TestRepo::new();
    let base = test.commit_file("a.txt", "a\n", "base");
    let c1 = test.commit_file("b.txt", "b\n", "add b");
    test.commit_file("c.txt", "c\n", "add c");

    {
        let mut git_repo = test.git_repo();
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(head_oid(&test)))
            .unwrap();
    }

    // A brand-new handle (simulating a restart) can still undo.
    let mut git_repo = test.git_repo();
    assert_eq!(expect_done(git_repo.undo().unwrap()), "Drop");
    assert_eq!(test.commits_from_head(base).len(), 2);
}

#[test]
fn undo_refuses_when_working_tree_dirty() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a\n", "base");
    let c1 = test.commit_file("b.txt", "b\n", "add b");
    test.commit_file("c.txt", "c\n", "add c");

    let mut git_repo = test.git_repo();
    git_repo
        .drop_commit(&Oid::from(c1), &Oid::from(head_oid(&test)))
        .unwrap();

    // Unstaged modification to a tracked file.
    test.write_file("a.txt", "dirty\n");
    assert!(
        git_repo.undo().is_err(),
        "undo must refuse to discard a dirty working tree"
    );
}

#[test]
fn undo_and_redo_empty_with_no_history() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a\n", "base");

    let mut git_repo = test.git_repo();
    assert!(matches!(git_repo.undo().unwrap(), UndoOutcome::Empty));
    assert!(matches!(git_repo.redo().unwrap(), UndoOutcome::Empty));
}

#[test]
fn prune_clears_stale_undo_history_and_pins() {
    let test = common::TestRepo::new();
    let base = test.commit_file("a.txt", "a\n", "base");
    let c1 = test.commit_file("b.txt", "b\n", "add b");
    let mut git_repo = test.git_repo();

    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(head_oid(&test)))
            .unwrap()
    );
    assert!(undo_pin_count(&test) >= 1);
    let _ = base;

    // History changed outside git-tailor: HEAD no longer matches the recorded
    // post-operation tip, so the stack is stale.
    test.commit_file("d.txt", "d\n", "external commit");

    git_repo.prune_stale_journal().unwrap();

    // The stale history and its gc-pin refs are gone.
    assert_eq!(undo_pin_count(&test), 0);
    assert!(matches!(git_repo.undo().unwrap(), UndoOutcome::Empty));
}

/// Pruning defaulted an unreadable journal, so it reconciled the pins against an
/// empty document and deleted every one. For an interrupted fold those pins are
/// the only thing holding the tree with the user's uncommitted work, and this
/// runs at startup, before anything has told the user the journal is unreadable.
#[test]
fn prune_leaves_the_pins_alone_when_the_journal_cannot_be_read() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a\n", "base");
    let c1 = test.commit_file("b.txt", "b\n", "add b");
    let mut git_repo = test.git_repo();
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(head_oid(&test)))
            .unwrap()
    );
    let pins_before = undo_pin_count(&test);
    assert!(pins_before >= 1);

    let journal = test.repo.path().join("git-tailor").join("journal.json");
    std::fs::write(&journal, "{ this is not valid json").unwrap();

    assert!(git_repo.prune_stale_journal().is_err());

    assert_eq!(undo_pin_count(&test), pins_before);
}

#[test]
fn prune_keeps_valid_undo_history_and_pins() {
    let test = common::TestRepo::new();
    let base = test.commit_file("a.txt", "a\n", "base");
    let c1 = test.commit_file("b.txt", "b\n", "add b");
    let mut git_repo = test.git_repo();

    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(head_oid(&test)))
            .unwrap()
    );
    let pins_before = undo_pin_count(&test);
    assert!(pins_before >= 1);
    let _ = base;

    // HEAD is still where git-tailor left it, so the stack stays valid across a
    // restart-time prune — pins preserved and undo still works.
    git_repo.prune_stale_journal().unwrap();
    assert_eq!(undo_pin_count(&test), pins_before);
    assert!(matches!(git_repo.undo().unwrap(), UndoOutcome::Done { .. }));
}

#[test]
fn prune_drops_orphaned_orig_and_stray_pins_keeping_valid_history() {
    let test = common::TestRepo::new();
    let base = test.commit_file("a.txt", "a\n", "base");
    let c1 = test.commit_file("b.txt", "b\n", "add b");
    let mut git_repo = test.git_repo();
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(head_oid(&test)))
            .unwrap()
    );

    // Refs not justified by the journal: an `orig` pin with no paused operation,
    // and a stray undo pin no record names.
    test.repo
        .reference("refs/git-tailor/orig", base, true, "stray")
        .unwrap();
    test.repo
        .reference("refs/git-tailor/undo/999", base, true, "stray")
        .unwrap();

    git_repo.prune_stale_journal().unwrap();

    // Both orphans are gone…
    assert!(test.repo.find_reference("refs/git-tailor/orig").is_err());
    assert!(
        test.repo
            .find_reference("refs/git-tailor/undo/999")
            .is_err()
    );
    // …while the valid history (and its reconciled pins) survives.
    assert!(undo_pin_count(&test) >= 1);
    assert!(matches!(git_repo.undo().unwrap(), UndoOutcome::Done { .. }));
}

/// 3.1.0 numbered this working tree's pins. Each is replaced by one named after
/// what it holds, rather than dropped as a pin no record names.
#[test]
fn numbered_pins_from_an_older_version_are_renamed_not_lost() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a\n", "base");
    let c1 = test.commit_file("b.txt", "b\n", "add b");
    let mut git_repo = test.git_repo();
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(c1), &Oid::from(head_oid(&test)))
            .unwrap()
    );

    let pinned: Vec<git2::Oid> = test
        .repo
        .references_glob("refs/git-tailor/wt/main/undo/*")
        .unwrap()
        .map(|r| r.unwrap())
        .map(|mut r| {
            let target = r.target().unwrap();
            r.delete().unwrap();
            target
        })
        .collect();
    assert!(!pinned.is_empty());
    for (i, oid) in pinned.iter().enumerate() {
        test.repo
            .reference(
                &format!("refs/git-tailor/wt/main/undo/{i}"),
                *oid,
                false,
                "3.1.0",
            )
            .unwrap();
    }

    git_repo.prune_stale_journal().unwrap();

    for (i, oid) in pinned.iter().enumerate() {
        assert!(
            test.repo
                .find_reference(&format!("refs/git-tailor/wt/main/undo/{i}"))
                .is_err(),
            "the numbered pin {i} should be gone"
        );
        assert_eq!(
            test.repo
                .find_reference(&format!("refs/git-tailor/wt/main/undo/{oid}"))
                .unwrap()
                .target(),
            Some(*oid)
        );
    }
    assert!(matches!(git_repo.undo().unwrap(), UndoOutcome::Done { .. }));
}

/// Undo reintroduces the files a dropped commit added, so it can land on an
/// untracked file of the same name just as the drop itself could.
#[test]
fn undo_does_not_clobber_a_colliding_untracked_file() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "v1\n", "base");
    let added = test.commit_file("notes.txt", "from history\n", "add notes");
    let head = test.commit_file("c.txt", "v1\n", "later");

    let mut git_repo = test.git_repo();
    assert_rebase_complete!(
        git_repo
            .drop_commit(&Oid::from(added), &Oid::from(head))
            .unwrap()
    );

    // The user creates their own file at the path the drop freed up.
    test.write_file("notes.txt", "my local scratch\n");

    let outcome = git_repo.undo();
    let workdir = test.repo.workdir().unwrap().to_path_buf();
    assert_eq!(
        std::fs::read_to_string(workdir.join("notes.txt")).unwrap_or_default(),
        "my local scratch\n",
        "undo must not overwrite an untracked file (outcome: {outcome:?})"
    );
}

/// A dropped commit on `feature`, with `main` fast-forwarded to the result and
/// checked out. Both branches are then on the tip the undo history expects.
fn on_main_after_a_drop_on_feature() -> common::TestRepo {
    let test = common::TestRepo::new();
    let base = test.commit_file("a.txt", "a\n", "base");
    test.repo
        .branch("feature", &test.repo.find_commit(base).unwrap(), true)
        .unwrap();
    test.repo.set_head("refs/heads/feature").unwrap();
    test.commit_file("b.txt", "b\n", "keep");
    let dropped = test.commit_file("c.txt", "c\n", "drop me");
    assert_rebase_complete!(
        test.git_repo()
            .drop_commit(&Oid::from(dropped), &Oid::from(dropped))
            .unwrap()
    );
    switch_to_same_tip(&test, "refs/heads/main");
    test
}

/// Check out `branch` after moving it to the commit HEAD is on.
fn switch_to_same_tip(test: &common::TestRepo, branch: &str) {
    test.repo
        .reference(branch, head_oid(test), true, "fast-forward")
        .unwrap();
    test.repo.set_head(branch).unwrap();
}

#[test]
fn undo_leaves_another_branch_on_the_same_commit_alone() {
    let test = on_main_after_a_drop_on_feature();
    let tip = head_oid(&test);
    assert!(matches!(
        test.git_repo().undo().unwrap(),
        UndoOutcome::Stale
    ));
    assert_eq!(head_oid(&test), tip);
}

#[test]
fn redo_leaves_another_branch_on_the_same_commit_alone() {
    let test = on_main_after_a_drop_on_feature();
    test.repo.set_head("refs/heads/feature").unwrap();
    expect_done(test.git_repo().undo().unwrap());
    switch_to_same_tip(&test, "refs/heads/main");
    let tip = head_oid(&test);
    assert!(matches!(
        test.git_repo().redo().unwrap(),
        UndoOutcome::Stale
    ));
    assert_eq!(head_oid(&test), tip);
}

#[test]
fn prune_clears_undo_history_from_another_branch() {
    let test = on_main_after_a_drop_on_feature();
    let mut git_repo = test.git_repo();
    git_repo.prune_stale_journal().unwrap();
    assert!(!git_repo.has_journal_entries().unwrap());
    assert_eq!(undo_pin_count(&test), 0);
}

#[test]
fn undo_stops_where_the_history_of_another_branch_begins() {
    let test = on_main_after_a_drop_on_feature();
    let tip = Oid::from(head_oid(&test));
    let mut git_repo = test.git_repo();
    assert_rebase_complete!(git_repo.drop_commit(&tip, &tip).unwrap());
    expect_done(git_repo.undo().unwrap());
    assert!(matches!(git_repo.undo().unwrap(), UndoOutcome::Empty));
    assert_eq!(Oid::from(head_oid(&test)), tip);
}

/// Take the branch out of the journal, which 4.0.0 did not write.
fn forget_undo_branch(test: &common::TestRepo) {
    let path = test.repo.path().join("git-tailor/journal.json");
    let mut journal: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    journal.as_object_mut().unwrap().remove("undo_branch");
    std::fs::write(&path, journal.to_string()).unwrap();
}

#[test]
fn undo_history_that_does_not_name_its_branch_still_works() {
    let test = on_main_after_a_drop_on_feature();
    forget_undo_branch(&test);
    expect_done(test.git_repo().undo().unwrap());
}

/// Nothing says which branch the older entry belongs to, so it must not pass
/// for this one's.
#[test]
fn a_new_operation_does_not_adopt_history_that_names_no_branch() {
    let test = on_main_after_a_drop_on_feature();
    forget_undo_branch(&test);
    let tip = Oid::from(head_oid(&test));
    let mut git_repo = test.git_repo();
    assert_rebase_complete!(git_repo.drop_commit(&tip, &tip).unwrap());
    expect_done(git_repo.undo().unwrap());
    assert!(matches!(git_repo.undo().unwrap(), UndoOutcome::Empty));
}

#[test]
fn undo_survives_renaming_the_branch() {
    let test = on_main_after_a_drop_on_feature();
    test.repo.set_head("refs/heads/feature").unwrap();
    for (from, to) in [("feature", "renamed"), ("renamed", "again")] {
        test.repo
            .find_branch(from, git2::BranchType::Local)
            .unwrap()
            .rename(to, false)
            .unwrap();
    }
    let mut git_repo = test.git_repo();
    git_repo.prune_stale_journal().unwrap();
    expect_done(git_repo.undo().unwrap());
}

/// As after merging it, which must not look like `main` being its new name.
#[test]
fn undo_leaves_another_branch_alone_once_its_own_is_deleted() {
    let test = on_main_after_a_drop_on_feature();
    test.repo
        .find_branch("feature", git2::BranchType::Local)
        .unwrap()
        .delete()
        .unwrap();
    let tip = head_oid(&test);
    assert!(matches!(
        test.git_repo().undo().unwrap(),
        UndoOutcome::Stale
    ));
    assert_eq!(head_oid(&test), tip);
}

/// `older` was called `feature` before the branch the history belongs to was, and
/// is on the same commit now.
#[test]
fn undo_leaves_a_branch_that_had_the_name_before_alone() {
    let test = common::TestRepo::new();
    let base = test.commit_file("a.txt", "a\n", "base");
    let branch = |name: &str| {
        let base = test.repo.find_commit(base).unwrap();
        test.repo.branch(name, &base, true).unwrap()
    };
    branch("feature").rename("older", false).unwrap();
    branch("feature");
    test.repo.set_head("refs/heads/feature").unwrap();
    test.commit_file("b.txt", "b\n", "keep");
    let dropped = Oid::from(test.commit_file("c.txt", "c\n", "drop me"));
    assert_rebase_complete!(test.git_repo().drop_commit(&dropped, &dropped).unwrap());
    switch_to_same_tip(&test, "refs/heads/older");
    let tip = head_oid(&test);

    assert!(matches!(
        test.git_repo().undo().unwrap(),
        UndoOutcome::Stale
    ));
    assert_eq!(head_oid(&test), tip);
}

/// The first undo moves the branch off the commit it was renamed on.
#[test]
fn undo_goes_on_after_the_first_on_a_renamed_branch() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a\n", "base");
    let kept = Oid::from(test.commit_file("b.txt", "b\n", "dropped last"));
    let head = Oid::from(test.commit_file("c.txt", "c\n", "dropped first"));
    for dropped in [&head, &kept] {
        assert_rebase_complete!(test.git_repo().drop_commit(dropped, dropped).unwrap());
    }
    test.repo
        .find_branch("main", git2::BranchType::Local)
        .unwrap()
        .rename("renamed", false)
        .unwrap();

    expect_done(test.git_repo().undo().unwrap());
    expect_done(test.git_repo().undo().unwrap());
    assert_eq!(test.git_repo().head_oid().unwrap(), head);
}
