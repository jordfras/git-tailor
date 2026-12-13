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

// Squash target selection — key handling only; rendering is done via the
// commit list footer (see `render_footer` in commit_list.rs).

use super::list_nav::{self, ListNav};
use crate::app::{AppAction, AppMode, AppState, KeyCommand, SquashSource};
use crate::fragmap::CommitPos;
use crate::repo::WorktreeSource;
use crate::{CommitInfo, VirtualOid};

/// Handle an action while in SquashSelect mode.
///
/// The user navigates the commit list to pick a squash target. The source row
/// (from `source_index`) — a commit, or one of the staged/unstaged rows — is
/// squashed *into* the chosen target, which must be a real commit. Navigation
/// is clamped so the cursor cannot move to rows later than the source: folding
/// into a later commit is not supported, and the other working-tree row is not
/// something changes can be folded into at all.
pub fn handle_key(action: KeyCommand, app: &mut AppState) -> AppAction {
    let (source_index, squash_mode) = match app.mode {
        AppMode::SquashSelect {
            source_index,
            squash_mode,
        } => (source_index, squash_mode),
        _ => return AppAction::Handled,
    };

    if matches!(action, KeyCommand::SearchNext | KeyCommand::SearchPrev) {
        select_squash_target(app, source_index);
        return AppAction::Handled;
    }

    let len = app.list.rows().len();
    let page_size = app.list.scroll.visible_height;
    let reverse = app.list.reverse;
    let mut cursor = app.list.selection_index;

    match list_nav::handle_list_navigation(action, &mut cursor, len, page_size, reverse) {
        ListNav::Moved => {
            app.list.selection_index = cursor.min(source_index);
            AppAction::Handled
        }
        ListNav::Confirmed => {
            if app.list.selection_index == source_index {
                app.set_error_message("Cannot squash a commit into itself");
                return AppAction::Handled;
            }

            let Some(target) = app.selected_real_commit("squash into") else {
                return AppAction::Handled;
            };
            let target_oid = target.oid.expect_real_oid();

            let source = &app.list.rows()[source_index].commit;
            let result = AppAction::PrepareSquash {
                source: squash_source(source),
                target_oid,
                squash_mode,
            };

            app.mode = AppMode::CommitList;
            result
        }
        ListNav::Canceled => {
            app.cancel_squash_select();
            AppAction::Handled
        }
        ListNav::Help => {
            app.toggle_help();
            AppAction::Handled
        }
        ListNav::Unhandled => AppAction::Handled,
    }
}

/// Select the commit the source folds into without conflict. There is at most
/// one: folding past a nearer commit touching the same lines would conflict.
fn select_squash_target(app: &mut AppState, source_index: usize) {
    let Some(fragmap) = &app.fragmap else {
        app.set_error_message("No hunk group matrix to find a squash target in");
        return;
    };
    let target = fragmap
        .squash_target(CommitPos(source_index))
        .map(|target| target.0)
        .filter(|&target| !app.list.rows()[target].commit.oid.is_synthetic());
    match target {
        Some(target) => app.list.selection_index = target,
        None => app.set_error_message("No earlier commit takes these changes without conflict"),
    }
}

/// Where the selected row's changes come from: an existing commit, or one of
/// the synthetic working-tree rows.
fn squash_source(source: &CommitInfo) -> SquashSource {
    match source.oid {
        VirtualOid::Staged => SquashSource::Worktree(WorktreeSource::Staged),
        VirtualOid::Unstaged => SquashSource::Worktree(WorktreeSource::Unstaged),
        VirtualOid::Real(_) => SquashSource::Commit {
            oid: source.oid.expect_real_oid(),
        },
    }
}
