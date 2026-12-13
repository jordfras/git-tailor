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

//! A failed operation puts the auto-stash back, and says so when it cannot,
//! and where the user's work is.

use super::*;

/// A failed operation restores the auto-stash, and if *that* fails too the user
/// has to be told: their tracked work is sitting in the stash, and the
/// operation's own error says nothing about where it went.
#[test]
fn execute_drop_error_reports_a_failed_autostash_restore() {
    let mut repo = MockRepo {
        drop_ok: false,
        autostash_restore_errs: true,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    let _ = handle_execute_drop(
        &mut repo,
        &mut app,
        Oid::from("a".repeat(40)),
        Oid::from("b".repeat(40)),
    );

    let message = app.status.message.as_deref().unwrap_or("").to_string();
    assert!(app.status.is_error());
    assert!(message.contains("Drop failed"), "{message}");
    assert!(
        message.contains("could not be restored"),
        "the restore failure must be reported too: {message}"
    );
    assert!(
        message.contains("git stash list"),
        "and the user must be told where their work is: {message}"
    );
}

/// The same holds for a failed split: the user has to hear that their tracked
/// work could not come back out of the stash, and where it is.
#[test]
fn execute_split_error_reports_a_failed_autostash_restore() {
    let mut repo = MockRepo {
        split_ok: false,
        autostash_restore_errs: true,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    let oid = Oid::from("a".repeat(40));
    let _ = execute_split(
        &mut repo,
        &mut app,
        SplitStrategy::PerFile,
        &oid,
        &oid,
        &mut NoProgress,
    );

    let message = app.status.message.as_deref().unwrap_or("").to_string();
    assert!(app.status.is_error());
    assert!(message.contains("Split failed"), "{message}");
    assert!(
        message.contains("could not be restored"),
        "the restore failure must be reported too: {message}"
    );
    assert!(
        message.contains("git stash list"),
        "and the user must be told where their work is: {message}"
    );
}

/// When the restore clashes instead of failing, the markers are on disk and the
/// resolution dialog is the urgent thing — but the message still has to say
/// what went wrong on the way in.
#[test]
fn execute_drop_error_opens_the_stash_dialog_when_the_restore_clashes() {
    let mut repo = MockRepo {
        drop_ok: false,
        autostash_restore_ok: false,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    let _ = handle_execute_drop(
        &mut repo,
        &mut app,
        Oid::from("a".repeat(40)),
        Oid::from("b".repeat(40)),
    );

    match &app.mode {
        AppMode::StashConflict(state) => assert_eq!(state.operation_label, "Drop"),
        other => panic!("expected StashConflict mode, got {other:?}"),
    }
    let message = app.status.message.as_deref().unwrap_or("");
    assert!(message.contains("Drop failed"), "{message}");
}

/// When the shell to edit a commit cannot even be launched and the resulting
/// abort itself fails (e.g. refused by an untracked-file collision), the
/// branch was never rewound back to the auto-stash's base — restoring it
/// anyway would reapply the stash onto a mismatched tree.
#[test]
fn shell_launch_failure_does_not_restore_autostash_when_abort_also_fails() {
    use super::edit::handle_shell_launch_failure;

    let mut repo = MockRepo {
        abort_edit_ok: false,
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    let result = handle_shell_launch_failure(&mut repo, &mut app, anyhow::anyhow!("no such shell"));

    assert!(matches!(result, LoopAction::Reload));
    assert_eq!(
        repo.autostash_restore_calls.get(),
        0,
        "must not restore the auto-stash when the branch was never rewound"
    );
    let message = app.status.message.as_deref().unwrap_or("");
    assert!(message.contains("Edit failed"), "{message}");
    assert!(
        message.contains("could not be restored"),
        "the abort failure must be reported too: {message}"
    );
}

/// The ordinary case: the abort succeeds, so the auto-stash is restored on
/// top of the tree it now matches again.
#[test]
fn shell_launch_failure_restores_autostash_when_abort_succeeds() {
    use super::edit::handle_shell_launch_failure;

    let mut repo = MockRepo::default();
    let mut app = AppState::default();

    let result = handle_shell_launch_failure(&mut repo, &mut app, anyhow::anyhow!("no such shell"));

    assert!(matches!(result, LoopAction::Reload));
    assert_eq!(repo.autostash_restore_calls.get(), 1);
    let message = app.status.message.as_deref().unwrap_or("");
    assert!(message.contains("Edit failed"), "{message}");
    assert!(!message.contains("could not be restored"), "{message}");
}

/// The abort succeeded, but reapplying the auto-stash clashed — the markers
/// are on disk, so the resolution dialog must open rather than the clash
/// being silently discarded.
#[test]
fn shell_launch_failure_opens_the_stash_dialog_when_the_restore_clashes() {
    use super::edit::handle_shell_launch_failure;

    let mut repo = MockRepo {
        autostash_restore_ok: false,
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    let result = handle_shell_launch_failure(&mut repo, &mut app, anyhow::anyhow!("no such shell"));

    assert!(matches!(result, LoopAction::Continue));
    match &app.mode {
        AppMode::StashConflict(state) => assert_eq!(state.operation_label, "Edit"),
        other => panic!("expected StashConflict mode, got {other:?}"),
    }
    let message = app.status.message.as_deref().unwrap_or("");
    assert!(message.contains("Edit failed"), "{message}");
}

/// The abort succeeded, but the auto-stash restore itself errored — that must
/// be reported, not silently dropped with the stash stranded in
/// `git stash list`.
#[test]
fn shell_launch_failure_reports_when_the_autostash_restore_itself_fails() {
    use super::edit::handle_shell_launch_failure;

    let mut repo = MockRepo {
        autostash_restore_errs: true,
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    let result = handle_shell_launch_failure(&mut repo, &mut app, anyhow::anyhow!("no such shell"));

    assert!(matches!(result, LoopAction::Reload));
    let message = app.status.message.as_deref().unwrap_or("");
    assert!(message.contains("Edit failed"), "{message}");
    assert!(
        message.contains("git stash list"),
        "the user must be told where their work is: {message}"
    );
}
