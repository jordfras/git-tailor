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

use super::*;
use crate::{CommitDiff, CommitInfo, FileDiff, Hunk, Oid, VirtualOid};
use std::path::{Path, PathBuf};

fn make_commit_info() -> CommitInfo {
    CommitInfo {
        oid: VirtualOid::Real(Oid::from("abc123")),
        summary: "Test commit".to_string(),
        summary_key: "Test commit".into(),
        author: Some("Test Author".to_string()),
        date: Some("123456789".to_string()),
        parent_oids: vec![],
        message: "Test commit".to_string(),
        author_email: Some("test@example.com".to_string()),
        author_date: Some(time::OffsetDateTime::from_unix_timestamp(123456789).unwrap()),
        committer: Some("Test Committer".to_string()),
        committer_email: Some("committer@example.com".to_string()),
        commit_date: Some(time::OffsetDateTime::from_unix_timestamp(123456789).unwrap()),
    }
}

#[test]
fn test_extract_spans_single_hunk() {
    let commit_diff = CommitDiff {
        commit: make_commit_info(),
        files: vec![FileDiff {
            old_path: Some("file.txt".into()),
            new_path: Some("file.txt".into()),
            status: crate::DeltaStatus::Modified,
            is_binary: false,
            hunks: vec![Hunk {
                old_start: 10,
                old_lines: 3,
                new_start: 10,
                new_lines: 5,
                lines: vec![],
            }],
        }],
    };

    let spans = extract_spans(&commit_diff);

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].path, Path::new("file.txt"));
    assert_eq!(spans[0].start_line, 10);
    assert_eq!(spans[0].end_line, 14); // 10 + 5 - 1
}

#[test]
fn test_extract_spans_multiple_hunks() {
    let commit_diff = CommitDiff {
        commit: make_commit_info(),
        files: vec![FileDiff {
            old_path: Some("file.txt".into()),
            new_path: Some("file.txt".into()),
            status: crate::DeltaStatus::Modified,
            is_binary: false,
            hunks: vec![
                Hunk {
                    old_start: 5,
                    old_lines: 2,
                    new_start: 5,
                    new_lines: 3,
                    lines: vec![],
                },
                Hunk {
                    old_start: 20,
                    old_lines: 1,
                    new_start: 21,
                    new_lines: 2,
                    lines: vec![],
                },
            ],
        }],
    };

    let spans = extract_spans(&commit_diff);

    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].path, Path::new("file.txt"));
    assert_eq!(spans[0].start_line, 5);
    assert_eq!(spans[0].end_line, 7); // 5 + 3 - 1

    assert_eq!(spans[1].path, Path::new("file.txt"));
    assert_eq!(spans[1].start_line, 21);
    assert_eq!(spans[1].end_line, 22); // 21 + 2 - 1
}

#[test]
fn test_extract_spans_multiple_files() {
    let commit_diff = CommitDiff {
        commit: make_commit_info(),
        files: vec![
            FileDiff {
                old_path: Some("a.txt".into()),
                new_path: Some("a.txt".into()),
                status: crate::DeltaStatus::Modified,
                is_binary: false,
                hunks: vec![Hunk {
                    old_start: 1,
                    old_lines: 1,
                    new_start: 1,
                    new_lines: 2,
                    lines: vec![],
                }],
            },
            FileDiff {
                old_path: Some("b.txt".into()),
                new_path: Some("b.txt".into()),
                status: crate::DeltaStatus::Modified,
                is_binary: false,
                hunks: vec![Hunk {
                    old_start: 10,
                    old_lines: 3,
                    new_start: 10,
                    new_lines: 4,
                    lines: vec![],
                }],
            },
        ],
    };

    let spans = extract_spans(&commit_diff);

    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].path, Path::new("a.txt"));
    assert_eq!(spans[0].start_line, 1);
    assert_eq!(spans[0].end_line, 2);

    assert_eq!(spans[1].path, Path::new("b.txt"));
    assert_eq!(spans[1].start_line, 10);
    assert_eq!(spans[1].end_line, 13);
}

#[test]
fn test_extract_spans_skips_deleted_files() {
    let commit_diff = CommitDiff {
        commit: make_commit_info(),
        files: vec![
            FileDiff {
                old_path: Some("file.txt".into()),
                new_path: Some("file.txt".into()),
                status: crate::DeltaStatus::Modified,
                is_binary: false,
                hunks: vec![Hunk {
                    old_start: 1,
                    old_lines: 1,
                    new_start: 1,
                    new_lines: 2,
                    lines: vec![],
                }],
            },
            FileDiff {
                old_path: Some("deleted.txt".into()),
                new_path: None, // File was deleted
                status: crate::DeltaStatus::Deleted,
                is_binary: false,
                hunks: vec![Hunk {
                    old_start: 1,
                    old_lines: 5,
                    new_start: 0,
                    new_lines: 0,
                    lines: vec![],
                }],
            },
        ],
    };

    let spans = extract_spans(&commit_diff);

    // Should only have span from file.txt, not from deleted.txt
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].path, Path::new("file.txt"));
}

#[test]
fn test_extract_spans_skips_empty_hunks() {
    let commit_diff = CommitDiff {
        commit: make_commit_info(),
        files: vec![FileDiff {
            old_path: Some("file.txt".into()),
            new_path: Some("file.txt".into()),
            status: crate::DeltaStatus::Modified,
            is_binary: false,
            hunks: vec![
                Hunk {
                    old_start: 5,
                    old_lines: 2,
                    new_start: 5,
                    new_lines: 3,
                    lines: vec![],
                },
                Hunk {
                    old_start: 10,
                    old_lines: 1,
                    new_start: 8,
                    new_lines: 0, // Empty hunk (pure deletion in context)
                    lines: vec![],
                },
            ],
        }],
    };

    let spans = extract_spans(&commit_diff);

    // Should only have span from first hunk, not the empty one
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_line, 5);
    assert_eq!(spans[0].end_line, 7);
}

#[test]
fn test_extract_spans_added_file() {
    let commit_diff = CommitDiff {
        commit: make_commit_info(),
        files: vec![FileDiff {
            old_path: None, // File was added
            new_path: Some("new_file.txt".into()),
            status: crate::DeltaStatus::Added,
            is_binary: false,
            hunks: vec![Hunk {
                old_start: 0,
                old_lines: 0,
                new_start: 1,
                new_lines: 10,
                lines: vec![],
            }],
        }],
    };

    let spans = extract_spans(&commit_diff);

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].path, Path::new("new_file.txt"));
    assert_eq!(spans[0].start_line, 1);
    assert_eq!(spans[0].end_line, 10);
}

#[test]
fn test_extract_spans_single_line_change() {
    let commit_diff = CommitDiff {
        commit: make_commit_info(),
        files: vec![FileDiff {
            old_path: Some("file.txt".into()),
            new_path: Some("file.txt".into()),
            status: crate::DeltaStatus::Modified,
            is_binary: false,
            hunks: vec![Hunk {
                old_start: 42,
                old_lines: 1,
                new_start: 42,
                new_lines: 1,
                lines: vec![],
            }],
        }],
    };

    let spans = extract_spans(&commit_diff);

    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start_line, 42);
    assert_eq!(spans[0].end_line, 42); // Single line: 42 + 1 - 1 = 42
}

#[test]
fn test_extract_spans_empty_commit() {
    let commit_diff = CommitDiff {
        commit: make_commit_info(),
        files: vec![],
    };

    let spans = extract_spans(&commit_diff);

    assert_eq!(spans.len(), 0);
}

#[test]
fn test_propagation_sequential_commits_same_file() {
    // Two commits touching different, distant parts of the same file.
    // After propagation they should not share a cluster.
    let commits = vec![
        CommitDiff {
            commit: make_commit_info_with_oid("c1"),
            files: vec![FileDiff {
                old_path: Some("f.rs".into()),
                new_path: Some("f.rs".into()),
                status: crate::DeltaStatus::Modified,
                is_binary: false,
                hunks: vec![Hunk {
                    old_start: 10,
                    old_lines: 5,
                    new_start: 10,
                    new_lines: 8,
                    lines: vec![],
                }],
            }],
        },
        CommitDiff {
            commit: make_commit_info_with_oid("c2"),
            files: vec![FileDiff {
                old_path: Some("f.rs".into()),
                new_path: Some("f.rs".into()),
                status: crate::DeltaStatus::Modified,
                is_binary: false,
                hunks: vec![Hunk {
                    old_start: 50,
                    old_lines: 5,
                    new_start: 50,
                    new_lines: 5,
                    lines: vec![],
                }],
            }],
        },
    ];

    let fm = build_fragmap(&commits, true, &mut |_| true).unwrap();
    assert!(!fm.shares_cluster_with(CommitPos(0), CommitPos(1)));
}

#[test]
fn test_propagation_overlapping_hunks_are_related() {
    // Commit 1 inserts a large block. Commit 2 modifies within that block.
    // After propagation commit 1's span includes commit 2's region.
    let commits = vec![
        CommitDiff {
            commit: make_commit_info_with_oid("c1"),
            files: vec![FileDiff {
                old_path: Some("f.rs".into()),
                new_path: Some("f.rs".into()),
                status: crate::DeltaStatus::Modified,
                is_binary: false,
                hunks: vec![Hunk {
                    old_start: 10,
                    old_lines: 5,
                    new_start: 10,
                    new_lines: 55,
                    lines: vec![],
                }],
            }],
        },
        CommitDiff {
            commit: make_commit_info_with_oid("c2"),
            files: vec![FileDiff {
                old_path: Some("f.rs".into()),
                new_path: Some("f.rs".into()),
                status: crate::DeltaStatus::Modified,
                is_binary: false,
                hunks: vec![Hunk {
                    old_start: 30,
                    old_lines: 10,
                    new_start: 30,
                    new_lines: 10,
                    lines: vec![],
                }],
            }],
        },
    ];

    let fm = build_fragmap(&commits, true, &mut |_| true).unwrap();
    assert!(fm.shares_cluster_with(CommitPos(0), CommitPos(1)));
}

#[test]
fn test_propagation_distant_changes_not_related() {
    // Changes far apart in the same file should not cluster.
    let commits = vec![
        CommitDiff {
            commit: make_commit_info_with_oid("c1"),
            files: vec![FileDiff {
                old_path: Some("f.rs".into()),
                new_path: Some("f.rs".into()),
                status: crate::DeltaStatus::Modified,
                is_binary: false,
                hunks: vec![Hunk {
                    old_start: 10,
                    old_lines: 3,
                    new_start: 10,
                    new_lines: 5,
                    lines: vec![],
                }],
            }],
        },
        CommitDiff {
            commit: make_commit_info_with_oid("c2"),
            files: vec![FileDiff {
                old_path: Some("f.rs".into()),
                new_path: Some("f.rs".into()),
                status: crate::DeltaStatus::Modified,
                is_binary: false,
                hunks: vec![Hunk {
                    old_start: 200,
                    old_lines: 5,
                    new_start: 202,
                    new_lines: 5,
                    lines: vec![],
                }],
            }],
        },
    ];

    let fm = build_fragmap(&commits, true, &mut |_| true).unwrap();
    assert!(!fm.shares_cluster_with(CommitPos(0), CommitPos(1)));
}

// Helper functions for matrix generation tests

fn make_commit_info_with_oid(oid: &str) -> CommitInfo {
    CommitInfo {
        oid: VirtualOid::Real(Oid::from(oid)),
        summary: format!("Commit {}", oid),
        summary_key: bstr::BString::from(format!("Commit {}", oid)),
        author: Some("Test Author".to_string()),
        date: Some("123456789".to_string()),
        parent_oids: vec![],
        message: format!("Commit {}", oid),
        author_email: Some("test@example.com".to_string()),
        author_date: Some(time::OffsetDateTime::from_unix_timestamp(123456789).unwrap()),
        committer: Some("Test Committer".to_string()),
        committer_email: Some("committer@example.com".to_string()),
        commit_date: Some(time::OffsetDateTime::from_unix_timestamp(123456789).unwrap()),
    }
}

fn make_file_diff(
    old_path: Option<&str>,
    new_path: Option<&str>,
    old_start: u32,
    old_lines: u32,
    new_start: u32,
    new_lines: u32,
) -> FileDiff {
    FileDiff {
        old_path: old_path.map(PathBuf::from),
        new_path: new_path.map(PathBuf::from),
        // Derived, not hardcoded: `determine_touch_kind` reads the status, so a
        // fixture that says `Modified` for every shape cannot exercise it. (A
        // real libgit2 add sets both paths *and* `Added`; what matters here is
        // that the two agree.)
        status: match (old_path, new_path) {
            (None, Some(_)) => crate::DeltaStatus::Added,
            (Some(_), None) => crate::DeltaStatus::Deleted,
            _ => crate::DeltaStatus::Modified,
        },
        is_binary: false,
        hunks: vec![Hunk {
            old_start,
            old_lines,
            new_start,
            new_lines,
            lines: vec![],
        }],
    }
}

fn make_commit_diff(oid: &str, files: Vec<FileDiff>) -> CommitDiff {
    CommitDiff {
        commit: make_commit_info_with_oid(oid),
        files,
    }
}

// Matrix generation tests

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

// Squashability analysis tests

#[test]
fn test_cluster_relation_no_relation_neither_touches() {
    // Two commits that don't touch the same cluster
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(Some("a.txt"), Some("a.txt"), 1, 0, 1, 5)],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(Some("b.txt"), Some("b.txt"), 1, 0, 1, 5)],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    // Two clusters, c1 only touches cluster 0
    assert_eq!(fragmap.clusters.len(), 2);

    let relation = fragmap.cluster_relation(CommitPos(0), CommitPos(1), ClusterPos(0));
    assert_eq!(relation, SquashRelation::NoRelation);
}

#[test]
fn test_cluster_relation_no_relation_only_one_touches() {
    // Only one commit touches the cluster
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                1,
                0,
                1,
                5,
            )],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                100,
                0,
                100,
                5, // Far away, different cluster
            )],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    assert_eq!(fragmap.clusters.len(), 2);

    // c1 touches cluster 0, c2 doesn't
    let relation = fragmap.cluster_relation(CommitPos(0), CommitPos(1), ClusterPos(0));
    assert_eq!(relation, SquashRelation::NoRelation);
}

#[test]
fn test_cluster_relation_squashable_no_collisions() {
    // Two commits touch same cluster, no commits in between
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                1,
                0,
                1,
                5,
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
                4, // Overlaps with c1
            )],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    // Find the shared cluster
    let shared_idx = fragmap
        .clusters
        .iter()
        .position(|c| {
            c.commit_oids.contains(&VirtualOid::Real(Oid::from("c1")))
                && c.commit_oids.contains(&VirtualOid::Real(Oid::from("c2")))
        })
        .expect("should have a shared cluster");

    let relation = fragmap.cluster_relation(CommitPos(0), CommitPos(1), ClusterPos(shared_idx));
    assert_eq!(relation, SquashRelation::Squashable);
}

#[test]
fn test_cluster_relation_conflicting_with_collision() {
    // Three commits touch same code region - middle one creates a collision
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                1,
                0,
                1,
                5,
            )],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                3,
                2,
                3,
                3, // Overlaps - collision
            )],
        ),
        make_commit_diff(
            "c3",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                2,
                3,
                2,
                4, // Also overlaps
            )],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    // All three commits should share at least one cluster
    let all_three_idx = fragmap
        .clusters
        .iter()
        .position(|c| {
            c.commit_oids.contains(&VirtualOid::Real(Oid::from("c1")))
                && c.commit_oids.contains(&VirtualOid::Real(Oid::from("c2")))
                && c.commit_oids.contains(&VirtualOid::Real(Oid::from("c3")))
        })
        .expect("should have a cluster with all three commits");

    // c1 and c3 have a collision (c2 in between)
    let relation = fragmap.cluster_relation(CommitPos(0), CommitPos(2), ClusterPos(all_three_idx));
    assert_eq!(relation, SquashRelation::Conflicting);
}

#[test]
fn test_cluster_relation_invalid_indices() {
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(Some("a.txt"), Some("a.txt"), 1, 0, 1, 5)],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(Some("a.txt"), Some("a.txt"), 3, 2, 3, 3)],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    // Out of range commit index
    let relation = fragmap.cluster_relation(CommitPos(0), CommitPos(10), ClusterPos(0));
    assert_eq!(relation, SquashRelation::NoRelation);

    // Out of range cluster index
    let relation = fragmap.cluster_relation(CommitPos(0), CommitPos(1), ClusterPos(10));
    assert_eq!(relation, SquashRelation::NoRelation);
}

#[test]
fn test_cluster_relation_earlier_not_less_than_later() {
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(Some("a.txt"), Some("a.txt"), 1, 0, 1, 5)],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(Some("a.txt"), Some("a.txt"), 3, 2, 3, 3)],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    // Same index
    let relation = fragmap.cluster_relation(CommitPos(1), CommitPos(1), ClusterPos(0));
    assert_eq!(relation, SquashRelation::NoRelation);

    // Earlier > later
    let relation = fragmap.cluster_relation(CommitPos(1), CommitPos(0), ClusterPos(0));
    assert_eq!(relation, SquashRelation::NoRelation);
}

#[test]
fn test_cluster_relation_multiple_clusters() {
    // Complex scenario with multiple clusters across files
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![
                make_file_diff(Some("a.txt"), Some("a.txt"), 1, 0, 1, 5),
                make_file_diff(Some("b.txt"), Some("b.txt"), 1, 0, 1, 5),
            ],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(Some("a.txt"), Some("a.txt"), 3, 2, 3, 3)],
        ),
        make_commit_diff(
            "c3",
            vec![make_file_diff(Some("b.txt"), Some("b.txt"), 3, 2, 3, 3)],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    // Find shared clusters by file
    let a_cluster_idx = fragmap
        .clusters
        .iter()
        .position(|c| {
            c.spans[0].path == Path::new("a.txt")
                && c.commit_oids.contains(&VirtualOid::Real(Oid::from("c1")))
                && c.commit_oids.contains(&VirtualOid::Real(Oid::from("c2")))
        })
        .expect("should have a shared a.txt cluster");
    let b_cluster_idx = fragmap
        .clusters
        .iter()
        .position(|c| {
            c.spans[0].path == Path::new("b.txt")
                && c.commit_oids.contains(&VirtualOid::Real(Oid::from("c1")))
                && c.commit_oids.contains(&VirtualOid::Real(Oid::from("c3")))
        })
        .expect("should have a shared b.txt cluster");

    // c1 and c2 both touch a.txt cluster - squashable (no collision)
    let relation = fragmap.cluster_relation(CommitPos(0), CommitPos(1), ClusterPos(a_cluster_idx));
    assert_eq!(relation, SquashRelation::Squashable);

    // c1 and c3 both touch b.txt cluster - squashable (no collision)
    let relation = fragmap.cluster_relation(CommitPos(0), CommitPos(2), ClusterPos(b_cluster_idx));
    assert_eq!(relation, SquashRelation::Squashable);

    // c2 and c3 don't share any cluster
    assert!(!fragmap.shares_cluster_with(CommitPos(1), CommitPos(2)));
}

#[test]
fn test_cluster_relation_squashable_with_gap() {
    // Four commits: c1 and c4 touch overlapping regions, c2 and c3 don't
    let commits = vec![
        make_commit_diff(
            "c1",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                1,
                0,
                1,
                5,
            )],
        ),
        make_commit_diff(
            "c2",
            vec![make_file_diff(
                Some("other.txt"),
                Some("other.txt"),
                1,
                0,
                1,
                5,
            )],
        ),
        make_commit_diff(
            "c3",
            vec![make_file_diff(
                Some("another.txt"),
                Some("another.txt"),
                1,
                0,
                1,
                5,
            )],
        ),
        make_commit_diff(
            "c4",
            vec![make_file_diff(
                Some("file.txt"),
                Some("file.txt"),
                3,
                2,
                3,
                3,
            )],
        ),
    ];

    let fragmap = build_fragmap(&commits, true, &mut |_| true).unwrap();

    // Find the shared file.txt cluster containing c1 and c4
    let file_cluster_idx = fragmap
        .clusters
        .iter()
        .position(|c| {
            c.spans[0].path == Path::new("file.txt")
                && c.commit_oids.contains(&VirtualOid::Real(Oid::from("c1")))
                && c.commit_oids.contains(&VirtualOid::Real(Oid::from("c4")))
        })
        .expect("should have a shared file.txt cluster");

    // c1 and c4 touch file.txt, c2 and c3 don't - squashable
    let relation =
        fragmap.cluster_relation(CommitPos(0), CommitPos(3), ClusterPos(file_cluster_idx));
    assert_eq!(relation, SquashRelation::Squashable);
}

/// Build a FragMap directly from a matrix (bypasses span extraction).
fn make_fragmap(commit_ids: &[&str], n_clusters: usize, touches: &[(usize, usize)]) -> FragMap {
    let commits: Vec<VirtualOid> = commit_ids
        .iter()
        .copied()
        .map(|s| VirtualOid::Real(Oid::from(s)))
        .collect();
    let clusters = (0..n_clusters)
        .map(|_| SpanCluster {
            spans: vec![FileSpan {
                path: "f.txt".into(),
                file: FileId::numbered(0),
                start_line: 1,
                end_line: 1,
            }],
            commit_oids: vec![],
        })
        .collect();
    let mut matrix = vec![vec![TouchKind::None; n_clusters]; commit_ids.len()];
    for &(c, cl) in touches {
        matrix[c][cl] = TouchKind::Modified;
    }
    FragMap {
        commits,
        clusters,
        matrix,
    }
}

// squash_target tests

#[test]
fn squash_target_no_shared_clusters() {
    // c0 touches cluster 0, c1 touches cluster 1 — no earlier commit in c1's cluster
    let fm = make_fragmap(&["c0", "c1"], 2, &[(0, 0), (1, 1)]);
    assert_eq!(fm.squash_target(CommitPos(1)), None);
}

#[test]
fn squash_target_adjacent() {
    // c0 and c1 both touch cluster 0 — c1's target is c0
    let fm = make_fragmap(&["c0", "c1"], 1, &[(0, 0), (1, 0)]);
    assert_eq!(fm.squash_target(CommitPos(1)), Some(CommitPos(0)));
}

#[test]
fn squash_target_with_gap() {
    // c0 and c2 touch cluster 0, c1 does not — c2's target is c0
    let fm = make_fragmap(&["c0", "c1", "c2"], 1, &[(0, 0), (2, 0)]);
    assert_eq!(fm.squash_target(CommitPos(2)), Some(CommitPos(0)));
}

#[test]
fn squash_target_chain_squashable_into_predecessor() {
    // c0, c1, c2 all touch cluster 0 — c2's nearest earlier is c1, so it
    // squashes into c1 (not blocked by c1 being "in between" c0 and c2).
    let fm = make_fragmap(&["c0", "c1", "c2"], 1, &[(0, 0), (1, 0), (2, 0)]);
    assert_eq!(fm.squash_target(CommitPos(2)), Some(CommitPos(1)));
}

#[test]
fn squash_target_multiple_clusters_same_target() {
    // c0 and c1 share clusters 0 and 1 — target is c0
    let fm = make_fragmap(&["c0", "c1"], 2, &[(0, 0), (0, 1), (1, 0), (1, 1)]);
    assert_eq!(fm.squash_target(CommitPos(1)), Some(CommitPos(0)));
}

#[test]
fn squash_target_multiple_clusters_different_targets() {
    // cluster 0: c0 and c2 → target c0
    // cluster 1: c1 and c2 → target c1
    // c2 has divergent targets → None
    let fm = make_fragmap(&["c0", "c1", "c2"], 2, &[(0, 0), (1, 1), (2, 0), (2, 1)]);
    assert_eq!(fm.squash_target(CommitPos(2)), None);
}

#[test]
fn squash_target_earliest_commit_returns_none() {
    // c0 is the earliest — nothing earlier to squash into
    let fm = make_fragmap(&["c0", "c1"], 1, &[(0, 0), (1, 0)]);
    assert_eq!(fm.squash_target(CommitPos(0)), None);
}

#[test]
fn squash_target_no_clusters_touched() {
    // c1 doesn't touch any cluster
    let fm = make_fragmap(&["c0", "c1"], 1, &[(0, 0)]);
    assert_eq!(fm.squash_target(CommitPos(1)), None);
}

// is_fully_squashable tests

#[test]
fn is_fully_squashable_single_cluster_adjacent() {
    // c0 and c1 touch cluster 0, c1 is squashable into c0
    let fm = make_fragmap(&["c0", "c1"], 1, &[(0, 0), (1, 0)]);
    assert!(fm.is_fully_squashable(CommitPos(1)));
}

#[test]
fn is_fully_squashable_first_commit_not_squashable() {
    // c0 is the earliest — nothing to squash into
    let fm = make_fragmap(&["c0", "c1"], 1, &[(0, 0), (1, 0)]);
    assert!(!fm.is_fully_squashable(CommitPos(0)));
}

#[test]
fn is_fully_squashable_multiple_clusters_same_target() {
    // c0 and c1 both touch clusters 0 and 1 — all squashable into c0
    let fm = make_fragmap(&["c0", "c1"], 2, &[(0, 0), (0, 1), (1, 0), (1, 1)]);
    assert!(fm.is_fully_squashable(CommitPos(1)));
}

#[test]
fn is_fully_squashable_multiple_clusters_different_targets() {
    // cluster 0: c0 and c2 — target c0
    // cluster 1: c1 and c2 — target c1
    // c2 has different targets, not fully squashable
    let fm = make_fragmap(&["c0", "c1", "c2"], 2, &[(0, 0), (1, 1), (2, 0), (2, 1)]);
    assert!(!fm.is_fully_squashable(CommitPos(2)));
}

#[test]
fn is_fully_squashable_chain_middle_is_squashable() {
    // c0, c1, c2 all touch cluster 0 — c2 squashes into c1 (nearest), so IS squashable
    let fm = make_fragmap(&["c0", "c1", "c2"], 1, &[(0, 0), (1, 0), (2, 0)]);
    assert!(fm.is_fully_squashable(CommitPos(2)));
}

#[test]
fn is_fully_squashable_no_clusters_touched() {
    // c1 doesn't touch any cluster
    let fm = make_fragmap(&["c0", "c1"], 1, &[(0, 0)]);
    assert!(!fm.is_fully_squashable(CommitPos(1)));
}

// shares_cluster_with tests

#[test]
fn shares_cluster_with_no_shared_cluster() {
    let fm = make_fragmap(&["c0", "c1"], 2, &[(0, 0), (1, 1)]);
    assert!(!fm.shares_cluster_with(CommitPos(0), CommitPos(1)));
}

#[test]
fn shares_cluster_with_adjacent_pair() {
    let fm = make_fragmap(&["c0", "c1"], 1, &[(0, 0), (1, 0)]);
    assert!(fm.shares_cluster_with(CommitPos(0), CommitPos(1)));
}

#[test]
fn shares_cluster_with_blocked_by_middle_commit() {
    let fm = make_fragmap(&["c0", "c1", "c2"], 1, &[(0, 0), (1, 0), (2, 0)]);
    assert!(fm.shares_cluster_with(CommitPos(0), CommitPos(2)));
}

#[test]
fn shares_cluster_with_is_symmetric() {
    let fm = make_fragmap(&["c0", "c1"], 1, &[(0, 0), (1, 0)]);
    assert_eq!(
        fm.shares_cluster_with(CommitPos(0), CommitPos(1)),
        fm.shares_cluster_with(CommitPos(1), CommitPos(0))
    );
}

#[test]
fn shares_cluster_with_same_commit() {
    let fm = make_fragmap(&["c0"], 1, &[(0, 0)]);
    assert!(!fm.shares_cluster_with(CommitPos(0), CommitPos(0)));
}

#[test]
fn shares_cluster_with_one_shared_is_enough() {
    // cluster 0: only c0. cluster 1: c0 and c1
    let fm = make_fragmap(&["c0", "c1"], 2, &[(0, 0), (0, 1), (1, 1)]);
    assert!(fm.shares_cluster_with(CommitPos(0), CommitPos(1)));
}

// build_fragmap SPG edge cases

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

// Hunk group assignment tests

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

/// A file added where another was renamed away from is a new file: an edit to
/// it relates to its addition, not to the renamed file's history.
#[test]
fn build_fragmap_keeps_a_file_added_at_a_renamed_path_apart_from_the_rename() {
    let rename = make_commit_diff("c0", vec![make_file_diff(Some("a"), Some("b"), 1, 3, 1, 3)]);
    let add = make_commit_diff("c1", vec![make_file_diff(None, Some("a"), 0, 0, 1, 3)]);
    let edit = make_commit_diff("c2", vec![make_file_diff(Some("a"), Some("a"), 1, 3, 1, 3)]);

    let fm = build_fragmap(&[rename, add, edit], true, &mut |_| true).unwrap();

    assert!(
        fm.shares_cluster_with(CommitPos(1), CommitPos(2)),
        "{:?}",
        fm.clusters
    );
    assert!(
        !fm.shares_cluster_with(CommitPos(0), CommitPos(2)),
        "{:?}",
        fm.clusters
    );
}

/// A change as libgit2 reports it: both paths set, whatever the status.
fn change(status: crate::DeltaStatus, old: &str, new: &str) -> FileDiff {
    FileDiff {
        old_path: Some(old.into()),
        new_path: Some(new.into()),
        status,
        is_binary: false,
        hunks: vec![],
    }
}

/// Lineages of a linear history: each commit's parent is the one before it.
fn lineages_of(commits: Vec<Vec<FileDiff>>) -> FileLineages {
    let names: Vec<String> = (0..commits.len()).map(|n| format!("c{n}")).collect();
    let graph = commits
        .into_iter()
        .enumerate()
        .map(|(n, files)| {
            let parents: Vec<&str> = n
                .checked_sub(1)
                .map(|p| names[p].as_str())
                .into_iter()
                .collect();
            (names[n].as_str(), parents, files)
        })
        .collect();
    lineages_of_graph(graph)
}

/// Lineages of commits given as (name, parents, changes), in the order a
/// commit list holds them. A merge's changes are against its first parent,
/// and one named "staged" is the staged row.
fn lineages_of_graph(commits: Vec<(&str, Vec<&str>, Vec<FileDiff>)>) -> FileLineages {
    let diffs: Vec<CommitDiff> = commits
        .into_iter()
        .map(|(name, parents, files)| {
            let mut diff = make_commit_diff(name, files);
            diff.commit.parent_oids = parents.into_iter().map(Oid::from).collect();
            if name == "staged" {
                diff.commit.oid = VirtualOid::Staged;
            }
            diff
        })
        .collect();
    FileLineages::new(&diffs)
}

#[test]
fn a_rename_carries_a_file_and_a_file_added_at_its_old_path_is_new() {
    use crate::DeltaStatus::{Added, Modified, Renamed};
    let lineages = lineages_of(vec![
        vec![change(Modified, "a", "a")],
        vec![change(Renamed, "a", "b")],
        vec![change(Added, "a", "a"), change(Modified, "b", "b")],
    ]);
    assert_eq!(
        lineages.of(CommitPos(1), ChangePos(0)),
        lineages.of(CommitPos(0), ChangePos(0))
    );
    assert_eq!(
        lineages.of(CommitPos(2), ChangePos(1)),
        lineages.of(CommitPos(0), ChangePos(0))
    );
    assert_ne!(
        lineages.of(CommitPos(2), ChangePos(0)),
        lineages.of(CommitPos(0), ChangePos(0))
    );
    assert_eq!(
        lineages.label(lineages.of(CommitPos(2), ChangePos(1))),
        Path::new("a")
    );
}

#[test]
fn a_file_restored_in_a_later_commit_is_the_one_deleted() {
    use crate::DeltaStatus::{Added, Deleted};
    let lineages = lineages_of(vec![
        vec![change(Deleted, "a", "a")],
        vec![change(Added, "a", "a")],
    ]);
    assert_eq!(
        lineages.of(CommitPos(1), ChangePos(0)),
        lineages.of(CommitPos(0), ChangePos(0))
    );
}

#[test]
fn a_file_added_where_one_is_deleted_in_the_same_commit_is_new() {
    use crate::DeltaStatus::{Added, Deleted, Modified};
    let lineages = lineages_of(vec![
        vec![
            change(Deleted, "link", "link"),
            change(Added, "link", "link"),
        ],
        vec![change(Modified, "link", "link")],
    ]);
    assert_ne!(
        lineages.of(CommitPos(0), ChangePos(1)),
        lineages.of(CommitPos(0), ChangePos(0))
    );
    assert_eq!(
        lineages.of(CommitPos(1), ChangePos(0)),
        lineages.of(CommitPos(0), ChangePos(1))
    );
}

/// A copy is a new file: the file it was copied from keeps its history.
#[test]
fn a_copy_is_new_and_its_source_keeps_its_history() {
    use crate::DeltaStatus::{Copied, Modified};
    let lineages = lineages_of(vec![
        vec![change(Modified, "a", "a")],
        vec![change(Modified, "a", "a"), change(Copied, "a", "c")],
        vec![change(Modified, "a", "a")],
    ]);
    assert_eq!(
        lineages.of(CommitPos(1), ChangePos(0)),
        lineages.of(CommitPos(0), ChangePos(0))
    );
    assert_eq!(
        lineages.of(CommitPos(2), ChangePos(0)),
        lineages.of(CommitPos(0), ChangePos(0))
    );
    assert_ne!(
        lineages.of(CommitPos(1), ChangePos(1)),
        lineages.of(CommitPos(0), ChangePos(0))
    );
}

// A merge's diff against its first parent shows what its branch brought in:
// a file it brings in is the branch's file, not a new one.
#[test]
fn a_file_a_merge_brings_in_is_the_branch_file() {
    use crate::DeltaStatus::{Added, Modified};
    let lineages = lineages_of_graph(vec![
        ("m0", vec![], vec![change(Modified, "b", "b")]),
        ("f1", vec!["m0"], vec![change(Added, "a", "a")]),
        ("f2", vec!["f1"], vec![change(Modified, "a", "a")]),
        ("m1", vec!["m0", "f2"], vec![change(Added, "a", "a")]),
        ("m2", vec!["m1"], vec![change(Modified, "a", "a")]),
    ]);
    let a = lineages.of(CommitPos(1), ChangePos(0));
    for commit in 2..5 {
        assert_eq!(
            lineages.of(CommitPos(commit), ChangePos(0)),
            a,
            "commit {commit}"
        );
    }
}

#[test]
fn a_rename_a_merge_brings_in_is_the_same_file() {
    use crate::DeltaStatus::{Modified, Renamed};
    let lineages = lineages_of_graph(vec![
        ("m0", vec![], vec![change(Modified, "x", "x")]),
        ("f1", vec!["m0"], vec![change(Renamed, "x", "y")]),
        ("m1", vec!["m0", "f1"], vec![change(Renamed, "x", "y")]),
        ("m2", vec!["m1"], vec![change(Modified, "y", "y")]),
    ]);
    for commit in 1..4 {
        assert_eq!(
            lineages.of(CommitPos(commit), ChangePos(0)),
            lineages.of(CommitPos(0), ChangePos(0)),
            "commit {commit}"
        );
    }
}

#[test]
fn a_deletion_a_merge_brings_in_still_lets_a_later_commit_restore_the_file() {
    use crate::DeltaStatus::{Added, Deleted, Modified};
    let lineages = lineages_of_graph(vec![
        ("m0", vec![], vec![change(Modified, "a", "a")]),
        ("f1", vec!["m0"], vec![change(Deleted, "a", "a")]),
        ("m1", vec!["m0", "f1"], vec![change(Deleted, "a", "a")]),
        ("m2", vec!["m1"], vec![change(Added, "a", "a")]),
    ]);
    for commit in 1..4 {
        assert_eq!(
            lineages.of(CommitPos(commit), ChangePos(0)),
            lineages.of(CommitPos(0), ChangePos(0)),
            "commit {commit}"
        );
    }
}

/// The merged-into line can still edit a file its branch renamed.
#[test]
fn an_edit_on_the_line_a_rename_has_not_reached_is_the_renamed_file() {
    use crate::DeltaStatus::{Modified, Renamed};
    let lineages = lineages_of_graph(vec![
        ("m0", vec![], vec![change(Modified, "x", "x")]),
        ("f1", vec!["m0"], vec![change(Renamed, "x", "y")]),
        ("m1", vec!["m0"], vec![change(Modified, "x", "x")]),
        ("m2", vec!["m1", "f1"], vec![change(Renamed, "x", "y")]),
    ]);
    for commit in 1..4 {
        assert_eq!(
            lineages.of(CommitPos(commit), ChangePos(0)),
            lineages.of(CommitPos(0), ChangePos(0)),
            "commit {commit}"
        );
    }
}

/// A merge bringing in a rename must not pull in the new file its branch
/// added at the old path.
#[test]
fn a_merged_rename_leaves_a_new_file_at_its_old_path_alone() {
    use crate::DeltaStatus::{Added, Modified, Renamed};
    let lineages = lineages_of_graph(vec![
        ("m0", vec![], vec![change(Modified, "a", "a")]),
        (
            "f1",
            vec!["m0"],
            vec![change(Renamed, "a", "b"), change(Added, "a", "a")],
        ),
        (
            "m1",
            vec!["m0", "f1"],
            vec![change(Renamed, "a", "b"), change(Added, "a", "a")],
        ),
        (
            "m2",
            vec!["m1"],
            vec![change(Modified, "a", "a"), change(Modified, "b", "b")],
        ),
    ]);
    let (renamed, added) = (
        lineages.of(CommitPos(1), ChangePos(0)),
        lineages.of(CommitPos(1), ChangePos(1)),
    );
    assert_eq!(renamed, lineages.of(CommitPos(0), ChangePos(0)));
    assert_ne!(added, renamed);
    assert_eq!(lineages.of(CommitPos(2), ChangePos(0)), renamed);
    assert_eq!(lineages.of(CommitPos(2), ChangePos(1)), added);
    assert_eq!(lineages.of(CommitPos(3), ChangePos(0)), added);
    assert_eq!(lineages.of(CommitPos(3), ChangePos(1)), renamed);
}

/// A branch renames x and rewrites it past recognition, so the merge reports
/// x deleted and y added: y is the branch's renamed file, and a new x added
/// later is a new file.
#[test]
fn a_merge_reporting_a_rewritten_rename_as_a_deletion_and_an_addition() {
    use crate::DeltaStatus::{Added, Deleted, Modified, Renamed};
    let lineages = lineages_of_graph(vec![
        ("m0", vec![], vec![change(Modified, "x", "x")]),
        ("f1", vec!["m0"], vec![change(Renamed, "x", "y")]),
        ("f2", vec!["f1"], vec![change(Modified, "y", "y")]),
        (
            "m1",
            vec!["m0", "f2"],
            vec![change(Deleted, "x", "x"), change(Added, "y", "y")],
        ),
        ("m2", vec!["m1"], vec![change(Added, "x", "x")]),
        (
            "m3",
            vec!["m2"],
            vec![change(Modified, "x", "x"), change(Modified, "y", "y")],
        ),
    ]);
    let renamed = lineages.of(CommitPos(0), ChangePos(0));
    assert_eq!(
        lineages.of(CommitPos(3), ChangePos(1)),
        renamed,
        "the merge's y is the branch's"
    );
    let new_x = lineages.of(CommitPos(4), ChangePos(0));
    assert_ne!(new_x, renamed);
    assert_eq!(lineages.of(CommitPos(5), ChangePos(0)), new_x);
    assert_eq!(lineages.of(CommitPos(5), ChangePos(1)), renamed);
}

/// A branch deletes x and adds y; the merge pairs them as a rename. Later
/// edits to y continue the y the branch added.
#[test]
fn a_merge_pairing_a_branch_deletion_and_addition_as_a_rename() {
    use crate::DeltaStatus::{Added, Deleted, Modified, Renamed};
    let lineages = lineages_of_graph(vec![
        ("m0", vec![], vec![change(Modified, "x", "x")]),
        ("f1", vec!["m0"], vec![change(Deleted, "x", "x")]),
        ("f2", vec!["f1"], vec![change(Added, "y", "y")]),
        ("m1", vec!["m0", "f2"], vec![change(Renamed, "x", "y")]),
        ("m2", vec!["m1"], vec![change(Modified, "y", "y")]),
    ]);
    let added = lineages.of(CommitPos(2), ChangePos(0));
    assert_eq!(lineages.of(CommitPos(3), ChangePos(0)), added);
    assert_eq!(lineages.of(CommitPos(4), ChangePos(0)), added);
}

/// Both lines rename the same file, to different paths.
#[test]
fn a_file_renamed_differently_on_two_lines_is_one_file() {
    use crate::DeltaStatus::{Modified, Renamed};
    let lineages = lineages_of_graph(vec![
        ("m0", vec![], vec![change(Modified, "x", "x")]),
        ("f1", vec!["m0"], vec![change(Renamed, "x", "y")]),
        ("m1", vec!["m0"], vec![change(Renamed, "x", "z")]),
        ("m2", vec!["m1"], vec![change(Modified, "z", "z")]),
    ]);
    for commit in 1..4 {
        assert_eq!(
            lineages.of(CommitPos(commit), ChangePos(0)),
            lineages.of(CommitPos(0), ChangePos(0)),
            "commit {commit}"
        );
    }
}

/// A merge bringing in a symlink replaced by a file: the file is the
/// branch's, the symlink the one that was there.
#[test]
fn a_merge_bringing_in_a_swap_keeps_both_sides() {
    use crate::DeltaStatus::{Added, Deleted, Modified};
    let lineages = lineages_of_graph(vec![
        ("m0", vec![], vec![change(Modified, "l", "l")]),
        (
            "f1",
            vec!["m0"],
            vec![change(Deleted, "l", "l"), change(Added, "l", "l")],
        ),
        (
            "m1",
            vec!["m0", "f1"],
            vec![change(Deleted, "l", "l"), change(Added, "l", "l")],
        ),
        ("m2", vec!["m1"], vec![change(Modified, "l", "l")]),
    ]);
    let (old, new) = (
        lineages.of(CommitPos(0), ChangePos(0)),
        lineages.of(CommitPos(1), ChangePos(1)),
    );
    assert_eq!(lineages.of(CommitPos(1), ChangePos(0)), old);
    assert_ne!(new, old);
    assert_eq!(lineages.of(CommitPos(2), ChangePos(0)), old);
    assert_eq!(lineages.of(CommitPos(2), ChangePos(1)), new);
    assert_eq!(lineages.of(CommitPos(3), ChangePos(0)), new);
}

/// A side line forked after a rename and a new file at the old path edits
/// that new file, even once the main line has deleted it.
#[test]
fn a_side_line_edits_the_file_its_fork_had_at_a_path() {
    use crate::DeltaStatus::{Added, Deleted, Modified, Renamed};
    let lineages = lineages_of_graph(vec![
        ("c0", vec![], vec![change(Modified, "x", "x")]),
        ("c1", vec!["c0"], vec![change(Renamed, "x", "y")]),
        ("c2", vec!["c1"], vec![change(Added, "x", "x")]),
        ("c3", vec!["c2"], vec![change(Deleted, "x", "x")]),
        ("s1", vec!["c2"], vec![change(Modified, "x", "x")]),
    ]);
    let new_x = lineages.of(CommitPos(2), ChangePos(0));
    assert_ne!(new_x, lineages.of(CommitPos(1), ChangePos(0)));
    assert_eq!(lineages.of(CommitPos(4), ChangePos(0)), new_x);
}

/// Commit timestamps need not grow from parent to child, so a date-ordered
/// list can hold a commit before its parent: it still continues its parent.
#[test]
fn a_commit_listed_before_its_parent_still_continues_it() {
    use crate::DeltaStatus::{Added, Modified};
    let lineages = lineages_of_graph(vec![
        ("c0", vec![], vec![change(Added, "a", "a")]),
        ("c2", vec!["c1"], vec![change(Modified, "a", "a")]),
        ("c1", vec!["c0"], vec![change(Modified, "a", "a")]),
    ]);
    assert_eq!(
        lineages.of(CommitPos(2), ChangePos(0)),
        lineages.of(CommitPos(0), ChangePos(0))
    );
    assert_eq!(
        lineages.of(CommitPos(1), ChangePos(0)),
        lineages.of(CommitPos(0), ChangePos(0))
    );
}

/// A branch renames p to q and adds a new p; the merge reports p modified and
/// q added. q is the renamed file and p the new one, and neither may become
/// the other.
#[test]
fn a_merge_keeps_a_renamed_file_and_the_new_file_at_its_old_path_apart() {
    use crate::DeltaStatus::{Added, Deleted, Modified, Renamed};
    let lineages = lineages_of_graph(vec![
        ("m0", vec![], vec![change(Modified, "p", "p")]),
        ("f1", vec!["m0"], vec![change(Renamed, "p", "q")]),
        ("f2", vec!["f1"], vec![change(Added, "p", "p")]),
        (
            "m1",
            vec!["m0", "f2"],
            vec![change(Modified, "p", "p"), change(Added, "q", "q")],
        ),
        (
            "k",
            vec!["m1"],
            vec![change(Modified, "p", "p"), change(Modified, "q", "q")],
        ),
        ("k2", vec!["k"], vec![change(Deleted, "q", "q")]),
        ("k3", vec!["k2"], vec![change(Added, "q", "q")]),
    ]);
    let (renamed, new_p) = (
        lineages.of(CommitPos(0), ChangePos(0)),
        lineages.of(CommitPos(2), ChangePos(0)),
    );
    assert_ne!(new_p, renamed);
    assert_eq!(
        lineages.of(CommitPos(3), ChangePos(0)),
        new_p,
        "the merge's p"
    );
    assert_eq!(
        lineages.of(CommitPos(3), ChangePos(1)),
        renamed,
        "the merge's q"
    );
    assert_eq!(lineages.of(CommitPos(4), ChangePos(0)), new_p);
    assert_eq!(lineages.of(CommitPos(4), ChangePos(1)), renamed);
    assert_eq!(
        lineages.of(CommitPos(6), ChangePos(0)),
        renamed,
        "q restored"
    );
}

/// A second root shares nothing with the commits listed before it.
#[test]
fn a_root_commit_starts_afresh_wherever_it_is_listed() {
    use crate::DeltaStatus::{Added, Deleted};
    let lineages = lineages_of_graph(vec![
        ("a0", vec![], vec![change(Added, "README", "README")]),
        ("a1", vec!["a0"], vec![change(Deleted, "README", "README")]),
        ("r0", vec![], vec![change(Added, "README", "README")]),
    ]);
    assert_ne!(
        lineages.of(CommitPos(2), ChangePos(0)),
        lineages.of(CommitPos(0), ChangePos(0))
    );
}

/// The staged row has no parents and continues from the commit before it.
#[test]
fn the_staged_row_continues_from_the_commit_before_it() {
    use crate::DeltaStatus::{Added, Modified};
    let lineages = lineages_of_graph(vec![
        ("c0", vec![], vec![change(Added, "a", "a")]),
        ("c1", vec!["c0"], vec![change(Modified, "a", "a")]),
        ("staged", vec![], vec![change(Modified, "a", "a")]),
    ]);
    assert_eq!(
        lineages.of(CommitPos(2), ChangePos(0)),
        lineages.of(CommitPos(0), ChangePos(0))
    );
}

/// A small deterministic generator, so a failing history can be replayed from
/// its seed.
pub(super) struct XorShift(pub(super) u64);

impl XorShift {
    pub(super) fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as u32
    }
}

/// Hunks for one change to a file of `len` lines, close together so that
/// commits overlap often, with pure insertions and pure deletions among them.
fn random_hunks(rng: &mut XorShift, len: &mut u32) -> Vec<Hunk> {
    let mut hunks = Vec::new();
    let mut at = 1 + rng.below(4);
    let mut delta: i64 = 0;
    loop {
        let old_lines = rng.below(4);
        let new_lines = if old_lines == 0 {
            1 + rng.below(3)
        } else {
            rng.below(4)
        };
        if (old_lines > 0 && at + old_lines - 1 > *len) || (old_lines == 0 && at > *len + 1) {
            break;
        }
        let new_at = (at as i64 + delta) as u32;
        hunks.push(Hunk {
            old_start: if old_lines > 0 { at } else { at - 1 },
            old_lines,
            new_start: if new_lines > 0 { new_at } else { new_at - 1 },
            new_lines,
            lines: vec![],
        });
        delta += new_lines as i64 - old_lines as i64;
        at += old_lines + 1 + rng.below(6);
        if rng.below(3) == 0 {
            break;
        }
    }
    *len = (*len as i64 + delta) as u32;
    hunks
}

pub(super) fn random_history(seed: u64) -> Vec<CommitDiff> {
    let mut rng = XorShift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let files = ["a.txt", "b.txt", "c.txt"];
    let mut lengths = vec![12 + rng.below(12); files.len()];
    let commits = 2 + rng.below(7);
    (0..commits)
        .map(|commit| {
            let mut changes = Vec::new();
            for (path, len) in files.iter().zip(lengths.iter_mut()) {
                if rng.below(3) == 0 {
                    continue;
                }
                let hunks = random_hunks(&mut rng, len);
                if !hunks.is_empty() {
                    changes.push(FileDiff {
                        old_path: Some(PathBuf::from(path)),
                        new_path: Some(PathBuf::from(path)),
                        status: crate::DeltaStatus::Modified,
                        is_binary: false,
                        hunks,
                    });
                }
            }
            make_commit_diff(&format!("{:040x}", commit + 1), changes)
        })
        .collect()
}

/// The deduplicated matrix is computed without listing every path through
/// the span propagation graph; it must keep exactly what listing them and
/// deduplicating would.
#[test]
fn deduplicated_columns_match_deduplicating_every_path() {
    for seed in 0..2000 {
        let diffs = random_history(seed);
        let columns = build_fragmap(&diffs, true, &mut |_| true).unwrap();
        let mut every_path = build_fragmap(&diffs, false, &mut |_| true).unwrap();
        deduplicate_clusters(&mut every_path.clusters);
        assert_eq!(columns.clusters, every_path.clusters, "seed {seed}");
    }
}
