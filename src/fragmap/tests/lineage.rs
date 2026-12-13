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

//! File lineage: which changes are the same file across renames, additions and
//! merges.

use super::*;

/// A file added where another was renamed away from is a new file: an edit to
/// it relates to its addition, not to the renamed file's history.
#[test]
fn build_fragmap_keeps_a_file_added_at_a_renamed_path_apart_from_the_rename() {
    let rename = make_commit_diff(
        "c0",
        vec![renamed("a", "b", Hunk::from_header("-1,3 +1,3"))],
    );
    let add = make_commit_diff("c1", vec![added("a", Hunk::from_header("-0,0 +1,3"))]);
    let edit = make_commit_diff("c2", vec![modified("a", Hunk::from_header("-1,3 +1,3"))]);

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
