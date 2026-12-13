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

//! Spans: what `extract_spans` reads from a commit's hunks, and how propagating
//! them relates commits that overlap.

use super::*;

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
