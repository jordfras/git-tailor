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

//! Preparing a split: counting its pieces, confirming a large one, and
//! opening the file and hunk pickers.

use super::*;

#[test]
fn prepare_split_count_error_sets_error_message() {
    let mut repo = MockRepo {
        count_ok: false,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();
    let result = handle_prepare_split(
        &mut repo,
        &mut app,
        SplitStrategy::PerFile,
        Oid::from("a".repeat(40)),
        &mut NoProgress,
    );
    assert!(matches!(result, Ok(LoopAction::Proceed)));
    assert!(app.status.is_error());
}

/// A progress screen that asks to stop at the first report, as Esc does.
struct Cancel;

impl ShowProgress for Cancel {
    fn show(
        &mut self,
        _: &mut AppState,
        _: &'static str,
        _: Option<(usize, usize)>,
        _: Option<git_tailor::app::LoadingEscape>,
    ) -> bool {
        false
    }
}

/// Canceling the per-hunk-group count leaves the list as it was and says so.
#[test]
fn prepare_split_per_hunk_group_canceled_leaves_the_list() {
    let mut repo = MockRepo {
        count_per_hunk_group: SPLIT_CONFIRM_THRESHOLD + 1,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();

    handle_prepare_split(
        &mut repo,
        &mut app,
        SplitStrategy::PerHunkGroup,
        Oid::from("a".repeat(40)),
        &mut Cancel,
    )
    .unwrap();

    assert_eq!(app.mode, AppMode::CommitList);
    assert!(!app.status.is_error());
    assert_eq!(app.status.message.as_deref(), Some("Split canceled"));
}

#[test]
fn prepare_split_above_threshold_enters_confirm_mode() {
    let mut repo = MockRepo {
        count_per_file: SPLIT_CONFIRM_THRESHOLD + 1,
        ..MockRepo::default()
    };
    let mut app = AppState::default();
    app.list.tip = Oid::from("a".repeat(40));
    app.list.branch = "refs/heads/main".to_string();
    let _ = handle_prepare_split(
        &mut repo,
        &mut app,
        SplitStrategy::PerFile,
        Oid::from("a".repeat(40)),
        &mut NoProgress,
    );
    assert!(matches!(app.mode, AppMode::SplitConfirm(_)));
}

/// The commit's diff is flattened into one `HunkPickerEntry` per hunk, in
/// file/hunk order, with `delta_idx`/`hunk_idx` matching that position — the
/// exact pair the backend expects back when the split is confirmed.
#[test]
fn prepare_split_out_hunks_flattens_diff_into_picker_entries() {
    let mut repo = MockRepo {
        commit_diff: Some(three_hunk_commit_diff()),
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    let result = handle_prepare_split_out_hunks(&mut repo, &mut app, Oid::from("a".repeat(40)), 3);

    assert!(matches!(result, Ok(LoopAction::Proceed)));
    match &app.mode {
        AppMode::SplitHunksSelect {
            hunks,
            context_lines,
            ..
        } => {
            let ids: Vec<(usize, usize, &str)> = hunks
                .iter()
                .map(|h| (h.delta_idx, h.hunk_idx, h.file_path.as_str()))
                .collect();
            assert_eq!(ids, vec![(0, 0, "a.txt"), (0, 1, "a.txt"), (1, 0, "b.txt")]);
            assert_eq!(*context_lines, 3);
        }
        other => panic!("expected SplitHunksSelect mode, got {other:?}"),
    }
}

/// A hunk of a moved file is listed under both names, as the detail view
/// lists the file.
#[test]
fn prepare_split_out_hunks_names_a_rename_by_both_paths() {
    let mut diff = three_hunk_commit_diff();
    diff.files[1].old_path = Some("old.txt".into());
    diff.files[1].status = DeltaStatus::Renamed;
    let mut repo = MockRepo {
        commit_diff: Some(diff),
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    handle_prepare_split_out_hunks(&mut repo, &mut app, Oid::from("a".repeat(40)), 3).unwrap();

    let AppMode::SplitHunksSelect { hunks, .. } = &app.mode else {
        panic!("expected SplitHunksSelect mode, got {:?}", app.mode);
    };
    assert_eq!(hunks[2].file_path, "old.txt → b.txt");
}

/// A single hunk with nothing beside it refuses to open the picker: picking
/// it would leave nothing in the original commit.
#[test]
fn prepare_split_out_hunks_refuses_fewer_than_two_hunks() {
    let mut diff = three_hunk_commit_diff();
    diff.files.truncate(1);
    diff.files[0].hunks.truncate(1);
    let mut repo = MockRepo {
        commit_diff: Some(diff),
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    let result = handle_prepare_split_out_hunks(&mut repo, &mut app, Oid::from("a".repeat(40)), 3);

    assert!(matches!(result, Ok(LoopAction::Proceed)));
    assert!(app.status.is_error());
    assert_eq!(app.mode, AppMode::CommitList);
}

/// A binary file has no hunk to pick but stays in the original commit, so a
/// single hunk beside it is still something to split out.
#[test]
fn prepare_split_out_hunks_opens_for_one_hunk_beside_a_hunkless_change() {
    let mut diff = three_hunk_commit_diff();
    diff.files[0].hunks.truncate(1);
    diff.files[1].is_binary = true;
    diff.files[1].hunks.clear();
    let mut repo = MockRepo {
        commit_diff: Some(diff),
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    handle_prepare_split_out_hunks(&mut repo, &mut app, Oid::from("a".repeat(40)), 3).unwrap();

    match &app.mode {
        AppMode::SplitHunksSelect { hunks, .. } => assert_eq!(hunks.len(), 1),
        other => panic!("expected SplitHunksSelect mode, got {other:?}"),
    }
}

/// Hunkless changes alone leave nothing to pick.
#[test]
fn prepare_split_out_hunks_refuses_a_commit_with_no_hunks() {
    let mut diff = three_hunk_commit_diff();
    for file in &mut diff.files {
        file.is_binary = true;
        file.hunks.clear();
    }
    let mut repo = MockRepo {
        commit_diff: Some(diff),
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    handle_prepare_split_out_hunks(&mut repo, &mut app, Oid::from("a".repeat(40)), 3).unwrap();

    assert!(app.status.is_error());
    assert_eq!(app.mode, AppMode::CommitList);
}

/// A commit that only replaces directory `a/` with file `a`: two files and two
/// hunks, but one swap that moves as a whole.
fn directory_becoming_a_file_diff() -> CommitDiff {
    let mut diff = three_hunk_commit_diff();
    diff.files = vec![
        FileDiff {
            old_path: None,
            new_path: Some("a".into()),
            status: DeltaStatus::Added,
            is_binary: false,
            hunks: vec![one_line_hunk(1)],
        },
        FileDiff {
            old_path: Some("a/x".into()),
            new_path: None,
            status: DeltaStatus::Deleted,
            is_binary: false,
            hunks: vec![one_line_hunk(1)],
        },
    ];
    diff
}

/// Picking either hunk of a swap takes both, which would leave nothing behind.
#[test]
fn prepare_split_out_hunks_refuses_a_commit_that_only_replaces_a_directory_with_a_file() {
    let mut repo = MockRepo {
        commit_diff: Some(directory_becoming_a_file_diff()),
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    handle_prepare_split_out_hunks(&mut repo, &mut app, Oid::from("a".repeat(40)), 3).unwrap();

    assert!(app.status.is_error());
    let message = app.status.message.as_deref().unwrap_or_default();
    assert!(message.contains("move as one"), "{message}");
    assert_eq!(app.mode, AppMode::CommitList);
}

/// A `commit_diff` failure surfaces as an error message rather than entering
/// the picker with stale or empty data.
#[test]
fn prepare_split_out_hunks_error_sets_error_message() {
    let mut repo = MockRepo::default(); // commit_diff left unconfigured -> Err
    let mut app = AppState::default();

    let result = handle_prepare_split_out_hunks(&mut repo, &mut app, Oid::from("a".repeat(40)), 3);

    assert!(matches!(result, Ok(LoopAction::Proceed)));
    assert!(app.status.is_error());
    assert_eq!(app.mode, AppMode::CommitList);
}

/// Three files: a.txt and b.txt modified, c.txt deleted (no `new_path`) — the
/// deleted-file case that exercises `FileDiff`'s "fall back to old_path"
/// identity resolution used both here and in `split_files_select`.
fn three_file_commit_diff() -> CommitDiff {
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
                hunks: vec![one_line_hunk(1)],
            },
            FileDiff {
                old_path: Some("b.txt".into()),
                new_path: Some("b.txt".into()),
                status: DeltaStatus::Modified,
                is_binary: false,
                hunks: vec![one_line_hunk(1)],
            },
            FileDiff {
                old_path: Some("c.txt".into()),
                new_path: None,
                status: DeltaStatus::Deleted,
                is_binary: false,
                hunks: vec![one_line_hunk(1)],
            },
        ],
    }
}

/// The commit's diff is loaded as-is into the picker's file list, in diff
/// order — including a deleted file, whose identity must resolve to its
/// `old_path` since it has no `new_path`.
#[test]
fn prepare_split_out_files_loads_diff_into_picker_files() {
    let mut repo = MockRepo {
        commit_diff: Some(three_file_commit_diff()),
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    let result = handle_prepare_split_out_files(&mut repo, &mut app, Oid::from("a".repeat(40)));

    assert!(matches!(result, Ok(LoopAction::Proceed)));
    match &app.mode {
        AppMode::SplitFilesSelect { files, .. } => {
            let paths: Vec<Option<&Path>> = files
                .iter()
                .map(|f| f.new_path.as_deref().or(f.old_path.as_deref()))
                .collect();
            assert_eq!(
                paths,
                vec![
                    Some(Path::new("a.txt")),
                    Some(Path::new("b.txt")),
                    Some(Path::new("c.txt"))
                ]
            );
        }
        other => panic!("expected SplitFilesSelect mode, got {other:?}"),
    }
}

/// A commit with fewer than 2 changed files refuses to open the picker — an
/// empty or single-file "rest" split is meaningless.
#[test]
fn prepare_split_out_files_refuses_fewer_than_two_files() {
    let mut diff = three_file_commit_diff();
    diff.files.truncate(1);
    let mut repo = MockRepo {
        commit_diff: Some(diff),
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    let result = handle_prepare_split_out_files(&mut repo, &mut app, Oid::from("a".repeat(40)));

    assert!(matches!(result, Ok(LoopAction::Proceed)));
    assert!(app.status.is_error());
    assert_eq!(app.mode, AppMode::CommitList);
}

/// Picking either file of a swap takes both, which would leave nothing behind.
#[test]
fn prepare_split_out_files_refuses_a_commit_that_only_replaces_a_directory_with_a_file() {
    let mut repo = MockRepo {
        commit_diff: Some(directory_becoming_a_file_diff()),
        ..MockRepo::default()
    };
    let mut app = AppState::default();

    handle_prepare_split_out_files(&mut repo, &mut app, Oid::from("a".repeat(40))).unwrap();

    assert!(app.status.is_error());
    let message = app.status.message.as_deref().unwrap_or_default();
    assert!(message.contains("move as one"), "{message}");
    assert_eq!(app.mode, AppMode::CommitList);
}

/// A `commit_diff` failure surfaces as an error message rather than entering
/// the picker with stale or empty data.
#[test]
fn prepare_split_out_files_error_sets_error_message() {
    let mut repo = MockRepo::default(); // commit_diff left unconfigured -> Err
    let mut app = AppState::default();

    let result = handle_prepare_split_out_files(&mut repo, &mut app, Oid::from("a".repeat(40)));

    assert!(matches!(result, Ok(LoopAction::Proceed)));
    assert!(app.status.is_error());
    assert_eq!(app.mode, AppMode::CommitList);
}
