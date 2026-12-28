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

//! What the journal records and pins for a fold, when that record is out of
//! date, and undo and redo.

use super::{mixed_state, stash_count, workdir};
use crate::common;
use crate::common::prelude::*;
use git_tailor::repo::{UndoOutcome, WorktreeSource};

/// The snapshot names the commit the branch was left on, which is what tells a
/// later run whether the record still describes the repository or something that
/// has long moved on.
#[test]
fn the_snapshot_names_the_commit_the_branch_was_left_on() {
    let test = mixed_state();
    let mut git_repo = test.git_repo();
    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Unstaged)
        .unwrap()
        .unwrap();

    assert_eq!(started.temp_oid, git_repo.head_oid().unwrap());

    // Once the branch moves elsewhere the record no longer matches it.
    git_repo.restore_lifted_row(&started).unwrap();
    assert_ne!(started.temp_oid, git_repo.head_oid().unwrap());
}

/// A crash between the temp commit and the squash must be recoverable, so the
/// snapshot is journalled write-ahead.
#[test]
fn beginning_records_the_snapshot_in_the_journal() {
    let test = mixed_state();
    let mut git_repo = test.git_repo();
    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .unwrap();

    // A fresh handle (simulating a restart) sees the paused operation.
    let mut reopened = test.git_repo();
    match reopened.read_journal().unwrap() {
        git_tailor::repo::JournalStatus::Recovered(record) => match *record {
            git_tailor::repo::InProgress::WorktreeSquash(snapshot) => {
                assert_eq!(snapshot, started)
            }
            other => panic!("expected a worktree-source record, got {other:?}"),
        },
        other => panic!("expected Recovered, got {other:?}"),
    }
}

/// The guard on uncommitted changes is switched off for the row's own changes
/// only while the fold that recorded them is actually running. A record left
/// behind by a fold that failed part-way describes the same working tree, and
/// must not go on excusing it for every later operation in the session.
#[test]
fn a_stranded_record_stops_excusing_a_dirty_working_tree() {
    let test = common::TestRepo::new();
    let first = test.commit_file("a.txt", "a1\n", "base");
    let second = test.commit_file("c.txt", "c1\n", "second");
    test.write_file("a.txt", "a2\n");
    test.stage_file("a.txt");
    test.write_file("b.txt", "b1\n");
    test.stage_file("b.txt");
    test.write_file("b.txt", "b2\n");
    let mut git_repo = test.git_repo();
    let lifted = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .unwrap();

    // The fold got as far as moving the branch and then failed before settling:
    // the record is still in the journal, and the working tree still looks
    // exactly like the one it recorded.
    test.repo
        .reference(
            "refs/heads/main",
            git2::Oid::from(&lifted.tip_before),
            true,
            "test: a fold that failed part-way",
        )
        .unwrap();

    let err = git_repo
        .drop_commit(&Oid::from(second), &Oid::from(lifted.tip_before.long()))
        .expect_err("a stranded record must not wave a later operation through");
    assert!(
        format!("{err:#}").contains("staged or unstaged changes"),
        "got {err:#}"
    );
    let _ = first;
}

/// A record whose branch has moved on is discarded, and the working tree it
/// named goes with it — so keep that tree under a ref first. The changes are
/// not on disk at that point: the fold had not put them back yet.
#[test]
fn a_discarded_record_keeps_the_working_tree_it_recorded() {
    let test = common::TestRepo::new();
    test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "base");
    test.write_file("a.txt", "a2\n");
    test.stage_file("a.txt");
    // The unstaged edit is the one at risk: the fold lifts the staged row, and
    // this is what a discarded record would take with it.
    test.write_file("b.txt", "b2\n");
    let mut git_repo = test.git_repo();
    let lifted = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .unwrap();

    let kept = git_repo
        .rescue_lifted_row(&lifted)
        .unwrap()
        .expect("the recorded tree holds an unstaged edit HEAD does not");

    let reference = test.repo.find_reference(&kept).unwrap();
    assert_eq!(
        reference.target().unwrap(),
        git2::Oid::from(&lifted.worktree_tree),
        "the ref must resolve to the tree the record named"
    );
    let tree = test.repo.find_tree(reference.target().unwrap()).unwrap();
    let entry = tree.get_path(std::path::Path::new("b.txt")).unwrap();
    let blob = test.repo.find_blob(entry.id()).unwrap();
    assert_eq!(
        std::str::from_utf8(blob.content()).unwrap(),
        "b2\n",
        "and hold the edit that was about to be discarded"
    );

    // The rescue dropped the stash, so unwinding falls back to the recorded
    // trees — which hold the same state, so the row still comes back.
    git_repo.restore_lifted_row(&lifted).unwrap();
    assert_eq!(workdir(&test, "b.txt"), "b2\n");
}

/// A carry-back that fails leaves a rewrite that has already landed. Reporting
/// it as a plain failure loses it: no undo entry is recorded, and the caller
/// does not reload, so the commit list still shows history the branch has moved
/// off.
#[test]
fn a_failed_carry_back_still_records_the_rewrite_it_landed() {
    let test = common::TestRepo::new();
    let base = test.commit_file("a.txt", "a1\n", "base");
    let target = test.commit_file("t.txt", "t1\n", "target commit");
    test.write_file("t.txt", "FOLDED\n");
    test.stage_file("t.txt");
    test.write_file("a.txt", "UNSTAGED\n");

    let mut git_repo = test.git_repo();
    let lifted = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .expect("the staged row has changes");
    let tip_before = lifted.tip_before.clone();

    // The stash goes out from under the fold — another terminal, or a linked
    // worktree clearing it.
    let mut other = git2::Repository::open(test.repo.workdir().unwrap()).unwrap();
    let mut found = None;
    other
        .stash_foreach(|i, _, _| {
            found = Some(i);
            false
        })
        .unwrap();
    other.stash_drop(found.unwrap()).unwrap();

    let err = git_repo
        .squash_commits(
            &lifted.temp_oid,
            &Oid::from(target),
            "target commit".into(),
            &lifted.temp_oid,
        )
        .expect_err("the carry-back cannot find its stash");
    assert!(
        format!("{err:#}").contains("rewrite landed"),
        "the failure must say the rewrite stands, got: {err:#}"
    );

    // And it must be undoable, since it really did happen.
    assert!(matches!(git_repo.undo().unwrap(), UndoOutcome::Done { .. }));
    assert_eq!(git_repo.head_oid().unwrap(), tip_before);
    let _ = base;
}

/// Nothing to keep when the record's working tree is what HEAD already holds:
/// a ref there would be noise, and the message that names one would be a lie.
#[test]
fn a_record_with_nothing_uncommitted_is_not_kept() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a1\n", "base");
    test.write_file("a.txt", "a2\n");
    test.stage_file("a.txt");
    let mut git_repo = test.git_repo();
    let lifted = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .unwrap();
    // The lift left the branch on the temporary commit, whose tree is the whole
    // working tree — nothing is uncommitted any more.
    assert!(git_repo.rescue_lifted_row(&lifted).unwrap().is_none());

    git_repo.restore_lifted_row(&lifted).unwrap();
}

/// A snapshot that is no longer the operation in hand must not be applied to
/// whatever operation *is*.
///
/// Completing an operation consults the recorded snapshot, because that is how a
/// fold resumed after a conflict finishes. A record stranded by something else
/// would otherwise be restored over an unrelated operation's result, and
/// recorded as that operation's undo entry.
#[test]
fn a_stale_snapshot_is_not_applied_to_another_operation() {
    let test = common::TestRepo::new();
    let base = test.commit_file("keep.txt", "keep\n", "base");
    let victim = test.commit_file("victim.txt", "v\n", "victim");
    test.commit_file("top.txt", "t\n", "top");
    test.write_file("keep.txt", "staged\n");
    test.stage_file("keep.txt");
    let mut git_repo = test.git_repo();

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .unwrap();

    // Strand the record: the branch goes back but nothing clears it, as a failed
    // unwind or a failed recovery would leave things.
    let tip_before = git2::Oid::from(&started.tip_before);
    test.repo
        .reference("refs/heads/main", tip_before, true, "strand")
        .unwrap();
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.force();
    test.repo
        .checkout_tree(
            &test.repo.find_commit(tip_before).unwrap().into_object(),
            Some(&mut checkout),
        )
        .unwrap();
    test.repo
        .index()
        .unwrap()
        .read_tree(&test.repo.find_commit(tip_before).unwrap().tree().unwrap())
        .unwrap();

    let head = git_repo.head_oid().unwrap();
    assert_rebase_complete!(git_repo.drop_commit(&Oid::from(victim), &head).unwrap());

    assert_history!(&test, base, &["top"]);
    assert_eq!(
        workdir(&test, "keep.txt"),
        "keep\n",
        "the stale snapshot's working tree must not be restored over the drop"
    );
    assert_eq!(
        undo_kinds(&test),
        ["RefMove"],
        "the drop must record its own undo entry, not a fold's"
    );
}

/// Discarding a journal must discard the snapshot with it.
///
/// A snapshot left behind is not inert: it tells every later operation that the
/// dirty working tree is accounted for, so the guard that protects uncommitted
/// changes stops firing — and the next startup would "recover" it by resetting
/// the branch and working tree to a state that has nothing to do with the
/// repository any more.
#[test]
fn discarding_the_journal_discards_the_snapshot() {
    let test = common::TestRepo::new();
    let base = test.commit_file("base.txt", "base\n", "base");
    test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "second");
    test.write_file("a.txt", "a2\n");
    test.stage_file("a.txt");
    test.write_file("b.txt", "b2\n");
    let mut git_repo = test.git_repo();
    common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .unwrap();

    git_repo.clear_journal().unwrap();

    assert!(
        matches!(
            git_repo.read_journal().unwrap(),
            git_tailor::repo::JournalStatus::None
        ),
        "a cleared journal must not still offer the snapshot for recovery"
    );

    // Clearing the journal leaves the parked record alone, so what the lift set
    // aside is still recorded. The tree is clean, but the branch still holds
    // the temporary commit, which nothing owns any more, so a rewrite over it
    // is refused.
    assert_eq!(
        stash_count(test.repo.path()),
        1,
        "clearing the journal must not discard the parked work"
    );
    let head = git_repo.head_oid().unwrap();
    let victim = git_repo.list_commits(&head, &Oid::from(base)).unwrap()[1]
        .oid
        .expect_real_oid();
    let err = git_repo
        .drop_commit(&victim, &head)
        .expect_err("the temporary commit is left over");
    assert!(
        format!("{err:#}").contains("interrupted working-tree squash"),
        "{err:#}"
    );
    assert_eq!(
        stash_count(test.repo.path()),
        1,
        "and the refusal must not have consumed it either"
    );
}

/// A stale snapshot from some earlier run must not disable the guard either.
/// The snapshot only makes the dirty tree safe while it still describes it.
#[test]
fn a_snapshot_that_no_longer_matches_the_working_tree_does_not_disable_the_guard() {
    let test = common::TestRepo::new();
    let base = test.commit_file("base.txt", "base\n", "base");
    test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "second");
    test.write_file("a.txt", "a2\n");
    test.stage_file("a.txt");
    test.write_file("b.txt", "b2\n");
    let mut git_repo = test.git_repo();
    common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .unwrap();

    // The user carries on working, so the recorded working tree is history.
    test.write_file("b.txt", "b3\n");

    let head = git_repo.head_oid().unwrap();
    let victim = git_repo.list_commits(&head, &Oid::from(base)).unwrap()[0]
        .oid
        .expect_real_oid();
    let err = git_repo
        .drop_commit(&victim, &head)
        .expect_err("a working tree the snapshot no longer covers must refuse a rewrite");
    assert!(
        format!("{err:#}").contains("staged or unstaged changes"),
        "got: {err:#}"
    );
}

/// Pruning must leave a fold in flight alone. Its temporary commit puts the
/// branch somewhere the undo stack does not expect, which is not the same thing
/// as history having been changed behind git-tailor's back.
#[test]
fn pruning_keeps_the_undo_history_of_a_fold_in_flight() {
    let test = common::TestRepo::new();
    test.commit_file("base.txt", "base\n", "base");
    let second = test.commit_file("a.txt", "a1\n", "second");
    test.commit_file("b.txt", "b1\n", "third");
    let mut git_repo = test.git_repo();

    // An earlier, completed operation to have some history worth keeping.
    let head = git_repo.head_oid().unwrap();
    git_repo
        .reword_commit(&Oid::from(second), "second reworded".into(), &head)
        .unwrap();
    assert!(matches!(
        git_repo.read_journal().unwrap(),
        git_tailor::repo::JournalStatus::None
    ));

    test.write_file("a.txt", "a2\n");
    test.stage_file("a.txt");
    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .unwrap();

    git_repo.prune_stale_journal().unwrap();

    assert_eq!(
        undo_labels(&test),
        ["Reword"],
        "the undo stack must survive"
    );
    git_repo.restore_lifted_row(&started).unwrap();
    assert_eq!(undo_labels(&test), ["Reword"]);
}

/// Aborting a conflict consults the recorded snapshot, because a fold that
/// conflicted has a temporary commit below the conflict that the generic reset
/// knows nothing about. A record stranded by something else describes a
/// repository that has moved on, and rewinding to it would take an unrelated
/// operation's history — and the user's work — with it.
#[test]
fn a_stale_snapshot_is_not_applied_to_another_abort() {
    let test = common::TestRepo::new();
    let base = test.commit_files(&[("a.txt", "base\n"), ("keep.txt", "keep\n")], "base");
    test.write_file("keep.txt", "staged\n");
    test.stage_file("keep.txt");
    let mut git_repo = test.git_repo();

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .unwrap();
    assert_eq!(started.tip_before, Oid::from(base));

    // Strand the record at `base`: the branch goes back but nothing clears it,
    // as a failed unwind or a failed recovery would leave things.
    test.repo
        .reference("refs/heads/main", base, true, "strand")
        .unwrap();
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.force();
    test.repo
        .checkout_tree(
            &test.repo.find_commit(base).unwrap().into_object(),
            Some(&mut checkout),
        )
        .unwrap();
    test.repo
        .index()
        .unwrap()
        .read_tree(&test.repo.find_commit(base).unwrap().tree().unwrap())
        .unwrap();

    // History moves on, well past where the stranded record thinks the branch is.
    let to_drop = test.commit_file("a.txt", "base\ndropped\n", "add dropped line");
    let head = test.commit_file("a.txt", "base\ndropped\nhead\n", "add head line");

    let state = expect_rebase_conflict!(
        git_repo
            .drop_commit(&Oid::from(to_drop), &Oid::from(head))
            .unwrap()
    );
    git_repo.rebase_abort(&state).unwrap();

    assert_eq!(
        git_repo.head_oid().unwrap(),
        Oid::from(head),
        "the abort must restore the aborted operation's own tip, not the stale snapshot's"
    );
    assert_history!(&test, base, &["add dropped line", "add head line"]);
    assert_eq!(workdir(&test, "a.txt"), "base\ndropped\nhead\n");
    assert_eq!(workdir(&test, "keep.txt"), "keep\n");
}

/// Everything the snapshot names is a loose object no ref reaches, so a `git gc`
/// between the lift and the fold finishing would take the operation with it.
#[test]
fn a_fold_in_flight_pins_everything_its_snapshot_names() {
    let test = mixed_state();
    let mut git_repo = test.git_repo();

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .unwrap();

    let pins: Vec<git2::Oid> = test
        .repo
        .references_glob("refs/git-tailor/wt/main/undo/*")
        .unwrap()
        .filter_map(|r| r.ok())
        .filter_map(|r| r.target())
        .collect();
    for (name, oid) in [
        ("tip_before", &started.tip_before),
        ("index_tree_before", &started.index_tree_before),
        ("worktree_tree", &started.worktree_tree),
        ("temp_oid", &started.temp_oid),
    ] {
        assert!(
            pins.contains(&git2::Oid::from(oid)),
            "{name} must be pinned against gc"
        );
    }
}

/// The pins are the only thing keeping the working tree a fold lifts out of
/// `git gc`'s reach, so a fold that cannot pin it must not start.
#[test]
fn a_fold_that_cannot_pin_its_snapshot_does_not_start() {
    let test = mixed_state();
    let tip = test.repo.head().unwrap().target().unwrap();
    // A ref where the pins' directory has to go: nothing can be created under it.
    test.repo
        .reference("refs/git-tailor/wt/main/undo", tip, true, "blocker")
        .unwrap();
    let mut git_repo = test.git_repo();

    let result = common::lift_at_head(&mut git_repo, WorktreeSource::Staged);

    assert!(result.is_err(), "the fold started with nothing pinning it");
    assert_eq!(test.repo.head().unwrap().target().unwrap(), tip);
    assert!(matches!(
        test.git_repo().read_journal().unwrap(),
        git_tailor::repo::JournalStatus::None
    ));
}

/// A completed fold pins what its undo entry needs, including the index trees —
/// neither of which any ref reaches once the branch has moved on.
#[test]
fn a_completed_fold_pins_what_its_undo_needs() {
    let test = mixed_state();
    let mut git_repo = test.git_repo();
    let target = test.repo.head().unwrap().target().unwrap();
    let tip_before = git_repo.head_oid().unwrap();
    let index_before = staged_tree(&test);

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .unwrap();
    assert_rebase_complete!(
        git_repo
            .squash_commits(
                &started.temp_oid,
                &Oid::from(target),
                "second".into(),
                &started.temp_oid,
            )
            .unwrap()
    );

    let pins: Vec<git2::Oid> = test
        .repo
        .references_glob("refs/git-tailor/wt/main/undo/*")
        .unwrap()
        .filter_map(|r| r.ok())
        .filter_map(|r| r.target())
        .collect();
    assert!(
        pins.contains(&git2::Oid::from(&tip_before)),
        "the tip the undo goes back to must be pinned"
    );
    assert!(
        pins.contains(&index_before),
        "and the index tree it restores"
    );
}

/// Redo, like undo, refuses once the index has moved on rather than forcing the
/// recorded state over whatever the user staged since.
#[test]
fn redo_refuses_once_the_index_has_moved_on() {
    let test = mixed_state();
    let mut git_repo = test.git_repo();
    let target = test.repo.head().unwrap().target().unwrap();

    let started = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .unwrap();
    assert_rebase_complete!(
        git_repo
            .squash_commits(
                &started.temp_oid,
                &Oid::from(target),
                "second".into(),
                &started.temp_oid,
            )
            .unwrap()
    );
    assert!(matches!(
        git_repo.undo().unwrap(),
        git_tailor::repo::UndoOutcome::Done { .. }
    ));

    // Stage something else, so the index no longer matches what redo expects.
    test.write_file("b.txt", "b3\n");
    test.stage_file("b.txt");
    let head_before = git_repo.head_oid().unwrap();

    assert!(matches!(
        git_repo.redo().unwrap(),
        git_tailor::repo::UndoOutcome::Stale
    ));
    assert_eq!(git_repo.head_oid().unwrap(), head_before);
}

/// The record kinds on the recorded undo stack, oldest first.
fn undo_kinds(test: &common::TestRepo) -> Vec<String> {
    journal_doc(test)["undo"]
        .as_array()
        .map(|records| {
            records
                .iter()
                .map(|r| r["kind"].as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// The parsed journal document, or null when there is none.
fn journal_doc(test: &common::TestRepo) -> serde_json::Value {
    let path = test.repo.path().join("git-tailor").join("journal.json");
    match std::fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap(),
        Err(_) => serde_json::Value::Null,
    }
}

/// The labels on the recorded undo stack, oldest first.
fn undo_labels(test: &common::TestRepo) -> Vec<String> {
    journal_doc(test)["undo"]
        .as_array()
        .map(|records| {
            records
                .iter()
                .map(|r| r["label"].as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// The index tree currently staged.
fn staged_tree(test: &common::TestRepo) -> git2::Oid {
    let mut index = test.repo.index().unwrap();
    index.read(true).unwrap();
    index.write_tree().unwrap()
}
