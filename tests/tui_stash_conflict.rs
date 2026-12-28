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

// TUI snapshot tests for the auto-stash conflict resolution dialog.

#[allow(dead_code)]
mod common;
use common::TuiTestHarness;

use git_tailor::{
    app::{AppMode, AppState},
    repo::{ConflictSide, StashConflictState, UndecidedConflict, UnmarkedCause},
    views,
};

fn make_app_in_stash_conflict(files: Vec<&str>, still_unresolved: bool) -> AppState {
    let mut app = AppState::new();
    app.list.set_rows(common::rows(vec![
        common::create_test_commit("abc123def456", "Refactor parser module"),
        common::create_test_commit("def456ghi789", "Add feature X"),
    ]));
    app.list.selection_index = 0;
    app.mode = AppMode::StashConflict(Box::new(StashConflictState {
        operation_label: "Drop".to_string(),
        conflicting_files: files.iter().map(std::path::PathBuf::from).collect(),
        still_unresolved,
    }));
    app
}

fn undecided_binaries(names: &[&str]) -> Vec<UndecidedConflict> {
    names
        .iter()
        .map(|name| UndecidedConflict {
            path: name.into(),
            cause: UnmarkedCause::Binary,
            on_disk: ConflictSide::Ours,
        })
        .collect()
}

fn render_over_list(harness: &mut TuiTestHarness, app: &mut AppState) -> ratatui::buffer::Buffer {
    harness.render(|frame| {
        views::commit_list::render(app, frame);
        views::stash_conflict::render_stash_conflict(app, frame);
    })
}

#[test]
fn test_stash_conflict_dialog_with_files() {
    let mut harness = TuiTestHarness::typical();
    let mut app = make_app_in_stash_conflict(vec!["src/main.rs", "README.md"], false);
    insta::assert_debug_snapshot!(render_over_list(&mut harness, &mut app));
}

#[test]
fn test_stash_conflict_dialog_still_unresolved_warning() {
    let mut harness = TuiTestHarness::typical();
    let mut app = make_app_in_stash_conflict(vec!["src/main.rs"], true);
    insta::assert_debug_snapshot!(render_over_list(&mut harness, &mut app));
}

#[test]
fn test_stash_conflict_dialog_narrow_terminal() {
    let mut harness = TuiTestHarness::new(40, 20);
    let mut app = make_app_in_stash_conflict(vec!["a/very/long/path/to/some/file.rs"], false);
    insta::assert_debug_snapshot!(render_over_list(&mut harness, &mut app));
}

#[test]
fn test_stash_conflict_dialog_asks_only_once_no_markers_are_left() {
    let mut harness = TuiTestHarness::typical();
    let mut app = make_app_in_stash_conflict(vec!["src/main.rs", "logo.png"], true);
    app.undecided_files = Some(undecided_binaries(&["logo.png"]));
    insta::assert_debug_snapshot!(render_over_list(&mut harness, &mut app));
}

#[test]
fn test_stash_conflict_dialog_explains_files_without_markers_at_once() {
    let mut harness = TuiTestHarness::typical();
    let mut app = make_app_in_stash_conflict(vec!["logo.png"], false);
    app.undecided_files = Some(undecided_binaries(&["logo.png"]));
    insta::assert_debug_snapshot!(render_over_list(&mut harness, &mut app));
}

/// Enter accepts the files once the dialog has asked, so the question must not
/// be below the fold.
#[test]
fn test_stash_conflict_dialog_shows_the_question_however_many_files() {
    let names = ["a.png", "b.png", "c.png", "d.png", "e.png"];
    for (width, height) in [(80, 24), (40, 20)] {
        let mut harness = TuiTestHarness::new(width, height);
        let mut app = make_app_in_stash_conflict(names.to_vec(), true);
        app.undecided_files = Some(undecided_binaries(&names));
        let buffer = harness.render(|frame| {
            views::stash_conflict::render_stash_conflict(&mut app, frame);
        });
        let screen: String = buffer.content().iter().map(|cell| cell.symbol()).collect();
        let words: Vec<_> = screen
            .split(|c: char| c.is_whitespace() || "│█".contains(c))
            .filter(|word| !word.is_empty())
            .collect();
        assert!(
            words.join(" ").contains("press Enter again to keep them"),
            "{width}x{height}: {buffer:?}"
        );
    }
}
