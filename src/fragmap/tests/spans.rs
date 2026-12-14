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

/// Each span's path and its first and last line.
fn ranges(spans: &[FileSpan]) -> Vec<(&str, u32, u32)> {
    spans
        .iter()
        .map(|span| (span.path.to_str().unwrap(), span.start_line, span.end_line))
        .collect()
}

#[test]
fn test_extract_spans_single_hunk() {
    let commit_diff = CommitDiff {
        commit: make_commit_info("abc123"),
        files: vec![modified("file.txt", Hunk::from_header("-10,3 +10,5"))],
    };

    let spans = extract_spans(&commit_diff);

    assert_eq!(ranges(&spans), [("file.txt", 10, 14)]);
}

#[test]
fn test_extract_spans_multiple_hunks() {
    let commit_diff = CommitDiff {
        commit: make_commit_info("abc123"),
        files: vec![
            modified("file.txt", Hunk::from_header("-5,2 +5,3"))
                .and_hunk(Hunk::from_header("-20,1 +21,2")),
        ],
    };

    let spans = extract_spans(&commit_diff);

    assert_eq!(ranges(&spans), [("file.txt", 5, 7), ("file.txt", 21, 22)]);
}

#[test]
fn test_extract_spans_multiple_files() {
    let commit_diff = CommitDiff {
        commit: make_commit_info("abc123"),
        files: vec![
            modified("a.txt", Hunk::from_header("-1,1 +1,2")),
            modified("b.txt", Hunk::from_header("-10,3 +10,4")),
        ],
    };

    let spans = extract_spans(&commit_diff);

    assert_eq!(ranges(&spans), [("a.txt", 1, 2), ("b.txt", 10, 13)]);
}

#[test]
fn test_extract_spans_skips_deleted_files() {
    let commit_diff = CommitDiff {
        commit: make_commit_info("abc123"),
        files: vec![
            modified("file.txt", Hunk::from_header("-1,1 +1,2")),
            deleted("deleted.txt", Hunk::from_header("-1,5 +0,0")),
        ],
    };

    let spans = extract_spans(&commit_diff);

    // Should only have span from file.txt, not from deleted.txt
    assert_eq!(ranges(&spans), [("file.txt", 1, 2)]);
}

#[test]
fn test_extract_spans_skips_empty_hunks() {
    let commit_diff = CommitDiff {
        commit: make_commit_info("abc123"),
        files: vec![
            // The second hunk is empty: a pure deletion.
            modified("file.txt", Hunk::from_header("-5,2 +5,3"))
                .and_hunk(Hunk::from_header("-10,1 +8,0")),
        ],
    };

    let spans = extract_spans(&commit_diff);

    // Should only have span from first hunk, not the empty one
    assert_eq!(ranges(&spans), [("file.txt", 5, 7)]);
}

#[test]
fn test_extract_spans_added_file() {
    let commit_diff = CommitDiff {
        commit: make_commit_info("abc123"),
        files: vec![added("new_file.txt", Hunk::from_header("-0,0 +1,10"))],
    };

    let spans = extract_spans(&commit_diff);

    assert_eq!(ranges(&spans), [("new_file.txt", 1, 10)]);
}

#[test]
fn test_extract_spans_single_line_change() {
    let commit_diff = CommitDiff {
        commit: make_commit_info("abc123"),
        files: vec![modified("file.txt", Hunk::from_header("-42,1 +42,1"))],
    };

    let spans = extract_spans(&commit_diff);

    assert_eq!(ranges(&spans), [("file.txt", 42, 42)]);
}

#[test]
fn test_extract_spans_empty_commit() {
    let commit_diff = CommitDiff {
        commit: make_commit_info("abc123"),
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
            commit: make_commit_info("c1"),
            files: vec![modified("f.rs", Hunk::from_header("-10,5 +10,8"))],
        },
        CommitDiff {
            commit: make_commit_info("c2"),
            files: vec![modified("f.rs", Hunk::from_header("-50,5 +50,5"))],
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
            commit: make_commit_info("c1"),
            files: vec![modified("f.rs", Hunk::from_header("-10,5 +10,55"))],
        },
        CommitDiff {
            commit: make_commit_info("c2"),
            files: vec![modified("f.rs", Hunk::from_header("-30,10 +30,10"))],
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
            commit: make_commit_info("c1"),
            files: vec![modified("f.rs", Hunk::from_header("-10,3 +10,5"))],
        },
        CommitDiff {
            commit: make_commit_info("c2"),
            files: vec![modified("f.rs", Hunk::from_header("-200,5 +202,5"))],
        },
    ];

    let fm = build_fragmap(&commits, true, &mut |_| true).unwrap();
    assert!(!fm.shares_cluster_with(CommitPos(0), CommitPos(1)));
}
