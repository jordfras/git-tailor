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

//! Dropping and moving a commit, and the refusal taken before any rewrite
//! whose journal cannot record it.

use super::*;

#[test]
fn execute_drop_complete_sets_success_message() {
    let mut repo = MockRepo::default();
    let mut app = AppState::default();
    let result = handle_execute_drop(
        &mut repo,
        &mut app,
        Oid::from("a".repeat(40)),
        Oid::from("b".repeat(40)),
    );
    assert!(matches!(result, Ok(LoopAction::ReloadPreserving)));
    assert_eq!(app.status.message.as_deref(), Some("Commit dropped"));
    assert!(!app.status.is_error());
}

/// An operation that cannot record itself must not start. The refusal is taken
/// before the stash, the editor and the dialog, where it costs the user nothing
/// — not where the journal is first written, which for a rewrite is after the
/// branch has already moved.
#[test]
fn an_operation_is_refused_before_anything_when_the_journal_cannot_record_it() {
    let mut repo = MockRepo {
        journal_corrupt: Some("invalid JSON in journal.json".to_string()),
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    let result = handle_execute_drop(
        &mut repo,
        &mut app,
        Oid::from("a".repeat(40)),
        Oid::from("b".repeat(40)),
    );

    assert!(matches!(result, Ok(LoopAction::Proceed)));
    assert!(app.status.is_error());
    assert_eq!(
        repo.autostash_save_calls.get(),
        0,
        "the refusal comes before the working tree is touched"
    );
    assert_ne!(
        app.status.message.as_deref(),
        Some("Commit dropped"),
        "and before the drop"
    );
}

#[test]
fn execute_drop_opens_stash_conflict_dialog_on_conflict() {
    // The drop completed, but reapplying the auto-stash conflicted. Instead of a
    // terse error the user is dropped into the resolution dialog (same as a
    // cherry-pick conflict), so their changes are never silently abandoned.
    let mut repo = MockRepo {
        autostash_restore_ok: false,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    let result = handle_execute_drop(
        &mut repo,
        &mut app,
        Oid::from("a".repeat(40)),
        Oid::from("b".repeat(40)),
    );
    assert!(matches!(result, Ok(LoopAction::Continue)));
    match &app.mode {
        AppMode::StashConflict(state) => {
            assert_eq!(state.operation_label, "Drop");
            assert_eq!(
                state.conflicting_files,
                vec![std::path::PathBuf::from("conflict.txt")]
            );
        }
        other => panic!("expected StashConflict mode, got {other:?}"),
    }
}

#[test]
fn execute_drop_error_sets_error_message() {
    let mut repo = MockRepo {
        drop_ok: false,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    let _ = handle_execute_drop(
        &mut repo,
        &mut app,
        Oid::from("a".repeat(40)),
        Oid::from("b".repeat(40)),
    );
    assert!(app.status.is_error());
    assert!(
        app.status
            .message
            .as_deref()
            .unwrap_or("")
            .contains("Drop failed")
    );
}

#[test]
fn execute_move_complete_sets_success_message() {
    let mut repo = MockRepo::default();
    let mut app = AppState::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();
    let result = handle_execute_move(&mut repo, &mut app, Oid::from("a".repeat(40)), None);
    assert!(matches!(result, Ok(LoopAction::ReloadPreserving)));
    assert_eq!(app.status.message.as_deref(), Some("Commit moved"));
    assert!(!app.status.is_error());
}
