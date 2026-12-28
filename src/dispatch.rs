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

// Action dispatch: turn the [`AppAction`] a view module requested into the git
// side effect that carries it out. Each operation's handler lives in a
// per-operation submodule; the shared control-flow helpers live here.

mod autofixup;
mod conflict;
mod edit;
mod rewrite;
mod split;
mod staging;
mod undo;

#[cfg(test)]
mod tests;

use anyhow::Result;
use bstr::{BStr, BString};
use git_tailor::Oid;
use git_tailor::app::{AppAction, AppState, ResumeFailure};
use git_tailor::editor;
use git_tailor::repo::{
    AutostashRestore, BranchMoved, GitRepo, LandedPartway, RebaseOutcome, StageOutcome,
    StashConflictState,
};
use git_tailor::views;

use crate::external_tool::with_tui_suspended;
use crate::progress_screen::ProgressScreen;

use autofixup::{
    handle_execute_autofixup, handle_prepare_autofixup_confirm,
    handle_prepare_autofixup_edit_message,
};
use conflict::{
    handle_autostash_abort, handle_autostash_continue, handle_rebase_abort, handle_rebase_continue,
    handle_run_conflict_tool, handle_run_stash_tool, run_editor_suspended, run_mergetool_suspended,
};
pub(crate) use conflict::{load_undecided_files, settle_before_force_quit};
use edit::handle_execute_edit;
use rewrite::{
    handle_execute_drop, handle_execute_move, handle_prepare_reword, handle_prepare_squash,
};
use split::{
    execute_split, handle_execute_split_out_files, handle_execute_split_out_hunks,
    handle_prepare_split, handle_prepare_split_out_files, handle_prepare_split_out_hunks,
};
use staging::{handle_commit_staged, handle_stage_all, handle_unstage_all};
use undo::{handle_redo, handle_undo};

/// Loop-control signal returned by [`dispatch_action`].
pub(crate) enum LoopAction {
    /// Skip the rest of this iteration (equivalent to `continue` in the loop).
    Continue,
    /// Fall through to the post-dispatch checks (e.g. `should_quit`).
    Proceed,
    /// Reload commits from HEAD, preserving the current selection index.
    ReloadPreserving,
    /// Reload commits from HEAD, resetting selection to the natural position.
    Reload,
    /// Reload commits from HEAD, selecting a specific (clamped) index —
    /// for operations where "the same index" isn't a good proxy for "the
    /// same commit" (e.g. autofixup, which can remove several commits
    /// scattered through the list in one batch).
    ReloadSelecting(usize),
}

/// Precomputed target selection index for an in-progress autofixup batch that
/// hit a conflict, carried across the conflict-resolution round trip (possibly
/// several, if more than one pair conflicts) so the cursor still lands on the
/// right commit once the whole batch finally completes.
///
/// Owned by the event loop rather than `AppState`: it is meaningful only
/// between one dispatch handler and another, and it must not reach the on-disk
/// journal — an index into the in-memory commit list would be nonsense after a
/// crash rebuilt that list.
#[derive(Default)]
pub(crate) struct PendingAutofixupSelection(Option<usize>);

impl PendingAutofixupSelection {
    /// Remember where the cursor should land, or `None` when there is nothing
    /// sensible to restore (e.g. the selection was a synthetic row).
    pub(crate) fn set(&mut self, index: Option<usize>) {
        self.0 = index;
    }

    pub(crate) fn take(&mut self) -> Option<usize> {
        self.0.take()
    }

    pub(crate) fn clear(&mut self) {
        self.0 = None;
    }
}

/// The tip the commit list was loaded from, while HEAD is still on it — the
/// same commit, on the same branch. Otherwise `None`, having said why.
///
/// Taken before an operation does anything — stash, editor, dialog — so a
/// refusal costs nothing; the repository refuses too, but only once that work
/// is done.
pub(crate) fn listed_tip(git_repo: &impl GitRepo, app: &mut AppState) -> Option<Oid> {
    let head = git_repo
        .head_oid()
        .and_then(|oid| Ok((oid, git_repo.head_branch()?)));
    match head {
        Ok((oid, branch)) if oid == app.list.tip && branch == app.list.branch => Some(oid),
        Ok(_) => {
            app.set_error_message(
                "The branch moved, or another is checked out, since this list was loaded \
                 — press R to reload",
            );
            None
        }
        Err(e) => {
            app.set_error_message(format!("Failed to get HEAD: {e:#}"));
            None
        }
    }
}

/// Refuse an operation the journal cannot record, setting an error message and
/// returning `LoopAction::Proceed` from the enclosing function.
///
/// Belongs at the top of the handler, ahead of the stash, the editor and the
/// dialog, because that is where a refusal costs the user nothing — the journal
/// is otherwise first touched where the operation writes it, which for a rewrite
/// is after the branch has moved. Every handler that reaches a `RepoWrite`
/// method owes this; the two whose return type does not fit a macro spell it out
/// instead. Used by the dispatch handlers; `LoopAction` must be in scope at the
/// call site.
#[macro_export]
macro_rules! refuse_unrecordable_or_bail {
    ($git_repo:expr, $app:expr) => {
        if let Err(e) = $git_repo
            .refuse_if_journal_unusable()
            .and_then(|()| $git_repo.refuse_if_operation_interrupted())
        {
            $app.set_error_message(format!("{e:#}"));
            return Ok(LoopAction::Proceed);
        }
    };
}

/// [`refuse_unrecordable_or_bail`] for the handlers of operations that may
/// write a commit: see `RepoWrite::refuse_if_cannot_commit`. A rewrite unless
/// an `Authorship` says otherwise.
#[macro_export]
macro_rules! refuse_uncommittable_or_bail {
    ($git_repo:expr, $app:expr) => {
        $crate::refuse_uncommittable_or_bail!($git_repo, $app, git_tailor::repo::Authorship::Kept);
    };
    ($git_repo:expr, $app:expr, $authorship:expr) => {
        if let Err(e) = $git_repo
            .refuse_if_cannot_commit($authorship)
            .and_then(|()| $git_repo.refuse_if_operation_interrupted())
        {
            $app.set_error_message(format!("{e:#}"));
            return Ok(LoopAction::Proceed);
        }
    };
}

/// [`refuse_uncommittable_or_bail`], then set the working tree aside for the
/// operation. For the handlers that stash unconditionally.
#[macro_export]
macro_rules! start_operation_or_bail {
    ($git_repo:expr, $app:expr) => {
        $crate::refuse_uncommittable_or_bail!($git_repo, $app);
        if let Err(e) = $git_repo.autostash_save() {
            $app.set_error_message(format!("Auto-stash failed: {e:#}"));
            return Ok(LoopAction::Proceed);
        }
    };
}

/// Handle the side effects requested by a view-module action. Returns whether
/// the caller should `continue` the event loop or fall through to the
/// post-dispatch checks.
pub(crate) fn dispatch_action(
    result: AppAction,
    app: &mut AppState,
    git_repo: &mut impl GitRepo,
    pending_autofixup: &mut PendingAutofixupSelection,
    terminal_guard: &mut crate::terminal_guard::TerminalGuard,
    kb_enhanced: bool,
) -> Result<LoopAction> {
    match result {
        AppAction::Handled => {}
        AppAction::Quit => app.should_quit = true,
        AppAction::ReloadCommits => return Ok(LoopAction::Reload),
        AppAction::LoadDetailDiff => views::commit_detail::load_diff(git_repo, app),
        AppAction::PrepareSplit {
            strategy,
            commit_oid,
        } => {
            let mut screen = ProgressScreen::new(terminal_guard, "Split Per Hunk Group");
            let action = handle_prepare_split(git_repo, app, strategy, commit_oid, &mut screen);
            screen.finish()?;
            return action;
        }
        AppAction::ExecuteSplit {
            strategy,
            commit_oid,
            head_oid,
        } => {
            let mut screen = ProgressScreen::new(terminal_guard, "Split Per Hunk Group");
            let action =
                execute_split(git_repo, app, strategy, &commit_oid, &head_oid, &mut screen);
            screen.finish()?;
            return Ok(action);
        }
        AppAction::PrepareSplitOutFiles { commit_oid } => {
            return handle_prepare_split_out_files(git_repo, app, commit_oid);
        }
        AppAction::ExecuteSplitOutFiles {
            commit_oid,
            file_paths,
        } => return handle_execute_split_out_files(git_repo, app, commit_oid, file_paths),
        AppAction::PrepareSplitOutHunks {
            commit_oid,
            context_lines,
        } => {
            return handle_prepare_split_out_hunks(git_repo, app, commit_oid, context_lines);
        }
        AppAction::ExecuteSplitOutHunks {
            commit_oid,
            hunks,
            context_lines,
        } => {
            return handle_execute_split_out_hunks(git_repo, app, commit_oid, hunks, context_lines);
        }
        AppAction::PrepareDropConfirm {
            commit_oid,
            commit_summary,
        } => {
            let Some(head_oid) = listed_tip(git_repo, app) else {
                return Ok(LoopAction::Continue);
            };
            app.enter_drop_confirm(commit_oid, commit_summary, head_oid);
        }
        AppAction::ExecuteDrop {
            commit_oid,
            head_oid,
        } => return handle_execute_drop(git_repo, app, commit_oid, head_oid),
        AppAction::ExecuteEdit {
            commit_oid,
            commit_summary,
        } => {
            return handle_execute_edit(
                git_repo,
                app,
                commit_oid,
                commit_summary,
                terminal_guard,
                kb_enhanced,
            );
        }
        AppAction::RebaseContinue(state) => {
            return handle_rebase_continue(
                git_repo,
                app,
                pending_autofixup,
                state,
                terminal_guard,
                kb_enhanced,
            );
        }
        AppAction::RebaseAbort(state) => {
            return handle_rebase_abort(git_repo, app, pending_autofixup, state);
        }
        AppAction::RunMergetool {
            files,
            conflict_state,
        } => {
            let outcome = run_mergetool_suspended(git_repo, &files, terminal_guard, kb_enhanced);
            return Ok(handle_run_conflict_tool(
                git_repo,
                app,
                conflict_state,
                "Merge tool",
                outcome,
            ));
        }
        AppAction::RunEditor {
            files,
            conflict_state,
        } => {
            let outcome = run_editor_suspended(git_repo, &files, terminal_guard, kb_enhanced);
            return Ok(handle_run_conflict_tool(
                git_repo,
                app,
                conflict_state,
                "Editor",
                outcome,
            ));
        }
        AppAction::AutostashContinue => return handle_autostash_continue(git_repo, app),
        AppAction::AutostashAbort => return handle_autostash_abort(git_repo, app),
        AppAction::RunMergetoolForStash { files } => {
            let outcome = run_mergetool_suspended(git_repo, &files, terminal_guard, kb_enhanced);
            return Ok(handle_run_stash_tool(git_repo, app, "Merge tool", outcome));
        }
        AppAction::RunEditorForStash { files } => {
            let outcome = run_editor_suspended(git_repo, &files, terminal_guard, kb_enhanced);
            return Ok(handle_run_stash_tool(git_repo, app, "Editor", outcome));
        }
        AppAction::PrepareReword { commit_oid } => {
            return handle_prepare_reword(git_repo, app, commit_oid, terminal_guard, kb_enhanced);
        }
        AppAction::PrepareSquash {
            source,
            target_oid,
            squash_mode,
        } => {
            return handle_prepare_squash(
                git_repo,
                app,
                source,
                target_oid,
                squash_mode,
                terminal_guard,
                kb_enhanced,
            );
        }
        AppAction::ExecuteMove {
            source_oid,
            insert_after_oid,
        } => return handle_execute_move(git_repo, app, source_oid, insert_after_oid),
        AppAction::PrepareAutofixupConfirm => {
            return handle_prepare_autofixup_confirm(git_repo, app);
        }
        AppAction::PrepareAutofixupEditMessage { group } => {
            return handle_prepare_autofixup_edit_message(
                git_repo,
                app,
                &group,
                terminal_guard,
                kb_enhanced,
            );
        }
        AppAction::ExecuteAutofixup {
            head_oid,
            reference_oid,
            pairs,
            message_overrides,
        } => {
            return handle_execute_autofixup(
                git_repo,
                app,
                pending_autofixup,
                head_oid,
                reference_oid,
                pairs,
                message_overrides,
            );
        }
        AppAction::StageAll => return handle_stage_all(git_repo, app),
        AppAction::UnstageAll => return handle_unstage_all(git_repo, app),
        AppAction::PrepareCommitStaged => {
            return handle_commit_staged(git_repo, app, terminal_guard, kb_enhanced);
        }
        AppAction::Undo => return handle_undo(git_repo, app),
        AppAction::Redo => return handle_redo(git_repo, app),
    }
    Ok(LoopAction::Proceed)
}

/// Report a stage-all / unstage-all outcome. A change triggers a reload so the
/// synthetic Staged/Unstaged rows refresh; a no-op leaves the view untouched.
pub(crate) fn report_stage_outcome(
    app: &mut AppState,
    outcome: Result<StageOutcome>,
    changed_msg: &str,
    noop_msg: &str,
) -> LoopAction {
    match outcome {
        Ok(StageOutcome::Changed) => {
            app.set_success_message(changed_msg.to_string());
            LoopAction::Reload
        }
        Ok(StageOutcome::NoOp) => {
            app.set_success_message(noop_msg.to_string());
            LoopAction::Proceed
        }
        Err(e) => {
            app.set_error_message(format!("{e:#}"));
            LoopAction::Proceed
        }
    }
}

/// Settle the auto-stash after an operation completed. On a clean reapply, show
/// `success` and return `done`. On a conflict, open the stash-conflict dialog
/// (Esc there aborts the whole operation). On an unexpected restore error, warn
/// the user that the stash was not restored.
///
/// `op_label` titles the conflict dialog (e.g. "Drop" → "after drop").
pub(crate) fn settle_autostash(
    app: &mut AppState,
    restored: Result<AutostashRestore>,
    op_label: &str,
    success: &str,
    done: LoopAction,
) -> LoopAction {
    match restored {
        Ok(AutostashRestore::Done) => {
            app.set_success_message(success.to_string());
            done
        }
        Ok(AutostashRestore::Conflict { files }) => {
            app.enter_stash_conflict(StashConflictState {
                operation_label: op_label.to_string(),
                conflicting_files: files,
                still_unresolved: false,
            });
            LoopAction::Continue
        }
        Err(e) => {
            app.set_error_message(format!("{success}; auto-stash NOT restored: {e:#}"));
            done
        }
    }
}

/// Restore the auto-stash after an operation that did **not** complete, folding
/// the result into what the user is told.
///
/// `let _ = autostash_restore()` is never right here. The user's tracked
/// changes are sitting in the stash, and if putting them back fails or clashes,
/// reporting only that the operation failed leaves them with no idea where
/// their work went — which is how work got stranded in the stash before.
///
/// This path also stopped being rare: refusing rather than overwriting an
/// untracked file is now an ordinary outcome, and a refusal arrives here.
pub(crate) fn settle_autostash_after_failure(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
    op_label: &str,
    headline: String,
    done: LoopAction,
) -> LoopAction {
    match git_repo.autostash_restore() {
        Ok(AutostashRestore::Done) => {
            app.set_error_message(headline);
            done
        }
        Ok(AutostashRestore::Conflict { files }) => {
            // Conflict markers are on disk, so resolving them is the urgent
            // thing and the dialog wins — but say what failed on the way in.
            app.set_error_message(format!(
                "{headline} — and your auto-stashed changes clashed coming back"
            ));
            app.enter_stash_conflict(StashConflictState {
                operation_label: op_label.to_string(),
                conflicting_files: files,
                still_unresolved: false,
            });
            LoopAction::Continue
        }
        Err(restore_err) => {
            app.set_error_message(format!(
                "{headline} — and your auto-stashed changes could not be restored: \
                 {restore_err:#}. They are still in `git stash list`"
            ));
            done
        }
    }
}

/// Whether an edited commit message is empty once ASCII whitespace is
/// trimmed from both ends — the signal to cancel the operation rather than
/// write a message nobody typed.
pub(crate) fn is_blank_message(message: &BStr) -> bool {
    message.trim_ascii().is_empty()
}

/// Suspend the TUI and run the user's `$EDITOR` seeded with `seed`, returning the
/// edited message. Either failure — suspending/restoring the TUI, or the editor
/// process itself — comes back as `Err` for the caller to show; neither is
/// fatal.
pub(crate) fn edit_message_suspended(
    git_repo: &mut impl GitRepo,
    terminal_guard: &mut crate::terminal_guard::TerminalGuard,
    kb_enhanced: bool,
    seed: &BStr,
) -> Result<BString> {
    let terminal_bg = terminal_guard.background();
    with_tui_suspended(terminal_guard.terminal(), kb_enhanced, terminal_bg, || {
        editor::edit_message_in_editor(git_repo, seed)
    })?
}

/// Like [`handle_rebase_outcome`], but for an outcome that came from *resuming*
/// a paused conflict.
///
/// Only the failure arm differs: a resume that fails in place leaves the
/// conflict journaled and the branch parked, so falling back to the commit list
/// would show history the branch has moved off, with no way back into the
/// dialog. The auto-stash stays deferred for the same reason.
pub(crate) fn handle_resume_outcome(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
    outcome: anyhow::Result<RebaseOutcome>,
    success_msg: &str,
    state: &git_tailor::repo::ConflictState,
    retry_message: Option<BString>,
) -> LoopAction {
    let op_label = &state.operation_label;
    match outcome {
        // The repository recorded what landed and dropped the conflict, so the
        // dialog would offer to resume something that is over.
        Err(e) if landed_partway(&e) => settle_autostash_after_failure(
            git_repo,
            app,
            op_label,
            format!("{op_label} failed: {e:#}"),
            LoopAction::Reload,
        ),
        Err(e) => {
            // `Continue`, not a reload: `load_with_progress` ends by setting
            // `AppMode::CommitList`, so reloading here would throw away the
            // dialog this just put back. The list behind it is refreshed when
            // the operation resolves or aborts, both of which reload.
            app.reenter_rebase_conflict_after_failure(
                state.clone(),
                resume_failure(format!("{e:#}"), &e),
                retry_message,
            );
            LoopAction::Continue
        }
        ok => handle_rebase_outcome(git_repo, app, ok, op_label, success_msg),
    }
}

/// Why resuming failed, as the conflict dialog shows it.
pub(crate) fn resume_failure(why: String, e: &anyhow::Error) -> ResumeFailure {
    ResumeFailure {
        why,
        branch_moved: e.downcast_ref::<BranchMoved>().is_some(),
    }
}

/// Whether a failed operation had already moved the branch, so the list on
/// screen no longer shows it.
pub(crate) fn landed_partway(e: &anyhow::Error) -> bool {
    e.downcast_ref::<LandedPartway>().is_some()
}

/// What follows a failure: `otherwise`, unless the branch moved and the list
/// has to be reloaded to show it.
pub(crate) fn after_failure(e: &anyhow::Error, otherwise: LoopAction) -> LoopAction {
    if landed_partway(e) {
        LoopAction::ReloadPreserving
    } else {
        otherwise
    }
}

/// Reduce a rebase result to its UI side effect.
///
/// On success, sets a status message and returns `LoopAction::ReloadPreserving`
/// so the caller can trigger a reload with the selection preserved. On conflict,
/// enters conflict mode. On error, sets an error message.
pub(crate) fn handle_rebase_outcome(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
    outcome: anyhow::Result<RebaseOutcome>,
    op_label: &str,
    success_msg: &str,
) -> LoopAction {
    match outcome {
        Ok(RebaseOutcome::Complete) => {
            // Operation finished — reapply any auto-stash, opening the
            // resolution dialog if it conflicts.
            settle_autostash(
                app,
                git_repo.autostash_restore(),
                op_label,
                success_msg,
                LoopAction::ReloadPreserving,
            )
        }
        Ok(RebaseOutcome::Conflict(state)) => {
            // Defer the auto-stash restore until the conflict is resolved/aborted.
            app.enter_rebase_conflict(*state);
            LoopAction::Continue
        }
        Err(e) => {
            // The operation did not complete — restore the working tree.
            let done = after_failure(&e, LoopAction::Proceed);
            settle_autostash_after_failure(
                git_repo,
                app,
                op_label,
                format!("{op_label} failed: {e:#}"),
                done,
            )
        }
    }
}
