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

//! See `RepoRead::refuse_if_operation_interrupted`: refused before anything is
//! stashed.

use super::*;
use crate::dispatch::conflict::settle_before_force_quit;
use crate::dispatch::staging::handle_stage_all;
use crate::mock_repo::mock_lifted_row;
use git_tailor::repo::{BranchStatus, ConflictState, EditInProgress, InProgress};

fn assert_refused(run: impl FnOnce(&mut MockRepo, &mut AppState)) {
    let mut repo = MockRepo {
        journal: Some(InProgress::Conflict(Box::new(ConflictState {
            branch_refname: "refs/heads/feature".to_string(),
            ..make_conflict_state()
        }))),
        branch_status: Some(BranchStatus::NotCheckedOut),
        ..MockRepo::default()
    };
    let mut app = app_on_branch();
    run(&mut repo, &mut app);
    assert_eq!(repo.autostash_save_calls.get(), 0, "nothing may be stashed");
    let message = app.status.message.as_deref().unwrap_or_default();
    assert!(message.contains("waiting on feature"), "{message:?}");
}

#[test]
fn an_edit_that_was_not_recovered_refuses_too() {
    let mut repo = MockRepo {
        journal: Some(InProgress::Edit(EditInProgress::default())),
        ..MockRepo::default()
    };
    let mut app = app_on_branch();
    handle_execute_drop(&mut repo, &mut app, oid_repeating('c'), oid_repeating('a')).unwrap();
    assert_eq!(repo.autostash_save_calls.get(), 0, "nothing may be stashed");
    let message = app.status.message.as_deref().unwrap_or_default();
    assert!(message.contains("edit not recovered"), "{message:?}");
}

#[test]
fn drop_is_refused() {
    assert_refused(|repo, app| {
        handle_execute_drop(repo, app, oid_repeating('c'), oid_repeating('a')).unwrap();
    });
}

#[test]
fn split_is_refused() {
    assert_refused(|repo, app| {
        execute_split(
            repo,
            app,
            SplitStrategy::PerFile,
            &oid_repeating('c'),
            &oid_repeating('a'),
            &mut NoProgress,
        );
    });
}

#[test]
fn staging_is_refused() {
    assert_refused(|repo, app| {
        handle_stage_all(repo, app).unwrap();
    });
}

/// The auto-stash belongs to the operation that is still to be recovered.
#[test]
fn force_quitting_leaves_its_auto_stash_alone() {
    for branch_status in [
        BranchStatus::CheckedOut,
        BranchStatus::NotCheckedOut,
        BranchStatus::Missing,
    ] {
        let mut repo = MockRepo {
            journal: Some(InProgress::Edit(EditInProgress::default())),
            branch_status: Some(branch_status),
            ..MockRepo::default()
        };
        settle_before_force_quit(&mut repo, &app_on_branch());
        assert_eq!(repo.autostash_restore_calls.get(), 0);
    }
}

#[test]
fn force_quitting_with_nothing_interrupted_restores_the_auto_stash() {
    let mut repo = MockRepo::default();
    settle_before_force_quit(&mut repo, &app_on_branch());
    assert_eq!(repo.autostash_restore_calls.get(), 1);
}

/// As the record of an older fold can be, after the operation it interrupted
/// was aborted.
#[test]
fn force_quitting_with_only_an_outdated_record_restores_the_auto_stash() {
    let mut repo = MockRepo {
        journal: Some(InProgress::WorktreeSquash(mock_lifted_row())),
        branch_status: Some(BranchStatus::MovedOn),
        ..MockRepo::default()
    };
    settle_before_force_quit(&mut repo, &app_on_branch());
    assert_eq!(repo.autostash_restore_calls.get(), 1);
}
