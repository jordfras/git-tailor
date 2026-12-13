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
mod refused_without_an_identity;
mod rewrite;
mod split;
mod squash_from_row;
mod staging;
mod undo;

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
        oid: Oid::from("b".repeat(40)),
    }
}

fn worktree_source() -> SquashSource {
    SquashSource::Worktree(WorktreeSource::Staged)
}

fn target() -> Oid {
    Oid::from("c".repeat(40))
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
    CommitDiff {
        commit: CommitInfo {
            oid: VirtualOid::Real(Oid::from("a".repeat(40))),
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
        },
        files: vec![
            FileDiff {
                old_path: Some("a.txt".into()),
                new_path: Some("a.txt".into()),
                status: DeltaStatus::Modified,
                is_binary: false,
                hunks: vec![one_line_hunk(1), one_line_hunk(10)],
            },
            FileDiff {
                old_path: Some("b.txt".into()),
                new_path: Some("b.txt".into()),
                status: DeltaStatus::Modified,
                is_binary: false,
                hunks: vec![one_line_hunk(1)],
            },
        ],
    }
}
