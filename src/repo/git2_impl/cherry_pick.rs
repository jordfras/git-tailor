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

//! Cherry-pick primitives shared by every operation that replays commits:
//! drop, move, squash, edit and conflict-resume, which pause on conflict, and
//! split and reword, which replay onto an identical tree and so cannot.

use anyhow::Result;
use bstr::ByteSlice;

use super::super::{ConflictState, RebaseOutcome, Resume};
use super::Git2Repo;
use super::commit_write::NewCommit;
use super::conflict;
use crate::Oid;

impl Git2Repo {
    /// Cherry-pick `desc` onto `onto`, committing the result when it merges
    /// cleanly and handing back the conflicted index when it does not.
    ///
    /// The single place the cherry-pick mechanics live; the two replay loops
    /// differ only in what they do with a conflict.
    fn cherry_pick_one(&self, onto: &git2::Commit, desc: &git2::Commit) -> Result<PickStep> {
        let repo = &self.inner;

        // Already where it would land, so kept as it is, as git keeps it:
        // rebuilding it would only change its committer date.
        if desc.parent_ids().next() == Some(onto.id()) {
            return Ok(PickStep::Picked(desc.id()));
        }

        // Root commits have no parent, so cherrypick_commit cannot compute
        // a diff base. Use merge_trees with the empty tree as the common
        // ancestor — this is the correct three-way merge equivalent of
        // cherry-picking a commit with no parent: files already present
        // with matching content are kept without conflict.
        let mut cherry_index = if desc.parent_count() == 0 {
            repo.merge_trees(&self.empty_tree()?, &onto.tree()?, &desc.tree()?, None)?
        } else {
            repo.cherrypick_commit(desc, onto, 0, None)?
        };
        if cherry_index.has_conflicts() {
            return Ok(PickStep::Conflicted(cherry_index));
        }

        let new_tree_oid = cherry_index.write_tree_to(repo)?;
        let new_tree = repo.find_tree(new_tree_oid)?;
        // Byte for byte: a replayed commit's message is not ours to edit, and
        // one we cannot read is still not empty.
        let picked = self.commit_preserving_message(NewCommit {
            author: &desc.author(),
            message: desc.message_bytes().as_bstr(),
            encoding: desc.message_encoding().ok().flatten(),
            tree: &new_tree,
            parents: &[onto],
        })?;
        Ok(PickStep::Picked(picked))
    }

    /// Replay the commits in `stop_oid..head_oid` onto `tip`, where `tip`'s tree
    /// is identical to the tree those commits were originally based on — so no
    /// cherry-pick can conflict.
    ///
    /// The guarantee is inductive: with ancestor-tree ≡ ours-tree, the merge
    /// resolves every path to *theirs*, so the result is byte-identical to the
    /// descendant's own tree, which re-establishes the premise for the next hop.
    /// Reword rebuilds the commit with `commit.tree()` verbatim, and every split
    /// strategy commits its last piece from the original `commit_tree`.
    ///
    /// A conflict therefore means that invariant was broken. Bail *without*
    /// journaling, writing the working tree, or moving any ref: callers (reword,
    /// `finalize_split`) only ever see `Result<()>` and their dispatch handlers
    /// wrap them in an auto-stash save/restore. Journaling an `InProgress`
    /// conflict here would pop that stash onto a half-rebased tree while the app
    /// never entered the conflict-resolution mode.
    pub(super) fn replay_descendants_conflict_free(
        &self,
        stop_oid: git2::Oid,
        head_oid: git2::Oid,
        mut tip: git2::Oid,
    ) -> Result<git2::Oid> {
        for desc_oid in self.replay_range(Some(stop_oid), head_oid)? {
            let desc_commit = self.inner.find_commit(desc_oid)?;
            let onto_commit = self.inner.find_commit(tip)?;

            match self.cherry_pick_one(&onto_commit, &desc_commit)? {
                PickStep::Picked(new_tip) => tip = new_tip,
                PickStep::Conflicted(_) => anyhow::bail!(
                    "internal error: replaying {} onto {} conflicted; the replay \
                     base's tree does not match the original commit's tree",
                    &desc_oid.to_string()[..10],
                    &tip.to_string()[..10],
                ),
            }
        }

        Ok(tip)
    }

    /// The commits a rewrite replays: `head`'s first-parent line down to, not
    /// including, `stop` — all of it when `stop` is `None` — oldest first. A
    /// merge among them is refused: a replay picks one parent. So is a `stop`
    /// that is not on that line, which leaves no range to replay.
    pub(super) fn replay_range(
        &self,
        stop: Option<git2::Oid>,
        head: git2::Oid,
    ) -> Result<Vec<git2::Oid>> {
        if let Some(stop) = stop
            && stop != head
            && !self.inner.graph_descendant_of(head, stop)?
        {
            anyhow::bail!("{} is not on the branch", Oid::from(stop).short());
        }
        let mut oids = Vec::new();
        for oid in self.first_parent_line(stop, head)? {
            let oid = oid?;
            if self.inner.find_commit(oid)?.parent_count() > 1 {
                return Err(super::guards::merge_refusal(oid));
            }
            oids.push(oid);
        }
        oids.reverse();
        Ok(oids)
    }

    /// The first merge on `head`'s first-parent line above `stop`, if any.
    pub(super) fn first_merge(
        &self,
        stop: Option<git2::Oid>,
        head: git2::Oid,
    ) -> Result<Option<git2::Oid>> {
        for oid in self.first_parent_line(stop, head)? {
            let oid = oid?;
            if self.inner.find_commit(oid)?.parent_count() > 1 {
                return Ok(Some(oid));
            }
        }
        Ok(None)
    }

    /// Cherry-pick a sequence of commits onto `tip`. Returns the final tip on
    /// success, or a `ConflictState` describing the first conflict.
    ///
    /// On conflict the operation is journaled and the conflicted index is
    /// written to the working tree — both handled by
    /// `write_conflicts_to_workdir`, which journals *before* mutating so a crash
    /// mid-operation is recoverable.
    pub(super) fn cherry_pick_chain(
        &mut self,
        mut tip: git2::Oid,
        commits: &[git2::Oid],
        ctx: &ChainCtx,
    ) -> Result<CherryPickResult> {
        for (idx, &desc_oid) in commits.iter().enumerate() {
            // Scoped: the two commit handles borrow the repository, and writing
            // the conflict out below needs it mutably.
            let step = {
                let desc_commit = self.inner.find_commit(desc_oid)?;
                let onto_commit = self.inner.find_commit(tip)?;
                self.cherry_pick_one(&onto_commit, &desc_commit)?
            };

            match step {
                PickStep::Picked(new_tip) => tip = new_tip,
                PickStep::Conflicted(cherry_index) => {
                    let mut state =
                        build_chain_conflict_state(&cherry_index, tip, commits, idx, ctx);
                    conflict::write_conflicts_to_workdir(self, &cherry_index, tip, &mut state)?;
                    return Ok(CherryPickResult::Conflict(Box::new(state)));
                }
            }
        }

        Ok(CherryPickResult::Complete(tip))
    }
}

/// Outcome of cherry-picking one commit: the new tip, or the conflicted index
/// for the caller to deal with according to its conflict policy.
enum PickStep {
    Picked(git2::Oid),
    Conflicted(git2::Index),
}

/// Operation context threaded into [`Git2Repo::cherry_pick_chain`] so it can
/// build (and journal) a `ConflictState` at the point a conflict is detected,
/// before any durable change is made.
pub(super) struct ChainCtx<'a> {
    pub label: &'a str,
    pub original_branch_oid: &'a Oid,
    pub moved_commit_oid: Option<&'a Oid>,
}

/// Internal result from `cherry_pick_chain`.
pub(super) enum CherryPickResult {
    Complete(git2::Oid),
    Conflict(Box<ConflictState>),
}

/// Finish a cherry-pick chain: on success, advance the branch ref to the new
/// tip (logging `reflog_msg`) and check it out over `on_disk`, the commit the
/// working tree reflects now, returning `RebaseOutcome::Complete`; on conflict,
/// surface the (already journaled) state. The single tail shared by drop, move,
/// squash, and conflict-resume.
pub(super) fn advance_and_finish(
    repo: &mut Git2Repo,
    result: CherryPickResult,
    on_disk: &Oid,
    reflog_msg: &str,
) -> Result<RebaseOutcome> {
    match result {
        CherryPickResult::Complete(tip) => {
            repo.advance_and_checkout(tip, on_disk, reflog_msg)?;
            Ok(RebaseOutcome::Complete)
        }
        CherryPickResult::Conflict(state) => Ok(RebaseOutcome::Conflict(state)),
    }
}

/// The inputs common to every chain/orphan/squash `ConflictState`. Named fields
/// (rather than positional args) so the two same-typed OIDs — `new_tip` and
/// `conflicting_commit` — cannot be silently transposed at a call site.
pub(super) struct ConflictBase<'a> {
    pub label: &'a str,
    pub original_branch_oid: Oid,
    pub new_tip: git2::Oid,
    pub conflicting_commit: git2::Oid,
    pub index: &'a git2::Index,
}

/// Build the fields common to every chain/orphan/squash `ConflictState`, reading
/// the conflicting paths from the in-memory index (before it is written to
/// disk). Callers set the op-specific `resume` (which carries `remaining_oids`
/// for a chain) and any `autofixup_context` via struct-update syntax.
pub(super) fn base_conflict_state(base: ConflictBase) -> ConflictState {
    ConflictState {
        operation_label: base.label.to_string(),
        original_branch_oid: base.original_branch_oid,
        new_tip_oid: Oid::from(base.new_tip),
        conflicting_commit_oid: Oid::from(base.conflicting_commit),
        conflicting_files: conflict::collect_conflict_files_from_index(base.index),
        ..Default::default()
    }
}

/// Build the `ConflictState` for a chain conflict.
fn build_chain_conflict_state(
    cherry_index: &git2::Index,
    tip: git2::Oid,
    oids: &[git2::Oid],
    conflicting_idx: usize,
    ctx: &ChainCtx,
) -> ConflictState {
    let remaining: Vec<Oid> = oids[conflicting_idx + 1..]
        .iter()
        .map(|&oid| Oid::from(oid))
        .collect();

    ConflictState {
        resume: Resume::Chain {
            remaining_oids: remaining,
            orphan_root: false,
            moved_commit_oid: ctx.moved_commit_oid.cloned(),
        },
        ..base_conflict_state(ConflictBase {
            label: ctx.label,
            original_branch_oid: ctx.original_branch_oid.clone(),
            new_tip: tip,
            conflicting_commit: oids[conflicting_idx],
            index: cherry_index,
        })
    }
}

/// Strip `root_tree`'s content from `first_commit` via a three-way merge to
/// create a new orphan root, then cherry-pick `remaining` commits on top.
///
/// Used by both drop-root and move-root-to-later: the caller prepares the
/// ordered commit list and this function handles the merge_trees, conflict
/// routing (with `is_orphan_root: true`), orphan commit creation, and the
/// cherry-pick chain.
#[allow(clippy::too_many_arguments)]
pub(super) fn replace_root_and_replay(
    repo: &mut Git2Repo,
    root_tree_oid: git2::Oid,
    first_commit_oid: git2::Oid,
    remaining: &[git2::Oid],
    operation_label: &str,
    original_branch_oid: Oid,
    moved_commit_oid: Option<Oid>,
    reflog_msg: &str,
) -> Result<RebaseOutcome> {
    let empty_tree_oid = repo.empty_tree()?.id();

    // Every lookup below is scoped: a `Tree` or `Commit` handle borrows the
    // repository, and the writes here need it mutably.
    let mut cherry_index = {
        let root_tree = repo.inner.find_tree(root_tree_oid)?;
        let empty_tree = repo.inner.find_tree(empty_tree_oid)?;
        let first_tree = repo.inner.find_commit(first_commit_oid)?.tree()?;
        repo.inner
            .merge_trees(&root_tree, &empty_tree, &first_tree, None)?
    };

    if cherry_index.has_conflicts() {
        let anchor_oid = {
            let first_commit = repo.inner.find_commit(first_commit_oid)?;
            let empty_tree = repo.inner.find_tree(empty_tree_oid)?;
            repo.inner.commit(
                None,
                &first_commit.author(),
                &repo.committer()?,
                "",
                &empty_tree,
                &[],
            )?
        };

        let remaining_oids: Vec<Oid> = remaining.iter().map(|&oid| Oid::from(oid)).collect();
        let mut state = ConflictState {
            resume: Resume::Chain {
                remaining_oids,
                orphan_root: true,
                moved_commit_oid,
            },
            ..base_conflict_state(ConflictBase {
                label: operation_label,
                original_branch_oid,
                new_tip: anchor_oid,
                conflicting_commit: first_commit_oid,
                index: &cherry_index,
            })
        };
        // Journals write-ahead, then mutates the ref/index/workdir.
        conflict::write_conflicts_to_workdir(repo, &cherry_index, anchor_oid, &mut state)?;
        return Ok(RebaseOutcome::Conflict(Box::new(state)));
    }

    let new_root_oid = {
        let new_tree_oid = cherry_index.write_tree_to(&repo.inner)?;
        let new_tree = repo.inner.find_tree(new_tree_oid)?;
        let first_commit = repo.inner.find_commit(first_commit_oid)?;
        repo.commit_preserving_message(NewCommit {
            author: &first_commit.author(),
            message: first_commit.message_bytes().as_bstr(),
            encoding: first_commit.message_encoding().ok().flatten(),
            tree: &new_tree,
            parents: &[],
        })?
    };

    let ctx = ChainCtx {
        label: operation_label,
        original_branch_oid: &original_branch_oid,
        moved_commit_oid: moved_commit_oid.as_ref(),
    };
    let result = repo.cherry_pick_chain(new_root_oid, remaining, &ctx)?;
    advance_and_finish(repo, result, &original_branch_oid, reflog_msg)
}

#[cfg(test)]
mod tests {
    use super::super::Git2Repo;

    /// The replay itself refuses a merge it meets, so an operation that skips
    /// the up-front check fails loudly rather than flattening the merge.
    #[test]
    fn collecting_a_replay_across_a_merge_is_refused() {
        let dir = tempfile::TempDir::new().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let sig = git2::Signature::now("T", "t@e").unwrap();
        let tree = repo
            .find_tree(repo.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        let commit = |message: &str, parents: &[git2::Oid]| {
            let parents: Vec<git2::Commit> = parents
                .iter()
                .map(|&p| repo.find_commit(p).unwrap())
                .collect();
            let parents: Vec<&git2::Commit> = parents.iter().collect();
            repo.commit(None, &sig, &sig, message, &tree, &parents)
                .unwrap()
        };
        let base = commit("base", &[]);
        let main = commit("main", &[base]);
        let side = commit("side", &[base]);
        let merge = commit("merge", &[main, side]);
        let top = commit("top", &[merge]);

        let git_repo = Git2Repo::open(dir.path().to_path_buf()).unwrap();
        let result = git_repo.replay_range(Some(base), top);

        let msg = format!(
            "{:#}",
            result.expect_err("a merge in the replay must be refused")
        );
        assert!(msg.contains("merge"), "{msg}");
    }
}
