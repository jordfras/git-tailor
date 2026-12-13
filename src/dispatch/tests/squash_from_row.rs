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

//! Squashing from a working-tree row. The handler itself needs a live terminal
//! for the editor step, so these cover the parts of it that decide anything:
//! how a source is prepared, how it is put back when the squash gives up, and
//! what the two messages say.

use super::*;

use crate::dispatch::rewrite::{prepare_source, squash_editor_seed, squash_success_message};
use crate::mock_repo::{LiftOutcome, SquashProbe, mock_temp_oid};
use git_tailor::app::{SquashMode, SquashSource};
use git_tailor::repo::WorktreeSource;

/// A commit source goes through the ordinary auto-stash.
#[test]
fn a_commit_source_is_prepared_behind_the_autostash() {
    let mut repo = MockRepo::default();
    let mut app = AppState::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();

    let prepared = prepare_source(&mut repo, &mut app, &commit_source(), &target(), "Squash")
        .unwrap()
        .expect("a commit source prepares");

    assert_eq!(repo.autostash_save_calls.get(), 1);
    assert_eq!(prepared.source_oid(), &Oid::from("b".repeat(40)));
    prepared.discard();
}

/// A working-tree row takes no auto-stash: the lift records the pre-operation
/// state exactly, which is the whole reason the fold works without one.
#[test]
fn a_worktree_row_is_prepared_without_the_autostash() {
    let mut repo = MockRepo {
        lift: LiftOutcome::Lifted,
        ..Default::default()
    };
    let mut app = AppState::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();

    let prepared = prepare_source(&mut repo, &mut app, &worktree_source(), &target(), "Squash")
        .unwrap()
        .expect("a lifted row prepares");

    assert_eq!(
        repo.autostash_save_calls.get(),
        0,
        "the lift replaces the stash, it does not join it"
    );
    assert_eq!(prepared.source_oid(), &mock_temp_oid());
    assert_eq!(
        prepared.head_oid(),
        &mock_temp_oid(),
        "the temporary commit is both the source and the tip to fold from"
    );
    prepared.discard();
}

/// An empty row is reported in the operation's own words, not as a failure.
#[test]
fn an_empty_worktree_row_says_there_is_nothing_to_fold() {
    for (label, expected) in [
        ("Squash", "Nothing to squash"),
        ("Fixup", "Nothing to fixup"),
    ] {
        let mut repo = MockRepo::default();
        let mut app = AppState::default();
        app.list.tip = Oid::from("a".repeat(40));
        app.list.branch = "refs/heads/main".to_string();

        let prepared =
            prepare_source(&mut repo, &mut app, &worktree_source(), &target(), label).unwrap();

        assert!(prepared.is_none());
        assert_eq!(app.status.message.as_deref(), Some(expected));
        assert!(app.status.is_error());
    }
}

/// A lift that fails keeps the underlying cause, which is the half that says
/// what actually went wrong.
#[test]
fn a_failed_lift_reports_the_underlying_cause() {
    let mut repo = MockRepo {
        lift: LiftOutcome::Error,
        ..Default::default()
    };
    let mut app = AppState::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();

    assert!(
        prepare_source(&mut repo, &mut app, &worktree_source(), &target(), "Squash")
            .unwrap()
            .is_none()
    );
    let message = app.status.message.unwrap();
    assert!(message.starts_with("Squash failed:"), "got {message:?}");
    assert!(
        message.contains("the index has conflicts"),
        "got {message:?}"
    );
}

/// The tripwire itself: a way out of a squash that names no ending is caught
/// where it is written, rather than by a user finding a temporary commit on
/// their branch.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "dropped without an ending")]
fn a_prepared_source_that_names_no_ending_trips() {
    let mut repo = MockRepo {
        lift: LiftOutcome::Lifted,
        ..Default::default()
    };
    let mut app = AppState::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();

    let _prepared = prepare_source(&mut repo, &mut app, &worktree_source(), &target(), "Squash")
        .unwrap()
        .unwrap();
}

/// Giving up on a lifted row unwinds the temporary commit rather than the
/// stash that was never taken.
#[test]
fn abandoning_a_lifted_row_unwinds_the_temporary_commit() {
    let mut repo = MockRepo {
        lift: LiftOutcome::Lifted,
        ..Default::default()
    };
    let mut app = AppState::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();
    let prepared = prepare_source(&mut repo, &mut app, &worktree_source(), &target(), "Squash")
        .unwrap()
        .unwrap();

    let action = prepared.unwind(
        &mut repo,
        &mut app,
        "Squash failed: nope".to_string(),
        LoopAction::Continue,
    );

    assert!(matches!(action, LoopAction::Continue));
    assert_eq!(repo.restore_lifted_calls.get(), 1);
    assert_eq!(app.status.message.as_deref(), Some("Squash failed: nope"));
}

/// An unwind that itself fails leaves the row's changes in a commit on the
/// branch. Say so, and reload — otherwise the commit is there and invisible.
#[test]
fn a_failed_unwind_names_the_temporary_commit_and_reloads() {
    let mut repo = MockRepo {
        lift: LiftOutcome::Lifted,
        restore_lifted_ok: false,
        ..Default::default()
    };
    let mut app = AppState::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();
    let prepared = prepare_source(&mut repo, &mut app, &worktree_source(), &target(), "Squash")
        .unwrap()
        .unwrap();

    let action = prepared.unwind(
        &mut repo,
        &mut app,
        "Squash failed: nope".to_string(),
        LoopAction::Continue,
    );

    assert!(
        matches!(action, LoopAction::Reload),
        "the branch has a commit on it the list does not show"
    );
    let message = app.status.message.unwrap();
    assert!(
        message.contains("your changes are in a temporary commit on the branch"),
        "got {message:?}"
    );
    assert!(message.contains("ref is locked"), "got {message:?}");
}

/// Abandoning a commit source puts the auto-stash back instead.
#[test]
fn abandoning_a_commit_source_restores_the_autostash() {
    let mut repo = MockRepo::default();
    let mut app = AppState::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();
    let prepared = prepare_source(&mut repo, &mut app, &commit_source(), &target(), "Squash")
        .unwrap()
        .unwrap();

    let action = prepared.unwind(
        &mut repo,
        &mut app,
        "Squash failed: nope".to_string(),
        LoopAction::Proceed,
    );

    assert!(matches!(action, LoopAction::Proceed));
    assert_eq!(
        repo.restore_lifted_calls.get(),
        0,
        "there is no temporary commit to unwind"
    );
}

/// Abandoning a commit source whose auto-stash will not come back says so, and
/// where the changes are.
#[test]
fn abandoning_a_commit_source_reports_an_autostash_it_cannot_restore() {
    let mut repo = MockRepo {
        autostash_restore_errs: true,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();
    let prepared = prepare_source(&mut repo, &mut app, &commit_source(), &target(), "Squash")
        .unwrap()
        .unwrap();

    prepared.unwind(
        &mut repo,
        &mut app,
        "Squash failed: nope".to_string(),
        LoopAction::Proceed,
    );

    let message = app.status.message.as_deref().unwrap_or("").to_string();
    assert!(app.status.is_error());
    assert!(message.contains("Squash failed: nope"), "{message}");
    assert!(message.contains("could not be restored"), "{message}");
    assert!(message.contains("git stash list"), "{message}");
}

/// Giving up on resuming a paused operation reports an auto-stash it cannot
/// put back, and where the changes are.
#[test]
fn abandoning_a_resume_reports_an_autostash_it_cannot_restore() {
    let mut repo = MockRepo {
        autostash_restore_errs: true,
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    crate::dispatch::conflict::abandon_resume(
        &mut repo,
        &mut app,
        &make_conflict_state(),
        "Squash aborted: empty commit message".to_string(),
        LoopAction::Continue,
    );

    let message = app.status.message.as_deref().unwrap_or("").to_string();
    assert!(app.status.is_error());
    assert!(message.contains("empty commit message"), "{message}");
    assert!(message.contains("could not be restored"), "{message}");
    assert!(message.contains("git stash list"), "{message}");
}

/// Giving up on a resume whose abort is refused keeps the conflict dialog, says
/// why, and leaves the auto-stash alone: the paused operation is still there.
#[test]
fn abandoning_a_resume_whose_abort_is_refused_keeps_the_dialog() {
    let mut repo = MockRepo {
        abort_ok: false,
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    crate::dispatch::conflict::abandon_resume(
        &mut repo,
        &mut app,
        &make_conflict_state(),
        "Squash aborted: empty commit message".to_string(),
        LoopAction::Continue,
    );

    assert!(
        matches!(app.mode, AppMode::RebaseConflict(_)),
        "got {:?}",
        app.mode
    );
    let failure = app.resume_failure.as_ref().map_or("", |f| f.why.as_str());
    assert!(failure.contains("empty commit message"), "{failure}");
    assert!(failure.contains("Abort failed"), "{failure}");
    assert_eq!(repo.autostash_restore_calls.get(), 0);
}

/// A squash from a commit joins the two messages; a row has none of its own, so
/// it starts from the target's alone rather than from a blank line under it.
#[test]
fn a_worktree_row_seeds_the_editor_with_the_target_message_alone() {
    assert_eq!(
        squash_editor_seed(Some("the source commit".into()), "the target commit".into()),
        "the target commit\n\nthe source commit"
    );
    assert_eq!(
        squash_editor_seed(None, "the target commit".into()),
        "the target commit"
    );
}

/// The report names what was folded in, which for a row is the row.
#[test]
fn a_completed_fold_names_what_it_folded_in() {
    assert_eq!(
        squash_success_message(&commit_source(), SquashMode::Squash),
        "Commit squashed"
    );
    assert_eq!(
        squash_success_message(&worktree_source(), SquashMode::Fixup),
        "Staged changes fixed up"
    );
    assert_eq!(
        squash_success_message(
            &SquashSource::Worktree(WorktreeSource::Unstaged),
            SquashMode::Squash
        ),
        "Unstaged changes squashed"
    );
}

/// The probe runs against the temporary commit and is given the message the
/// fold would keep.
#[test]
fn a_conflict_probe_from_a_row_is_reported_as_a_conflict() {
    let mut repo = MockRepo {
        lift: LiftOutcome::Lifted,
        squash_probe: SquashProbe::Conflict,
        ..Default::default()
    };
    let mut app = AppState::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();
    let prepared = prepare_source(&mut repo, &mut app, &worktree_source(), &target(), "Fixup")
        .unwrap()
        .unwrap();

    let probe = repo
        .squash_try_combine(
            prepared.source_oid(),
            &Oid::from("b".repeat(40)),
            "the target commit".into(),
            SquashMode::Fixup,
            prepared.head_oid(),
        )
        .unwrap();

    assert!(probe.is_some());
    assert_eq!(
        repo.squash_probe_message.borrow().as_deref(),
        Some("the target commit")
    );
    prepared.discard();
}

/// A probe that fails carries its cause up, the same as a failed lift.
#[test]
fn a_failed_conflict_probe_reports_the_underlying_cause() {
    let mut repo = MockRepo {
        squash_probe: SquashProbe::Error,
        ..Default::default()
    };

    let error = repo
        .squash_try_combine(
            &Oid::from("b".repeat(40)),
            &Oid::from("c".repeat(40)),
            "the target commit".into(),
            SquashMode::Fixup,
            &Oid::from("a".repeat(40)),
        )
        .unwrap_err();

    assert_eq!(
        format!("{error:#}"),
        "failed to combine the two commits: tree is unmergeable"
    );
}
