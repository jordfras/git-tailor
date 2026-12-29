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

pub mod git2_impl;

pub use git2_impl::Git2Repo;

use anyhow::Result;
use bstr::{BStr, BString};
use serde::{Deserialize, Serialize};

use crate::fragmap::FragMapProgress;
use std::path::{Path, PathBuf};

use crate::{CommitDiff, CommitInfo, Oid, app::SquashMode};

/// Default number of diff context lines, matching git's own default.
pub const DEFAULT_CONTEXT_LINES: u32 = 3;

/// Result of reading the crash-safety journal at startup.
///
/// Crash detection keys off an in-progress record inside the journal, not the
/// file's existence — so `None` covers both "no journal file" and "a journal
/// exists but holds no interrupted operation".
#[derive(Debug)]
pub enum JournalStatus {
    /// No interrupted operation to recover.
    None,
    /// An operation was interrupted; the persisted record can resume/abort a
    /// paused conflict or restore an in-progress Edit.
    Recovered(Box<InProgress>),
    /// The journal was written by a newer git-tailor (`version` exceeds what
    /// this build understands). The file is left untouched.
    NewerVersion(u32),
    /// An older journal held an operation interrupted mid-flight whose record is
    /// not representable in the current schema, so this version cannot resume it.
    /// The file is left untouched (an older git-tailor can still finish the
    /// operation). `op` names the interrupted operation.
    UpgradeInterrupted { op: String },
    /// The journal could not be read or parsed; the message describes why.
    Corrupt(String),
}

/// Summary of what [`GitRepo::clean_journal`] removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalCleanSummary {
    /// Number of `refs/git-tailor/*` refs deleted.
    pub refs_removed: usize,
    /// Whether an on-disk journal file was present and removed.
    pub journal_removed: bool,
    /// Rescued working trees left in place. Each is uncommitted work with no
    /// other copy, so removing one is asked for separately.
    pub rescue_refs_kept: usize,
    /// `Some` when the journal's own record could not be used — unreadable, or
    /// a shape this version does not parse — counting the trees its pins still
    /// named that were kept instead. `None` when the record drove the rescue.
    pub trees_rescued: Option<usize>,
    /// The interrupted operation discarded with the journal, when its branch
    /// was not back on the commit it started from.
    pub discarded_operation: Option<DiscardedOperation>,
}

/// An operation whose record was discarded with its branch part-way rewritten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscardedOperation {
    /// What was interrupted, as in "interrupted drop".
    pub operation: String,
    /// The branch it is on, by its short name.
    pub branch: String,
    /// Where the branch was before it.
    pub original_tip: Oid,
    pub restore_advice: RestoreAdvice,
}

/// How to get the commits of a discarded operation back on its branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreAdvice {
    /// The branch is as the operation left it, so a reset loses nothing else.
    ResetBranch,
    /// The branch moved since, so a reset could lose newer commits.
    CompareFirst,
    /// It is gone.
    RecreateBranch,
}

/// A working tree git-tailor kept when it had to discard the record naming it.
#[derive(Debug, Clone)]
pub struct RescuedTree {
    /// Full ref name, which is also how the user reaches it with plain git.
    pub refname: String,
    /// The tree object the ref resolves to, or `None` for a ref under the
    /// namespace that does not peel to one. Still listed, so it stays
    /// removable.
    pub tree: Option<Oid>,
    /// Paths it holds, so the listing can say how much is at stake. `None` when
    /// the tree could not be walked — an understated count is worse than no
    /// count when it is what an irreversible delete is argued from.
    pub file_count: Option<usize>,
}

/// Result of an undo or redo request.
#[derive(Debug)]
pub enum UndoOutcome {
    /// The corresponding stack was empty — nothing to undo/redo.
    Empty,
    /// The branch no longer matched the recorded tip (history was changed
    /// outside git-tailor), so the undo/redo stack was discarded.
    Stale,
    /// An operation was undone/redone; `label` names it (e.g. "Drop").
    Done { label: String },
}

/// The stretch of a branch an operation sees: from `head`, the tip the commit
/// list was read at, down to `reference`, the commit the branch is measured
/// from.
#[derive(Debug, Clone, Copy)]
pub struct CommitRange<'a> {
    pub head: &'a Oid,
    pub reference: &'a Oid,
}

/// Whose identity a commit about to be written needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Authorship {
    /// Each commit keeps its author, as a rewrite does: only the committer is
    /// the user's.
    Kept,
    /// A commit made from scratch, the user's as author and committer both.
    New,
}

/// Result of a stage-all / unstage-all operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageOutcome {
    /// The index changed and an undo entry was recorded.
    Changed,
    /// The index was already in the requested state — nothing to do.
    NoOp,
}

/// Result of a commit-staged operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitOutcome {
    /// A commit was created from the staged changes.
    Committed,
    /// Nothing was staged (the index matched HEAD), so no commit was made.
    NothingStaged,
}

/// Which working-tree row a squash or fixup draws its changes from — the
/// synthetic "staged" / "unstaged" entries the commit list shows above the real
/// commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WorktreeSource {
    #[default]
    Staged,
    Unstaged,
}

impl WorktreeSource {
    /// How the row is named in status messages, sentence-initial.
    pub fn label(self) -> &'static str {
        match self {
            WorktreeSource::Staged => "Staged changes",
            WorktreeSource::Unstaged => "Unstaged changes",
        }
    }

    /// The row a fold from this one leaves behind, whose changes have to go
    /// back where they came from once the fold lands.
    pub fn other(self) -> Self {
        match self {
            WorktreeSource::Staged => WorktreeSource::Unstaged,
            WorktreeSource::Unstaged => WorktreeSource::Staged,
        }
    }
}

/// A working-tree row lifted into a temporary commit, with the pre-operation
/// state the fold must be able to get back to.
///
/// The three trees pin down the whole starting point: `tip_before` is where the
/// branch sat, `index_tree_before` what was staged, and `worktree_tree` what was
/// on disk (tracked paths only — untracked files belong to neither row and are
/// never touched). Restoring from them is exact and needs no merge, which is why
/// these operations do not go through the auto-stash.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LiftedRow {
    /// The row whose changes were lifted into the temporary commit.
    pub source: WorktreeSource,
    /// The branch tip before the temporary commit was created.
    pub tip_before: Oid,
    /// The index tree before the operation.
    pub index_tree_before: Oid,
    /// The working tree (tracked paths) as a tree object. Unchanged by the
    /// operation — it only moves content between committed, staged and unstaged.
    pub worktree_tree: Oid,
    /// Branch the fold started on. The unwind moves a ref, and it has to be
    /// this one: a branch made while sitting on the temporary commit names the
    /// same commit `temp_oid` does, so comparing tips cannot tell them apart.
    /// Recorded here rather than read off the set-aside record, which a fold
    /// with nothing to park never writes. Empty means the record predates this
    /// being tracked, so the check stands aside.
    pub branch_refname: String,
    /// The temporary commit itself, which the fold left the branch on. Its diff
    /// against its parent is exactly the row's diff, so it serves as both
    /// `source_oid` and `head_oid` for the squash built on it. Also identifies
    /// the record as belonging to the operation in hand: a record whose
    /// temporary commit is not where the branch is describes something that has
    /// already moved on, and unwinding it would take the user's later work with
    /// it.
    pub temp_oid: Oid,
}

/// Context on the error of an operation that had already moved the branch
/// when it failed. What landed is recorded for undo, and a conflict the
/// operation resumed is over, so the caller has nothing left to resume.
#[derive(Debug)]
pub struct LandedPartway {
    pub label: String,
}

impl std::fmt::Display for LandedPartway {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = self.label.to_lowercase();
        write!(f, "{label} stopped part-way; undo puts the branch back")
    }
}

/// The refusal when the branch is no longer where an operation left or found
/// it: moved on, or HEAD switched to another branch.
#[derive(Debug)]
pub struct BranchMoved(pub String);

impl std::fmt::Display for BranchMoved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for BranchMoved {}

/// Result of a rebase operation that may encounter merge conflicts.
#[derive(Debug)]
pub enum RebaseOutcome {
    /// The rebase completed without conflicts.
    Complete,
    /// A cherry-pick step produced a merge conflict. The conflicted state has
    /// been written to the working tree and index so the user can resolve it.
    Conflict(Box<ConflictState>),
}

/// Enough state to resume or abort a conflicted rebase.
///
/// When a cherry-pick produces conflicts during a rebase, the partially
/// merged index is written to the working tree. The user resolves the
/// conflicts, then calls `rebase_continue` (which reads the resolved
/// index and creates the commit) or `rebase_abort` (which restores
/// the branch to `original_branch_oid`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ConflictState {
    /// Human-readable label for the operation that triggered this conflict
    /// (e.g. "Drop", "Squash"). Used in dialog titles and messages.
    pub operation_label: String,
    /// Full name of the branch the operation is rewriting, as HEAD resolved it
    /// when the conflict was written.
    ///
    /// Resuming or aborting writes to a branch, and it has to be *this* one.
    /// Comparing tips is not enough: another branch sitting on the same commit
    /// passes that test and is then rewritten to a history it never had.
    ///
    /// `serde(default)` so a journal written before this field existed still
    /// loads; an empty name simply skips the check, which is the behavior that
    /// journal was written under.
    #[serde(default)]
    pub branch_refname: String,
    /// The branch tip OID before the operation started, used to restore on
    /// abort.
    pub original_branch_oid: Oid,
    /// The new tip OID built so far (all commits cherry-picked before the
    /// conflicting one).
    pub new_tip_oid: Oid,
    /// The OID of the commit whose cherry-pick conflicted.
    pub conflicting_commit_oid: Oid,
    /// Paths of files that have conflict markers in the index (stage > 0).
    /// Collected at the point of conflict so the dialog can list them.
    ///
    /// Paths, not text: git does not guarantee a path is UTF-8. Serialized one
    /// path at a time as a string when it happens to be UTF-8, which keeps the
    /// journal readable and lets a journal written before this load unchanged.
    #[serde(with = "crate::domain::path_list")]
    pub conflicting_files: Vec<PathBuf>,
    /// The files that conflicted too but are staged by now. The user may still
    /// change them while others are left, so they are staged again at the end.
    #[serde(with = "crate::domain::path_list")]
    pub settled_files: Vec<PathBuf>,
    /// True when `rebase_continue` was called but the index still had
    /// unresolved entries. The dialog uses this to show a warning to the user.
    pub still_unresolved: bool,
    /// How the conflict is carried to completion once the user resolves it.
    pub resume: Resume,
    /// Set only for a step of an in-progress autofixup batch, so the batch
    /// continues after this pair's conflict resolves. Orthogonal to `resume`
    /// (a batch step can conflict either in its squash tree or its descendants).
    pub autofixup_context: Option<AutofixupContext>,
}

/// How a resolved conflict is carried to completion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Resume {
    /// Re-commit the resolved index at the conflicting commit, then continue
    /// cherry-picking `remaining_oids`. `orphan_root` makes the conflicting
    /// commit a parentless root (dropping or moving the root commit);
    /// `moved_commit_oid` is a display hint naming the commit a Move relocated.
    Chain {
        /// Commits still to cherry-pick after the resolved one, in order
        /// (oldest first).
        remaining_oids: Vec<Oid>,
        orphan_root: bool,
        moved_commit_oid: Option<Oid>,
    },
    /// Finalize a squash (open the editor if needed, then `squash_finalize`)
    /// after the user resolves the squash-tree conflict.
    Squash(SquashContext),
    /// Put the *other* working-tree row back after the user resolves its clash
    /// with the fold's own resolution. The history is already rewritten by the
    /// time this conflict is raised — what is left is where the row's changes
    /// go, so continuing settles the working tree and aborting unwinds the whole
    /// fold through [`LiftedRow`].
    CarryRow(LiftedRow),
}

impl Default for Resume {
    fn default() -> Self {
        Resume::Chain {
            remaining_oids: Vec::new(),
            orphan_root: false,
            moved_commit_oid: None,
        }
    }
}

/// The journal's in-progress record: either a paused conflict awaiting
/// resolution, or an "Edit" shell session in progress (which carries no
/// conflict — just enough to restore the branch on abort/crash).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InProgress {
    Conflict(Box<ConflictState>),
    Edit(EditInProgress),
    /// A working-tree row has been lifted into a temporary commit but the squash
    /// built on it has not reached a conflict or completion yet. Recovery
    /// rewinds it.
    WorktreeSquash(LiftedRow),
}

/// State captured while an "Edit" (interactive shell edit of a commit) is in
/// progress, so a crash can restore the branch even if the user left HEAD
/// detached or on another branch from inside the shell.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EditInProgress {
    /// Full name of the branch ref being edited (e.g. `refs/heads/main`), so
    /// recovery/abort can restore it by name regardless of where HEAD points.
    pub branch_refname: String,
    /// The branch tip before the edit began, restored on abort.
    pub original_branch_oid: Oid,
    /// The commit being edited.
    pub edited_commit_oid: Oid,
}

impl InProgress {
    /// What was interrupted, as in "interrupted drop".
    pub fn operation(&self) -> String {
        match self {
            InProgress::Conflict(c) => c.operation_label.trim().to_lowercase(),
            InProgress::Edit(_) => "edit".to_string(),
            InProgress::WorktreeSquash(s) => {
                format!("squash of {}", s.source.label().to_lowercase())
            }
        }
    }

    /// Full name of the branch it is on. Empty in a record from before this was
    /// tracked.
    pub fn branch_refname(&self) -> &str {
        match self {
            InProgress::Conflict(c) => &c.branch_refname,
            InProgress::Edit(e) => &e.branch_refname,
            InProgress::WorktreeSquash(s) => &s.branch_refname,
        }
    }

    /// The pre-operation branch tip this record pins and restores, whichever
    /// kind of record it is.
    pub fn original_branch_oid(&self) -> &Oid {
        match self {
            InProgress::Conflict(c) => &c.original_branch_oid,
            InProgress::Edit(e) => &e.original_branch_oid,
            InProgress::WorktreeSquash(s) => &s.tip_before,
        }
    }
}

/// An operation the journal says was interrupted, and whether that still
/// describes the repository. Everything that acts on such an operation asks
/// this, so that they agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterruptedOperation {
    pub record: InProgress,
    pub branch_status: BranchStatus,
}

/// The branch of an interrupted operation, compared with how it was left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchStatus {
    /// Checked out, and as the operation left it.
    CheckedOut,
    /// As the operation left it, but another branch is checked out. Recovery would
    /// write to that one, which it has nothing to do with.
    NotCheckedOut,
    /// Moved since, so there is nothing left to go back to.
    MovedOn,
    /// Deleted or renamed. Nothing says which, and taking another branch for it
    /// would rewrite that one.
    Missing,
}

impl InterruptedOperation {
    /// The branch it is on, by its short name.
    pub fn branch(&self) -> &str {
        short_branch(self.record.branch_refname())
    }
}

/// `refname` as the user knows it.
pub(crate) fn short_branch(refname: &str) -> &str {
    refname.strip_prefix("refs/heads/").unwrap_or(refname)
}

impl std::fmt::Display for InterruptedOperation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let operation = self.record.operation();
        match self.branch_status {
            BranchStatus::CheckedOut => write!(
                f,
                "Interrupted {operation} not recovered: restart gt to recover it, or to see \
                 what is in the way"
            ),
            BranchStatus::NotCheckedOut => write!(
                f,
                "Interrupted {operation} waiting on {}: switch there and run gt to recover it",
                self.branch()
            ),
            BranchStatus::MovedOn => write!(f, "Interrupted {operation} is out of date"),
            BranchStatus::Missing => write!(
                f,
                "Interrupted {operation} was on {}, which is gone: rename it back, or see \
                 `gt --clean-journal` for how to restore it",
                self.branch()
            ),
        }
    }
}

/// Result of finishing an in-progress "Edit".
#[derive(Debug)]
pub enum EditOutcome {
    /// The user's authored commit chain was spliced in and descendants replayed.
    Complete,
    /// Replaying the original descendants onto the edited chain conflicted;
    /// resolve via the normal conflict flow (`RebaseConflict`).
    Conflict(Box<ConflictState>),
    /// The user made no change (exited the shell with the commit untouched);
    /// the branch was restored and nothing was rewritten.
    Canceled,
}

/// Extra state carried through an in-progress autofixup batch's conflict so
/// it can be resumed correctly.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AutofixupContext {
    /// The range's base: where the walk that `plan`'s positions count along
    /// stops.
    pub reference_oid: Oid,
    /// User-edited final messages chosen up front in the confirmation dialog.
    /// Applied only to the last pair squashed into a given target, so it is the
    /// final message: a later `squash!` would append to it.
    pub message_overrides: crate::autofixup::MessageOverrides,
    /// The batch as planned when it started. `None` in a context an older build
    /// paused, which kept no plan.
    pub plan: Option<crate::autofixup::BatchPlan>,
    /// How many of `plan`'s steps are in once the paused one completes.
    pub landed: usize,
}

/// Extra state carried through a squash-time conflict so that the squash
/// can be finalized after the user resolves the conflicting tree.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SquashContext {
    /// OID of the target commit's parent (the base for the squash commit).
    /// `None` when the target is the repository root (squash commit is an orphan).
    pub base_oid: Option<Oid>,
    /// OID of the source commit (removed after squash).
    pub source_oid: Oid,
    /// OID of the target commit (author/committer are taken from here).
    pub target_oid: Oid,
    /// The message to use for the squash commit. For squash this is the
    /// combined (target + source) message shown in the editor; for fixup
    /// this is just the target message, used as-is without opening an editor.
    /// Bytes, not text: a message git-tailor cannot read is still the
    /// user's. Serialized as a string when it happens to be UTF-8, which keeps
    /// the journal readable and lets a v2 journal written before this load
    /// unchanged.
    #[serde(with = "crate::domain::message_bytes")]
    pub combined_message: BString,
    /// OIDs of descendants to rebase after the squash commit is created.
    pub descendant_oids: Vec<Oid>,
    /// Whether this is a squash (editor shown) or fixup (target message kept as-is).
    pub squash_mode: SquashMode,
}

/// Enough state to drive the resolution dialog for a conflicting auto-stash
/// reapply. The stash OID and the pre-operation tip needed to continue or abort
/// live in the journal; this only carries what the dialog displays.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StashConflictState {
    /// Label of the operation whose auto-stash reapply conflicted (e.g. "Drop"),
    /// used in the dialog title.
    pub operation_label: String,
    /// Paths with conflict markers left by the reapply.
    pub conflicting_files: Vec<PathBuf>,
    /// True when the user pressed continue but conflicts still remain.
    pub still_unresolved: bool,
}

/// A conflicted file that carries no markers and that nobody has touched since
/// the conflict was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndecidedConflict {
    pub path: PathBuf,
    pub cause: UnmarkedCause,
    /// The side whose version is in the working tree.
    pub on_disk: ConflictSide,
}

/// Why a conflict could not be marked in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnmarkedCause {
    Binary,
    Symlink,
    /// Only the side on disk has the file.
    OneSided,
}

/// A side of a merge, as git names them: `Ours` is what is being built on, and
/// `Theirs` the change being applied to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictSide {
    Ours,
    Theirs,
}

/// Result of reapplying the auto-stash after an operation.
#[derive(Debug)]
pub enum AutostashRestore {
    /// Nothing was stashed, or the stash was reapplied cleanly.
    Done,
    /// The reapply conflicted: markers are in the working tree and the stash is
    /// kept. Carries the conflicting file paths for the resolution dialog.
    Conflict { files: Vec<PathBuf> },
}

/// Result of attempting to finish a conflicting auto-stash reapply.
#[derive(Debug)]
pub enum AutostashContinue {
    /// All conflicts resolved; the stash was dropped.
    Resolved,
    /// Conflicts still remain; `files` lists them.
    StillUnresolved { files: Vec<PathBuf> },
}

/// Read-only git queries: HEAD/refs, commit walking, diffs, config, and index
/// inspection. No method mutates history or the working tree, so consumers that
/// only render or load (the loader, the detail/main views, the editor resolver)
/// depend on this narrow trait rather than the full [`GitRepo`] surface — and
/// their test doubles need only implement these.
pub trait RepoRead {
    /// Returns the OID that HEAD currently points at.
    ///
    /// Fails if HEAD is detached or does not resolve to a direct commit
    /// reference.
    fn head_oid(&self) -> Result<Oid>;

    /// Full name of the branch HEAD is on, such as `refs/heads/main`.
    fn head_branch(&self) -> Result<String>;

    /// Find the merge-base (reference point) between HEAD and a given commit-ish.
    ///
    /// The commit-ish can be:
    /// - A branch name (e.g., "main", "feature")
    /// - A tag name (e.g., "v1.0")
    /// - A commit hash (short or long)
    ///
    /// Returns the OID of the common ancestor as a string.
    fn find_reference_point(&self, commit_ish: &str) -> Result<Oid>;

    /// List commits from one commit back to another (inclusive).
    ///
    /// Walks the commit graph from `from_oid` back to `to_oid`, collecting
    /// commit metadata. Returns commits in oldest-to-newest order.
    ///
    /// Both `from_oid` and `to_oid` can be any commit-ish (branch, tag, hash).
    /// The range includes both endpoints.
    fn list_commits(&self, from_oid: &Oid, to_oid: &Oid) -> Result<Vec<CommitInfo>>;

    /// Extract the full diff for a single commit compared to its first parent.
    ///
    /// For the root commit (no parents), diffs against an empty tree so all
    /// files show as additions. Returns a `CommitDiff` containing the commit
    /// metadata and every file/hunk/line changed. `context_lines` is the number
    /// of unchanged lines shown around each hunk; git merges hunks whose context
    /// regions overlap, so a larger value yields fewer, larger hunks.
    fn commit_diff(&self, oid: &Oid, context_lines: u32) -> Result<CommitDiff>;

    /// Extract commit diff with zero context lines, suitable for fragmap analysis.
    ///
    /// The fragmap algorithm needs each logical change as its own hunk. With
    /// the default 3-line context, git merges adjacent hunks together which
    /// produces fewer but larger hunks — breaking the SPG's fine-grained
    /// span tracking.
    fn commit_diff_for_fragmap(&self, oid: &Oid) -> Result<CommitDiff>;

    /// Return a synthetic `CommitDiff` for changes staged in the index (index vs
    /// HEAD), with `context_lines` of surrounding context for the detail view.
    ///
    /// Returns `Ok(None)` when the index is clean (no staged changes).
    fn staged_diff(&self, context_lines: u32) -> Result<Option<CommitDiff>>;

    /// Like [`staged_diff`](Self::staged_diff) but with zero-context tight spans
    /// for fragmap analysis (see [`commit_diff_for_fragmap`](Self::commit_diff_for_fragmap)).
    fn staged_diff_for_fragmap(&self) -> Result<Option<CommitDiff>>;

    /// Return a synthetic `CommitDiff` for unstaged working-tree changes (workdir
    /// vs index), with `context_lines` of surrounding context for the detail view.
    ///
    /// Returns `Ok(None)` when the working tree is clean relative to the index.
    fn unstaged_diff(&self, context_lines: u32) -> Result<Option<CommitDiff>>;

    /// Like [`unstaged_diff`](Self::unstaged_diff) but with zero-context tight
    /// spans for fragmap analysis.
    fn unstaged_diff_for_fragmap(&self) -> Result<Option<CommitDiff>>;

    /// Read a string value from the repository's git configuration.
    ///
    /// Returns `Ok(None)` when the key does not exist.
    fn get_config_string(&self, key: &str) -> Result<Option<String>>;

    /// As [`Self::get_config_string`], for any of the forms git takes for a
    /// boolean.
    fn get_config_bool(&self, key: &str) -> Result<Option<bool>>;

    /// Return the path of the repository's working directory, if any.
    ///
    /// Bare repositories have no working directory and return `None`.
    fn workdir(&self) -> Option<std::path::PathBuf>;

    /// Whether the working tree or index differs from HEAD (submodule pointer
    /// updates ignored). Used by the Edit flow to re-prompt the shell when the
    /// user left uncommitted changes, so they are never silently discarded.
    fn is_worktree_dirty(&self) -> Result<bool>;

    /// Read the raw blob content of a specific index stage for a conflicted path.
    ///
    /// Stage 1 = base (common ancestor), 2 = ours, 3 = theirs.
    /// Returns `None` when that stage entry does not exist for the path.
    fn read_index_stage(&self, path: &std::path::Path, stage: i32) -> Result<Option<Vec<u8>>>;

    /// Return the list of paths that currently have conflict markers in the index
    /// (entries with stage > 0), sorted alphabetically and deduplicated.
    fn read_conflicting_files(&self) -> Vec<PathBuf>;

    /// The conflicted files nobody has resolved although no marker says so.
    ///
    /// A binary file, a symlink, or a file one side deleted cannot be marked, so
    /// the working tree gets one side whole. A file still in that state is
    /// undecided; changing or deleting it resolves it.
    fn undecided_conflicts(&self) -> Result<Vec<UndecidedConflict>>;

    /// Return the OID of the root (parentless) commit reachable from HEAD.
    ///
    /// Walks the ancestry of HEAD until it finds a commit with no parents.
    /// For repositories with a single linear history this is the initial commit.
    fn root_commit_oid(&self) -> Result<Oid>;

    /// Return the name of the repository's default upstream branch.
    ///
    /// Looks up the symbolic target of `refs/remotes/origin/HEAD` (the pointer
    /// that `git remote set-head origin --auto` sets) and strips the
    /// `refs/remotes/` prefix, giving the name a user knows it by: for example
    /// `Some("origin/main")` for `refs/remotes/origin/main`. Look it up by the
    /// full name, as by the short one git finds a tag of the same name first.
    ///
    /// Returns `Ok(None)` when the remote tracking ref is absent or has no symbolic
    /// target (e.g. the repo has no remote configured, or `origin/HEAD` was
    /// never set).
    fn default_branch(&self) -> Result<Option<String>>;

    /// Whether the reference `full_name`, such as `refs/heads/main`, exists and,
    /// when symbolic, still points at one that does.
    fn has_reference(&self, full_name: &str) -> Result<bool>;

    /// Yield commits incrementally from `from_oid` to `to_oid`, newest first.
    ///
    /// Unlike `list_commits`, this streams one `CommitInfo` per `.next()` call
    /// so callers can render progress between iterations. It covers the same OID
    /// range but yields it in the opposite order: `list_commits` collects the
    /// whole walk and reverses it to oldest-first, which a stream cannot do
    /// without buffering everything and giving up the incremental progress this
    /// exists for. Callers wanting oldest-first reverse what they collected, as
    /// `loader::load_with_progress` does.
    fn commit_walker<'a>(
        &'a self,
        from_oid: &Oid,
        to_oid: &Oid,
    ) -> Result<Box<dyn Iterator<Item = Result<CommitInfo>> + 'a>>;

    /// A commit's message exactly as git stores it: bytes, not text.
    ///
    /// [`CommitInfo::message`] is a *lossy* rendering for display. Anything
    /// that will be written back — an editor seed, a reword, a squash — must
    /// come from here instead, or a message git-tailor cannot read is silently
    /// replaced by one it can.
    fn commit_message_bytes(&self, commit_oid: &Oid) -> Result<BString>;

    /// Count how many commits `split_commit_per_file` would produce for this commit.
    fn count_split_per_file(&self, commit_oid: &Oid) -> Result<usize>;

    /// Count how many commits `split_commit_per_hunk` would produce for this commit.
    fn count_split_per_hunk(&self, commit_oid: &Oid) -> Result<usize>;

    /// Count how many fragmap groups `split_commit_per_hunk_group` would produce
    /// for this commit, given the full branch context in `range`.
    fn count_split_per_hunk_group(
        &self,
        commit_oid: &Oid,
        range: CommitRange<'_>,
        progress: &mut dyn FnMut(FragMapProgress) -> bool,
    ) -> Result<usize>;

    /// Whether the next [`undo`](RepoWrite::undo) leaves the working tree untouched (a
    /// stage/unstage-all op or a commit's soft reset). The caller uses this to
    /// skip the auto-stash dance, which would otherwise stash away and reapply
    /// the very state being restored.
    fn pending_undo_skips_autostash(&self) -> Result<bool>;

    /// Whether the next [`redo`](RepoWrite::redo) leaves the working tree untouched.
    /// See [`pending_undo_skips_autostash`](Self::pending_undo_skips_autostash).
    fn pending_redo_skips_autostash(&self) -> Result<bool>;

    /// Whether the journal holds anything to recover, undo or redo.
    fn has_journal_entries(&self) -> Result<bool>;

    /// The interrupted operation in the journal, if any.
    fn interrupted_operation(&self) -> Result<Option<InterruptedOperation>>;

    /// Refuse to start an operation while an interrupted one is waiting to be
    /// recovered: the journal holds one, and recording a second would lose the
    /// first.
    fn refuse_if_operation_interrupted(&self) -> Result<()> {
        let Some(interrupted) = self.interrupted_operation()? else {
            return Ok(());
        };
        let refuses = match interrupted.branch_status {
            BranchStatus::NotCheckedOut | BranchStatus::Missing => true,
            // A fold is a step of an operation that is still running.
            BranchStatus::CheckedOut => {
                !matches!(interrupted.record, InProgress::WorktreeSquash(_))
            }
            BranchStatus::MovedOn => false,
        };
        if refuses {
            anyhow::bail!("{interrupted}");
        }
        Ok(())
    }
}

/// Every history-mutating and journal/undo/staging operation on a repository —
/// the write half of the abstraction (see [`RepoRead`] for the read half).
pub trait RepoWrite {
    /// Split a commit into one commit per changed file.
    ///
    /// Creates N new commits (one per file touched by `commit_oid`), each applying
    /// only that file's changes. Rebases all commits between `commit_oid` (exclusive)
    /// and `head_oid` (inclusive) onto the resulting commits, then fast-forwards the
    /// branch ref to the new tip. A swap (see [`crate::SwapGroups`]) counts as one
    /// file.
    ///
    /// Fails if:
    /// - the commit has fewer than 2 changed files (nothing to split)
    /// - staged or unstaged changes share file paths with the commit being split
    /// - a rebase conflict occurs while rebuilding descendants
    fn split_commit_per_file(&mut self, commit_oid: &Oid, head_oid: &Oid) -> Result<()>;

    /// Split a commit into one commit per hunk.
    ///
    /// Creates N new commits (one per hunk across all files), in file-then-hunk-index
    /// order. Each intermediate tree is built by cumulatively applying the first k hunks
    /// of the full diff (with 0 context lines) onto the original parent tree. A swap
    /// (see [`crate::SwapGroups`]) counts as one hunk.
    ///
    /// Fails if:
    /// - the commit has fewer than 2 hunks (nothing to split)
    /// - staged or unstaged changes share file paths with the commit being split
    /// - a rebase conflict occurs while rebuilding descendants
    fn split_commit_per_hunk(&mut self, commit_oid: &Oid, head_oid: &Oid) -> Result<()>;

    /// Split a commit into one commit per hunk group.
    ///
    /// Hunks are grouped using the same SPG-based fragmap algorithm shown in the
    /// hunk group matrix: two hunks from the commit end up in the same group when
    /// they sit in the same column — their clusters are touched by the same set of
    /// commits, which is what deduplication merges on — *and* their lines concern
    /// the same commits. This yields fewer, more cohesive commits than per-hunk
    /// splitting. Hunks in different columns are never merged, but a hunk that
    /// spans columns is divided only as far as is needed to make the split
    /// possible, so the result can have fewer commits than the matrix has
    /// columns.
    ///
    /// Fails if:
    /// - the commit cannot be mapped to at least 2 fragmap groups (nothing to split)
    /// - staged or unstaged changes share file paths with the commit being split
    /// - a rebase conflict occurs while rebuilding descendants
    fn split_commit_per_hunk_group(
        &mut self,
        commit_oid: &Oid,
        range: CommitRange<'_>,
        progress: &mut dyn FnMut(FragMapProgress) -> bool,
    ) -> Result<()>;

    /// Peel a set of selected files out of `commit_oid` into a follow-up commit.
    ///
    /// Produces exactly two commits: the first keeps every
    /// file *not* selected under the original (unchanged) message; the second
    /// contains only the selected files' changes, with a summary suffix
    /// naming the file (or a file count when more than one). A picked file
    /// takes the rest of its swap along (see [`crate::SwapGroups`]). All
    /// commits between `commit_oid` (exclusive) and `head_oid` (inclusive) are
    /// rebased onto the result and the branch ref is fast-forwarded.
    ///
    /// Fails if:
    /// - `file_paths` is empty
    /// - `file_paths` contains a path not changed by the commit
    /// - `file_paths` covers every file in the commit (nothing would remain)
    /// - staged or unstaged changes share file paths with the commit being split
    /// - a rebase conflict occurs while rebuilding descendants
    fn split_commit_out_files(
        &mut self,
        commit_oid: &Oid,
        file_paths: &[PathBuf],
        head_oid: &Oid,
    ) -> Result<()>;

    /// Peel a set of selected hunks out of `commit_oid` into a follow-up commit.
    ///
    /// `hunks` identifies each selected hunk as `(delta_idx, hunk_idx)` against
    /// the commit's diff at `context_lines` of context (`delta_idx` is the
    /// file's position in diff order, `hunk_idx` its position within that
    /// file) — the same context level a caller displaying the diff must use
    /// when deriving these indices, since more context can merge what would
    /// otherwise be separate hunks into one. Produces exactly two commits: the
    /// first keeps everything *not* selected under the original (unchanged)
    /// message; the second contains only the selected hunks, with a summary
    /// suffix describing them (the file name when they're all in one file, a
    /// hunk/file count otherwise). A picked hunk takes the rest of its swap
    /// along (see [`crate::SwapGroups`]). All commits between `commit_oid`
    /// (exclusive) and `head_oid` (inclusive) are rebased onto the result and
    /// the branch ref is fast-forwarded.
    ///
    /// Fails if:
    /// - `hunks` is empty
    /// - `hunks` contains an out-of-range `(delta_idx, hunk_idx)` pair
    /// - `hunks` covers every hunk in the commit (nothing would remain)
    /// - staged or unstaged changes share file paths with the commit being split
    /// - a rebase conflict occurs while rebuilding descendants
    fn split_commit_out_hunks(
        &mut self,
        commit_oid: &Oid,
        hunks: &[(usize, usize)],
        head_oid: &Oid,
        context_lines: u32,
    ) -> Result<()>;

    /// Reword the message of an existing commit.
    ///
    /// Creates a new commit with the same tree and parents as `commit_oid` but
    /// with `new_message` as the commit message, then cherry-picks all commits
    /// strictly between `commit_oid` and `head_oid` (inclusive) onto the new
    /// commit, and fast-forwards the branch ref to the resulting tip.
    ///
    /// Because only the message changes the diff at every step is identical, so
    /// no conflicts can arise from staged or unstaged working-tree changes.
    fn reword_commit(&mut self, commit_oid: &Oid, new_message: &BStr, head_oid: &Oid)
    -> Result<()>;

    /// Drop a commit from the branch by cherry-picking its descendants onto
    /// its parent.
    ///
    /// Returns `RebaseOutcome::Complete` when all descendants are
    /// successfully rebased, or `RebaseOutcome::Conflict` when a cherry-pick
    /// step produces merge conflicts. In the conflict case the working tree
    /// and index contain the partially merged state for the user to resolve.
    fn drop_commit(&mut self, commit_oid: &Oid, head_oid: &Oid) -> Result<RebaseOutcome>;

    /// Move a commit to a different position on the branch.
    ///
    /// Removes `commit_oid` from its current position and inserts it
    /// immediately after `insert_after_oid`. All affected descendants are
    /// cherry-picked in the new order.
    ///
    /// `insert_after_oid` may be the merge-base (reference point) to move
    /// the commit to the very beginning of the branch.
    ///
    /// Returns `RebaseOutcome::Complete` on success or
    /// `RebaseOutcome::Conflict` when a cherry-pick step conflicts.
    fn move_commit(
        &mut self,
        commit_oid: &Oid,
        insert_after_oid: Option<&Oid>,
        head_oid: &Oid,
    ) -> Result<RebaseOutcome>;

    /// Begin editing `commit_oid` (interactive-rebase's `edit`): rewind the
    /// current branch to that commit and check it out, so the caller can drop
    /// the user into a shell to rewrite it by hand (amend, or `git reset` +
    /// re-commit to split it into several commits). The branch's descendants
    /// are held via the write-ahead journal until [`Self::finish_edit`].
    ///
    /// Fails (leaving the branch untouched) if the working tree is dirty, or the
    /// commit is a merge or the root commit.
    fn begin_edit(&mut self, commit_oid: &Oid, head_oid: &Oid) -> Result<()>;

    /// Finish an edit begun with [`Self::begin_edit`]: take the user-authored
    /// commit chain now on the branch, validate it, replay the original
    /// descendants onto it, and advance the branch. `commit_oid` is the commit
    /// that was edited; the original branch tip and branch name are read from
    /// the in-progress journal.
    ///
    /// Returns `Canceled` when nothing changed, `Conflict` when replaying
    /// descendants conflicts, or `Complete` on success. On an unexpected
    /// repository state (uncommitted leftovers, HEAD moved off the branch, a
    /// merge commit, or commits that don't build on the edited commit's parent)
    /// it restores the branch to its original tip and returns an error.
    fn finish_edit(&mut self, commit_oid: &Oid) -> Result<EditOutcome>;

    /// Abort (or crash-recover) an in-progress edit: restore the branch to its
    /// original tip and check it out, using the branch name and original tip
    /// recorded in the in-progress journal. A no-op when no edit is in progress.
    ///
    /// Uncommitted changes are stashed, and the stash returned, or refuse the
    /// abort when auto-stash is off.
    fn abort_edit(&mut self) -> Result<Option<Oid>>;

    /// Resume a conflicted rebase after the user has resolved conflicts.
    ///
    /// Reads the current index (which the user resolved), creates a commit
    /// for the conflicting cherry-pick, then continues cherry-picking the
    /// remaining descendants. Returns a new `RebaseOutcome` — the next
    /// cherry-pick may also conflict.
    fn rebase_continue(&mut self, state: &ConflictState) -> Result<RebaseOutcome>;

    /// Abort a conflicted rebase and restore the branch to its original state.
    ///
    /// Resets the branch ref to `state.original_branch_oid`, cleans up the
    /// working tree and index.
    fn rebase_abort(&mut self, state: &ConflictState) -> Result<()>;

    /// Refuse when the operation journal is not this build's to add to, so an
    /// operation that cannot record itself never starts.
    ///
    /// Taken before anything an operation does — stash, editor, dialog, rewrite
    /// — because that is where a refusal costs nothing. Without it the failure
    /// lands wherever the journal is first written, which for a rewrite is after
    /// the branch has moved: reported as a failure, with the rewrite landed and
    /// no undo entry.
    fn refuse_if_journal_unusable(&self) -> Result<()>;

    /// Refuse when there is no identity to write a commit of `authorship` as.
    fn refuse_if_uncommittable(&self, authorship: Authorship) -> Result<()>;

    /// Taken before an operation's editor or picker, so a refusal never costs a
    /// typed message or a selection; a one-key dialog may come first. Operations
    /// that write no commit (undo, redo, abort, continuing a carry conflict) take
    /// [`Self::refuse_if_journal_unusable`] alone.
    fn refuse_if_cannot_commit(&self, authorship: Authorship) -> Result<()> {
        self.refuse_if_journal_unusable()?;
        self.refuse_if_uncommittable(authorship)
    }

    /// Read the crash-safety journal to detect an operation interrupted by a
    /// previous run (process killed or crashed mid-conflict).
    ///
    /// Returns [`JournalStatus::Recovered`] with the persisted [`ConflictState`]
    /// when an interrupted operation is found, so the caller can resume it
    /// (via the normal conflict flow) or abort it.
    fn read_journal(&mut self) -> Result<JournalStatus>;

    /// Discard whatever the journal says is in flight — the paused record *and*
    /// any working-tree snapshot — without otherwise touching the repository.
    /// Used when a recovered operation is stale (the branch has moved since it
    /// was journaled), so resuming or aborting would be unsafe. The snapshot has
    /// to go too: left behind, it keeps telling later operations that a dirty
    /// working tree is accounted for.
    fn clear_journal(&mut self) -> Result<()>;

    /// Drop undo/redo history (and its `refs/git-tailor/*` gc-pins) that no
    /// longer matches the branch, and reconcile the remaining pins. Run at
    /// startup so stale refs don't linger in tools like `gitk`; a still-valid
    /// stack is preserved so undo/redo survives across restarts.
    fn prune_stale_journal(&mut self) -> Result<()>;

    /// Remove this working tree's git-tailor recovery state: its own pins under
    /// `refs/git-tailor/` and the on-disk journal file. Refs are found by
    /// namespace rather than from the journal, so stray refs are removed even if
    /// the journal is missing or out of sync. A manual escape hatch (the
    /// `--clean-journal` CLI flag); returns a summary of what was removed.
    ///
    /// Rescued working trees are kept and counted, not removed — see
    /// [`Self::drop_rescued_trees`]. A journal that cannot be read adds to them:
    /// the pins are then all that names what it referenced.
    fn clean_journal(&mut self) -> Result<JournalCleanSummary>;

    /// Every working tree kept under `refs/git-tailor/rescue/*`.
    ///
    /// Repository-wide, not scoped to this working tree: the refs are
    /// content-addressed and record no owner.
    fn rescued_trees(&self) -> Result<Vec<RescuedTree>>;

    /// Delete the rescue refs named, and report how many went.
    ///
    /// Each is uncommitted work with no other copy, so this is only ever run
    /// from an explicit request that has already listed them.
    fn drop_rescued_trees(&mut self, refnames: &[String]) -> Result<usize>;

    /// Undo the most recent history-rewriting operation by restoring the branch
    /// to the tip recorded before it ran (and moving the record to the redo
    /// stack). Refuses if the working tree is dirty; reports
    /// [`UndoOutcome::Stale`] and discards the stack if the branch no longer
    /// matches the recorded post-operation tip, or is another one.
    ///
    /// Undoing a working-tree fold moves the branch and the index and leaves the
    /// files alone, which restores everything a fold that ran cleanly touched —
    /// it only ever moved content between committed, staged and unstaged. A fold
    /// that went through a conflict also changed the files, to whatever the user
    /// resolved to, and that stands: what they replaced is gone the moment they
    /// resolve, so there is nothing left to put back.
    fn undo(&mut self) -> Result<UndoOutcome>;

    /// Redo the most recently undone operation, restoring its post-operation
    /// tip. Same dirty-tree and staleness rules as [`undo`](Self::undo).
    fn redo(&mut self) -> Result<UndoOutcome>;

    /// Stage all changes to tracked files (modifications and deletions), like
    /// `git add -u`. Untracked files are left alone, matching what the unstaged
    /// row's diff shows. Recorded as an undoable index-only operation. Returns
    /// [`StageOutcome::NoOp`] when there was nothing to stage.
    fn stage_all(&mut self) -> Result<StageOutcome>;

    /// Unstage all staged changes by resetting the index to HEAD. Recorded as an
    /// undoable index-only operation. Returns [`StageOutcome::NoOp`] when there
    /// was nothing staged.
    fn unstage_all(&mut self) -> Result<StageOutcome>;

    /// Create a commit from the currently staged changes with `message`, using
    /// HEAD as the parent and advancing the branch ref. Recorded as an undoable
    /// operation whose undo is a soft reset (the committed changes reappear as
    /// staged). Returns [`CommitOutcome::NothingStaged`] when the index matches
    /// HEAD.
    fn commit_staged(&mut self, message: &BStr) -> Result<CommitOutcome>;

    /// Lift the staged or unstaged working-tree changes into a temporary commit
    /// on top of HEAD, so the squash machinery can take them as its source.
    ///
    /// The commit's diff against its parent is exactly the row's diff, and the
    /// *other* row's changes are left in the index and working tree, still on
    /// their own side of the staged/unstaged line. Returns `None` when the row
    /// has nothing to fold in.
    ///
    /// Records the returned row in the journal write-ahead, so a crash before
    /// the squash finishes leaves a recoverable temporary commit rather than a
    /// stray one. Every path out of the operation must end in either
    /// [`restore_lifted_row`](Self::restore_lifted_row) or a completed squash.
    ///
    /// Refused when the branch has moved off `head_oid`. Fails when the unstaged
    /// row cannot be separated from the staged one, as when both edit the same
    /// lines. `target_oid` is the commit the row will be folded into.
    fn lift_worktree_row(
        &mut self,
        source: WorktreeSource,
        target_oid: &Oid,
        head_oid: &Oid,
    ) -> Result<Option<LiftedRow>>;

    /// Unwind [`lift_worktree_row`](Self::lift_worktree_row): put the branch,
    /// the index and the working tree back exactly as `lifted` recorded them,
    /// and clear the journal record. Untracked files are left alone.
    ///
    /// The parked row comes back from the stash when the slot still names it,
    /// and from the recorded trees when it does not — either way it ends up
    /// where it came from, so there is nothing for the caller to report.
    fn restore_lifted_row(&mut self, lifted: &LiftedRow) -> Result<()>;

    /// The working-tree fold the journal still records, if any — whatever phase
    /// it has reached.
    ///
    /// A fold that conflicts becomes a paused *conflict* record, and the
    /// snapshot stays alongside it. Reading the snapshot directly is the only
    /// way to ask "is there a fold behind this?" without enumerating every
    /// resume variant a fold can produce.
    fn recorded_lifted_row(&mut self) -> Result<Option<LiftedRow>>;

    /// Consolidate an abandoned fold into one object: keep the working tree
    /// `lifted` recorded reachable under a ref, and drop the changes the lift
    /// set aside — for a record about to be discarded because the branch has
    /// moved past it.
    ///
    /// Both halves, because the recorded tree holds *both* rows and so already
    /// contains everything the set-aside copy does. Leaving that copy behind is
    /// not harmless: discarding a journal spares the auto-stash record, and
    /// startup reapplies a leftover one — which for a fold nobody is finishing
    /// means pasting it onto a branch that has moved away from the temporary
    /// commit it was based on.
    ///
    /// Returns the ref's name, or `None` when the recorded tree is what HEAD
    /// already holds and there is nothing to lose. The ref lives under the
    /// git-tailor namespace, so `--clean-journal` sweeps it along with the rest.
    fn rescue_lifted_row(&mut self, lifted: &LiftedRow) -> Result<Option<String>>;

    /// When auto-stash is enabled and the working tree is dirty, stash the
    /// staged/unstaged/untracked changes (recording them in the journal) so a
    /// following operation sees a clean tree. Idempotent: a second call while a
    /// stash is already pending is a no-op. No-op when auto-stash is disabled or
    /// the tree is clean.
    fn autostash_save(&mut self) -> Result<()>;

    /// Reapply the pending auto-stash, restoring the original staged/unstaged
    /// split, and drop it. Returns [`AutostashRestore::Done`] when nothing was
    /// stashed or it reapplied cleanly. On a conflict the stash is **kept** (with
    /// markers left in the working tree) and [`AutostashRestore::Conflict`] is
    /// returned so the caller can open the resolution dialog — the user's changes
    /// are never silently lost.
    fn autostash_restore(&mut self) -> Result<AutostashRestore>;

    /// Finish a conflicting auto-stash reapply: stage the files the user has
    /// resolved and, if none remain conflicted, drop the stash. Returns whether
    /// the resolution is complete or files still conflict.
    fn autostash_conflict_continue(&mut self) -> Result<AutostashContinue>;

    /// Abort a conflicting auto-stash reapply: rewind the branch and working
    /// tree to the pre-operation tip (undoing the operation), restore the
    /// original dirty changes there (always conflict-free), and drop the stash.
    fn autostash_conflict_abort(&mut self) -> Result<()>;

    /// Squash two commits into one.
    ///
    /// Creates a single commit that combines `target_oid` (older) and
    /// `source_oid` (newer) by cherry-picking source's diff onto target's
    /// tree. The result replaces target's position in the history and source
    /// is removed. All descendants between target and `head_oid` (excluding
    /// source) are rebased onto the squash commit.
    ///
    /// Returns `RebaseOutcome::Complete` on success or
    /// `RebaseOutcome::Conflict` when a cherry-pick conflicts.
    ///
    /// When the initial squash tree creation (source vs target) conflicts,
    /// the returned `ConflictState` carries a `squash_context` so the TUI
    /// can let the user resolve, then call `squash_finalize`.
    fn squash_commits(
        &mut self,
        source_oid: &Oid,
        target_oid: &Oid,
        message: &BStr,
        head_oid: &Oid,
    ) -> Result<RebaseOutcome>;

    /// Test whether combining source onto target produces a conflict.
    ///
    /// Returns `Ok(None)` when the trees merge cleanly (caller should proceed
    /// to open the editor and then call `squash_commits`).
    ///
    /// Returns `Ok(Some(ConflictState))` when the cherry-pick conflicts. The
    /// conflict is written to the working tree and index. The `ConflictState`
    /// carries a `SquashContext` so the TUI can let the user resolve, then
    /// (for squash) open the editor and call `squash_finalize`, or (for fixup)
    /// call `squash_finalize` directly without opening the editor.
    fn squash_try_combine(
        &mut self,
        source_oid: &Oid,
        target_oid: &Oid,
        combined_message: &BStr,
        squash_mode: SquashMode,
        head_oid: &Oid,
    ) -> Result<Option<ConflictState>>;

    /// Finalize a squash after the user resolved a squash-time tree conflict.
    ///
    /// Reads the resolved index, creates the squash commit with `message`,
    /// then cherry-picks the descendants listed in `ctx`. Returns
    /// `RebaseOutcome::Complete` or `Conflict` for a descendant conflict.
    ///
    /// `autofixup_context` is `Some` when this finalizes a step of an
    /// in-progress autofixup batch: once this step completes, the remaining
    /// fixup/target pairs in the batch are applied before returning, so the
    /// batch keeps going through a squash-time conflict the same way it does
    /// through a descendant one.
    fn squash_finalize(
        &mut self,
        ctx: &SquashContext,
        message: &BStr,
        original_branch_oid: &Oid,
        autofixup_context: Option<&AutofixupContext>,
    ) -> Result<RebaseOutcome>;

    /// Bulk-squash each of `pairs` — the plan the confirmation dialog showed,
    /// from [`crate::autofixup::plan_autofixup`] over the listed commits — oldest
    /// fixup first, so multiple fixups aimed at the same target stack
    /// correctly. The plan is followed rather than made again here, because
    /// only the caller knows which commits the list showed: the merge-base is
    /// left out, and a fixup must never fold into it. `squash!` pairs
    /// combine messages non-interactively (target message, blank line,
    /// source message — the same default text the manual squash editor
    /// starts from); `fixup!` pairs keep the target's message unchanged.
    ///
    /// `message_overrides` lets the caller pin the final message for a
    /// target's whole fixup/squash group instead of the computed default — see
    /// [`AutofixupContext::message_overrides`].
    ///
    /// The whole batch is one undoable operation: a single undo entry
    /// restores `range.head`, recorded on success and also when an error stops
    /// the batch after some pairs have landed. Returns `RebaseOutcome::Conflict` if any
    /// individual squash step conflicts; resuming via
    /// [`rebase_continue`](Self::rebase_continue) continues the remaining
    /// pairs in the same batch.
    fn autofixup(
        &mut self,
        range: CommitRange<'_>,
        pairs: &[crate::autofixup::AutofixupPair],
        message_overrides: &crate::autofixup::MessageOverrides,
    ) -> Result<RebaseOutcome>;

    /// Stage a working-tree file, clearing any conflict entries for that path.
    ///
    /// Equivalent to `git add <path>`. Reads the file from the working directory,
    /// adds it to the index at stage 0 (which removes stages 1/2/3), and writes
    /// the updated index to disk, so that `index.has_conflicts()` no longer
    /// counts the file.
    fn stage_file(&mut self, path: &Path) -> Result<()>;

    /// Auto-stage conflicting files whose working-tree content no longer
    /// contains conflict markers.
    ///
    /// When a user resolves conflicts in an external editor (instead of the
    /// built-in mergetool), the index still carries stage 1/2/3 entries.
    /// This method reads each file from disk and stages it if no line starts
    /// with `<<<<<<<` or `>>>>>>>`, so that `index.has_conflicts()` reflects
    /// the actual resolution state. Leaves out
    /// [`undecided_conflicts`](RepoRead::undecided_conflicts).
    fn auto_stage_resolved_conflicts(&mut self, files: &[PathBuf]) -> Result<()>;

    /// Stage those of `files` that are still
    /// [undecided](RepoRead::undecided_conflicts), as the user chose to keep
    /// them the way they are.
    fn keep_undecided_conflicts(&mut self, files: &[PathBuf]) -> Result<()>;
}

/// A full repository handle: everything a caller can do, read and write. This is
/// the bundle bound most consumers use; the read-only ones (loader, views,
/// editor) narrow to [`RepoRead`] instead. Automatically implemented for any type
/// that is both [`RepoRead`] and [`RepoWrite`], so implementors just provide
/// those two — there is nothing to write here.
pub trait GitRepo: RepoRead + RepoWrite {}

impl<T: RepoRead + RepoWrite> GitRepo for T {}

impl ConflictState {
    /// This conflict with only `left` still to resolve.
    pub fn with_files_left(self, left: Vec<PathBuf>, still_unresolved: bool) -> Self {
        let mut settled_files = self.files_to_stage();
        settled_files.retain(|file| !left.contains(file));
        ConflictState {
            conflicting_files: left,
            settled_files,
            still_unresolved,
            ..self
        }
    }

    /// The files to stage as they are on disk before continuing, if resolved.
    pub fn files_to_stage(&self) -> Vec<PathBuf> {
        [&self.conflicting_files[..], &self.settled_files].concat()
    }

    /// Whether this conflict arose from a squash-time tree conflict
    /// (as opposed to a descendant rebase conflict).
    pub fn is_squash_tree_conflict(&self) -> bool {
        matches!(self.resume, Resume::Squash(_))
    }

    /// Commits still to cherry-pick after the resolved one. Only a chain
    /// continuation carries these; a squash-tree conflict resumes via
    /// `squash_finalize` and reports none.
    pub fn remaining_oids(&self) -> &[Oid] {
        match &self.resume {
            Resume::Chain { remaining_oids, .. } => remaining_oids,
            Resume::Squash(_) | Resume::CarryRow(_) => &[],
        }
    }

    /// Whether this conflict is the *other* working-tree row failing to land on
    /// what the user resolved the fold to, rather than a rewrite conflicting.
    pub fn is_carry_conflict(&self) -> bool {
        matches!(self.resume, Resume::CarryRow(_))
    }
}
