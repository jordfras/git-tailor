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

// TUI snapshot tests for the drop confirmation dialog.

#[allow(dead_code)]
mod common;
use common::TuiTestHarness;

use git_tailor::{
    Oid,
    app::{AppMode, AppState, PendingDrop},
    repo::{ConflictSide, ConflictState, Resume, UndecidedConflict, UnmarkedCause},
    views,
};

fn make_app_in_drop_confirm(commit_oid: &str, commit_summary: &str) -> AppState {
    let mut app = AppState::new();
    app.list.set_rows(common::rows(vec![
        common::create_test_commit("abc123def456", "Refactor parser module"),
        common::create_test_commit("def456ghi789", "Add feature X"),
    ]));
    app.list.selection_index = 0;
    app.mode = AppMode::DropConfirm(PendingDrop {
        commit_oid: Oid::from(commit_oid),
        commit_summary: commit_summary.to_string(),
        head_oid: Oid::from("def456ghi789abcdef012"),
    });
    app
}

#[test]
fn test_drop_confirm_dialog() {
    let mut harness = TuiTestHarness::typical();

    let mut app = make_app_in_drop_confirm("abc123def456", "Refactor parser module");

    insta::assert_debug_snapshot!(harness.render(|frame| {
        views::commit_list::render(&mut app, frame);
        views::drop::render_drop_confirm(&mut app, frame);
    }));
}

#[test]
fn test_drop_confirm_dialog_long_summary() {
    let mut harness = TuiTestHarness::typical();

    let mut app = make_app_in_drop_confirm(
        "abc123def456",
        "Refactor the entire parser module to use trait-based dispatching for better extensibility",
    );

    insta::assert_debug_snapshot!(harness.render(|frame| {
        views::commit_list::render(&mut app, frame);
        views::drop::render_drop_confirm(&mut app, frame);
    }));
}

#[test]
fn test_drop_confirm_dialog_narrow_terminal() {
    let mut harness = TuiTestHarness::very_narrow();

    let mut app = make_app_in_drop_confirm("abc123def456", "Add feature X");

    insta::assert_debug_snapshot!(harness.render(|frame| {
        views::commit_list::render(&mut app, frame);
        views::drop::render_drop_confirm(&mut app, frame);
    }));
}

// ---------------------------------------------------------------------------
// RebaseConflict dialog
// ---------------------------------------------------------------------------

fn make_app_in_drop_conflict(conflicting_oid: &str, remaining: Vec<&str>) -> AppState {
    let mut app = AppState::new();
    app.list.set_rows(common::rows(vec![
        common::create_test_commit("abc123def456", "Refactor parser module"),
        common::create_test_commit("def456ghi789", "Add feature X"),
    ]));
    app.list.selection_index = 0;
    app.mode = AppMode::RebaseConflict(Box::new(ConflictState {
        operation_label: "Drop".to_string(),
        original_branch_oid: Oid::from("def456ghi789abcdef012"),
        new_tip_oid: Oid::from("aabbccddeeff00112233"),
        conflicting_commit_oid: Oid::from(conflicting_oid),
        conflicting_files: vec![],
        resume: Resume::Chain {
            remaining_oids: remaining.iter().copied().map(Oid::from).collect(),
            orphan_root: false,
            moved_commit_oid: None,
        },
        ..Default::default()
    }));
    app
}

#[test]
fn test_drop_conflict_dialog_no_remaining() {
    let mut harness = TuiTestHarness::typical();

    let mut app = make_app_in_drop_conflict("abc123def456", vec![]);

    insta::assert_debug_snapshot!(harness.render(|frame| {
        views::commit_list::render(&mut app, frame);
        views::conflict::render_conflict(&mut app, frame);
    }));
}

#[test]
fn test_drop_conflict_dialog_explains_files_without_markers() {
    let mut harness = TuiTestHarness::new(80, 34);
    let mut app = make_app_in_drop_conflict("abc123def456", vec![]);
    let files = [
        ("logo.png", UnmarkedCause::Binary, ConflictSide::Ours),
        ("latest", UnmarkedCause::Symlink, ConflictSide::Theirs),
        ("notes.txt", UnmarkedCause::OneSided, ConflictSide::Theirs),
        ("old.txt", UnmarkedCause::OneSided, ConflictSide::Ours),
    ];
    if let AppMode::RebaseConflict(state) = &mut app.mode {
        state.conflicting_files = files.iter().map(|(path, ..)| path.into()).collect();
        state.still_unresolved = true;
    }
    let undecided = files.map(|(path, cause, on_disk)| UndecidedConflict {
        path: path.into(),
        cause,
        on_disk,
    });
    app.undecided_files = Some(undecided.into());

    insta::assert_debug_snapshot!(harness.render(|frame| {
        views::commit_list::render(&mut app, frame);
        views::conflict::render_conflict(&mut app, frame);
    }));
}

#[test]
fn test_drop_conflict_dialog_with_remaining() {
    let mut harness = TuiTestHarness::typical();

    let mut app = make_app_in_drop_conflict(
        "abc123def456",
        vec!["111111111111", "222222222222", "333333333333"],
    );

    insta::assert_debug_snapshot!(harness.render(|frame| {
        views::commit_list::render(&mut app, frame);
        views::conflict::render_conflict(&mut app, frame);
    }));
}

#[test]
fn test_drop_conflict_dialog_narrow_terminal() {
    let mut harness = TuiTestHarness::very_narrow();

    let mut app = make_app_in_drop_conflict("abc123def456", vec!["111111111111"]);

    insta::assert_debug_snapshot!(harness.render(|frame| {
        views::commit_list::render(&mut app, frame);
        views::conflict::render_conflict(&mut app, frame);
    }));
}

#[test]
fn test_drop_conflict_dialog_long_summary() {
    let mut harness = TuiTestHarness::typical();

    let mut app = AppState::new();
    app.list.set_rows(common::rows(vec![
        common::create_test_commit(
            "abc123def456",
            "Refactor the entire parser module to use trait-based dispatching for better extensibility",
        ),
        common::create_test_commit("def456ghi789", "Add feature X"),
    ]));
    app.list.selection_index = 0;
    app.mode = AppMode::RebaseConflict(Box::new(ConflictState {
        operation_label: "Drop".to_string(),
        original_branch_oid: Oid::from("def456ghi789abcdef012"),
        new_tip_oid: Oid::from("aabbccddeeff00112233"),
        conflicting_commit_oid: Oid::from("abc123def456"),
        conflicting_files: vec![],
        resume: Resume::Chain {
            remaining_oids: vec![Oid::from("111111111111"), Oid::from("222222222222")],
            orphan_root: false,
            moved_commit_oid: None,
        },
        ..Default::default()
    }));

    insta::assert_debug_snapshot!(harness.render(|frame| {
        views::commit_list::render(&mut app, frame);
        views::conflict::render_conflict(&mut app, frame);
    }));
}

#[test]
fn test_drop_conflict_dialog_with_files() {
    let mut harness = TuiTestHarness::typical();

    let mut app = AppState::new();
    app.list.set_rows(common::rows(vec![
        common::create_test_commit("abc123def456", "Refactor parser module"),
        common::create_test_commit("def456ghi789", "Add feature X"),
    ]));
    app.list.selection_index = 0;
    app.mode = AppMode::RebaseConflict(Box::new(ConflictState {
        operation_label: "Drop".to_string(),
        original_branch_oid: Oid::from("def456ghi789abcdef012"),
        new_tip_oid: Oid::from("aabbccddeeff00112233"),
        conflicting_commit_oid: Oid::from("abc123def456"),
        conflicting_files: vec![
            std::path::PathBuf::from("src/parser/mod.rs"),
            std::path::PathBuf::from("src/parser/expr.rs"),
            std::path::PathBuf::from("tests/integration.rs"),
        ],
        ..Default::default()
    }));

    insta::assert_debug_snapshot!(harness.render(|frame| {
        views::commit_list::render(&mut app, frame);
        views::conflict::render_conflict(&mut app, frame);
    }));
}

#[test]
fn test_drop_conflict_dialog_still_unresolved_warning() {
    let mut harness = TuiTestHarness::typical();

    let mut app = AppState::new();
    app.list.set_rows(common::rows(vec![
        common::create_test_commit("abc123def456", "Refactor parser module"),
        common::create_test_commit("def456ghi789", "Add feature X"),
    ]));
    app.list.selection_index = 0;
    app.mode = AppMode::RebaseConflict(Box::new(ConflictState {
        operation_label: "Drop".to_string(),
        original_branch_oid: Oid::from("def456ghi789abcdef012"),
        new_tip_oid: Oid::from("aabbccddeeff00112233"),
        conflicting_commit_oid: Oid::from("abc123def456"),
        conflicting_files: vec![std::path::PathBuf::from("src/parser/mod.rs")],
        still_unresolved: true,
        ..Default::default()
    }));

    insta::assert_debug_snapshot!(harness.render(|frame| {
        views::commit_list::render(&mut app, frame);
        views::conflict::render_conflict(&mut app, frame);
    }));
}
