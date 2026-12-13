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

//! Splitting a commit per hunk group: `assign_hunk_groups`.

use super::*;

/// A commit that only *inserts* lines, into regions two different earlier
/// commits own, must still split into one piece per column.
///
/// The matrix puts such a commit in two columns — insertions overlap the
/// clusters they land in — so the documented aim of "one result commit per
/// column" means two groups here. Attribution alone cannot see it: a line
/// that did not exist before rewrites nobody's output, so every hunk comes
/// back with an empty relation set and they collapse into a single group.
#[test]
fn test_assign_hunk_groups_insertions_into_two_files_split_by_column() {
    // Two earlier commits, each creating a file.
    let lexer = make_commit_diff(
        "aaa111",
        vec![make_file_diff(None, Some("src/lexer.rs"), 0, 0, 1, 24)],
    );
    let parser = make_commit_diff(
        "bbb222",
        vec![make_file_diff(None, Some("src/parser.rs"), 0, 0, 1, 29)],
    );
    // The commit under test inserts into both, rewriting no existing line.
    let bundled = make_commit_diff(
        "ccc333",
        vec![
            make_file_diff(Some("src/lexer.rs"), Some("src/lexer.rs"), 8, 0, 8, 2),
            make_file_diff(Some("src/parser.rs"), Some("src/parser.rs"), 23, 0, 23, 6),
        ],
    );

    let diffs = vec![lexer, parser, bundled];
    let assignment = assign_hunk_groups(&diffs, &Oid::from("ccc333"), &mut |_| true)
        .unwrap()
        .expect("commit is present in the diffs");

    assert_eq!(
        assignment.group_count, 2,
        "insertions into two different files belong to two columns, so the \
         split must produce two groups, not {}",
        assignment.group_count
    );
    assert_eq!(
        assignment
            .by_change
            .iter()
            .flatten()
            .flat_map(|hunk| hunk.groups())
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        2,
        "both groups must actually receive hunks"
    );
}

/// A hunk that only deletes lines sits in a matrix column like any other, so
/// it must group with the hunks sharing that column and those relations.
///
/// Its own span in the graph is empty — nothing is left of it in the new
/// file — which is no reason for it to belong to no column.
#[test]
fn a_deleted_region_groups_with_the_hunks_of_its_column() {
    let hunk = |old_start, old_lines, new_start, new_lines| Hunk {
        old_start,
        old_lines,
        new_start,
        new_lines,
        lines: vec![],
    };
    // One commit, nobody else touching the file: it modifies line 3 and
    // deletes lines 15-16. Both regions are its own column alone.
    let target = make_commit_diff(
        "aaa111",
        vec![FileDiff {
            old_path: Some(PathBuf::from("a.rs")),
            new_path: Some(PathBuf::from("a.rs")),
            status: crate::DeltaStatus::Modified,
            is_binary: false,
            hunks: vec![hunk(3, 1, 3, 1), hunk(15, 2, 14, 0)],
        }],
    );

    let assignment = assign_hunk_groups(&[target], &Oid::from("aaa111"), &mut |_| true)
        .unwrap()
        .expect("commit is present in the diffs");

    let group_of = |hunk| {
        assignment
            .hunk(ChangePos(0), HunkPos(hunk))
            .unwrap()
            .groups()
    };
    assert_eq!(
        group_of(1),
        group_of(0),
        "the deletion shares the modification's column and relations"
    );
    assert_eq!(assignment.group_count, 1);
}

/// A progress callback that asks to stop ends the assignment early.
#[test]
fn assign_hunk_groups_stops_when_progress_asks_it_to() {
    let earlier = make_commit_diff(
        "aaa111",
        vec![make_file_diff(None, Some("a.rs"), 0, 0, 1, 10)],
    );
    let target = make_commit_diff(
        "bbb222",
        vec![make_file_diff(Some("a.rs"), Some("a.rs"), 3, 1, 3, 1)],
    );

    let result = assign_hunk_groups(&[earlier, target], &Oid::from("bbb222"), &mut |_| false);

    assert_eq!(result.unwrap_err(), Interrupted);
}

/// A delta with no hunks contributes no cluster.
///
/// The staged/unstaged rows now appear for a change that carries no hunks — a
/// binary file, an empty one, a mode-only change — and a fragmap is about line
/// ranges, which such a change has none of. The row is present with an empty
/// column rather than dropped or faked onto lines it does not touch.
#[test]
fn test_hunkless_delta_contributes_no_cluster() {
    let hunkless = CommitDiff {
        commit: make_commit_info(),
        files: vec![FileDiff {
            old_path: Some("image.png".into()),
            new_path: Some("image.png".into()),
            status: crate::DeltaStatus::Modified,
            is_binary: true,
            hunks: vec![],
        }],
    };
    let with_hunks = CommitDiff {
        commit: make_commit_info(),
        files: vec![FileDiff {
            old_path: Some("file.txt".into()),
            new_path: Some("file.txt".into()),
            status: crate::DeltaStatus::Modified,
            is_binary: false,
            hunks: vec![Hunk {
                old_start: 1,
                old_lines: 1,
                new_start: 1,
                new_lines: 1,
                lines: vec![],
            }],
        }],
    };

    assert!(extract_spans(&hunkless).is_empty());

    let fragmap = build_fragmap(&[hunkless, with_hunks], false, &mut |_| true).unwrap();
    assert_eq!(fragmap.matrix.len(), 2, "both commits keep a row");
    assert!(
        fragmap.matrix[0].iter().all(|t| *t == TouchKind::None),
        "the hunkless commit touches no cluster"
    );
    assert!(
        fragmap.matrix[1].iter().any(|t| *t != TouchKind::None),
        "the commit with hunks still clusters"
    );
}

/// Columns come out in the order git lists files, which is the order of their
/// bytes. `Path` compares component by component, so it sorts `repo/x.rs`
/// before `repo.rs` where the bytes put `.` (0x2E) before `/` (0x2F) — and this
/// project's own layout has that pair for every module with sub-modules.
///
/// The order is not cosmetic: `assign_hunk_groups` walks the same list, so it
/// also decides which hunk group is numbered first and which hunk the rescue
/// path cuts.
#[test]
fn clusters_come_out_in_byte_order_not_path_component_order() {
    let commits = vec![make_commit_diff(
        "c1",
        vec![
            make_file_diff(None, Some("repo/git2_impl.rs"), 0, 0, 1, 3),
            make_file_diff(None, Some("repo.rs"), 0, 0, 1, 3),
        ],
    )];

    // Undeduplicated: both files are touched by the same commit, so dedup
    // would merge their columns and hide the order being asserted.
    let fragmap = build_fragmap(&commits, false, &mut |_| true).unwrap();

    let paths: Vec<&Path> = fragmap
        .clusters
        .iter()
        .map(|c| c.spans[0].path.as_path())
        .collect();
    assert_eq!(
        paths,
        vec![Path::new("repo.rs"), Path::new("repo/git2_impl.rs")]
    );
}
