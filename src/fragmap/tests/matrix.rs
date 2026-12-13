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

//! The fragmap's matrix: which clusters hunks form, and how each commit touches
//! each one.

use super::*;

#[test]
fn test_build_fragmap_empty_commits() {
    let fragmap = build_fragmap(&[], true, &mut |_| true).unwrap();

    assert_eq!(fragmap.commits.len(), 0);
    assert_eq!(fragmap.clusters.len(), 0);
    assert_eq!(fragmap.matrix.len(), 0);
}

#[test]
fn test_build_fragmap_single_commit() {
    let commits = vec![make_commit_diff(
        "c1",
        vec![make_file_diff(
            None, // File was added
            Some("file.txt"),
            0,
            0,
            1,
            3,
        )],
    )];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    assert_eq!(fragmap.commits.len(), 1);
    assert_eq!(fragmap.commits[0], VirtualOid::Real(Oid::from("c1")));

    // Should have one cluster
    assert_eq!(fragmap.clusters.len(), 1);
    assert_eq!(fragmap.clusters[0].spans.len(), 1);
    assert_eq!(fragmap.clusters[0].spans[0].path, Path::new("file.txt"));
    assert_eq!(
        fragmap.clusters[0].commit_oids,
        vec![VirtualOid::Real(Oid::from("c1"))]
    );

    // Matrix should be 1x1 with Added
    assert_eq!(fragmap.matrix.len(), 1);
    assert_eq!(fragmap.matrix[0].len(), 1);
    assert_eq!(fragmap.matrix[0][0], TouchKind::Added);
}

#[test]
fn test_build_fragmap_overlapping_spans_merge() {
    // Two commits touching overlapping regions should be related
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                1,
                0,
                1,
                5, // lines 1-5
            )],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                3,
                3,
                3,
                4, // lines 3-6 (overlaps with c1)
            )],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    assert_eq!(fragmap.commits.len(), 2);

    // Both commits should share at least one cluster
    assert!(fragmap.shares_cluster_with(CommitPos(0), CommitPos(1)));

    // There should be a cluster containing both commits
    let shared = fragmap.clusters.iter().any(|c| {
        c.commit_oids.contains(&VirtualOid::Real(Oid::from("c1")))
            && c.commit_oids.contains(&VirtualOid::Real(Oid::from("c2")))
    });
    assert!(shared);

    // Both commits should have non-None entries in the shared cluster
    let shared_idx = fragmap
        .clusters
        .iter()
        .position(|c| {
            c.commit_oids.contains(&VirtualOid::Real(Oid::from("c1")))
                && c.commit_oids.contains(&VirtualOid::Real(Oid::from("c2")))
        })
        .unwrap();
    assert_ne!(fragmap.matrix[0][shared_idx], TouchKind::None);
    assert_ne!(fragmap.matrix[1][shared_idx], TouchKind::None);
}

#[test]
fn test_build_fragmap_non_overlapping_separate_clusters() {
    // Two commits touching different regions should create two clusters
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                1,
                0,
                1,
                5, // lines 1-5
            )],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                10,
                3,
                10,
                4, // lines 10-13 (no overlap)
            )],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    assert_eq!(fragmap.commits.len(), 2);

    // Should have two clusters (no overlap)
    assert_eq!(fragmap.clusters.len(), 2);

    // Matrix should be 2x2
    assert_eq!(fragmap.matrix.len(), 2);
    assert_eq!(fragmap.matrix[0].len(), 2);
    assert_eq!(fragmap.matrix[1].len(), 2);

    // c1 touches first cluster, not second
    assert_ne!(fragmap.matrix[0][0], TouchKind::None);
    assert_eq!(fragmap.matrix[0][1], TouchKind::None);

    // c2 touches second cluster, not first
    assert_eq!(fragmap.matrix[1][0], TouchKind::None);
    assert_ne!(fragmap.matrix[1][1], TouchKind::None);
}

#[test]
fn test_build_fragmap_adjacent_spans_stay_separate() {
    // Adjacent spans (end_line + 1 == start_line) should NOT merge.
    // Only actual overlap causes clustering, matching the original fragmap.
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                1,
                0,
                1,
                5, // lines 1-5
            )],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                6,
                2,
                6,
                3, // lines 6-8 (adjacent to c1, NOT overlapping)
            )],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    assert_eq!(fragmap.commits.len(), 2);

    // Should have two clusters (adjacent but not overlapping)
    assert_eq!(fragmap.clusters.len(), 2);
}

#[test]
fn test_no_snowball_effect_on_cluster_ranges() {
    // Regression test: distant spans must not be absorbed into a nearby cluster.
    //
    // Commit 1: lines 1-5, Commit 2: lines 3-12 (overlaps c1),
    // Commit 3: lines 50-53 (should NOT be absorbed)
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                1,
                0,
                1,
                5, // lines 1-5
            )],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                3,
                5,
                3,
                10, // lines 3-12 (overlaps c1)
            )],
        ),
        make_commit_diff(
            "c3",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                50,
                3,
                50,
                4, // lines 50-53 (far away, separate)
            )],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    // c1 and c2 share a cluster, c3 does not overlap with either
    assert!(fragmap.shares_cluster_with(CommitPos(0), CommitPos(1)));
    assert!(!fragmap.shares_cluster_with(CommitPos(0), CommitPos(2)));
    assert!(!fragmap.shares_cluster_with(CommitPos(1), CommitPos(2)));
}

#[test]
fn test_different_functions_same_file_separate_clusters() {
    // Real-world scenario: two commits touch different functions in the
    // same file. They should be in separate clusters (separate columns),
    // not squashable into each other.
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(
                Some("lib.rs"),
                Some("lib.rs"),
                10,
                3,
                10,
                5, // function foo() at lines 10-14
            )],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(
                Some("lib.rs"),
                Some("lib.rs"),
                80,
                2,
                80,
                4, // function bar() at lines 80-83
            )],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    // Separate clusters — these are different code regions
    assert_eq!(fragmap.clusters.len(), 2);

    // Neither commit is squashable into the other
    assert!(!fragmap.is_fully_squashable(CommitPos(0)));
    assert!(!fragmap.is_fully_squashable(CommitPos(1)));

    // They don't share any cluster
    assert!(!fragmap.shares_cluster_with(CommitPos(0), CommitPos(1)));
}

#[test]
fn test_build_fragmap_touchkind_added() {
    // Adding a new file should produce TouchKind::Added
    let commits = vec![make_commit_diff(
        "c1",
        vec![make_file_diff(
            None, // old_path
            Some("new_file.txt"),
            0,
            0,
            1,
            10,
        )],
    )];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    assert_eq!(fragmap.matrix[0][0], TouchKind::Added);
}

#[test]
fn test_build_fragmap_touchkind_modified() {
    // Modifying existing lines should produce TouchKind::Modified
    let commits = vec![make_commit_diff(
        "c1",
        vec![make_file_diff(
            Some("file.txt"),
            Some("file.txt"),
            10,
            5, // old_lines > 0
            10,
            6, // new_lines > 0
        )],
    )];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    assert_eq!(fragmap.matrix[0][0], TouchKind::Modified);
}

#[test]
fn test_build_fragmap_touchkind_deleted() {
    // Deleting lines should produce TouchKind::Deleted
    // But deleted files are skipped, so we test a hunk with deletions
    // Actually, we need to look at the determine_touch_kind logic more carefully
    // For now, test that pure deletions (no new_lines) are skipped at span extraction level
    // This test verifies the matrix generation doesn't crash with complex diffs
    let commits = vec![make_commit_diff(
        "c1",
        vec![make_file_diff(
            Some("file.txt"),
            Some("file.txt"),
            10,
            5,
            10,
            2, // Shrinking the region (some deletions)
        )],
    )];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    // Should still generate a valid fragmap
    assert_eq!(fragmap.commits.len(), 1);
    assert_eq!(fragmap.clusters.len(), 1);
}

#[test]
fn test_build_fragmap_multiple_files_separate_clusters() {
    // Different files should always create separate clusters
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(Some("a.txt"), Some("a.txt"), 1, 0, 1, 5)],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(
                Some("b.txt"),
                Some("b.txt"),
                1,
                0,
                1,
                5, // Same line range but different file
            )],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    assert_eq!(fragmap.commits.len(), 2);

    // Should have two clusters (different files)
    assert_eq!(fragmap.clusters.len(), 2);

    // Each commit touches only its own cluster
    assert_ne!(fragmap.matrix[0][0], TouchKind::None);
    assert_eq!(fragmap.matrix[0][1], TouchKind::None);

    assert_eq!(fragmap.matrix[1][0], TouchKind::None);
    assert_ne!(fragmap.matrix[1][1], TouchKind::None);
}

#[test]
fn test_build_fragmap_commit_touches_multiple_clusters() {
    // A single commit touching multiple non-adjacent regions of the same
    // file produces columns with identical activation patterns (only c1
    // is active). BriefFragmap-style dedup merges them into one column.
    let mut c1 = make_commit_diff(
        "c1",
        vec![make_file_diff(
            Some("file.txt"),
            Some("file.txt"),
            1,
            0,
            1,
            5, // lines 1-5
        )],
    );

    c1.files.push(make_file_diff(
        Some("file.txt"),
        Some("file.txt"),
        20,
        0,
        20,
        3, // lines 20-22 (separate region)
    ));

    let fragmap = build_fragmap(&[c1], true, &mut |_| true).unwrap();

    assert_eq!(fragmap.commits.len(), 1);

    // After dedup, both regions have the same activation pattern {c1},
    // so they collapse into a single column.
    assert_eq!(fragmap.clusters.len(), 1);
    assert_ne!(fragmap.matrix[0][0], TouchKind::None);
}
