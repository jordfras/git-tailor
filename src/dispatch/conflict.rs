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

// Side-effect handlers for resolving rebase and auto-stash conflicts: running
// the merge tool or editor, and continuing or aborting the paused operation.

use anyhow::Result;
use bstr::ByteSlice;
use git_tailor::app::{AppMode, AppState};
use git_tailor::repo::{
    AutostashContinue, BranchStatus, ConflictState, GitRepo, Resume, StashConflictState,
};
use git_tailor::{editor, mergetool};

use crate::dispatch::autofixup::apply_pending_autofixup_selection;
use crate::dispatch::{
    LoopAction, PendingAutofixupSelection, edit_message_suspended, handle_resume_outcome,
    is_blank_message, resume_failure, settle_autostash, settle_autostash_after_failure,
};
use crate::external_tool::with_tui_suspended;

pub(crate) fn handle_rebase_abort(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
    pending: &mut PendingAutofixupSelection,
    state: ConflictState,
) -> Result<LoopAction> {
    // Not the macro: on another branch, the abort's own refusal reopens the dialog.
    if let Err(e) = git_repo.refuse_if_journal_unusable() {
        app.set_error_message(format!("{e:#}"));
        return Ok(LoopAction::Proceed);
    }
    // Aborting unwinds the whole (possibly autofixup) operation back to its
    // original tip, so any pending cursor-restoration index no longer
    // applies — clear it rather than risk it leaking into a later reload.
    pending.clear();
    match git_repo.rebase_abort(&state) {
        Ok(()) => {
            let restored = git_repo.autostash_restore();
            let label = state.operation_label.to_lowercase();
            Ok(settle_autostash(
                app,
                restored,
                &state.operation_label,
                &format!("{} aborted", label.trim()),
                LoopAction::Reload,
            ))
        }
        Err(e) => {
            // The abort refused, so the conflict is still journaled — but
            // `handle_conflict_key` already dropped the mode to `CommitList` on
            // the way here, leaving no way back into the dialog.
            app.reenter_rebase_conflict_after_failure(
                state,
                resume_failure(format!("Abort failed: {e:#}"), &e),
                None,
            );
            Ok(LoopAction::Continue)
        }
    }
}

/// Ctrl-C: abort any rebase in progress, and put auto-stashed changes back so
/// the user's work is not stranded.
pub(crate) fn settle_before_force_quit(git_repo: &mut impl GitRepo, app: &AppState) {
    if let AppMode::RebaseConflict(ref state) = app.mode {
        let _ = git_repo.rebase_abort(state);
    }
    // One still to be recovered needs its auto-stash then, on its own branch.
    let to_be_recovered = match git_repo.interrupted_operation() {
        Ok(Some(operation)) => operation.branch_status != BranchStatus::MovedOn,
        Ok(None) => false,
        Err(_) => true,
    };
    if !to_be_recovered {
        let _ = git_repo.autostash_restore();
    }
}

/// Returns `state` if the conflict may be continued. Otherwise reopens the
/// conflict dialog with the reason, since the conflict is still journaled,
/// and returns `None`.
pub(crate) fn refuse_resume(
    git_repo: &impl GitRepo,
    app: &mut AppState,
    state: ConflictState,
) -> Option<ConflictState> {
    // A carry conflict's history is already written; continuing it only
    // settles the working tree.
    let refusal = if state.is_carry_conflict() {
        git_repo.refuse_if_journal_unusable()
    } else {
        git_repo.refuse_if_cannot_commit(git_tailor::repo::Authorship::Kept)
    };
    match refusal {
        Ok(()) => Some(state),
        Err(e) => {
            app.reenter_rebase_conflict_after_failure(
                state,
                resume_failure(format!("Cannot continue: {e:#}"), &e),
                None,
            );
            None
        }
    }
}

/// Keep the files without markers as they are, if that is what the dialog over
/// `files` was asking.
fn keep_confirmed_files(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
    still_unresolved: bool,
    files: &[std::path::PathBuf],
) {
    if !app.asks_to_keep_undecided(still_unresolved, files) {
        return;
    }
    if let Err(e) = git_repo.keep_undecided_conflicts(files) {
        app.set_error_message(format!("Could not keep the files as they are: {e:#}"));
    }
}

/// Look up the files the open conflict dialog has to explain, unless that is
/// done. Called before each frame, since a conflict can open from anywhere.
pub(crate) fn load_undecided_files(git_repo: &impl GitRepo, app: &mut AppState) {
    let in_conflict = matches!(
        app.mode,
        AppMode::RebaseConflict(_) | AppMode::StashConflict(_)
    );
    if !in_conflict || app.undecided_files.is_some() {
        return;
    }
    let files = git_repo.undecided_conflicts().unwrap_or_else(|e| {
        app.set_error_message(format!("Could not check the conflicted files: {e:#}"));
        Vec::new()
    });
    app.undecided_files = Some(files);
}

pub(crate) fn handle_rebase_continue(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
    pending: &mut PendingAutofixupSelection,
    state: ConflictState,
    terminal_guard: &mut crate::terminal_guard::TerminalGuard,
    kb_enhanced: bool,
) -> Result<LoopAction> {
    let Some(state) = refuse_resume(git_repo, app, state) else {
        return Ok(LoopAction::Continue);
    };
    keep_confirmed_files(
        git_repo,
        app,
        state.still_unresolved,
        &state.conflicting_files,
    );
    let is_autofixup = state.autofixup_context.is_some();
    let _ = git_repo.auto_stage_resolved_conflicts(&state.files_to_stage());
    if let Resume::Squash(ref ctx) = state.resume {
        let original_oid = state.original_branch_oid.clone();
        let ctx_clone = ctx.clone();
        let conflict_files = git_repo.read_conflicting_files();
        if !conflict_files.is_empty() {
            app.enter_rebase_conflict(state.with_files_left(conflict_files, true));
            return Ok(LoopAction::Continue);
        }
        // An autofixup batch never pauses for interactive editing per pair
        // (the confirmation dialog is the only prompt) — squash!-mode
        // conflicts keep the non-interactive combined message computed up
        // front, the same as fixup!-mode already does.
        let final_msg = if ctx.squash_mode.keeps_target_message() || is_autofixup {
            ctx.combined_message.clone()
        } else {
            // Seeded from what the user wrote last time when a previous attempt
            // failed: the retry the dialog invites should not silently discard
            // the message and start from the computed default again.
            let combined = app
                .resume_message
                .clone()
                .unwrap_or_else(|| ctx.combined_message.clone());
            let editor_result =
                edit_message_suspended(git_repo, terminal_guard, kb_enhanced, combined.as_bstr());
            match editor_result {
                Err(e) => {
                    let headline = format!("Editor error: {e:#}");
                    return Ok(abandon_resume(
                        git_repo,
                        app,
                        &state,
                        headline,
                        LoopAction::Reload,
                    ));
                }
                Ok(msg) if is_blank_message(msg.as_bstr()) => {
                    let label = &state.operation_label;
                    let headline = format!("{label} aborted: empty commit message");
                    return Ok(abandon_resume(
                        git_repo,
                        app,
                        &state,
                        headline,
                        LoopAction::Continue,
                    ));
                }
                Ok(msg) => msg,
            }
        };
        // Named after the operation, not its source: resuming here knows only
        // that a squash or a fixup is finishing, and it may well have started
        // from a working-tree row rather than a commit.
        let success_msg = format!("{} complete", state.operation_label);
        let outcome = git_repo.squash_finalize(
            &ctx_clone,
            final_msg.as_bstr(),
            &original_oid,
            state.autofixup_context.as_ref(),
        );
        let result = handle_resume_outcome(
            git_repo,
            app,
            outcome,
            &success_msg,
            &state,
            Some(final_msg),
        );
        return Ok(apply_pending_autofixup_selection(
            pending,
            is_autofixup,
            result,
        ));
    }
    let success_msg = continued_message(&state);
    let outcome = git_repo.rebase_continue(&state);
    let result = handle_resume_outcome(git_repo, app, outcome, &success_msg, &state, None);
    Ok(apply_pending_autofixup_selection(
        pending,
        is_autofixup,
        result,
    ))
}

/// What to report once `state` has been continued to its end.
///
/// A carry conflict finishes the fold it belongs to, not a commit: the rewrite
/// landed before the dialog opened, and what the user just resolved is where the
/// other row's changes ended up. An autofixup finishes its batch.
fn continued_message(state: &ConflictState) -> String {
    if state.is_carry_conflict() || state.autofixup_context.is_some() {
        format!("{} complete", state.operation_label)
    } else {
        format!("Commit {} complete", state.operation_label.to_lowercase())
    }
}

/// Outcome of running an external conflict-resolution tool.
pub(crate) enum ToolRun {
    /// The tool ran to completion (the merge tool finished, or the editor closed).
    Finished,
    /// No merge tool is configured.
    NoMergeTool,
}

/// Suspend the TUI and run the merge tool over `files`. Either failure —
/// suspending/restoring the TUI, or the merge tool itself — comes back as `Err`
/// for the caller to show; neither is fatal.
pub(crate) fn run_mergetool_suspended(
    git_repo: &mut impl GitRepo,
    files: &[std::path::PathBuf],
    terminal_guard: &mut crate::terminal_guard::TerminalGuard,
    kb_enhanced: bool,
) -> Result<ToolRun> {
    let terminal_bg = terminal_guard.background();
    with_tui_suspended(terminal_guard.terminal(), kb_enhanced, terminal_bg, || {
        Ok(if mergetool::run_mergetool(git_repo, files)? {
            ToolRun::Finished
        } else {
            ToolRun::NoMergeTool
        })
    })?
}

/// Suspend the TUI and open each of `files` in `$EDITOR`. Either failure —
/// suspending/restoring the TUI, or the editor itself — comes back as `Err` for
/// the caller to show; neither is fatal.
pub(crate) fn run_editor_suspended(
    git_repo: &mut impl GitRepo,
    files: &[std::path::PathBuf],
    terminal_guard: &mut crate::terminal_guard::TerminalGuard,
    kb_enhanced: bool,
) -> Result<ToolRun> {
    let workdir = git_repo.workdir();
    let terminal_bg = terminal_guard.background();
    with_tui_suspended(terminal_guard.terminal(), kb_enhanced, terminal_bg, || {
        let workdir =
            workdir.ok_or_else(|| anyhow::anyhow!("repository has no working directory"))?;
        for file_path in files {
            editor::open_file_in_editor(git_repo, &workdir.join(file_path))?;
        }
        Ok(ToolRun::Finished)
    })?
}

/// Refresh the conflict dialog after a tool ran over the files: rebuild the mode
/// via `build_mode` (given the still-conflicting files) and set the banner, or
/// report "no merge tool" / a tool failure. Shared by the rebase-conflict and
/// auto-stash-conflict paths, which differ only in the mode they rebuild. Takes
/// the tool's already-computed outcome, so it does no TUI work of its own.
fn finish_conflict_tool(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
    tool_name: &str,
    outcome: Result<ToolRun>,
    build_mode: impl FnOnce(Vec<std::path::PathBuf>) -> AppMode,
) -> LoopAction {
    // Even a tool that failed may have changed them.
    app.undecided_files = None;
    match outcome {
        Ok(ToolRun::Finished) => {
            app.mode = build_mode(git_repo.read_conflicting_files());
            app.set_success_message(format!(
                "{tool_name} finished \u{2014} press Enter when done or Esc to abort"
            ));
        }
        Ok(ToolRun::NoMergeTool) => {
            app.set_error_message("No merge tool configured (set merge.tool in git config)");
        }
        Err(e) => {
            app.mode = build_mode(git_repo.read_conflicting_files());
            app.set_error_message(format!("{tool_name} failed: {e:#}"));
        }
    }
    LoopAction::Proceed
}

/// Abort the paused operation `state` when resuming it cannot go on, put the
/// auto-stash back and report `headline`. An abort that is refused leaves the
/// operation paused, so the dialog stays and the stash stays put.
pub(super) fn abandon_resume(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
    state: &ConflictState,
    headline: String,
    done: LoopAction,
) -> LoopAction {
    if let Err(e) = git_repo.rebase_abort(state) {
        app.reenter_rebase_conflict_after_failure(
            state.clone(),
            resume_failure(format!("{headline}. Abort failed: {e:#}"), &e),
            None,
        );
        return LoopAction::Continue;
    }
    settle_autostash_after_failure(git_repo, app, &state.operation_label, headline, done)
}

/// Refresh the rebase-conflict dialog after `tool_name` ran (its `outcome` passed
/// in), with the remaining conflicts.
pub(crate) fn handle_run_conflict_tool(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
    conflict_state: ConflictState,
    tool_name: &str,
    outcome: Result<ToolRun>,
) -> LoopAction {
    finish_conflict_tool(git_repo, app, tool_name, outcome, |new_files| {
        AppMode::RebaseConflict(Box::new(conflict_state.with_files_left(new_files, false)))
    })
}

/// Refresh the auto-stash-conflict dialog after `tool_name` ran (its `outcome`
/// passed in), with the remaining conflicts.
pub(crate) fn handle_run_stash_tool(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
    tool_name: &str,
    outcome: Result<ToolRun>,
) -> LoopAction {
    let operation_label = match &app.mode {
        AppMode::StashConflict(s) => s.operation_label.clone(),
        _ => String::new(),
    };
    finish_conflict_tool(git_repo, app, tool_name, outcome, |new_files| {
        AppMode::StashConflict(Box::new(StashConflictState {
            operation_label,
            conflicting_files: new_files,
            still_unresolved: false,
        }))
    })
}

/// Finish a conflicting auto-stash reapply: drop the stash if everything is
/// resolved, otherwise refresh the dialog with the remaining conflicts.
pub(crate) fn handle_autostash_continue(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
) -> Result<LoopAction> {
    let StashConflictState {
        operation_label,
        conflicting_files,
        still_unresolved,
    } = match &app.mode {
        AppMode::StashConflict(state) => state.as_ref().clone(),
        _ => StashConflictState::default(),
    };
    keep_confirmed_files(git_repo, app, still_unresolved, &conflicting_files);
    match git_repo.autostash_conflict_continue() {
        Ok(AutostashContinue::Resolved) => {
            app.mode = AppMode::CommitList;
            app.set_success_message("Auto-stash conflict resolved");
            Ok(LoopAction::ReloadPreserving)
        }
        Ok(AutostashContinue::StillUnresolved { files }) => {
            app.enter_stash_conflict(StashConflictState {
                operation_label,
                conflicting_files: files,
                still_unresolved: true,
            });
            Ok(LoopAction::Continue)
        }
        Err(e) => {
            app.set_error_message(format!("Failed to finish auto-stash: {e:#}"));
            Ok(LoopAction::Continue)
        }
    }
}

/// Abort a conflicting auto-stash reapply: rewind the whole operation and put
/// the user's original dirty changes back.
pub(crate) fn handle_autostash_abort(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
) -> Result<LoopAction> {
    let label = match &app.mode {
        AppMode::StashConflict(s) => s.operation_label.to_lowercase(),
        _ => String::new(),
    };
    match git_repo.autostash_conflict_abort() {
        Ok(()) => {
            app.mode = AppMode::CommitList;
            app.set_success_message(format!(
                "{} aborted \u{2014} changes restored",
                label.trim()
            ));
            Ok(LoopAction::Reload)
        }
        Err(e) => {
            app.set_error_message(format!("Abort failed: {e:#}"));
            Ok(LoopAction::Continue)
        }
    }
}
