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

//! Undo, and when it runs the auto-stash around itself.

use super::*;

#[test]
fn worktree_preserving_undo_skips_autostash() {
    // The working-tree-preserving undo paths (stage/unstage all, commit soft
    // reset) must not stash/restore, or they would squirrel away and reapply the
    // very state they are restoring.
    let mut repo = MockRepo {
        undo_skips_autostash: true,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    let result = handle_undo(&mut repo, &mut app);
    assert!(matches!(result, Ok(LoopAction::Reload)));
    assert_eq!(repo.autostash_save_calls.get(), 0);
    assert_eq!(app.status.message.as_deref(), Some("Undid stage all"));
    assert!(!app.status.is_error());
}

#[test]
fn ref_move_undo_runs_autostash() {
    // A normal (ref-moving) undo still runs the auto-stash dance.
    let mut repo = MockRepo::default();
    let mut app = AppState::default();
    let _ = handle_undo(&mut repo, &mut app);
    assert_eq!(repo.autostash_save_calls.get(), 1);
}
