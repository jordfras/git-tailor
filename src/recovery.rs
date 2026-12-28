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

//! Startup recovery: work out what a previous run was killed in the middle of
//! and either undo it, offer to resume it, or say why neither is safe.
//!
//! Every decision here turns on whether the journal still describes the
//! repository in front of us. A record whose branch has moved on describes
//! something that happened before the user's later work, and acting on it would
//! take that work with it.

use git_tailor::app::{AppMode, AppState};
use git_tailor::repo::{
    AutostashRestore, BranchStatus, ConflictState, GitRepo, InProgress, JournalStatus, LiftedRow,
    StashConflictState,
};

/// Why the TUI must not open on this journal, as the message to print, or
/// `None` when it may. Each refusal would otherwise drop the user into a
/// confusing half-finished state.
///
/// Matched variant by variant rather than with a `_` arm: a status nobody has
/// decided about must not default to opening anyway.
pub(crate) fn journal_refusal(git_repo: &mut impl GitRepo) -> anyhow::Result<Option<String>> {
    Ok(match git_repo.read_journal()? {
        JournalStatus::UpgradeInterrupted { op } => Some(format!(
            "git-tailor was upgraded while \"{op}\" was interrupted mid-operation.\n\
             This version cannot resume it. Finish it with the previous git-tailor, \
             or run `gt --clean-journal` to discard it and start fresh — any \
             uncommitted work it recorded is kept, and `gt --list-rescued` \
             shows it."
        )),
        // The journal is the only record of what the repository is in the middle
        // of, and every operation starts by reading it to add to it. Opening
        // anyway means the first write defaults the document and puts that over
        // the file — taking an auto-stash record, and the only reference to the
        // stash holding the user's uncommitted changes, with it.
        JournalStatus::Corrupt(why) => Some(format!(
            "git-tailor cannot read its operation journal: {why}\n\
             Nothing can run against a journal it cannot add to. Run \
             `gt --clean-journal` to discard it — it keeps any uncommitted \
             work it can still find, and `git stash list` holds what was \
             stashed for an operation. `gt --static` browses without it."
        )),
        // Reading it is not the problem; adding to it is. Every write goes
        // through the current schema, so the first one would rewrite a document
        // this build cannot represent as one it can — and an in-progress record
        // naming a variant it has never heard of fails the whole read anyway,
        // which is the case above.
        JournalStatus::NewerVersion(version) => Some(format!(
            "git-tailor's operation journal was written by a newer version \
             (format v{version}), which this one cannot add to.\n\
             Upgrade git-tailor, or run `gt --clean-journal` to discard the \
             journal — any uncommitted work it recorded is kept, and \
             `gt --list-rescued` shows it. `gt --static` browses without it."
        )),
        JournalStatus::Recovered(_) | JournalStatus::None => None,
    })
}

/// On startup, detect an operation a previous run was killed in the middle of
/// (from the persisted journal) and surface a recovery prompt — or inform the
/// user when the journal can't be used.
pub(crate) fn check_journal_recovery(git_repo: &mut impl GitRepo, app: &mut AppState) {
    // Drop undo/redo history (and its gc-pin refs) left stale by external
    // history changes, so it doesn't clutter the journal or tools like gitk.
    let _ = git_repo.prune_stale_journal();

    // Not even the auto-stash is restored: it belongs to that operation. An
    // unreadable journal is reported below.
    let interrupted = git_repo.interrupted_operation().ok().flatten();
    if let Some(waiting) = &interrupted
        && matches!(
            waiting.branch_status,
            BranchStatus::NotCheckedOut | BranchStatus::Missing
        )
    {
        app.set_error_message(waiting.to_string());
        return;
    }
    let outdated = interrupted.is_none_or(|it| it.branch_status == BranchStatus::MovedOn);

    // Set when a recovered Edit's abort fails, so the branch is left wherever
    // the crash left it rather than back at the edit's original tip — the
    // trailing auto-stash restore below has to know not to reapply a stash
    // taken against a tree that no longer matches.
    let mut edit_abort_failed = false;

    // Set when the journal is not this build's to use — unreadable, or from a
    // version it cannot represent. The restore below has to stay off it: it
    // reads the same journal to find the stash, so it either fails and leaves
    // its own message where the report should be, or parses a document it will
    // then write back as this version.
    let mut journal_unusable = false;

    match git_repo.read_journal() {
        Ok(JournalStatus::Recovered(record)) => match *record {
            InProgress::Edit(_) => edit_abort_failed = !recover_edit(git_repo, app),
            InProgress::WorktreeSquash(snapshot) => recover_fold(git_repo, app, snapshot, outdated),
            InProgress::Conflict(state) => recover_conflict(git_repo, app, *state, outdated),
        },
        // Handled before the TUI starts (see main): those paths bail out early,
        // so reaching here would be a bug. Nothing to do but keep away from the
        // file — a journal this build cannot represent is one the restore below
        // would rewrite as this version, or delete.
        Ok(JournalStatus::UpgradeInterrupted { .. }) | Ok(JournalStatus::NewerVersion(_)) => {
            journal_unusable = true;
        }
        // Also refused before the TUI starts, so getting here means the journal
        // became unreadable between that read and this one. Nothing is ignored:
        // every operation needs to add to it, and will refuse.
        Ok(JournalStatus::Corrupt(e)) => {
            journal_unusable = true;
            app.set_error_message(format!(
                "Cannot read the operation journal: {e}. Nothing can run against \
                 it — restart, or run `gt --clean-journal` to discard it"
            ));
        }
        Ok(JournalStatus::None) => {}
        Err(e) => {
            journal_unusable = true;
            app.set_error_message(format!("Failed to read operation journal: {e:#}"));
        }
    }

    // A leftover auto-stash with no operation to recover (e.g. a crash after the
    // op finished but before the stash was reapplied) — restore it now. If it
    // conflicts (or a previous run already left markers), open the resolution
    // dialog so the user can finish or abort rather than being stuck.
    if !edit_abort_failed && !journal_unusable && !matches!(app.mode, AppMode::RecoverConfirm(_)) {
        match git_repo.autostash_restore() {
            Ok(AutostashRestore::Done) => {}
            Ok(AutostashRestore::Conflict { files }) => {
                app.enter_stash_conflict(StashConflictState {
                    operation_label: "the operation".to_string(),
                    conflicting_files: files,
                    still_unresolved: false,
                });
            }
            Err(e) => {
                app.set_error_message(format!(
                    "Failed to restore auto-stashed changes from an earlier run: {e:#}. \
                     They remain in `git stash list`"
                ));
            }
        }
    }
}

/// Undo an interrupted edit. False when that failed, which leaves the branch
/// wherever the crash did.
fn recover_edit(git_repo: &mut impl GitRepo, app: &mut AppState) -> bool {
    // A crashed Edit: the shell session cannot be resumed and the
    // branch may be anywhere the user left it, so the only safe action
    // is to restore the branch to its original tip. In-shell commits
    // remain reachable via the reflog and the pinned `orig` ref.
    let aborted = git_repo.abort_edit();
    let restored = aborted.is_ok();
    match aborted {
        Ok(Some(stash)) => app.set_error_message(format!(
            "Recovered an interrupted Edit — restored the branch; its \
             uncommitted changes are in stash {}",
            stash.short()
        )),
        Ok(None) => app.set_error_message(
            "Recovered an interrupted Edit — restored the branch \
             (in-shell commits remain in the reflog)",
        ),
        Err(e) => {
            app.set_error_message(format!("Failed to recover an interrupted Edit: {e:#}"));
        }
    }
    restored
}

/// Unwind an interrupted squash of working-tree changes, or discard its record
/// when the branch has moved on.
fn recover_fold(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
    snapshot: LiftedRow,
    outdated: bool,
) {
    // A squash of working-tree changes died between lifting them
    // into a temporary commit and folding it away. Unwinding is
    // lossless — the snapshot holds the exact pre-operation state,
    // so there is nothing to prompt about — but only while the
    // branch is still on that temporary commit. Anywhere else and
    // the repository has moved on without us, and the rewind would
    // take the user's later work with it.
    let label = snapshot.source.label().to_lowercase();
    if outdated {
        // The changes this record describes are not on disk — the
        // fold had not put them back yet — so discarding it silently
        // would take uncommitted work with it.
        discard_stale(git_repo, app, Some(&snapshot));
    } else {
        match git_repo.restore_lifted_row(&snapshot) {
            Ok(()) => app.set_error_message(format!(
                "Recovered an interrupted squash of {label} — restored the branch"
            )),
            Err(e) => app.set_error_message(format!(
                "Failed to recover an interrupted squash of {label}: {e:#}"
            )),
        }
    }
}

/// Offer to resume or abort a paused conflict, or discard its record when the
/// branch has moved on.
fn recover_conflict(
    git_repo: &mut impl GitRepo,
    app: &mut AppState,
    state: ConflictState,
    outdated: bool,
) {
    // Only offer recovery when the branch is still where the
    // interrupted operation left it; otherwise the journal is stale
    // (history changed outside git-tailor) and resuming or aborting
    // would be unsafe.
    if !outdated {
        app.enter_recover_confirm(state);
    } else {
        // A conflict can have a fold behind it — the snapshot stays
        // in the journal through every phase — so ask the journal
        // rather than the resume variant: a fold conflicting during
        // the squash carries `Resume::Squash`, and one replaying
        // descendants `Resume::Chain`.
        let fold = git_repo.recorded_lifted_row().ok().flatten();
        discard_stale(git_repo, app, fold.as_ref());
    }
}

/// Discard a stale journal, one written before the branch moved, keeping
/// whatever uncommitted work the fold behind it recorded.
///
/// Shared by both stale paths — an interrupted fold, and a paused conflict with
/// a fold behind it. `fold` is `None` for a conflict with no fold.
///
/// A rescue that fails keeps the journal: the record is the last thing pinning
/// the tree the rescue could not name.
fn discard_stale(git_repo: &mut impl GitRepo, app: &mut AppState, fold: Option<&LiftedRow>) {
    let rescued = match fold {
        Some(lifted) => git_repo.rescue_lifted_row(lifted),
        None => Ok(None),
    };
    match rescued {
        // Deliberately vague about which step failed: the ref may well have been
        // written before the failure, and claiming otherwise would send the user
        // looking for work that is actually safe.
        Err(e) => app.set_error_message(format!(
            "A stale interrupted-operation journal (branch has moved) is being kept \
             because preserving the fold it recorded failed: {e:#}"
        )),
        Ok(kept) => {
            let _ = git_repo.clear_journal();
            app.set_error_message(match kept {
                Some(kept) => format!(
                    "Discarded a stale interrupted-operation journal (branch has moved); \
                     the working tree it recorded is kept at {kept}"
                ),
                None => {
                    "Discarded a stale interrupted-operation journal (branch has moved)".to_string()
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock_repo::{MockRepo, make_conflict_state, mock_lifted_row};
    use git_tailor::Oid;
    use git_tailor::repo::{EditInProgress, Resume, WorktreeSource};

    /// The OID `MockRepo::head_oid` reports.
    fn mock_head() -> Oid {
        Oid::from("a".repeat(40))
    }

    /// A snapshot whose temporary commit is where the branch actually is — an
    /// operation this run can still recover.
    fn live_snapshot(source: WorktreeSource) -> LiftedRow {
        LiftedRow {
            source,
            temp_oid: mock_head(),
            ..mock_lifted_row()
        }
    }

    /// A paused conflict whose new tip is where the branch actually is.
    fn conflict_at_head() -> ConflictState {
        ConflictState {
            new_tip_oid: mock_head(),
            ..make_conflict_state()
        }
    }

    fn recover(repo: &mut MockRepo) -> AppState {
        let mut app = AppState::default();
        check_journal_recovery(repo, &mut app);
        app
    }

    #[test]
    fn an_operation_an_older_version_left_refuses_naming_it() {
        let mut repo = MockRepo {
            journal_upgrade_interrupted: Some("Squash".to_string()),
            ..Default::default()
        };
        let why = journal_refusal(&mut repo).unwrap().unwrap();

        assert!(why.contains("\"Squash\""), "{why}");
        assert!(why.contains("--clean-journal"), "{why}");
    }

    #[test]
    fn an_unreadable_journal_refuses_with_its_reason_and_the_way_out() {
        let mut repo = MockRepo {
            journal_corrupt: Some("invalid JSON in journal.json".to_string()),
            ..Default::default()
        };
        let why = journal_refusal(&mut repo).unwrap().unwrap();

        assert!(why.contains("invalid JSON in journal.json"), "{why}");
        assert!(why.contains("--clean-journal"), "{why}");
    }

    #[test]
    fn a_journal_from_the_future_refuses_naming_its_version() {
        let mut repo = MockRepo {
            journal_newer_version: Some(9),
            ..Default::default()
        };
        let why = journal_refusal(&mut repo).unwrap().unwrap();

        assert!(why.contains("v9"), "{why}");
        assert!(why.contains("--clean-journal"), "{why}");
    }

    #[test]
    fn a_journal_this_build_can_recover_does_not_refuse() {
        let mut repo = MockRepo {
            journal: Some(InProgress::Conflict(Box::new(conflict_at_head()))),
            ..Default::default()
        };
        assert_eq!(journal_refusal(&mut repo).unwrap(), None);
    }

    #[test]
    fn no_journal_does_not_refuse() {
        assert_eq!(journal_refusal(&mut MockRepo::default()).unwrap(), None);
    }

    #[test]
    fn an_interrupted_fold_still_on_its_temporary_commit_is_unwound() {
        let mut repo = MockRepo {
            journal: Some(InProgress::WorktreeSquash(live_snapshot(
                WorktreeSource::Staged,
            ))),
            ..Default::default()
        };
        let app = recover(&mut repo);

        assert_eq!(repo.restore_lifted_calls.get(), 1);
        assert_eq!(repo.clear_journal_calls.get(), 0);
        assert_eq!(
            app.status.message.as_deref(),
            Some("Recovered an interrupted squash of staged changes — restored the branch")
        );
    }

    /// A journal that went unreadable mid-session is reported with the way out
    /// of it. The auto-stash restore that follows reads the same journal and
    /// fails, and its own message would be the one the user is left looking at.
    #[test]
    fn an_unreadable_journal_is_reported_with_the_way_out() {
        let mut repo = MockRepo {
            journal_corrupt: Some("invalid JSON in journal.json".to_string()),
            ..Default::default()
        };
        let app = recover(&mut repo);

        assert_eq!(
            repo.autostash_restore_calls.get(),
            0,
            "restoring a stash named by a journal that will not parse cannot work"
        );
        let message = app.status.message.as_deref().unwrap_or_default();
        assert!(
            message.contains("--clean-journal"),
            "the report has to carry the way out: {message}"
        );
    }

    /// A journal from the future is not ours to touch either. Restoring an
    /// auto-stash from it reads it through the current schema, and a document
    /// that happens to parse is then written back as this version — the clobber
    /// main refuses to open on.
    #[test]
    fn a_journal_from_the_future_is_left_alone() {
        let mut repo = MockRepo {
            journal_newer_version: Some(9),
            ..Default::default()
        };
        let app = recover(&mut repo);

        assert_eq!(repo.autostash_restore_calls.get(), 0);
        assert_eq!(app.status.message, None, "main has already said it");
    }

    /// The row the fold started from names itself in the report, so the user can
    /// tell which half of their work just came back.
    #[test]
    fn an_unwound_fold_names_the_row_it_started_from() {
        let mut repo = MockRepo {
            journal: Some(InProgress::WorktreeSquash(live_snapshot(
                WorktreeSource::Unstaged,
            ))),
            ..Default::default()
        };
        let app = recover(&mut repo);

        assert_eq!(
            app.status.message.as_deref(),
            Some("Recovered an interrupted squash of unstaged changes — restored the branch")
        );
    }

    /// Unwinding is only lossless while the branch is still on the temporary
    /// commit. Anywhere else, the repository has moved on without us and the
    /// rewind would take the user's later work with it.
    #[test]
    fn an_interrupted_fold_whose_branch_has_moved_is_discarded() {
        let mut repo = MockRepo {
            journal: Some(InProgress::WorktreeSquash(mock_lifted_row())),
            ..Default::default()
        };
        let app = recover(&mut repo);

        assert_eq!(
            repo.restore_lifted_calls.get(),
            0,
            "a record that no longer describes the repository must not be applied"
        );
        assert_eq!(repo.clear_journal_calls.get(), 1);
        assert_eq!(
            app.status.message.as_deref(),
            Some("Discarded a stale interrupted-operation journal (branch has moved)")
        );
    }

    /// Discarding the record throws away the only reference to the working tree
    /// it named, so the report says where that tree was kept.
    #[test]
    fn a_discarded_fold_names_where_its_working_tree_went() {
        let mut repo = MockRepo {
            journal: Some(InProgress::WorktreeSquash(mock_lifted_row())),
            rescued_ref: Some("refs/git-tailor/rescue/eeeeeeee".to_string()),
            ..Default::default()
        };
        let app = recover(&mut repo);

        assert_eq!(
            app.status.message.as_deref(),
            Some(
                "Discarded a stale interrupted-operation journal (branch has moved); \
                 the working tree it recorded is kept at refs/git-tailor/rescue/eeeeeeee"
            )
        );
    }

    /// A stale *carry* conflict belongs to a fold too. Its lift set the other
    /// row aside, and discarding the journal spares the record naming that
    /// stash — so without rescuing here the work sits in `git stash list` with
    /// nothing left that would ever settle it, and the next fold is refused
    /// because the slot is occupied.
    #[test]
    fn a_discarded_carry_conflict_keeps_what_its_fold_set_aside() {
        let mut repo = MockRepo {
            journal: Some(InProgress::Conflict(Box::new(ConflictState {
                resume: Resume::CarryRow(mock_lifted_row()),
                ..make_conflict_state()
            }))),
            // The journal holds both: the paused conflict, and the snapshot of
            // the fold it belongs to.
            recorded_lifted: Some(mock_lifted_row()),
            rescued_ref: Some("refs/git-tailor/rescue/eeeeeeee".to_string()),
            ..Default::default()
        };

        let app = recover(&mut repo);

        assert_eq!(repo.clear_journal_calls.get(), 1);
        assert_eq!(
            app.status.message.as_deref(),
            Some(
                "Discarded a stale interrupted-operation journal (branch has moved); \
                 the working tree it recorded is kept at refs/git-tailor/rescue/eeeeeeee"
            ),
            "the report must say where the fold's work was kept"
        );
    }

    /// The same for a fold that never reached a conflict: a failed rescue must
    /// not be reported as nothing to keep and then followed by discarding the
    /// record, which is the last thing pinning the tree the rescue failed to
    /// name.
    #[test]
    fn a_failed_rescue_of_an_interrupted_fold_keeps_the_journal() {
        let mut repo = MockRepo {
            journal: Some(InProgress::WorktreeSquash(mock_lifted_row())),
            rescue_ok: false,
            ..Default::default()
        };

        let app = recover(&mut repo);

        assert_eq!(
            repo.clear_journal_calls.get(),
            0,
            "the record pinning the tree must survive a failed rescue"
        );
        let message = app.status.message.as_deref().unwrap_or_default();
        assert!(
            message.contains("is being kept") && message.contains("failed"),
            "the failure must be reported, got: {message}"
        );
    }

    /// A fold that conflicts during the squash carries `Resume::Squash`, not
    /// `Resume::CarryRow` — the snapshot is still in the journal alongside it.
    /// Keying the rescue off the resume variant misses those, which is most of
    /// them.
    #[test]
    fn a_discarded_conflict_keeps_its_folds_work_whatever_the_resume_kind() {
        let mut repo = MockRepo {
            journal: Some(InProgress::Conflict(Box::new(make_conflict_state()))),
            recorded_lifted: Some(mock_lifted_row()),
            rescued_ref: Some("refs/git-tailor/rescue/eeeeeeee".to_string()),
            ..Default::default()
        };

        let app = recover(&mut repo);

        assert_eq!(
            app.status.message.as_deref(),
            Some(
                "Discarded a stale interrupted-operation journal (branch has moved); \
                 the working tree it recorded is kept at refs/git-tailor/rescue/eeeeeeee"
            ),
            "a fold behind the conflict must be kept, whatever its resume kind"
        );
    }

    /// A rescue that fails must not be reported as nothing to keep, and must not
    /// be followed by discarding the record that pins the tree.
    #[test]
    fn a_failed_rescue_keeps_the_journal_and_says_so() {
        let mut repo = MockRepo {
            journal: Some(InProgress::Conflict(Box::new(make_conflict_state()))),
            recorded_lifted: Some(mock_lifted_row()),
            rescue_ok: false,
            ..Default::default()
        };

        let app = recover(&mut repo);

        assert_eq!(
            repo.clear_journal_calls.get(),
            0,
            "the record pinning the tree must survive a failed rescue"
        );
        let message = app.status.message.as_deref().unwrap_or_default();
        assert!(
            message.contains("is being kept") && message.contains("failed"),
            "the failure must be reported, got: {message}"
        );
    }

    /// An ordinary stale conflict has no fold behind it and nothing to rescue.
    #[test]
    fn a_discarded_plain_conflict_has_no_working_tree_to_keep() {
        let mut repo = MockRepo {
            journal: Some(InProgress::Conflict(Box::new(make_conflict_state()))),
            rescued_ref: Some("refs/git-tailor/rescue/eeeeeeee".to_string()),
            ..Default::default()
        };

        let app = recover(&mut repo);

        assert_eq!(
            app.status.message.as_deref(),
            Some("Discarded a stale interrupted-operation journal (branch has moved)")
        );
    }

    /// HEAD that cannot be read is not a match, so the record is discarded
    /// rather than applied on a guess.
    #[test]
    fn an_interrupted_fold_is_discarded_when_head_cannot_be_read() {
        let mut repo = MockRepo {
            head_ok: false,
            journal: Some(InProgress::WorktreeSquash(live_snapshot(
                WorktreeSource::Staged,
            ))),
            ..Default::default()
        };
        let app = recover(&mut repo);

        assert_eq!(repo.restore_lifted_calls.get(), 0);
        assert_eq!(repo.clear_journal_calls.get(), 1);
        assert!(app.status.is_error());
    }

    #[test]
    fn a_failed_fold_recovery_reports_the_underlying_cause() {
        let mut repo = MockRepo {
            journal: Some(InProgress::WorktreeSquash(live_snapshot(
                WorktreeSource::Staged,
            ))),
            restore_lifted_ok: false,
            ..Default::default()
        };
        let app = recover(&mut repo);

        let message = app.status.message.unwrap();
        assert!(
            message.starts_with("Failed to recover an interrupted squash of staged changes:"),
            "got {message:?}"
        );
        assert!(
            message.contains("ref is locked"),
            "the underlying cause must survive: {message:?}"
        );
    }

    #[test]
    fn an_interrupted_edit_restores_the_branch() {
        let mut repo = MockRepo {
            journal: Some(InProgress::Edit(EditInProgress {
                original_branch_oid: mock_head(),
                ..Default::default()
            })),
            ..Default::default()
        };
        let app = recover(&mut repo);

        assert_eq!(
            app.status.message.as_deref(),
            Some(
                "Recovered an interrupted Edit — restored the branch \
                 (in-shell commits remain in the reflog)"
            )
        );
    }

    #[test]
    fn an_interrupted_edit_says_where_its_uncommitted_changes_went() {
        let mut repo = MockRepo {
            journal: Some(InProgress::Edit(EditInProgress::default())),
            abort_edit_stash: Some(Oid::from("5".repeat(40))),
            ..Default::default()
        };
        let app = recover(&mut repo);

        let message = app.status.message.as_deref().unwrap_or_default();
        assert!(message.contains("in stash 5555555"), "{message}");
    }

    /// If the abort itself fails (e.g. refused by an untracked-file collision),
    /// the branch was never restored to the edit's original tip — restoring a
    /// pending auto-stash on top of it anyway would reapply a stash taken
    /// against a tree that no longer matches.
    #[test]
    fn a_failed_interrupted_edit_abort_does_not_restore_autostash() {
        let mut repo = MockRepo {
            journal: Some(InProgress::Edit(EditInProgress {
                original_branch_oid: mock_head(),
                ..Default::default()
            })),
            abort_edit_ok: false,
            ..Default::default()
        };
        let app = recover(&mut repo);

        assert!(
            app.status
                .message
                .as_deref()
                .unwrap_or("")
                .contains("Failed to recover an interrupted Edit")
        );
        assert_eq!(
            repo.autostash_restore_calls.get(),
            0,
            "must not restore the auto-stash when the branch was never restored"
        );
    }

    /// Not discarded, as the branch may only have been renamed.
    #[test]
    fn an_operation_whose_branch_is_missing_is_only_reported() {
        let mut repo = MockRepo {
            journal: Some(InProgress::Conflict(Box::new(conflict_at_head()))),
            branch_status: Some(BranchStatus::Missing),
            ..Default::default()
        };
        let app = recover(&mut repo);

        let message = app.status.message.as_deref().unwrap_or_default();
        assert!(message.contains("rename it back"), "{message}");
        assert!(matches!(app.mode, AppMode::CommitList));
        assert_eq!(repo.clear_journal_calls.get(), 0);
        assert_eq!(repo.autostash_restore_calls.get(), 0);
    }

    #[test]
    fn an_operation_waiting_on_another_branch_is_only_reported() {
        for journal in [
            InProgress::Edit(EditInProgress::default()),
            InProgress::Conflict(Box::new(conflict_at_head())),
            InProgress::WorktreeSquash(live_snapshot(WorktreeSource::Staged)),
        ] {
            let mut repo = MockRepo {
                journal: Some(journal),
                branch_status: Some(BranchStatus::NotCheckedOut),
                ..Default::default()
            };
            let app = recover(&mut repo);

            let message = app.status.message.as_deref().unwrap_or_default();
            assert!(message.contains("waiting on "), "{message}");
            assert!(matches!(app.mode, AppMode::CommitList));
            assert_eq!(repo.restore_lifted_calls.get(), 0);
            assert_eq!(repo.clear_journal_calls.get(), 0);
            assert_eq!(repo.autostash_restore_calls.get(), 0);
        }
    }

    /// A paused conflict is the one case the user is asked about, because
    /// resuming it needs their resolution.
    #[test]
    fn a_paused_conflict_still_at_its_tip_is_offered_for_recovery() {
        let mut repo = MockRepo {
            journal: Some(InProgress::Conflict(Box::new(conflict_at_head()))),
            ..Default::default()
        };
        let app = recover(&mut repo);

        assert!(matches!(app.mode, AppMode::RecoverConfirm(_)));
        assert_eq!(repo.clear_journal_calls.get(), 0);
    }

    #[test]
    fn a_paused_conflict_whose_branch_has_moved_is_discarded() {
        let mut repo = MockRepo {
            journal: Some(InProgress::Conflict(Box::new(make_conflict_state()))),
            ..Default::default()
        };
        let app = recover(&mut repo);

        assert!(!matches!(app.mode, AppMode::RecoverConfirm(_)));
        assert_eq!(repo.clear_journal_calls.get(), 1);
        assert_eq!(
            app.status.message.as_deref(),
            Some("Discarded a stale interrupted-operation journal (branch has moved)")
        );
    }

    /// A leftover auto-stash from an earlier crash that cannot even be
    /// restored — not a conflict, an outright error — must still tell the
    /// user their stashed work is stuck, not start up as if nothing were
    /// wrong.
    #[test]
    fn a_leftover_autostash_restore_failure_is_reported() {
        let mut repo = MockRepo {
            autostash_restore_errs: true,
            ..Default::default()
        };
        let app = recover(&mut repo);

        assert!(
            app.status.message.is_some(),
            "a restore failure must not pass in silence"
        );
    }
}
