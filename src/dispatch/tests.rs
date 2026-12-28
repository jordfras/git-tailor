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

//! Dispatch's handlers, against `MockRepo`: one submodule per part of
//! dispatch, and two for behavior every rewrite shares. What they all use is
//! here.

use git_tailor::Oid;
use git_tailor::app::{AppMode, AppState, CommitListState, SplitStrategy, SquashSource};
use git_tailor::repo::{RepoWrite, WorktreeSource};
use git_tailor::{
    CommitDiff, CommitInfo, DeltaStatus, DiffLine, DiffLineKind, FileDiff, Hunk, VirtualOid,
};
use std::path::Path;

use crate::mock_repo::{MockRepo, make_conflict_state};
use crate::progress_screen::ShowProgress;

use super::conflict::ToolRun;
use super::split::SPLIT_CONFIRM_THRESHOLD;
use super::*;

mod autofixup;
mod autostash_after_failure;
mod conflict;
mod refused_when_the_list_is_stale;
mod refused_while_another_branch_waits;
mod refused_without_an_identity;
mod rewrite;
mod split;
mod squash_from_row;
mod staging;
mod undo;

/// A test oid: `c` forty times.
fn oid_repeating(c: char) -> Oid {
    Oid::from(c.to_string().repeat(40))
}

/// The app with a list loaded from `refs/heads/main` at the mock's HEAD.
fn app_on_branch() -> AppState {
    let mut app = AppState::default();
    app.list.tip = oid_repeating('a');
    app.list.branch = "refs/heads/main".to_string();
    app
}

fn assert_success_status(app: &AppState, expected: &str) {
    assert!(!app.status.is_error(), "{:?}", app.status.message);
    assert_eq!(app.status.message.as_deref(), Some(expected));
}

/// The status message, which has to be an error.
fn assert_error_get_message(app: &AppState) -> String {
    assert!(app.status.is_error(), "{:?}", app.status.message);
    app.status.message.clone().unwrap_or_default()
}

/// `message` has to say the auto-stash did not come back, and where the
/// user's work is.
fn assert_names_the_stash(message: &str) {
    assert!(message.contains("could not be restored"), "{message}");
    assert!(message.contains("git stash list"), "{message}");
}

/// A commit with nothing but its oid.
fn commit_info(oid: VirtualOid) -> CommitInfo {
    CommitInfo {
        oid,
        summary: String::new(),
        summary_key: Default::default(),
        author: None,
        date: None,
        parent_oids: vec![],
        message: String::new(),
        author_email: None,
        author_date: None,
        committer: None,
        committer_email: None,
        commit_date: None,
    }
}

/// Commit `aaaa…` changing `files`.
fn commit_diff(files: Vec<FileDiff>) -> CommitDiff {
    CommitDiff {
        commit: commit_info(VirtualOid::Real(oid_repeating('a'))),
        files,
    }
}

fn modified(path: &str, hunks: Vec<Hunk>) -> FileDiff {
    FileDiff {
        old_path: Some(path.into()),
        new_path: Some(path.into()),
        status: DeltaStatus::Modified,
        is_binary: false,
        hunks,
    }
}

/// A progress screen that shows nothing and never asks to stop.
struct NoProgress;

impl ShowProgress for NoProgress {
    fn show(
        &mut self,
        _: &mut AppState,
        _: &'static str,
        _: Option<(usize, usize)>,
        _: Option<git_tailor::app::LoadingEscape>,
    ) -> bool {
        true
    }
}

fn commit_source() -> SquashSource {
    SquashSource::Commit {
        oid: oid_repeating('b'),
    }
}

fn worktree_source() -> SquashSource {
    SquashSource::Worktree(WorktreeSource::Staged)
}

fn target() -> Oid {
    oid_repeating('c')
}

/// A single-line hunk, for `handle_prepare_split_out_hunks` fixtures.
fn one_line_hunk(old_start: u32) -> Hunk {
    Hunk {
        old_start,
        old_lines: 1,
        new_start: old_start,
        new_lines: 1,
        lines: vec![
            DiffLine {
                kind: DiffLineKind::Deletion,
                content: "old\n".to_string(),
            },
            DiffLine {
                kind: DiffLineKind::Addition,
                content: "new\n".to_string(),
            },
        ],
    }
}

/// Two files, three hunks total: a.txt has two, b.txt has one — matching the
/// commit_diff fixture `handle_prepare_split_out_hunks` flattens into
/// `HunkPickerEntry` rows.
fn three_hunk_commit_diff() -> CommitDiff {
    commit_diff(vec![
        modified("a.txt", vec![one_line_hunk(1), one_line_hunk(10)]),
        modified("b.txt", vec![one_line_hunk(1)]),
    ])
}
