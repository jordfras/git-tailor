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

//! Clustering edge cases of the span propagation graph: insertions, deletions,
//! renames and deduplication.

use super::*;

#[test]
fn build_fragmap_pure_insertion_clusters_with_later_modifier() {
    // c1 inserts 10 lines starting at position 5 (old_lines=0).
    // c2 then modifies 3 lines starting at old position 7 (within c1's block).
    // They overlap → must share a cluster.
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(Some("f.rs"), Some("f.rs"), 5, 0, 5, 10)],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(Some("f.rs"), Some("f.rs"), 7, 3, 7, 3)],
        ),
    ];
    let fm = build_fragmap(&commits, true, &mut |_| true).unwrap();
    assert!(fm.shares_cluster_with(CommitPos(0), CommitPos(1)));
}

#[test]
fn build_fragmap_far_deletion_does_not_cluster_with_unrelated_modify() {
    // c1 modifies lines 1-5 of one region.
    // c2 only deletes lines 50-53 (far away, different region, new_lines=0).
    // c2's deletion is far from c1 → separate clusters.
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(Some("f.rs"), Some("f.rs"), 1, 3, 1, 5)],
        ),
        make_commit_diff(
            "c2",
            vec![FileDiff {
                old_path: Some("f.rs".into()),
                new_path: Some("f.rs".into()),
                status: crate::DeltaStatus::Modified,
                is_binary: false,
                hunks: vec![Hunk {
                    old_start: 50,
                    old_lines: 3,
                    new_start: 50,
                    new_lines: 0,
                    lines: vec![],
                }],
            }],
        ),
    ];
    let fm = build_fragmap(&commits, true, &mut |_| true).unwrap();
    assert!(!fm.shares_cluster_with(CommitPos(0), CommitPos(1)));
}

#[test]
fn build_fragmap_file_rename_cluster_is_labeled_with_the_first_path() {
    // A commit that renames foo.rs → bar.rs. The cluster is labeled with the
    // path the file was first seen under — foo.rs.
    let c1 = CommitDiff {
        commit: make_commit_info_with_oid("c1"),
        files: vec![FileDiff {
            old_path: Some("foo.rs".into()),
            new_path: Some("bar.rs".into()),
            status: crate::DeltaStatus::Modified,
            is_binary: false,
            hunks: vec![Hunk {
                old_start: 5,
                old_lines: 3,
                new_start: 5,
                new_lines: 4,
                lines: vec![],
            }],
        }],
    };
    let fm = build_fragmap(&[c1], true, &mut |_| true).unwrap();
    assert_eq!(fm.clusters.len(), 1);
    assert_eq!(fm.clusters[0].spans[0].path, Path::new("foo.rs"));
}

#[test]
fn build_fragmap_rename_groups_old_and_new_in_same_cluster() {
    // Commit 0 touches foo.rs lines 1-10.
    // Commit 1 renames foo.rs → bar.rs and modifies overlapping lines 5-12.
    // Both should land in the same cluster because the rename carries foo.rs
    // on as bar.rs: one file.
    let c0 = make_commit_diff(
        "c0",
        vec![make_file_diff(Some("foo.rs"), Some("foo.rs"), 1, 0, 1, 10)],
    );
    let c1 = CommitDiff {
        commit: make_commit_info_with_oid("c1"),
        files: vec![FileDiff {
            old_path: Some("foo.rs".into()),
            new_path: Some("bar.rs".into()),
            status: crate::DeltaStatus::Modified,
            is_binary: false,
            hunks: vec![Hunk {
                old_start: 5,
                old_lines: 6,
                new_start: 5,
                new_lines: 8,
                lines: vec![],
            }],
        }],
    };
    let fm = build_fragmap(&[c0, c1], true, &mut |_| true).unwrap();
    // Both commits share a cluster — the overlapping region groups them.
    assert!(
        fm.clusters.iter().any(|cl| {
            cl.commit_oids.contains(&VirtualOid::Real(Oid::from("c0")))
                && cl.commit_oids.contains(&VirtualOid::Real(Oid::from("c1")))
        }),
        "expected c0 and c1 to share a cluster via rename tracking"
    );
}

#[test]
fn build_fragmap_single_commit_two_regions_deduped_to_one_column() {
    // One commit touching two non-overlapping regions of the same file.
    // Both SPG paths have the same active-node set {c1} → deduplicated to 1 column.
    let mut c1 = make_commit_diff(
        "c1",
        vec![make_file_diff(Some("f.rs"), Some("f.rs"), 1, 0, 1, 5)],
    );
    c1.files
        .push(make_file_diff(Some("f.rs"), Some("f.rs"), 100, 0, 100, 5));
    let fm = build_fragmap(&[c1], true, &mut |_| true).unwrap();
    assert_eq!(fm.clusters.len(), 1);
    assert_ne!(fm.matrix[0][0], TouchKind::None);
}

#[test]
fn build_fragmap_no_dedup_keeps_identical_activation_pattern_columns() {
    // Same scenario as the dedup test above, but with deduplicate=false.
    // Both clusters have the same activation pattern {c1}, but they must
    // NOT be merged — the full view should expose all raw columns.
    let mut c1 = make_commit_diff(
        "c1",
        vec![make_file_diff(Some("f.rs"), Some("f.rs"), 1, 0, 1, 5)],
    );
    c1.files
        .push(make_file_diff(Some("f.rs"), Some("f.rs"), 100, 0, 100, 5));
    let fm = build_fragmap(&[c1], false, &mut |_| true).unwrap();
    assert_eq!(fm.clusters.len(), 2);
    assert_ne!(fm.matrix[0][0], TouchKind::None);
    assert_ne!(fm.matrix[0][1], TouchKind::None);
}

#[test]
fn build_fragmap_two_commits_separate_regions_not_deduped() {
    // c1 and c2 each touch a distinct region → different activation patterns → 2 columns.
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(Some("f.rs"), Some("f.rs"), 1, 0, 1, 5)],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(Some("f.rs"), Some("f.rs"), 100, 0, 100, 5)],
        ),
    ];
    let fm = build_fragmap(&commits, true, &mut |_| true).unwrap();
    assert_eq!(fm.clusters.len(), 2);
}

#[test]
fn build_fragmap_three_commits_sequential_on_same_region() {
    // c1 introduces a block, c2 refines it, c3 refines it again.
    // All three share a cluster; c1 and c3 are also related.
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(Some("f.rs"), Some("f.rs"), 10, 5, 10, 10)],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(Some("f.rs"), Some("f.rs"), 12, 3, 12, 3)],
        ),
        make_commit_diff(
            "c3",
            vec![make_file_diff(Some("f.rs"), Some("f.rs"), 11, 2, 11, 2)],
        ),
    ];
    let fm = build_fragmap(&commits, true, &mut |_| true).unwrap();
    assert!(fm.shares_cluster_with(CommitPos(0), CommitPos(1)));
    assert!(fm.shares_cluster_with(CommitPos(0), CommitPos(2)));
    assert!(fm.shares_cluster_with(CommitPos(1), CommitPos(2)));
}

#[test]
fn build_fragmap_empty_span_does_not_panic() {
    // A commit with a single-line addition (new_lines=1) followed by a
    // commit that touches an adjacent but non-overlapping line.
    // Regression guard: no panic or infinite loop in SPG construction.
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(Some("f.rs"), Some("f.rs"), 10, 1, 10, 1)],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(Some("f.rs"), Some("f.rs"), 20, 1, 20, 1)],
        ),
    ];
    let fm = build_fragmap(&commits, true, &mut |_| true).unwrap();
    assert_eq!(fm.commits.len(), 2);
}

#[test]
fn build_fragmap_adjacent_insertions_cluster_despite_generation_gap() {
    // Reproduces a bug where adjacent insertions in the same file failed to
    // cluster when non-touching commits created a generation gap.
    //
    // Setup:
    //   c0: creates f.rs by inserting 182 lines (@@ -0,0 +1,182 @@)
    //   c1..c7: touch DIFFERENT files only (generation gap for f.rs)
    //   c8: inserts 1 line in f.rs (@@ -29,0 +31,1 @@)
    //   c9..c21: touch DIFFERENT files only (another generation gap)
    //   c22: inserts 1 line adjacent to c8's insertion (@@ -31,0 +32,1 @@)
    //
    // c0, c8, and c22 all insert at adjacent positions in f.rs, so they must
    // share a cluster.  Before the fix, c8's active node stayed active across
    // the gap (c9-c21), causing spg_add_on_top_of level 3 to reject the
    // Point-on-border overlap that would connect c22 back to c8's lineage.
    let mut commits = Vec::new();

    // c0 (gen 0): create f.rs with 182 lines
    commits.push(make_commit_diff(
        "c0",
        vec![FileDiff {
            old_path: None,
            new_path: Some("f.rs".into()),
            status: crate::DeltaStatus::Added,
            is_binary: false,
            hunks: vec![Hunk {
                old_start: 0,
                old_lines: 0,
                new_start: 1,
                new_lines: 182,
                lines: vec![],
            }],
        }],
    ));

    // c1..c7 (gen 1-7): only touch other files
    for i in 1..=7 {
        commits.push(make_commit_diff(
            &format!("c{i}"),
            vec![make_file_diff(
                Some("other.rs"),
                Some("other.rs"),
                i as u32,
                1,
                i as u32,
                2,
            )],
        ));
    }

    // c8 (gen 8): insert 1 line in f.rs
    commits.push(make_commit_diff(
        "c8",
        vec![FileDiff {
            old_path: Some("f.rs".into()),
            new_path: Some("f.rs".into()),
            status: crate::DeltaStatus::Modified,
            is_binary: false,
            hunks: vec![Hunk {
                old_start: 29,
                old_lines: 0,
                new_start: 31,
                new_lines: 1,
                lines: vec![],
            }],
        }],
    ));

    // c9..c21 (gen 9-21): only touch other files
    for i in 9..=21 {
        commits.push(make_commit_diff(
            &format!("c{i}"),
            vec![make_file_diff(
                Some("other.rs"),
                Some("other.rs"),
                i as u32,
                1,
                i as u32,
                2,
            )],
        ));
    }

    // c22 (gen 22): insert 1 line adjacent to c8's insertion
    commits.push(make_commit_diff(
        "c22",
        vec![FileDiff {
            old_path: Some("f.rs".into()),
            new_path: Some("f.rs".into()),
            status: crate::DeltaStatus::Modified,
            is_binary: false,
            hunks: vec![Hunk {
                old_start: 31,
                old_lines: 0,
                new_start: 32,
                new_lines: 1,
                lines: vec![],
            }],
        }],
    ));

    let fm = build_fragmap(&commits, true, &mut |_| true).unwrap();

    // c0 (index 0), c8 (index 8), and c22 (index 22) insert at adjacent
    // positions in f.rs — they must all share a cluster.
    assert!(
        fm.shares_cluster_with(CommitPos(0), CommitPos(8)),
        "c0 and c8 should share a cluster"
    );
    assert!(
        fm.shares_cluster_with(CommitPos(8), CommitPos(22)),
        "c8 and c22 should share a cluster (adjacent insertions despite generation gap)"
    );
    assert!(
        fm.shares_cluster_with(CommitPos(0), CommitPos(22)),
        "c0 and c22 should share a cluster"
    );
}
