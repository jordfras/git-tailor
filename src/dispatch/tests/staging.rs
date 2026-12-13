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

//! Staging or unstaging everything, and what the status line says after.

use super::*;

#[test]
fn stage_all_changed_reloads_and_reports_success() {
    let mut repo = MockRepo::default();
    let mut app = AppState::default();
    let action = report_stage_outcome(
        &mut app,
        repo.stage_all(),
        "Staged all changes",
        "Nothing to stage",
    );
    assert!(matches!(action, LoopAction::Reload));
    assert_eq!(app.status.message.as_deref(), Some("Staged all changes"));
    assert!(!app.status.is_error());
}

#[test]
fn stage_all_noop_reports_without_reload() {
    let mut repo = MockRepo {
        stage_changed: false,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    let action = report_stage_outcome(
        &mut app,
        repo.stage_all(),
        "Staged all changes",
        "Nothing to stage",
    );
    assert!(matches!(action, LoopAction::Proceed));
    assert_eq!(app.status.message.as_deref(), Some("Nothing to stage"));
    assert!(!app.status.is_error());
}

#[test]
fn stage_all_error_sets_error_message() {
    let mut repo = MockRepo {
        stage_ok: false,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    let action = report_stage_outcome(
        &mut app,
        repo.unstage_all(),
        "Unstaged all changes",
        "Nothing to unstage",
    );
    assert!(matches!(action, LoopAction::Proceed));
    assert!(app.status.is_error());
}

#[test]
fn stage_all_error_message_keeps_the_underlying_cause() {
    // `format!("{e}")` on an `anyhow::Error` prints only the outermost context
    // and drops the source chain, which hid libgit2's "invalid path: 'nul'"
    // behind a bare "failed to stage working-tree changes".
    let mut repo = MockRepo {
        stage_ok: false,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    report_stage_outcome(
        &mut app,
        repo.stage_all(),
        "Staged all changes",
        "Nothing to stage",
    );
    let message = app.status.message.as_deref().unwrap();
    assert!(
        message.contains("failed to stage working-tree changes"),
        "outer context missing from {message:?}"
    );
    assert!(
        message.contains("invalid path: 'nul'"),
        "underlying cause missing from {message:?}"
    );
}
