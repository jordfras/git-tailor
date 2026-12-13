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

//! Autofixup: where the selection lands once fixups fold away, the confirm
//! dialog, the batch itself, and the editor it seeds.

use super::*;
use crate::dispatch::autofixup::{
    apply_pending_autofixup_selection, autofixup_target_selection_index, handle_execute_autofixup,
};
use git_tailor::VirtualOid;
use git_tailor::app::SquashMode as Mode;
use git_tailor::autofixup::AutofixupPair;

fn commit(oid: &str) -> CommitInfo {
    CommitInfo {
        oid: VirtualOid::Real(Oid::new(oid.repeat(40))),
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

fn synthetic(oid: VirtualOid) -> CommitInfo {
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

fn pair(source: &str, target: &str) -> AutofixupPair {
    AutofixupPair {
        source_oid: Oid::new(source.repeat(40)),
        target_oid: Oid::new(target.repeat(40)),
        source_summary: String::new(),
        target_summary: String::new(),
        source_message: String::new(),
        target_message: String::new(),
        mode: Mode::Fixup,
    }
}

fn list_with(commits: Vec<CommitInfo>, selection_index: usize) -> CommitListState {
    let rows = commits
        .into_iter()
        .map(|commit| CommitDiff {
            commit,
            files: vec![],
        })
        .collect();
    CommitListState::with_selection(rows, selection_index)
}

// Layout: A, T(target), F1(fixup->T), C(survivor), F2(fixup->T)
// Batch removes F1 and F2, folding both into T.
fn commits() -> Vec<CommitInfo> {
    vec![
        commit("a"),
        commit("t"),
        commit("1"),
        commit("c"),
        commit("2"),
    ]
}

fn pairs() -> Vec<AutofixupPair> {
    vec![pair("1", "t"), pair("2", "t")]
}

#[test]
fn selection_on_a_surviving_commit_shifts_down_by_removed_commits_before_it() {
    // C is at index 3; only F1 (index 2) is removed before it -> index 2.
    let idx = autofixup_target_selection_index(&commits(), 3, &pairs());
    assert_eq!(idx, Some(2));
}

#[test]
fn selection_before_any_removal_is_unaffected() {
    // T is at index 1; nothing removed before it.
    let idx = autofixup_target_selection_index(&commits(), 1, &pairs());
    assert_eq!(idx, Some(1));
}

#[test]
fn selection_on_a_folded_away_fixup_lands_on_its_target() {
    // F2 (index 4) was folded into T (index 1); nothing removed before T.
    let idx = autofixup_target_selection_index(&commits(), 4, &pairs());
    assert_eq!(idx, Some(1));
}

#[test]
fn selection_on_the_first_fixup_also_lands_on_its_target() {
    let idx = autofixup_target_selection_index(&commits(), 2, &pairs());
    assert_eq!(idx, Some(1));
}

#[test]
fn synthetic_row_selection_falls_back_to_none() {
    let mut cs = commits();
    cs.push(synthetic(VirtualOid::Unstaged));
    let idx = autofixup_target_selection_index(&cs, 5, &pairs());
    assert_eq!(idx, None, "synthetic rows aren't touched by autofixup");
}

#[test]
fn result_never_exceeds_the_commit_list_bounds() {
    // Even in degenerate/empty inputs the caller still clamps with `.min(len-1)`
    // before assigning to `selection_index` — verify the raw index this
    // function returns is sane (in-bounds) for a normal batch too.
    let idx = autofixup_target_selection_index(&commits(), 4, &pairs()).unwrap();
    assert!(idx < commits().len());
}

fn named(oid: &str, summary: &str) -> CommitInfo {
    CommitInfo {
        summary: summary.to_string(),
        summary_key: summary.into(),
        ..commit(oid)
    }
}

/// A fixup naming a summary two commits share is left in place, and the
/// dialog says so — otherwise it silently stays behind.
#[test]
fn the_dialog_lists_a_fixup_left_in_place_because_its_target_is_ambiguous() {
    let mut app = AppState {
        list: list_with(
            vec![
                named("1", "Tweak"),
                named("2", "Tweak"),
                named("3", "Add parser"),
                named("4", "fixup! Add parser"),
                named("5", "fixup! Tweak"),
            ],
            0,
        ),
        ..Default::default()
    };

    let mut repo = MockRepo::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();
    crate::dispatch::autofixup::handle_prepare_autofixup_confirm(&mut repo, &mut app).unwrap();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
    terminal
        .draw(|frame| git_tailor::views::autofixup::render_autofixup_confirm(&mut app, frame))
        .unwrap();
    let screen: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect();

    assert!(screen.contains("Left in place"), "{screen}");
    assert!(screen.contains("fixup! Tweak"), "{screen}");
}

/// With nothing to squash the dialog does not open, so the status bar is
/// the only place to say which fixups stayed and how to name their target.
#[test]
fn when_every_fixup_is_ambiguous_the_status_names_them() {
    let mut app = AppState {
        list: list_with(
            vec![
                named("1", "Tweak"),
                named("2", "Tweak"),
                named("5", "fixup! Tweak"),
            ],
            0,
        ),
        ..Default::default()
    };

    let mut repo = MockRepo::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();
    crate::dispatch::autofixup::handle_prepare_autofixup_confirm(&mut repo, &mut app).unwrap();

    let message = app.status.message.as_deref().unwrap_or_default();
    assert!(message.contains(&"5".repeat(8)), "{message}");
    assert!(message.contains("hash"), "{message}");
}

#[test]
fn execute_autofixup_reloads_selecting_the_computed_index() {
    let mut repo = MockRepo::default();
    let mut app = AppState {
        list: list_with(commits(), 4), // F2, folded into T (index 1).
        ..Default::default()
    };
    let mut pending = PendingAutofixupSelection::default();

    let result = handle_execute_autofixup(
        &mut repo,
        &mut app,
        &mut pending,
        Oid::from("a".repeat(40)),
        Oid::from("b".repeat(40)),
        pairs(),
        Default::default(),
    );

    assert!(matches!(result, Ok(LoopAction::ReloadSelecting(1))));
    assert_eq!(app.status.message.as_deref(), Some("Commits autofixed up"));
}

#[test]
fn execute_autofixup_that_fails_after_moving_the_branch_reloads() {
    let mut repo = MockRepo {
        autofixup_ok: false,
        failure_landed_partway: true,
        ..Default::default()
    };
    let mut app = AppState {
        list: list_with(commits(), 4),
        ..Default::default()
    };
    let mut pending = PendingAutofixupSelection::default();

    let result = handle_execute_autofixup(
        &mut repo,
        &mut app,
        &mut pending,
        Oid::from("a".repeat(40)),
        Oid::from("b".repeat(40)),
        pairs(),
        Default::default(),
    );

    assert!(matches!(result, Ok(LoopAction::ReloadPreserving)));
    assert!(
        app.status
            .message
            .as_deref()
            .unwrap_or_default()
            .contains("autofixup failed")
    );
}

#[test]
fn execute_autofixup_stashes_the_index_when_it_hits_a_conflict() {
    let mut repo = MockRepo {
        autofixup_conflicts: true,
        ..Default::default()
    };
    let mut app = AppState {
        list: list_with(commits(), 4), // F2, folded into T (index 1).
        ..Default::default()
    };
    let mut pending = PendingAutofixupSelection::default();

    let result = handle_execute_autofixup(
        &mut repo,
        &mut app,
        &mut pending,
        Oid::from("a".repeat(40)),
        Oid::from("b".repeat(40)),
        pairs(),
        Default::default(),
    );

    assert!(matches!(result, Ok(LoopAction::Continue)));
    assert_eq!(
        pending.0,
        Some(1),
        "the target index computed up front must survive into the conflict dialog"
    );
}

#[test]
fn apply_pending_selection_swaps_reload_preserving_for_reload_selecting() {
    let mut pending = PendingAutofixupSelection::default();
    pending.set(Some(2));
    let result =
        apply_pending_autofixup_selection(&mut pending, true, LoopAction::ReloadPreserving);
    assert!(matches!(result, LoopAction::ReloadSelecting(2)));
    assert_eq!(pending.0, None, "consumed on the completing round");
}

#[test]
fn apply_pending_selection_is_a_no_op_for_non_autofixup_operations() {
    let mut pending = PendingAutofixupSelection::default();
    pending.set(Some(2));
    let result =
        apply_pending_autofixup_selection(&mut pending, false, LoopAction::ReloadPreserving);
    assert!(matches!(result, LoopAction::ReloadPreserving));
    assert_eq!(pending.0, Some(2), "not this batch's field to touch");
}

#[test]
fn apply_pending_selection_falls_back_when_nothing_was_stashed() {
    let mut pending = PendingAutofixupSelection::default();
    let result =
        apply_pending_autofixup_selection(&mut pending, true, LoopAction::ReloadPreserving);
    assert!(matches!(result, LoopAction::ReloadPreserving));
}

#[test]
fn apply_pending_selection_keeps_the_index_across_another_conflict_round() {
    let mut pending = PendingAutofixupSelection::default();
    pending.set(Some(2));
    let result = apply_pending_autofixup_selection(&mut pending, true, LoopAction::Continue);
    assert!(matches!(result, LoopAction::Continue));
    assert_eq!(
        pending.0,
        Some(2),
        "still resolving the batch; next round needs it"
    );
}

#[test]
fn apply_pending_selection_clears_stale_state_on_failure() {
    let mut pending = PendingAutofixupSelection::default();
    pending.set(Some(2));
    let result = apply_pending_autofixup_selection(&mut pending, true, LoopAction::Proceed);
    assert!(matches!(result, LoopAction::Proceed));
    assert_eq!(
        pending.0, None,
        "batch abandoned; don't leak into a later, unrelated reload"
    );
}

/// The editor is seeded from the target's own bytes, not from the message the
/// commit list draws. Saving an untouched template stores the seed verbatim as
/// the override, so a lossy seed rewrites a message git-tailor cannot read
/// with one it can — silently, and with no way back.
#[test]
fn the_autofixup_editor_seed_keeps_a_target_message_that_is_not_utf8() {
    // Latin-1 "Fix för åäö handling": valid git, invalid UTF-8.
    let latin1 = &b"Fix f\xf6r \xe5\xe4\xf6 handling\n"[..];
    let target_oid = Oid::from("aaaaaaaaaaaa");

    let mut repo = MockRepo::default();
    repo.commit_messages
        .insert(target_oid.clone(), latin1.into());

    let group = git_tailor::autofixup::AutofixupGroup {
        target_oid: target_oid.clone(),
        target_summary: "Fix f\u{fffd}r \u{fffd}\u{fffd}\u{fffd} handling".to_string(),
        // What `CommitInfo` holds: the lossy rendering, which is exactly what
        // must not reach the editor.
        target_message: String::from_utf8_lossy(latin1).into_owned(),
        sources: vec![],
    };

    let seed = crate::dispatch::autofixup::edit_seed(&repo, &group, None);

    assert_eq!(seed, b"Fix f\xf6r \xe5\xe4\xf6 handling\n");
}

/// Editing a group's message twice starts from what the user wrote the first
/// time. Seeding the second edit from the commit instead silently discards the
/// first, while the dialog still shows the group as edited.
#[test]
fn the_autofixup_editor_seed_starts_from_a_previous_edit() {
    let target_oid = Oid::from("aaaaaaaaaaaa");
    let mut repo = MockRepo::default();
    repo.commit_messages
        .insert(target_oid.clone(), "Add parser\n".into());

    let group = git_tailor::autofixup::AutofixupGroup {
        target_oid: target_oid.clone(),
        target_summary: "Add parser".to_string(),
        target_message: "Add parser\n".to_string(),
        sources: vec![],
    };

    let seed = crate::dispatch::autofixup::edit_seed(&repo, &group, Some("what I wrote\n".into()));

    assert_eq!(seed, "what I wrote\n");
}
