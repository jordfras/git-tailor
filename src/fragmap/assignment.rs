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

//! The hunk-group assignment for splitting a commit per hunk group: its types,
//! and [`assign_hunk_groups`] computing it.
//!
//! Each hunk of the commit being split — or a fragment of it, when its lines
//! relate to different commits — is routed to one group.  A group is a column
//! of the matrix paired with a relation pattern: the set of other commits
//! whose changes a fragment's lines concern, computed exactly by the
//! [`attribution`] module.  Splitting along these groups
//! keeps every resulting commit related only to the commits its lines actually
//! concern, never to sibling pieces.
//!
//! The relation pattern alone would not do, because lines that only add
//! rewrite nobody's output and so relate to nothing — a commit made entirely
//! of insertions would collapse into one group however many columns it
//! occupies.

use std::collections::{HashMap, HashSet};

use super::lineage::{FileId, FileLineages};
use super::position::{ChangePos, CommitPos, HunkPos};
use super::spg::{self, build_target_columns};
use super::{FragMapProgress, HunkInfo, Interrupted, attribution, collect_file_commits};
use crate::{CommitDiff, Oid, VirtualOid};

/// Half-open `[start, end)` range of 1-based file line numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineRange {
    pub start: u32,
    pub end: u32,
}

impl LineRange {
    pub fn len(&self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    pub fn is_empty(&self) -> bool {
        self.start >= self.end
    }
}

/// A contiguous piece of one hunk, addressed on both sides of the diff.
///
/// `old_lines` is a sub-range of the hunk's removed lines in old-file
/// coordinates; `new_lines` a sub-range of its added lines in new-file
/// coordinates.  Either side may be empty (pure-insertion / pure-deletion
/// fragments).  The fragments of one hunk tile both sides in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HunkFragment {
    pub old_lines: LineRange,
    pub new_lines: LineRange,
}

/// One fragment routed to one output group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FragmentAssignment {
    pub fragment: HunkFragment,
    pub group: usize,
}

/// How one hunk of the split commit maps to output groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HunkAssignment {
    /// The entire hunk goes to a single group.
    Whole { group: usize },
    /// The hunk is split into fragments that go to different groups.
    Fragmented { fragments: Vec<FragmentAssignment> },
}

impl HunkAssignment {
    /// All groups this hunk contributes changes to.
    pub fn groups(&self) -> Vec<usize> {
        match self {
            HunkAssignment::Whole { group } => vec![*group],
            HunkAssignment::Fragmented { fragments } => fragments.iter().map(|f| f.group).collect(),
        }
    }
}

/// The hunk-group assignment for a commit being split per hunk group.
#[derive(Debug, Clone)]
pub struct HunkGroupAssignment {
    /// Number of distinct groups (column and relation pattern).
    pub group_count: usize,
    /// Per change of the split commit, one entry per hunk; see [`Self::hunk`].
    pub(super) by_change: Vec<Vec<HunkAssignment>>,
}

impl HunkGroupAssignment {
    /// The assignment of hunk `hunk` of change `change`, both numbered as in
    /// the split commit's 0-context, rename-detecting diff — the one
    /// `GitRepo::commit_diff_for_fragmap` produces. `None` for a change with
    /// no hunks.
    pub fn hunk(&self, change: ChangePos, hunk: HunkPos) -> Option<&HunkAssignment> {
        self.by_change.get(change.0)?.get(hunk.0)
    }

    /// Whether this covers exactly a diff whose changes have `hunk_counts`
    /// hunks: the split must not route one diff's hunks by another's groups.
    pub fn lines_up_with(&self, hunk_counts: &[usize]) -> bool {
        self.by_change.len() == hunk_counts.len()
            && self
                .by_change
                .iter()
                .zip(hunk_counts)
                .all(|(hunks, &count)| hunks.len() == count)
    }
}

/// Compute the hunk group assignment for splitting commit `commit_oid`.
///
/// Each hunk of `commit_oid` in `commit_diffs` is assigned — whole — to a
/// group by its column and its exact relation set: the earlier commits whose
/// output its removed lines rewrote and the later commits that reworked its
/// added lines, computed by composing the line maps of the intermediate diffs
/// (see the `attribution` module).
///
/// The column is what the matrix deduplicates on, the set of commits touching
/// the cluster, so hunks in different columns never merge. Relation alone is
/// not enough: a hunk that only adds lines rewrites nobody's output and so
/// relates to nothing, and a commit made entirely of such hunks would collapse
/// into one group and be refused however many columns it occupies.
///
/// Hunks are kept whole deliberately: 0-context hunks are separated by
/// unchanged lines, so whole-hunk pieces are never adjacent and the resulting
/// commits stay unrelated to each other in the matrix.  Slicing hunks into
/// per-relation fragments — however exact — interleaves the pieces, and the
/// clustering then relates them at every seam.  The single exception
/// is the rescue: when every hunk shares one relation set the split would be
/// refused, so one hunk with more than one distinct per-line relation pattern
/// has each of its fragments routed to its own group by that exact pattern —
/// the minimal cutting needed to make the commit splittable at all.  (A
/// prefix/suffix cut is not always enough: a hunk whose two ends both relate
/// to the same commit around an unrelated middle needs the middle carved out
/// specifically, not lumped into whichever end it is compared against.)
///
/// `progress` hears a [`FragMapProgress::ClusteringFile`] as each file the
/// commit touches is clustered, and stops the assignment with [`Interrupted`]
/// by returning `false`. Returns `Ok(None)` if `commit_oid` is not found in
/// `commit_diffs`.
pub fn assign_hunk_groups(
    commit_diffs: &[CommitDiff],
    commit_oid: &Oid,
    progress: &mut impl FnMut(FragMapProgress) -> bool,
) -> Result<Option<HunkGroupAssignment>, Interrupted> {
    let Some(k) = commit_diffs
        .iter()
        .position(|d| d.commit.oid.as_oid() == Some(commit_oid))
        .map(CommitPos)
    else {
        return Ok(None);
    };

    let lineages = FileLineages::new(commit_diffs);
    let file_commits = collect_file_commits(commit_diffs, &lineages);

    let attributed = attribute_target(&file_commits, &lineages, k);
    let fragmented_hunk = hunk_to_fragment(&attributed);

    // Hunks in different columns are separate pieces of the commit and must
    // never merge, whatever their relation sets say. Relation alone cannot see
    // this: a hunk that only inserts lines rewrites nobody's output, so every
    // such hunk comes back relating to nothing and they collapse into a single
    // group even when they are in different files entirely.
    let mut column_of: HashMap<(FileId, HunkPos), Vec<VirtualOid>> = HashMap::new();
    let files_total = attributed.len();
    for (files_done, &(file, _)) in attributed.iter().enumerate() {
        let mut poll = || {
            progress(FragMapProgress::ClusteringFile {
                files_done,
                files_total,
            })
        };
        let columns = target_hunk_columns(&file_commits[&file], commit_diffs, k, &mut poll)
            .ok_or(Interrupted)?;
        column_of.extend(
            columns
                .into_iter()
                .map(|(hunk, column)| ((file, hunk), column)),
        );
    }

    let mut numbers = GroupNumbers::default();
    let by_file: HashMap<FileId, Vec<HunkAssignment>> = attributed
        .iter()
        .map(|(file, per_hunk)| {
            let entries = per_hunk
                .iter()
                .enumerate()
                .map(|(hunk_idx, fragments)| {
                    let hunk = (*file, HunkPos(hunk_idx));
                    let column = column_of.get(&hunk).cloned();
                    assign_hunk(
                        &mut numbers,
                        column,
                        fragments,
                        fragmented_hunk == Some(hunk),
                    )
                })
                .collect();
            (*file, entries)
        })
        .collect();

    let by_change = (0..commit_diffs[k.0].files.len())
        .map(|change| {
            by_file
                .get(&lineages.of(k, ChangePos(change)))
                .cloned()
                .unwrap_or_default()
        })
        .collect();

    Ok(Some(HunkGroupAssignment {
        group_count: numbers.count(),
        by_change,
    }))
}

/// One file's hunks of the commit being split, each as its attributed
/// fragments.
type AttributedHunks = Vec<Vec<attribution::AttributedFragment>>;

/// `k`'s hunks with their attributions, files alphabetically and hunks top to
/// bottom, so groups appear in a stable, positional order.
fn attribute_target(
    file_commits: &HashMap<FileId, Vec<(CommitPos, Vec<HunkInfo>)>>,
    lineages: &FileLineages,
    k: CommitPos,
) -> Vec<(FileId, AttributedHunks)> {
    lineages
        .sorted(file_commits.keys().copied())
        .into_iter()
        .filter_map(|file| {
            Some((
                file,
                attribution::attribute_target_hunks(&file_commits[&file], k)?,
            ))
        })
        .collect()
}

/// Every commit any line of the hunk relates to: an earlier one whose lines it
/// rewrites, or a later one that rewrites it.
fn related_commits(fragments: &[attribution::AttributedFragment]) -> Vec<CommitPos> {
    let mut commits: Vec<CommitPos> = fragments
        .iter()
        .flat_map(|f| f.related.iter().copied())
        .collect();
    commits.sort();
    commits.dedup();
    commits
}

/// When every hunk relates to the same commits, the split would make a single
/// piece and be refused. Then this picks the first hunk whose lines relate to
/// different commits, so its lines can be grouped one by one. `None` otherwise.
fn hunk_to_fragment(attributed: &[(FileId, AttributedHunks)]) -> Option<(FileId, HunkPos)> {
    let distinct: HashSet<Vec<CommitPos>> = attributed
        .iter()
        .flat_map(|(_, per_hunk)| per_hunk.iter().map(|fragments| related_commits(fragments)))
        .collect();
    if distinct.len() >= 2 {
        return None;
    }
    attributed
        .iter()
        .flat_map(|(file, per_hunk)| {
            per_hunk
                .iter()
                .enumerate()
                .map(move |(hunk_idx, fragments)| ((*file, HunkPos(hunk_idx)), fragments))
        })
        .find(|(_, fragments)| {
            let patterns: HashSet<&Vec<CommitPos>> = fragments.iter().map(|f| &f.related).collect();
            patterns.len() >= 2
        })
        .map(|(hunk, _)| hunk)
}

/// The column each of `k`'s hunks in one file sits in: the commits touching
/// the node built from it. `None` when `poll` asks to stop.
fn target_hunk_columns(
    file_hunks: &[(CommitPos, Vec<HunkInfo>)],
    commit_diffs: &[CommitDiff],
    k: CommitPos,
    poll: &mut impl FnMut() -> bool,
) -> Option<Vec<(HunkPos, Vec<VirtualOid>)>> {
    let columns = build_target_columns(file_hunks, commit_diffs, k, poll)?;
    let Some((_, k_hunks)) = file_hunks.iter().find(|(commit, _)| *commit == k) else {
        return Some(Vec::new());
    };
    // Matched by span, not overlap: a deletion's span is empty.
    let hunk_columns = k_hunks.iter().enumerate().filter_map(|(hunk_idx, hunk)| {
        let span = spg::SpgSpan::from_new_hunk(hunk);
        let column = columns.iter().find(|column| column.span == span)?;
        Some((HunkPos(hunk_idx), column.touching.clone()))
    });
    Some(hunk_columns.collect())
}

/// What a hunk, or a fragment of the fragmented hunk, is grouped by: its
/// column and the commits it relates to. The fragmented hunk's fragments share
/// its column, so they divide by related commits alone: what is separable
/// there is bounded by the hunk, not by how many columns the pairings generate.
#[derive(PartialEq)]
struct GroupKey {
    column: Option<Vec<VirtualOid>>,
    related: Vec<CommitPos>,
}

/// Group numbers, handed out in order of first appearance so the split
/// pieces come out positionally.
#[derive(Default)]
struct GroupNumbers(Vec<GroupKey>);

impl GroupNumbers {
    /// `key`'s group number, giving a new key the next one.
    fn number_for(&mut self, key: GroupKey) -> usize {
        match self.0.iter().position(|known| *known == key) {
            Some(group) => group,
            None => {
                self.0.push(key);
                self.0.len() - 1
            }
        }
    }

    fn count(&self) -> usize {
        self.0.len()
    }
}

/// One hunk's assignment: whole, by the commits it relates to, or for the
/// fragmented hunk fragment by fragment.
fn assign_hunk(
    numbers: &mut GroupNumbers,
    column: Option<Vec<VirtualOid>>,
    fragments: &[attribution::AttributedFragment],
    fragmented: bool,
) -> HunkAssignment {
    if !fragmented {
        let related = related_commits(fragments);
        return HunkAssignment::Whole {
            group: numbers.number_for(GroupKey { column, related }),
        };
    }
    let fragments = fragments
        .iter()
        .map(|f| FragmentAssignment {
            fragment: f.fragment,
            group: numbers.number_for(GroupKey {
                column: column.clone(),
                related: f.related.clone(),
            }),
        })
        .collect();
    HunkAssignment::Fragmented { fragments }
}
