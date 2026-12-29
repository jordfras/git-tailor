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

//! A paused operation: resuming it, aborting it, and the merge tools run on
//! its conflicts or a stash's.

use super::*;

#[test]
fn rebase_abort_success_sets_success_message() {
    let mut repo = MockRepo::default();
    let mut app = AppState::default();
    let state = make_conflict_state();
    let result = handle_rebase_abort(
        &mut repo,
        &mut app,
        &mut PendingAutofixupSelection::default(),
        state,
    );
    assert!(matches!(result, Ok(LoopAction::Reload)));
    assert!(!app.status.is_error());
    assert!(
        app.status
            .message
            .as_deref()
            .unwrap_or("")
            .contains("aborted")
    );
}

#[test]
fn rebase_abort_error_keeps_the_dialog_and_says_why() {
    let mut repo = MockRepo {
        abort_ok: false,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    let state = make_conflict_state();
    let _ = handle_rebase_abort(
        &mut repo,
        &mut app,
        &mut PendingAutofixupSelection::default(),
        state,
    );
    assert!(
        matches!(app.mode, AppMode::RebaseConflict(_)),
        "a refused abort must not leave the dialog closed, got {:?}",
        app.mode
    );
    assert!(
        app.resume_failure
            .as_ref()
            .map(|f| f.why.as_str())
            .unwrap_or("")
            .contains("Abort failed"),
        "and must say why"
    );
}

#[test]
fn a_resume_that_fails_stays_in_the_conflict_dialog() {
    // The conflict is still journaled and the branch is still parked on the
    // commit it paused at, so dropping to the commit list shows history the
    // branch has moved off with no way back into the dialog — which is how a
    // user ends up quitting with an operation still in progress.
    let mut repo = MockRepo::default();
    let mut app = AppState::default();

    let action = handle_resume_outcome(
        &mut repo,
        &mut app,
        Err(anyhow::anyhow!(
            "This would overwrite untracked files: later.rs"
        )),
        "Commit squash complete",
        &make_conflict_state(),
        Some("the message the user typed\n".into()),
    );

    assert!(
        matches!(app.mode, AppMode::RebaseConflict(_)),
        "the dialog must stay up, got {:?}",
        app.mode
    );
    // Not a reload: `load_with_progress` ends by setting `AppMode::CommitList`,
    // so reloading here would throw the dialog straight back away — which is
    // exactly what the first attempt at this fix did.
    assert!(
        matches!(action, LoopAction::Continue),
        "a reload would discard the dialog this just restored"
    );
    assert!(
        app.resume_failure
            .as_ref()
            .map(|f| f.why.as_str())
            .unwrap_or_default()
            .contains("overwrite untracked"),
        "the dialog needs the reason, not just the status bar"
    );
    assert_eq!(
        repo.autostash_restore_calls.get(),
        0,
        "the auto-stash belongs to an operation that has not finished"
    );
    assert_eq!(
        app.resume_message.as_deref(),
        Some(&b"the message the user typed\n"[..].to_vec()),
        "a retry must not throw away what the user wrote"
    );

    // And any other dialog opening drops both, so neither can leak into an
    // unrelated conflict later in the session.
    app.enter_stash_conflict(git_tailor::repo::StashConflictState::default());
    assert!(app.resume_failure.is_none());
    assert!(app.resume_message.is_none());
}

#[test]
fn conflict_tool_finished_refreshes_rebase_dialog() {
    // After a tool resolved (some) files, the rebase-conflict dialog is rebuilt
    // with the still-conflicting files and a success banner naming the tool.
    let mut repo = MockRepo {
        conflicting_files: vec![std::path::PathBuf::from("a.txt")],
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    let action = handle_run_conflict_tool(
        &mut repo,
        &mut app,
        make_conflict_state(),
        "Merge tool",
        Ok(ToolRun::Finished),
    );
    assert!(matches!(action, LoopAction::Proceed));
    match &app.mode {
        AppMode::RebaseConflict(state) => {
            assert_eq!(
                state.conflicting_files,
                vec![std::path::PathBuf::from("a.txt")]
            );
            assert!(!state.still_unresolved);
        }
        other => panic!("expected RebaseConflict mode, got {other:?}"),
    }
    assert!(
        app.status
            .message
            .as_deref()
            .unwrap_or("")
            .contains("Merge tool finished")
    );
    assert!(!app.status.is_error());
}

#[test]
fn conflict_tool_no_merge_tool_sets_error() {
    let mut repo = MockRepo::default();
    let mut app = AppState::default();
    let action = handle_run_conflict_tool(
        &mut repo,
        &mut app,
        make_conflict_state(),
        "Merge tool",
        Ok(ToolRun::NoMergeTool),
    );
    assert!(matches!(action, LoopAction::Proceed));
    assert!(assert_error_get_message(&app).contains("No merge tool configured"));
}

#[test]
fn a_resume_refused_because_the_branch_moved_says_so() {
    let mut repo = MockRepo::default();
    let mut app = AppState::default();

    handle_resume_outcome(
        &mut repo,
        &mut app,
        Err(git_tailor::repo::BranchMoved("The branch moved".to_string()).into()),
        "Commit drop complete",
        &make_conflict_state(),
        None,
    );

    assert!(app.resume_failure.is_some_and(|f| f.branch_moved));
}

/// A resume that fails after moving the branch has nothing left to resume or
/// abort: the repository recorded what landed and dropped the conflict, so the
/// dialog would trap the user.
#[test]
fn a_resume_that_fails_after_moving_the_branch_reloads_the_list() {
    let mut repo = MockRepo::default();
    let mut app = AppState::default();

    let action = handle_resume_outcome(
        &mut repo,
        &mut app,
        Err(
            anyhow::anyhow!("This would overwrite untracked files: later.rs").context(
                git_tailor::repo::LandedPartway {
                    label: "Autofixup".to_string(),
                },
            ),
        ),
        "Commit squash complete",
        &git_tailor::repo::ConflictState {
            operation_label: "Autofixup".to_string(),
            ..make_conflict_state()
        },
        None,
    );

    assert!(
        !matches!(app.mode, AppMode::RebaseConflict(_)),
        "no dialog for a conflict that is over"
    );
    assert!(matches!(action, LoopAction::Reload));
    let message = app.status.message.as_deref().unwrap_or_default();
    assert!(
        message.starts_with("Autofixup failed:") && message.contains("overwrite untracked"),
        "the failure is named after the operation, not the resume step: {message:?}"
    );
    assert_eq!(
        repo.autostash_restore_calls.get(),
        1,
        "the operation is over, so the auto-stash comes back"
    );
}

#[test]
fn an_operation_that_fails_after_moving_the_branch_reloads_the_list() {
    let mut repo = MockRepo {
        drop_ok: false,
        failure_landed_partway: true,
        ..Default::default()
    };
    let mut app = AppState::default();

    let outcome = repo.drop_commit(&oid_repeating('c'), &oid_repeating('a'));
    let action = handle_rebase_outcome(&mut repo, &mut app, outcome, "Drop", "Dropped");

    assert!(matches!(action, LoopAction::ReloadPreserving));
    let message = app.status.message.as_deref().unwrap_or_default();
    assert!(message.contains("drop failed"), "{message:?}");
}

#[test]
fn conflict_tool_failure_reports_the_tool_name() {
    let mut repo = MockRepo::default();
    let mut app = AppState::default();
    let action = handle_run_conflict_tool(
        &mut repo,
        &mut app,
        make_conflict_state(),
        "Editor",
        Err(anyhow::anyhow!("boom")),
    );
    assert!(matches!(action, LoopAction::Proceed));
    assert!(app.status.is_error());
    let msg = app.status.message.as_deref().unwrap_or("");
    assert!(msg.contains("Editor failed"), "unexpected message: {msg}");
    assert!(msg.contains("boom"), "unexpected message: {msg}");
}

/// It may have resolved some of them before it failed on another.
#[test]
fn conflict_tool_failure_refreshes_the_files_left() {
    let left = vec![std::path::PathBuf::from("left.txt")];
    let mut repo = MockRepo {
        conflicting_files: left.clone(),
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    handle_run_conflict_tool(
        &mut repo,
        &mut app,
        make_conflict_state(),
        "Merge tool",
        Err(anyhow::anyhow!("boom")),
    );
    let AppMode::RebaseConflict(state) = &app.mode else {
        panic!("expected RebaseConflict mode, got {:?}", app.mode);
    };
    assert_eq!(state.conflicting_files, left);
    assert!(app.status.is_error());
}

#[test]
fn stash_tool_finished_refreshes_stash_dialog_keeping_the_label() {
    let mut repo = MockRepo {
        conflicting_files: vec![std::path::PathBuf::from("b.txt")],
        ..MockRepo::default()
    };
    // handle_run_stash_tool reads the operation label off the current mode.
    let mut app = AppState {
        mode: AppMode::StashConflict(Box::new(StashConflictState {
            operation_label: "Drop".to_string(),
            conflicting_files: vec![],
            still_unresolved: true,
        })),
        ..Default::default()
    };
    let action = handle_run_stash_tool(&mut repo, &mut app, "Editor", Ok(ToolRun::Finished));
    assert!(matches!(action, LoopAction::Proceed));
    match &app.mode {
        AppMode::StashConflict(state) => {
            assert_eq!(state.operation_label, "Drop");
            assert_eq!(
                state.conflicting_files,
                vec![std::path::PathBuf::from("b.txt")]
            );
            assert!(!state.still_unresolved);
        }
        other => panic!("expected StashConflict mode, got {other:?}"),
    }
    assert!(
        app.status
            .message
            .as_deref()
            .unwrap_or("")
            .contains("Editor finished")
    );
}

fn undecided_binary(path: &str) -> git_tailor::repo::UndecidedConflict {
    git_tailor::repo::UndecidedConflict {
        path: path.into(),
        cause: git_tailor::repo::UnmarkedCause::Binary,
        on_disk: git_tailor::repo::ConflictSide::Ours,
    }
}

fn app_in_stash_conflict() -> AppState {
    AppState {
        mode: AppMode::StashConflict(Box::default()),
        ..Default::default()
    }
}

#[test]
fn only_the_second_continue_keeps_files_without_markers() {
    let undecided = vec![undecided_binary("a.bin")];
    let mut repo = MockRepo {
        undecided_files: undecided.clone(),
        ..MockRepo::default()
    };
    let mut app = app_in_stash_conflict();

    load_undecided_files(&repo, &mut app);
    assert_eq!(app.undecided_files.as_ref(), Some(&undecided));

    handle_autostash_continue(&mut repo, &mut app).unwrap();
    load_undecided_files(&repo, &mut app);
    assert!(matches!(&app.mode, AppMode::StashConflict(state) if state.still_unresolved));
    assert_eq!(app.undecided_files.as_ref(), Some(&undecided));
    assert_eq!(repo.undecided_files, undecided, "nothing kept unasked");

    handle_autostash_continue(&mut repo, &mut app).unwrap();
    assert!(matches!(app.mode, AppMode::CommitList));
}

/// The question is at the top, so a dialog scrolled down would hide it.
#[test]
fn a_dialog_that_starts_asking_is_scrolled_to_the_top() {
    let mut repo = MockRepo {
        undecided_files: vec![undecided_binary("a.bin")],
        ..MockRepo::default()
    };
    let mut app = app_in_stash_conflict();
    app.dialog.offset = 5;
    handle_autostash_continue(&mut repo, &mut app).unwrap();
    assert_eq!(app.dialog.offset, 0);
}

/// The dialog has only said that conflicts are left. The question comes once
/// the files with markers are out of the way.
#[test]
fn files_without_markers_are_not_kept_while_others_are_unresolved() {
    let undecided = vec![undecided_binary("a.bin")];
    let mut repo = MockRepo {
        undecided_files: undecided.clone(),
        conflicting_files: vec!["marked.txt".into()],
        ..MockRepo::default()
    };
    let mut app = app_in_stash_conflict();
    let mut press_enter = |repo: &mut MockRepo| {
        load_undecided_files(repo, &mut app);
        handle_autostash_continue(repo, &mut app).unwrap();
        matches!(app.mode, AppMode::CommitList)
    };

    assert!(!press_enter(&mut repo));
    assert!(!press_enter(&mut repo));
    assert_eq!(repo.undecided_files, undecided);

    repo.conflicting_files.clear();
    assert!(
        !press_enter(&mut repo),
        "the question has not been shown yet"
    );
    assert_eq!(repo.undecided_files, undecided);
    assert!(press_enter(&mut repo));
}

/// The answer would otherwise cover a file the user has just been working on.
#[test]
fn running_a_tool_withdraws_the_question() {
    let mut repo = MockRepo::default();
    let mut app = app_in_stash_conflict();
    if let AppMode::StashConflict(state) = &mut app.mode {
        state.still_unresolved = true;
    }
    app.undecided_files = Some(vec![undecided_binary("a.bin")]);

    handle_run_stash_tool(&mut repo, &mut app, "Editor", Ok(ToolRun::Finished));

    assert!(app.undecided_files.is_none(), "to be looked up again");
    assert!(matches!(&app.mode, AppMode::StashConflict(state) if !state.still_unresolved));
}
