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

//! How the row a fold sets aside and the auto-stash stay out of each
//! other's way.

use super::{mixed_state, stash_count, workdir};
use crate::common;
use crate::common::prelude::*;
use git_tailor::repo::{AutostashRestore, WorktreeSource};

/// Abandoning a fold must take its stash with it: `discard_in_flight` spares
/// the auto-stash record, and startup would reapply it onto a branch that has
/// moved away from the temporary commit it was based on.
#[test]
fn abandoning_a_stale_fold_takes_its_stash_with_it() {
    let test = common::TestRepo::new();
    test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "base");
    test.write_file("a.txt", "a2\n");
    test.stage_file("a.txt");
    // The unstaged edit is what the lift sets aside, and so what the stash holds.
    test.write_file("b.txt", "b2\n");

    let mut git_repo = test.git_repo();
    let lifted = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .unwrap();
    assert_eq!(
        stash_count(test.repo.path()),
        1,
        "the lift must have set the unstaged edit aside"
    );

    // History moves on outside git-tailor, which is what makes the record stale
    // and the rewind unsafe.
    test.commit_file("c.txt", "c\n", "later work");

    let kept = git_repo
        .rescue_lifted_row(&lifted)
        .unwrap()
        .expect("the recorded tree holds work HEAD does not");
    git_repo.clear_journal().unwrap();

    // The kept tree carries both rows, so nothing needs the stash any more.
    let reference = test.repo.find_reference(&kept).unwrap();
    let tree = test.repo.find_tree(reference.target().unwrap()).unwrap();
    for (path, content) in [("a.txt", "a2\n"), ("b.txt", "b2\n")] {
        let entry = tree.get_path(std::path::Path::new(path)).unwrap();
        let blob = test.repo.find_blob(entry.id()).unwrap();
        assert_eq!(
            std::str::from_utf8(blob.content()).unwrap(),
            content,
            "the kept tree must hold {path}"
        );
    }

    assert_eq!(
        stash_count(test.repo.path()),
        0,
        "the abandoned fold's stash must not be left for startup to reapply"
    );
}

/// The ordinary case, with a row of its own to park; the variant below parks
/// nothing. A policy rather than a slot conflict — see
/// `Git2Repo::refuse_if_work_set_aside` for what the two together cost.
#[test]
fn a_fold_is_refused_while_an_autostash_is_out() {
    let test = common::TestRepo::new();
    test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "base");

    test.write_file("a.txt", "AUTOSTASHED\n");
    test.stage_file("a.txt");
    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();
    assert_eq!(stash_count(test.repo.path()), 1);

    // The user carries on and folds a row while that record is still live.
    test.write_file("b.txt", "STAGED\n");
    test.stage_file("b.txt");
    test.write_file("a.txt", "UNSTAGED\n");

    let err = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .expect_err("a fold must not park over work already set aside");
    assert!(
        format!("{err:#}").contains("set aside"),
        "the refusal must say what is in the way, got: {err:#}"
    );
    assert_eq!(
        stash_count(test.repo.path()),
        1,
        "and must not have taken a second stash"
    );
}

/// The same refusal when the fold parks nothing — the case that slipped past a
/// check living in the parking step.
#[test]
fn a_fold_is_refused_while_an_autostash_is_out_even_parking_nothing() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a1\n", "base");
    test.commit_file("t.txt", "t1\n", "target commit");

    test.write_file("a.txt", "AUTOSTASHED\n");
    test.stage_file("a.txt");
    let mut git_repo = test.git_repo();
    git_repo.set_autostash(true);
    git_repo.autostash_save().unwrap();

    // Only the staged row is dirty, so the lift would park nothing of its own.
    test.write_file("t.txt", "FOLDED\n");
    test.stage_file("t.txt");

    let err = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .expect_err("a fold must not start while an auto-stash is out");
    assert!(
        format!("{err:#}").contains("set aside"),
        "the refusal must say what is in the way, got: {err:#}"
    );
    assert_eq!(
        stash_count(test.repo.path()),
        1,
        "and must not have taken a stash of its own"
    );
}

/// Refused, not silently skipped: skipping runs the operation against a tree it
/// believes was put away, and taking one would record the fold's temporary
/// commit as the tip to rewind to.
#[test]
fn an_autostash_is_refused_while_a_folds_row_is_parked() {
    let test = mixed_state();
    let mut git_repo = test.git_repo();

    common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .expect("the staged row has changes");
    assert_eq!(
        stash_count(test.repo.path()),
        1,
        "the fold parked the unstaged row"
    );

    // Uncommitted work that arrives after the fold parked its row, with
    // auto-stash asked for.
    test.write_file("b.txt", "LATER\n");
    test.stage_file("b.txt");
    git_repo.set_autostash(true);

    let err = git_repo
        .autostash_save()
        .expect_err("an auto-stash must not be taken on top of a fold in flight");
    assert!(
        format!("{err:#}").contains("working-tree squash"),
        "the refusal must say what is in the way, got: {err:#}"
    );
    assert_eq!(
        stash_count(test.repo.path()),
        1,
        "and must not have taken a second stash"
    );
    assert_eq!(
        workdir(&test, "b.txt"),
        "LATER\n",
        "nor moved the work it refused to stash"
    );
}

/// Startup reapplies a leftover auto-stash — work parked by an operation that
/// finished without putting it back. A fold's leftover is not that, and must be
/// left for the fold to settle.
///
/// Holds structurally now that the slots are separate, and fails the moment
/// anything reaches the parked row through the auto-stash accessor.
#[test]
fn the_leftover_autostash_restore_leaves_a_folds_work_alone() {
    let test = common::TestRepo::new();
    test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "base");
    test.write_file("a.txt", "STAGED\n");
    test.stage_file("a.txt");
    test.write_file("b.txt", "UNSTAGED\n");

    let mut git_repo = test.git_repo();
    let lifted = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .expect("the staged row has changes");
    assert_eq!(
        stash_count(test.repo.path()),
        1,
        "the fold parked the unstaged row"
    );

    // What startup runs once it has dealt with (or discarded) the journal.
    let restored = git_repo.autostash_restore().unwrap();

    assert!(
        matches!(restored, AutostashRestore::Done),
        "a fold's leftover is not a leftover auto-stash, got {restored:?}"
    );
    assert_eq!(
        stash_count(test.repo.path()),
        1,
        "and must still be parked for the fold to settle"
    );
    assert_eq!(
        workdir(&test, "b.txt"),
        "b1\n",
        "nothing should have been put back into the working tree"
    );

    // The fold can still finish normally afterwards.
    git_repo.restore_lifted_row(&lifted).unwrap();
    assert_eq!(workdir(&test, "b.txt"), "UNSTAGED\n");
    assert_eq!(stash_count(test.repo.path()), 0);
}

/// The dialog resets to the auto-stash record's `pre_op_tip`. A fold's row is in
/// its own slot, so there is nothing here for it to see or reset to.
#[test]
fn the_stash_abort_leaves_work_a_fold_parked_alone() {
    let test = common::TestRepo::new();
    test.commit_files(&[("a.txt", "a1\n"), ("b.txt", "b1\n")], "base");
    test.write_file("a.txt", "STAGED\n");
    test.stage_file("a.txt");
    test.write_file("b.txt", "UNSTAGED\n");

    let mut git_repo = test.git_repo();
    let lifted = common::lift_at_head(&mut git_repo, WorktreeSource::Staged)
        .unwrap()
        .expect("the staged row has changes");
    let on_temp = git_repo.head_oid().unwrap();
    assert_eq!(on_temp, lifted.temp_oid);

    let result = git_repo.autostash_conflict_abort();

    assert!(
        result.is_ok(),
        "nothing of the dialog's to abort: {result:?}"
    );
    assert_eq!(
        git_repo.head_oid().unwrap(),
        on_temp,
        "and must not have reset anything"
    );
    assert_eq!(stash_count(test.repo.path()), 1, "nor dropped the row");
}
