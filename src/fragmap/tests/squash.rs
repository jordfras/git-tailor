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

//! The fragmap's squash queries: `cluster_relation`, `squash_target`,
//! `is_fully_squashable` and `shares_cluster_with`.

use super::*;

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
