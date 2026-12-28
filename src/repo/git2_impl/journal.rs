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

//! Persistent journal under the git dir (`<gitdir>/git-tailor/journal.json`).
//!
//! Holds two kinds of state in one versioned JSON document:
//!
//! - `in_progress`: an operation interrupted mid-conflict (process killed,
//!   terminal closed, hard crash), so the next launch can detect it and resume
//!   or abort. Crash detection keys off the *presence* of this record, **not**
//!   the file's existence — because the file also persists the undo stack across
//!   clean exits, a leftover file must not look like a crash.
//! - `undo` / `redo`: a stack of completed operations so they can be undone (and
//!   redone) even across restarts. Undo needs no per-op inverse: a
//!   history-rewriting op only moves the branch ref forward and leaves the old
//!   commits in the object database, so undo just restores the recorded
//!   pre-operation tip; an index-only op (stage/unstage all) leaves the ref alone
//!   and records the index *tree* OIDs before/after, so undo just restores the
//!   recorded tree into the index. Either way the recorded OIDs are a complete,
//!   diff-free snapshot of the pre-operation state.
//!
//! Tips and index trees referenced by either stack are pinned under
//! `refs/git-tailor/undo/*` so `git gc` cannot prune them; the pins are kept in
//! sync with the stacks and the undo depth is capped so they cannot accumulate
//! without bound.

use std::collections::BTreeSet;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::durable_file;

use super::super::{
    InProgress, JournalCleanSummary, JournalStatus, LiftedRow, Resume, UndoOutcome,
};
use super::Git2Repo;
use crate::Oid;
use crate::repo::RepoRead;

/// On-disk journal format version.
///
/// Bump when a document this version writes would no longer *parse* in the
/// version before it, and add a matching upgrade branch in [`read`]. A new
/// optional field on [`JournalDoc`] is safe, since an older reader skips what it
/// does not know; a new [`UndoRecord`] variant is not, because the enum is
/// tagged and an unknown tag fails the whole document — the reader then reports
/// a perfectly good journal as corrupt instead of as one from the future.
///
/// Bump for a change of *meaning* as well. v3 is that case: the shape is
/// identical to v2, but a fold now sets the other row aside in the stash where
/// v2 left it on disk and restored it from recorded trees. A v2 build reading a
/// v3 journal would rewind the fold from those trees and strand the stash; a v3
/// build resuming a v2 fold would find no stash and discard what is on disk.
/// Neither is representable in the other, so the version is what keeps them
/// apart — see [`migrate_v2`].
///
/// Which release shipped each version — a shape nobody released is free to
/// change. A bump adds its line as `unreleased`; the release fills it in.
///
///   v1  2.0.0   journal introduced
///   v2  3.0.0   (also 3.1.0)
///   v3  4.0.0
const JOURNAL_VERSION: u32 = 3;

/// Common namespace for every ref git-tailor writes. Single source of truth:
/// the leaf names below build on it, and `--clean-journal` finds every ref by
/// this prefix regardless of the journal contents. (Stable Rust can't
/// concatenate `&str` consts, so the full names are composed at use sites.)
const REF_NAMESPACE: &str = "refs/git-tailor/";

/// Leaf (under [`REF_NAMESPACE`]) under which each working tree keeps its own
/// pins, as `wt/<id>/…`.
///
/// The journal is per-working-tree — `repo.path()` is `<gitdir>/worktrees/<name>/`
/// for a linked one — while refs are shared across all of them. Under flat pin
/// names, [`drop_unwanted_pins`], which drops every pin its own journal does not
/// name, would unpin every *other* working tree's objects. For an interrupted
/// fold that is the user's uncommitted work: the recorded working tree is a
/// tree object no commit and no reflog names, so the pin is the only thing
/// holding it.
///
/// Not git's own `refs/worktree/` namespace, which would isolate them properly
/// and is the obvious answer — `git gc` prunes straight through it. See
/// `tests/gc_pins.rs`.
const WORKTREE_REF_LEAF: &str = "wt/";

/// Leaf (under this working tree's [`WORKTREE_REF_LEAF`] subdirectory) of the
/// ref pinning the pre-operation branch tip of an *interrupted* operation so
/// `git gc` cannot prune the commits it still needs while it is paused.
const ORIG_REF_LEAF: &str = "orig";

/// Leaf (under this working tree's [`WORKTREE_REF_LEAF`] subdirectory) of the
/// subdirectory pinning every object the journal names: the undo/redo stacks'
/// tips and index trees, and a fold's snapshot.
const UNDO_REF_LEAF: &str = "undo/";

/// Pin names written by versions before pins were scoped per working tree.
/// Cleared alongside our own so an upgrade does not strand them.
const LEGACY_PIN_PREFIXES: [&str; 2] = ["refs/git-tailor/undo/", "refs/git-tailor/orig"];

/// Leaf (under [`REF_NAMESPACE`]) of the subdirectory keeping the working tree
/// a discarded lift record still named, so the uncommitted work in it stays
/// reachable rather than becoming garbage the next `git gc` collects.
const RESCUE_REF_LEAF: &str = "rescue/";

/// Full name of the rescue ref holding `tree`. Named after the tree so rescuing
/// the same content twice is one ref rather than two.
pub(super) fn rescue_ref(tree: &Oid) -> String {
    // The whole oid, not `short()`: written with `force`, so a prefix collision
    // would silently discard someone's rescued work.
    format!("{REF_NAMESPACE}{RESCUE_REF_LEAF}{tree}")
}

/// Prefix of every pin belonging to this working tree.
///
/// `repo.path()` is `<gitdir>/` for the main working tree and
/// `<gitdir>/worktrees/<name>/` for a linked one, so the name is the last
/// component when the one before it is `worktrees`. Hashing the name and not
/// the full path keeps the pins matching after the repository is moved.
fn worktree_prefix(repo: &Git2Repo) -> String {
    let path = repo.inner.path();
    let name = path
        .parent()
        .filter(|parent| parent.file_name() == Some(std::ffi::OsStr::new("worktrees")))
        .and_then(|_| path.file_name());
    let id = name.map_or_else(|| "main".to_string(), worktree_id);
    format!("{REF_NAMESPACE}{WORKTREE_REF_LEAF}{id}/")
}

/// Ref-name-safe id for a linked working tree's name.
///
/// Hashed rather than used as-is because a working tree's name only has to be
/// a valid directory name, while this has to be a valid ref name. Hashed as
/// bytes because a decoded name maps every invalid byte to the same character,
/// and two trees sharing an id share their pins.
///
/// Truncated to 12 hex chars (48 bits): two working trees landing on the same
/// prefix needs on the order of 2^24 of them on one repository before it
/// becomes likely, far past anything a real project has open at once.
/// Widening this would help nothing already on disk — a ref written under the
/// old, shorter id would stop matching the new prefix and never be pruned —
/// so it stays exactly this long rather than trading a theoretical collision
/// for a real leak.
fn worktree_id(name: &std::ffi::OsStr) -> String {
    let bytes = crate::domain::path_to_bytes(std::path::Path::new(name));
    match git2::Oid::hash_object(git2::ObjectType::Blob, &bytes) {
        Ok(oid) => oid.to_string()[..12].to_string(),
        // Only if libgit2 cannot hash at all; sharing one bucket is still
        // better than failing an operation over a pin name.
        Err(_) => "unknown".to_string(),
    }
}

/// Every ref whose name starts with one of `prefixes`.
fn refs_matching(repo: &Git2Repo, prefixes: &[&str]) -> Result<Vec<String>> {
    let mut refs = repo
        .inner
        .references()
        .context("failed to enumerate references")?;
    Ok(refs
        .names()
        .filter_map(|name| name.ok())
        .filter(|name| prefixes.iter().any(|prefix| name.starts_with(prefix)))
        .map(String::from)
        .collect())
}

/// Pins belonging to this working tree, under `mine` — plus anything an older
/// version left under the flat names. Another working tree's pin may be the only
/// thing keeping a paused conflict or interrupted fold of its own reachable, and
/// this tree's journal knows nothing about it.
fn my_pins(repo: &Git2Repo, mine: &str) -> Result<Vec<String>> {
    let mut prefixes = vec![mine];
    prefixes.extend(LEGACY_PIN_PREFIXES);
    refs_matching(repo, &prefixes)
}

/// Every rescue ref. Repository-wide: they are content-addressed and record no
/// owning working tree.
fn rescue_ref_names(repo: &Git2Repo) -> Result<Vec<String>> {
    refs_matching(repo, &[&format!("{REF_NAMESPACE}{RESCUE_REF_LEAF}")])
}

/// The commit the in-progress pin names, which outlives a journal that can no
/// longer be read.
pub(super) fn pinned_original_tip(repo: &Git2Repo) -> Option<Oid> {
    let tip = repo.inner.refname_to_id(&orig_ref(repo)).ok()?;
    Some(Oid::from(tip))
}

/// Full name of the in-progress `orig` pin for this working tree.
fn orig_ref(repo: &Git2Repo) -> String {
    format!("{}{ORIG_REF_LEAF}", worktree_prefix(repo))
}

/// Maximum number of undo records kept. Bounds how many old tips stay pinned
/// against `git gc`; pushing past it drops the oldest record (and its pin).
const MAX_UNDO_DEPTH: usize = 50;

/// One reversible operation.
///
/// Tagged on `kind` so the flavors stay self-describing on disk.
#[derive(Serialize, Deserialize, Clone)]
#[serde(tag = "kind")]
enum UndoRecord {
    /// A history-rewriting op: restoring `tip_before` undoes it, `tip_after`
    /// redoes it. Undo/redo check the restored tip out (hard ref move).
    RefMove {
        label: String,
        tip_before: Oid,
        tip_after: Oid,
    },
    /// An index-only op (stage/unstage all): the ref stays at `head` while the
    /// index tree moves from `index_tree_before` to `index_tree_after`. Undo/redo
    /// restore the respective tree into the index without touching the ref or the
    /// working tree.
    IndexChange {
        label: String,
        head: Oid,
        index_tree_before: Oid,
        index_tree_after: Oid,
    },
    /// A new commit (commit-staged). Undo/redo is a *soft* ref move
    /// (`reset --soft`): the ref moves between `tip_before` (parent) and
    /// `tip_after` (the commit) while the index and working tree are left
    /// untouched, so the committed changes reappear as staged on undo.
    Commit {
        label: String,
        tip_before: Oid,
        tip_after: Oid,
    },
    /// A squash whose source was a working-tree row. Undo/redo are *mixed*
    /// resets (`reset --mixed`): the ref moves and the index tree is restored,
    /// but the working tree is left alone — a fold that ran clean only moved
    /// content between committed, staged and unstaged, so the files on disk are
    /// the same before and after.
    ///
    /// A fold the user resolved a conflict in is the exception: the resolution
    /// is what ends up on disk, and undo does not take it back off. The undo
    /// restores what was committed and what was staged, and the resolution stays
    /// as the unstaged difference from it.
    MixedReset {
        label: String,
        tip_before: Oid,
        tip_after: Oid,
        index_tree_before: Oid,
        index_tree_after: Oid,
    },
}

impl UndoRecord {
    fn label(&self) -> &str {
        match self {
            UndoRecord::RefMove { label, .. }
            | UndoRecord::IndexChange { label, .. }
            | UndoRecord::Commit { label, .. }
            | UndoRecord::MixedReset { label, .. } => label,
        }
    }

    /// Whether undo/redo leave the working tree untouched (so the caller can skip
    /// the auto-stash dance that protects the working tree during `RefMove`
    /// checkouts). True for index-only ops and for commits (a soft ref move).
    fn skips_autostash(&self) -> bool {
        matches!(
            self,
            UndoRecord::IndexChange { .. }
                | UndoRecord::Commit { .. }
                | UndoRecord::MixedReset { .. }
        )
    }

    /// Where HEAD should sit while this op is *applied* (top of the undo stack):
    /// after the ref move, or unchanged for an index-only op.
    fn applied_head(&self) -> &Oid {
        match self {
            UndoRecord::RefMove { tip_after, .. }
            | UndoRecord::Commit { tip_after, .. }
            | UndoRecord::MixedReset { tip_after, .. } => tip_after,
            UndoRecord::IndexChange { head, .. } => head,
        }
    }

    /// Where HEAD should sit while this op is *undone* (top of the redo stack):
    /// back at the pre-op tip, or unchanged for an index-only op.
    fn unapplied_head(&self) -> &Oid {
        match self {
            UndoRecord::RefMove { tip_before, .. }
            | UndoRecord::Commit { tip_before, .. }
            | UndoRecord::MixedReset { tip_before, .. } => tip_before,
            UndoRecord::IndexChange { head, .. } => head,
        }
    }

    /// OIDs that must stay reachable (gc-pinned) while this record lives.
    fn pinned_oids(&self) -> Vec<&Oid> {
        match self {
            UndoRecord::RefMove {
                tip_before,
                tip_after,
                ..
            }
            | UndoRecord::Commit {
                tip_before,
                tip_after,
                ..
            } => vec![tip_before, tip_after],
            UndoRecord::IndexChange {
                index_tree_before,
                index_tree_after,
                ..
            } => vec![index_tree_before, index_tree_after],
            UndoRecord::MixedReset {
                tip_before,
                tip_after,
                index_tree_before,
                index_tree_after,
                ..
            } => vec![tip_before, tip_after, index_tree_before, index_tree_after],
        }
    }
}

/// State of an auto-stash created for the in-flight operation.
///
/// Kept in the journal so the stash can be reapplied — or, on a conflicting
/// reapply, aborted back to `pre_op_tip` — even across a crash or restart.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub(super) struct AutostashRecord {
    /// OID of the stash commit holding the user's dirty changes.
    pub stash: Oid,
    /// Branch tip at the moment the stash was taken (before the operation
    /// advanced the ref). Aborting a conflicting reapply rewinds here; the stash
    /// re-applies cleanly there because that tip is the stash's own base.
    pub pre_op_tip: Oid,
    /// Set once the stash has been reapplied and left conflict markers in the
    /// working tree, so startup recovery does not reapply it a second time.
    pub applied_with_conflict: bool,
    /// Branch the stash was taken on. An empty name means the record predates
    /// this being tracked, so the check it enables stands aside.
    pub branch_refname: String,
}

/// The row a working-tree fold set aside while it works.
///
/// Its own slot rather than the auto-stash's, because the two are put back at
/// different moments: an auto-stash when the operation around it finishes, this
/// when that particular fold does.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub(super) struct ParkedRow {
    /// OID of the stash commit holding the row.
    pub stash: Oid,
    /// Temporary commit of the fold that parked it. A record naming any other
    /// belongs to a fold this one is not finishing.
    pub temp_oid: Oid,
    /// Set once the row has been put back and left conflict markers, so it is
    /// not reapplied a second time.
    pub applied_with_conflict: bool,
}

/// The full journal document.
///
/// All fields carry `#[serde(default)]` so that adding fields is an additive,
/// auto-upgradeable change that still parses older files.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct JournalDoc {
    version: u32,
    /// `Some` while an operation is paused/incomplete (a conflict awaiting
    /// resolution, or an Edit shell in progress); `None` after a clean
    /// completion or abort.
    in_progress: Option<InProgress>,
    /// Completed operations available to undo, oldest first (top = last).
    undo: Vec<UndoRecord>,
    /// Undone operations available to redo, oldest first (top = last).
    redo: Vec<UndoRecord>,
    /// Full name of the branch `undo` and `redo` belong to, `HEAD` when it was
    /// detached. Another branch may be on the very commit they expect. `None` in
    /// a journal from before this was recorded, which skips the check.
    undo_branch: Option<String>,
    /// Auto-stash created for the in-flight operation, to be reapplied when it
    /// completes or aborts (survives a crash so recovery can restore the user's
    /// working-tree changes).
    autostash: Option<AutostashRecord>,
    /// The row a working-tree fold set aside, a sibling of `autostash` for the
    /// same reason the snapshot below is a sibling of `in_progress`: it outlives
    /// the phase changes of the fold that owns it.
    parked: Option<ParkedRow>,
    /// Pre-operation state of a squash whose source is a working-tree row. Like
    /// the auto-stash it is a sibling of `in_progress` rather than part of it,
    /// because it has to outlive the phase changes — `in_progress` becomes a
    /// conflict record the moment the squash conflicts, and the snapshot is
    /// still what abort and completion restore from.
    ///
    /// The key keeps the name the type had when v2 was written: a journal from an
    /// earlier build of this format must still read back, and `serde(default)`
    /// would turn a renamed key into a silently stranded temporary commit.
    worktree_source: Option<LiftedRow>,
}

/// Just the version field, parsed first so a newer-format file can be rejected
/// without depending on the rest of the (possibly unknown) schema.
#[derive(Deserialize)]
struct VersionHeader {
    #[serde(default)]
    version: u32,
}

fn journal_dir(repo: &Git2Repo) -> PathBuf {
    repo.git_dir().join("git-tailor")
}

fn journal_path(repo: &Git2Repo) -> PathBuf {
    journal_dir(repo).join("journal.json")
}

/// Load the current document, returning an empty default when the file is absent.
///
/// Never default an error from this: [`save`] would then overwrite or remove a
/// journal nobody could read.
fn load_doc(repo: &Git2Repo) -> Result<JournalDoc> {
    let path = journal_path(repo);
    let Some(bytes) = durable_file::read(&path)? else {
        return Ok(JournalDoc::default());
    };
    serde_json::from_slice(&bytes)
        .with_context(|| format!("failed to parse journal at {}", path.display()))
}

/// Refuse when the journal is not this build's to add to, before an operation
/// that would have to add to it starts.
///
/// Every mutating helper begins by loading the document, so without this the
/// refusal lands wherever that load happens to sit — for a rewrite, after the
/// branch has already moved, which reports a landed rewrite as a failure and
/// leaves no undo entry. One parse buys the refusal while it is still free.
pub(super) fn refuse_if_unusable(repo: &Git2Repo) -> Result<()> {
    load_doc(repo)
        .map(|_| ())
        .context("git-tailor cannot record this operation, so it will not run")
}

fn write_doc(repo: &mut Git2Repo, doc: &JournalDoc) -> Result<()> {
    let dir = journal_dir(repo);
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("failed to create journal dir {}", dir.display()))?;
    // The journal cannot outlive the directory's own entry in `.git`.
    durable_file::sync_parent_dir(&dir)?;
    let path = journal_path(repo);
    let json = serde_json::to_vec_pretty(doc)?;
    durable_file::write(&path, &json)
        .with_context(|| format!("failed to write journal {}", path.display()))
}

/// Persist the document — removing the file when nothing is left to store — and
/// reconcile the pin refs with it: pinned before the record that relies on
/// them, dropped only once it no longer does.
fn save(repo: &mut Git2Repo, doc: &mut JournalDoc) -> Result<()> {
    doc.version = JOURNAL_VERSION;
    add_pins(repo, doc)?;
    if is_empty(doc) {
        durable_file::remove(&journal_path(repo))?;
    } else {
        write_doc(repo, doc)?;
    }
    drop_unwanted_pins(repo, doc);
    Ok(())
}

pub(super) fn has_entries(repo: &Git2Repo) -> Result<bool> {
    Ok(!is_empty(&load_doc(repo)?))
}

/// Whether the document holds nothing worth persisting.
fn is_empty(doc: &JournalDoc) -> bool {
    doc.in_progress.is_none()
        && doc.undo.is_empty()
        && doc.redo.is_empty()
        && doc.autostash.is_none()
        && doc.parked.is_none()
        && doc.worktree_source.is_none()
}

/// Read the recorded working-tree-source snapshot, if any.
pub(super) fn worktree_source(repo: &Git2Repo) -> Result<Option<LiftedRow>> {
    Ok(load_doc(repo)?.worktree_source)
}

/// Record (or clear, with `None`) the working-tree-source snapshot for the
/// in-flight operation.
pub(super) fn set_worktree_source(repo: &mut Git2Repo, snapshot: Option<LiftedRow>) -> Result<()> {
    let mut doc = load_doc(repo)?;
    doc.worktree_source = snapshot;
    save(repo, &mut doc)
}

/// Read the recorded auto-stash, if any.
pub(super) fn autostash(repo: &Git2Repo) -> Result<Option<AutostashRecord>> {
    Ok(load_doc(repo)?.autostash)
}

/// Record (or clear, with `None`) the auto-stash for the in-flight operation.
pub(super) fn set_autostash(repo: &mut Git2Repo, record: Option<AutostashRecord>) -> Result<()> {
    let mut doc = load_doc(repo)?;
    doc.autostash = record;
    save(repo, &mut doc)
}

/// Read the row a fold parked, if any.
pub(super) fn parked(repo: &Git2Repo) -> Result<Option<ParkedRow>> {
    Ok(load_doc(repo)?.parked)
}

/// Record (or clear, with `None`) the row a fold parked.
pub(super) fn set_parked(repo: &mut Git2Repo, record: Option<ParkedRow>) -> Result<()> {
    let mut doc = load_doc(repo)?;
    doc.parked = record;
    save(repo, &mut doc)
}

/// Restore the undo/redo stacks to the state captured before a forward
/// operation, by dropping its just-recorded undo entry. Called when a
/// conflicting auto-stash reapply is aborted, so the reverted operation does
/// not linger in the undo history. The entry is removed only when it precisely
/// matches a forward operation that advanced `pre_op_tip` to the current
/// `discarded_tip`; undo/redo records (which move between stacks) do not match
/// and are left to the staleness check.
pub(super) fn drop_reverted_undo_record(
    repo: &mut Git2Repo,
    pre_op_tip: &Oid,
    discarded_tip: &Oid,
) -> Result<()> {
    let mut doc = load_doc(repo)?;
    if doc.undo.last().is_some_and(|r| {
        matches!(
            r,
            UndoRecord::RefMove { tip_before, tip_after, .. }
                if tip_before == pre_op_tip && tip_after == discarded_tip
        )
    }) {
        doc.undo.pop();
        save(repo, &mut doc)?;
    }
    Ok(())
}

/// Drop every `refs/git-tailor/*` ref no longer justified by the journal, so
/// stale entries don't linger in tools like `gitk`. Run at startup.
///
/// - **Undo/redo history**: a *valid* stack — HEAD still at the position
///   git-tailor left it (`undo.last().tip_after`, or `redo.last().tip_before`
///   once everything is undone) — is preserved so undo/redo survives across
///   restarts; a stale one (HEAD moved outside git-tailor) is cleared. The
///   staleness check is skipped while an operation is paused mid-conflict
///   (`in_progress`), since HEAD then sits on a partial tip.
/// - **gc-pins**: the `undo/*` pins are always reconciled with the surviving
///   stacks — even while paused, since they are independent of the in-progress
///   operation — dropping any orphans. The `orig` pin belongs to a paused
///   operation, so it is dropped whenever there is none.
///
/// What was interrupted is kept, and its branch followed or brought back.
pub(super) fn prune_stale(repo: &mut Git2Repo) -> Result<()> {
    follow_renamed_branches(repo)?;
    recreate_edited_branch(repo)?;
    let mut doc = load_doc(repo)?;

    // A fold in flight is an operation in progress too, even before it reaches a
    // conflict: its temporary commit moves the branch off the tip the undo stack
    // records, which is not history changing behind git-tailor's back.
    let mut cleared = false;
    if doc.in_progress.is_none() && doc.worktree_source.is_none() {
        if stacks_stale(repo, &doc)? {
            doc.undo.clear();
            doc.redo.clear();
            cleared = true;
        }
        // An `orig` pin without a paused operation is orphaned (e.g. left by a
        // crash between clearing the in-progress record and deleting the ref).
        delete_orig_ref(repo);
    }

    if cleared {
        // `save` removes the now-empty journal and reconciles the undo pins.
        save(repo, &mut doc)
    } else {
        add_pins(repo, &doc)?;
        drop_unwanted_pins(repo, &doc);
        Ok(())
    }
}

/// Record the new name of every branch the journal knows by an old one, since
/// everything that resumes or aborts compares names.
fn follow_renamed_branches(repo: &mut Git2Repo) -> Result<()> {
    let mut doc = load_doc(repo)?;
    let mut renamed = false;
    for name in recorded_branches(&mut doc) {
        if repo.inner.refname_to_id(name).is_err()
            && let Some(new) = new_name_of(repo, name)
        {
            *name = new;
            renamed = true;
        }
    }
    if renamed {
        save(repo, &mut doc)?;
    }
    Ok(())
}

/// Every branch name in `doc`.
fn recorded_branches(doc: &mut JournalDoc) -> impl Iterator<Item = &mut String> {
    let (operation, carried) = match &mut doc.in_progress {
        Some(InProgress::Conflict(state)) => {
            let state = &mut **state;
            let carried = match &mut state.resume {
                Resume::CarryRow(fold) => Some(&mut fold.branch_refname),
                _ => None,
            };
            (Some(&mut state.branch_refname), carried)
        }
        Some(InProgress::Edit(edit)) => (Some(&mut edit.branch_refname), None),
        Some(InProgress::WorktreeSquash(fold)) => (Some(&mut fold.branch_refname), None),
        None => (None, None),
    };
    operation
        .into_iter()
        .chain(carried)
        .chain(doc.worktree_source.as_mut().map(|f| &mut f.branch_refname))
        .chain(doc.autostash.as_mut().map(|a| &mut a.branch_refname))
        .chain(doc.undo_branch.as_mut())
}

/// What the branch once called `old` is called now.
fn new_name_of(repo: &Git2Repo, old: &str) -> Option<String> {
    let branches = repo.inner.branches(Some(git2::BranchType::Local)).ok()?;
    branches.flatten().find_map(|(branch, _)| {
        let name = branch.get().name().ok()?;
        was_renamed(repo, old, name).then(|| name.to_string())
    })
}

/// Bring back the branch of an interrupted edit if it has been deleted. The
/// edit had moved it, so its reflog was the only other way to the commits above
/// the edited one, and that went with it.
fn recreate_edited_branch(repo: &mut Git2Repo) -> Result<()> {
    if let Some(InProgress::Edit(edit)) = in_progress(repo)?
        && repo.inner.refname_to_id(&edit.branch_refname).is_err()
    {
        repo.inner.reference(
            &edit.branch_refname,
            git2::Oid::from(&edit.original_branch_oid),
            false,
            "git-tailor: bring back the branch of an interrupted edit",
        )?;
    }
    Ok(())
}

/// Whether the undo/redo stacks belong to another branch than HEAD is on.
fn on_another_branch(repo: &Git2Repo, doc: &JournalDoc) -> bool {
    let Some(recorded) = &doc.undo_branch else {
        return false;
    };
    let current = repo.current_branch_refname().unwrap_or_default();
    *recorded != current && !was_renamed(repo, recorded, &current)
}

/// Whether the branch `current` was once called `old`, by its reflog. That `old`
/// is gone does not say so: a merged branch is often deleted.
fn was_renamed(repo: &Git2Repo, old: &str, current: &str) -> bool {
    let renamed = format!("branch: renamed {old} to ");
    repo.inner.reflog(current).is_ok_and(|log| {
        log.iter().any(|entry| {
            entry.message_bytes().is_some_and(|message| {
                // Git writes `Branch:` where libgit2 writes `branch:`.
                message
                    .get(..renamed.len())
                    .is_some_and(|start| start.eq_ignore_ascii_case(renamed.as_bytes()))
            })
        })
    })
}

/// Whether the undo/redo stacks no longer match HEAD (history was changed
/// outside git-tailor, or another branch checked out). An empty history is never stale.
fn stacks_stale(repo: &Git2Repo, doc: &JournalDoc) -> Result<bool> {
    if doc.undo.is_empty() && doc.redo.is_empty() {
        return Ok(false);
    }
    if on_another_branch(repo, doc) {
        return Ok(true);
    }
    let current = doc
        .undo
        .last()
        .map(UndoRecord::applied_head)
        .or_else(|| doc.redo.last().map(UndoRecord::unapplied_head));
    Ok(current != Some(&repo.head_oid()?))
}

/// What the snapshot names: loose objects no ref reaches, among them the only
/// copy of the working tree the fold lifted.
fn snapshot_oids(doc: &JournalDoc) -> impl Iterator<Item = &Oid> {
    doc.worktree_source.iter().flat_map(|snapshot| {
        [
            &snapshot.tip_before,
            &snapshot.index_tree_before,
            &snapshot.worktree_tree,
            &snapshot.temp_oid,
        ]
    })
}

fn undo_oids(doc: &JournalDoc) -> impl Iterator<Item = &Oid> {
    doc.undo
        .iter()
        .chain(doc.redo.iter())
        .flat_map(UndoRecord::pinned_oids)
}

/// Prefix of this working tree's pins. Each is named after the oid it holds, so
/// a pin still wanted is left alone, never dropped and rewritten.
fn pin_prefix(repo: &Git2Repo) -> String {
    format!("{}{UNDO_REF_LEAF}", worktree_prefix(repo))
}

/// Pin everything `doc` names against `git gc`. Failing to pin the snapshot is
/// an error, since it holds the user's uncommitted work. The undo stacks' pins
/// are best-effort: failing on them would report a rewrite that already landed.
fn add_pins(repo: &mut Git2Repo, doc: &JournalDoc) -> Result<()> {
    let prefix = pin_prefix(repo);
    for oid in snapshot_oids(doc) {
        add_pin(repo, &prefix, oid)
            .with_context(|| format!("failed to pin {oid} against git gc"))?;
    }
    for oid in undo_oids(doc) {
        let _ = add_pin(repo, &prefix, oid);
    }
    Ok(())
}

fn add_pin(repo: &mut Git2Repo, prefix: &str, oid: &Oid) -> Result<()> {
    let name = format!("{prefix}{oid}");
    if repo.inner.find_reference(&name).is_err() {
        repo.inner
            .reference(&name, git2::Oid::from(oid), false, "git-tailor: pin")?;
    }
    Ok(())
}

/// Drop this working tree's pins `doc` no longer names, plus anything an older
/// version left under the flat names. Another working tree's belong to its
/// journal, not ours.
fn drop_unwanted_pins(repo: &mut Git2Repo, doc: &JournalDoc) {
    let prefix = pin_prefix(repo);
    let wanted: BTreeSet<String> = snapshot_oids(doc)
        .chain(undo_oids(doc))
        .map(|oid| format!("{prefix}{oid}"))
        .collect();
    // Pins that could not be listed stay put, which only keeps objects alive longer.
    for name in my_pins(repo, &prefix).unwrap_or_default() {
        if !wanted.contains(&name)
            && let Ok(mut r) = repo.inner.find_reference(&name)
        {
            let _ = r.delete();
        }
    }
}

/// Record `record` as the in-progress operation and pin the original branch tip.
pub(super) fn set_in_progress(repo: &mut Git2Repo, record: &InProgress) -> Result<()> {
    let mut doc = load_doc(repo)?;
    doc.in_progress = Some(record.clone());
    save(repo, &mut doc)?;

    let orig = git2::Oid::from(record.original_branch_oid());
    repo.inner.reference(
        &orig_ref(repo),
        orig,
        true,
        "git-tailor: journal in-progress",
    )?;
    Ok(())
}

/// Read the in-progress operation record, if any.
pub(super) fn in_progress(repo: &Git2Repo) -> Result<Option<InProgress>> {
    Ok(load_doc(repo)?.in_progress)
}

/// The operation a run would leave interrupted if it died now.
pub(super) fn interrupted_record(repo: &Git2Repo) -> Result<Option<InProgress>> {
    Ok(interrupted_record_in(load_doc(repo)?))
}

/// A snapshot with no paused operation is a squash that has lifted the
/// working-tree row into its temporary commit but not reached a conflict or
/// completion, which is a phase of its own to recover.
fn interrupted_record_in(doc: JournalDoc) -> Option<InProgress> {
    doc.in_progress
        .or(doc.worktree_source.map(InProgress::WorktreeSquash))
}

/// Clear the in-progress record after a clean completion or abort, keeping any
/// undo/redo stack intact, and drop the in-progress pin ref.
pub(super) fn clear_in_progress(repo: &mut Git2Repo) -> Result<()> {
    let mut doc = load_doc(repo)?;
    doc.in_progress = None;
    save(repo, &mut doc)?;
    delete_orig_ref(repo);
    Ok(())
}

/// Abandon whatever operation was in flight: the paused record *and* the
/// working-tree snapshot. Used when a stale journal is discarded, where leaving
/// the snapshot behind would keep telling later operations that a dirty working
/// tree is accounted for. Distinct from [`clear_in_progress`], which only ends
/// one phase of an operation that is still running.
pub(super) fn discard_in_flight(repo: &mut Git2Repo) -> Result<()> {
    let mut doc = load_doc(repo)?;
    doc.in_progress = None;
    doc.worktree_source = None;
    save(repo, &mut doc)?;
    delete_orig_ref(repo);
    Ok(())
}

fn delete_orig_ref(repo: &mut Git2Repo) {
    if let Ok(mut r) = repo.inner.find_reference(&orig_ref(repo)) {
        let _ = r.delete();
    }
}

/// Remove this working tree's git-tailor recovery state: its own undo pins and
/// in-progress `orig` pin, plus anything repo-wide that is not tied to a
/// particular working tree, and the on-disk journal file.
///
/// Refs are discovered by namespace rather than from the journal, so stray refs
/// are removed even when the journal is missing, corrupt, or out of sync — this
/// is the manual escape hatch behind `--clean-journal`.
///
/// Rescue refs are left alone and only counted. They are repository-wide, and
/// each is uncommitted work with no other copy — a per-working-tree cleanup has
/// no business destroying it, least of all silently.
pub(super) fn clean(repo: &mut Git2Repo) -> Result<JournalCleanSummary> {
    let rescue_refs_kept = rescue_ref_names(repo)?.len();
    let mut refs_removed = 0;
    for name in my_pins(repo, &worktree_prefix(repo))? {
        if let Ok(mut r) = repo.inner.find_reference(&name)
            && r.delete().is_ok()
        {
            refs_removed += 1;
        }
    }

    let path = journal_path(repo);
    let journal_removed = durable_file::remove(&path)?;
    // A temp file may linger if a write was interrupted; drop it too, then
    // remove the now-hopefully-empty directory (best-effort).
    let _ = durable_file::remove(&durable_file::temp_path(&path));
    let _ = std::fs::remove_dir(journal_dir(repo));

    Ok(JournalCleanSummary {
        refs_removed,
        journal_removed,
        rescue_refs_kept,
        // The caller knows whether the journal could be read; this does not.
        trees_rescued: None,
        // Read from what is gone by now, so also the caller's to fill in.
        discarded_operation: None,
    })
}

/// Keep every tree this working tree's pins name under the rescue namespace, so
/// [`clean`] can drop the pins without the trees becoming garbage. Reports how
/// many were kept.
///
/// For a journal that cannot be read, where the pins are all that is left of
/// what it referenced and nothing tells a fold's working tree from an undo
/// record's index tree. Both are kept: over-keeping costs a ref the user can see
/// with `--list-rescued` and remove with `--drop-rescued`, where under-keeping
/// costs the only assembled copy of a working tree.
///
/// Commit pins are not kept. A branch reflog still names those, while a tree
/// object is reached by nothing once the pin is gone.
pub(super) fn rescue_pinned_trees(repo: &mut Git2Repo) -> Result<usize> {
    let head_tree = repo
        .head_oid()
        .and_then(|head| repo.commit_tree_id(git2::Oid::from(&head)))
        .ok();
    let trees: BTreeSet<git2::Oid> = my_pins(repo, &worktree_prefix(repo))?
        .iter()
        .filter_map(|name| pinned_tree(repo, name))
        // A tree HEAD reaches is not uncommitted work, as in [`lift_op::rescue`].
        .filter(|tree| Some(*tree) != head_tree)
        .collect();

    let mut kept = 0;
    for tree in trees {
        repo.inner
            .reference(
                &rescue_ref(&Oid::from(tree)),
                tree,
                true,
                "git-tailor: kept the tree of a journal that could not be read",
            )
            .with_context(|| format!("failed to keep the tree {tree}"))?;
        kept += 1;
    }
    Ok(kept)
}

/// The tree `refname` points at, or `None` when it points at anything else.
///
/// The ref's own target, not `peel`: peeling a commit pin yields that commit's
/// tree, and every undo tip would come back as a tree to rescue.
fn pinned_tree(repo: &Git2Repo, refname: &str) -> Option<git2::Oid> {
    let oid = repo.inner.find_reference(refname).ok()?.target()?;
    let object = repo.inner.find_object(oid, None).ok()?;
    (object.kind() == Some(git2::ObjectType::Tree)).then_some(oid)
}

/// Every working tree kept under the rescue namespace.
pub(super) fn rescued_trees(repo: &Git2Repo) -> Result<Vec<crate::repo::RescuedTree>> {
    let names = rescue_ref_names(repo)?;
    let mut out = Vec::with_capacity(names.len());
    for refname in names {
        let Ok(reference) = repo.inner.find_reference(&refname) else {
            continue;
        };
        // Peeled rather than read straight off the ref: git-tailor writes these
        // pointing at a tree, but the namespace is swept by prefix. A stray ref
        // that does not peel is still listed, or nothing could remove it.
        let tree = reference
            .peel(git2::ObjectType::Tree)
            .and_then(|obj| obj.peel_to_tree())
            .ok();

        // What the user is deciding about is the files, not the oid — so a walk
        // that fails reports nothing rather than an undercount.
        let file_count = tree.as_ref().and_then(|tree| {
            let mut n = 0;
            tree.walk(git2::TreeWalkMode::PreOrder, |_, entry| {
                if entry.kind() == Some(git2::ObjectType::Blob) {
                    n += 1;
                }
                git2::TreeWalkResult::Ok
            })
            .ok()
            .map(|()| n)
        });

        out.push(crate::repo::RescuedTree {
            refname,
            tree: tree.map(|t| Oid::from(t.id())),
            file_count,
        });
    }
    Ok(out)
}

/// Delete the rescue refs named, reporting how many went.
///
/// A ref that will not delete is named rather than quietly missing from the
/// count — this is the one command whose job is destroying the last copy of
/// somebody's work, so "did it actually go" has to be answerable.
pub(super) fn drop_rescued_trees(repo: &mut Git2Repo, refnames: &[String]) -> Result<usize> {
    let mut removed = 0;
    let mut failed = Vec::new();
    for name in refnames {
        let deleted = repo
            .inner
            .find_reference(name)
            .and_then(|mut r| r.delete())
            .is_ok();
        if deleted {
            removed += 1;
        } else {
            failed.push(name.as_str());
        }
    }
    if !failed.is_empty() {
        anyhow::bail!(
            "removed {removed} ref(s), but could not remove: {}",
            failed.join(", ")
        );
    }
    Ok(removed)
}

/// Push a completed history-rewriting operation onto the undo stack.
pub(super) fn record_undo(
    repo: &mut Git2Repo,
    label: &str,
    tip_before: &Oid,
    tip_after: &Oid,
) -> Result<()> {
    push_undo(
        repo,
        UndoRecord::RefMove {
            label: label.to_string(),
            tip_before: tip_before.clone(),
            tip_after: tip_after.clone(),
        },
    )
}

/// Push a completed index-only operation (stage/unstage all) onto the undo stack.
pub(super) fn record_index_undo(
    repo: &mut Git2Repo,
    label: &str,
    head: &Oid,
    index_tree_before: &Oid,
    index_tree_after: &Oid,
) -> Result<()> {
    push_undo(
        repo,
        UndoRecord::IndexChange {
            label: label.to_string(),
            head: head.clone(),
            index_tree_before: index_tree_before.clone(),
            index_tree_after: index_tree_after.clone(),
        },
    )
}

/// Push a completed commit-staged operation onto the undo stack.
pub(super) fn record_commit_undo(
    repo: &mut Git2Repo,
    label: &str,
    tip_before: &Oid,
    tip_after: &Oid,
) -> Result<()> {
    push_undo(
        repo,
        UndoRecord::Commit {
            label: label.to_string(),
            tip_before: tip_before.clone(),
            tip_after: tip_after.clone(),
        },
    )
}

/// What a completed working-tree-sourced squash moved, for
/// [`record_mixed_undo`].
///
/// Named fields because all four are OIDs, and swapping a before for an after
/// would still typecheck while recording an undo entry that runs backwards.
pub(super) struct MixedUndo<'a> {
    pub tip_before: &'a Oid,
    pub tip_after: &'a Oid,
    pub index_tree_before: &'a Oid,
    pub index_tree_after: &'a Oid,
}

/// Push a completed working-tree-sourced squash onto the undo stack.
pub(super) fn record_mixed_undo(
    repo: &mut Git2Repo,
    label: &str,
    moved: MixedUndo<'_>,
) -> Result<()> {
    push_undo(
        repo,
        UndoRecord::MixedReset {
            label: label.to_string(),
            tip_before: moved.tip_before.clone(),
            tip_after: moved.tip_after.clone(),
            index_tree_before: moved.index_tree_before.clone(),
            index_tree_after: moved.index_tree_after.clone(),
        },
    )
}

/// Append a record to the undo stack, clearing the redo stack (a new action
/// invalidates redo) and whatever belongs to another branch, and capping the
/// depth.
fn push_undo(repo: &mut Git2Repo, record: UndoRecord) -> Result<()> {
    let mut doc = load_doc(repo)?;
    // Naming the branch vouches for every entry, so one of unknown origin goes.
    if doc.undo_branch.is_none() || on_another_branch(repo, &doc) {
        doc.undo.clear();
    }
    doc.undo_branch = repo.current_branch_refname().ok();
    doc.undo.push(record);
    doc.redo.clear();
    while doc.undo.len() > MAX_UNDO_DEPTH {
        doc.undo.remove(0);
    }
    save(repo, &mut doc)
}

/// Whether the next undo leaves the working tree untouched, so the caller can
/// skip the auto-stash dance that would otherwise stash away (and reapply) the
/// very state it restores.
pub(super) fn pending_undo_skips_autostash(repo: &Git2Repo) -> Result<bool> {
    Ok(load_doc(repo)?
        .undo
        .last()
        .is_some_and(UndoRecord::skips_autostash))
}

/// Whether the next redo leaves the working tree untouched. See
/// [`pending_undo_skips_autostash`].
pub(super) fn pending_redo_skips_autostash(repo: &Git2Repo) -> Result<bool> {
    Ok(load_doc(repo)?
        .redo
        .last()
        .is_some_and(UndoRecord::skips_autostash))
}

/// Undo the most recent operation, moving its record to the redo stack. A
/// history-rewriting op restores its pre-operation tip; an index-only op restores
/// its pre-operation index tree; a commit soft-resets to its parent.
pub(super) fn apply_undo(repo: &mut Git2Repo) -> Result<UndoOutcome> {
    let mut doc = load_doc(repo)?;
    let Some(record) = doc.undo.last().cloned() else {
        return Ok(UndoOutcome::Empty);
    };
    if on_another_branch(repo, &doc) {
        clear_stacks(repo, &mut doc)?;
        return Ok(UndoOutcome::Stale);
    }

    match &record {
        UndoRecord::RefMove {
            tip_before,
            tip_after,
            label,
        } => {
            if !revert_ref(repo, &mut doc, tip_after, tip_before, "undo", label)? {
                return Ok(UndoOutcome::Stale);
            }
        }
        UndoRecord::IndexChange {
            head,
            index_tree_before,
            index_tree_after,
            ..
        } => {
            if !revert_index(repo, &mut doc, head, index_tree_after, index_tree_before)? {
                return Ok(UndoOutcome::Stale);
            }
        }
        UndoRecord::Commit {
            tip_before,
            tip_after,
            label,
        } => {
            if !revert_soft(repo, &mut doc, tip_after, tip_before, "undo", label)? {
                return Ok(UndoOutcome::Stale);
            }
        }
        UndoRecord::MixedReset {
            tip_before,
            tip_after,
            index_tree_before,
            index_tree_after,
            label,
        } => {
            if !revert_mixed(
                repo,
                &mut doc,
                MixedRevert {
                    expected_tip: tip_after,
                    expected_index: index_tree_after,
                    target_tip: tip_before,
                    target_index: index_tree_before,
                },
                "undo",
                label,
            )? {
                return Ok(UndoOutcome::Stale);
            }
        }
    }

    doc.undo.pop();
    doc.redo.push(record.clone());
    save(repo, &mut doc)?;
    Ok(UndoOutcome::Done {
        label: record.label().to_string(),
    })
}

/// Redo the most recently undone operation, moving its record back to the undo
/// stack: restore its post-operation tip, or its post-operation index tree.
pub(super) fn apply_redo(repo: &mut Git2Repo) -> Result<UndoOutcome> {
    let mut doc = load_doc(repo)?;
    let Some(record) = doc.redo.last().cloned() else {
        return Ok(UndoOutcome::Empty);
    };
    if on_another_branch(repo, &doc) {
        clear_stacks(repo, &mut doc)?;
        return Ok(UndoOutcome::Stale);
    }

    match &record {
        UndoRecord::RefMove {
            tip_before,
            tip_after,
            label,
        } => {
            if !revert_ref(repo, &mut doc, tip_before, tip_after, "redo", label)? {
                return Ok(UndoOutcome::Stale);
            }
        }
        UndoRecord::IndexChange {
            head,
            index_tree_before,
            index_tree_after,
            ..
        } => {
            if !revert_index(repo, &mut doc, head, index_tree_before, index_tree_after)? {
                return Ok(UndoOutcome::Stale);
            }
        }
        UndoRecord::Commit {
            tip_before,
            tip_after,
            label,
        } => {
            if !revert_soft(repo, &mut doc, tip_before, tip_after, "redo", label)? {
                return Ok(UndoOutcome::Stale);
            }
        }
        UndoRecord::MixedReset {
            tip_before,
            tip_after,
            index_tree_before,
            index_tree_after,
            label,
        } => {
            if !revert_mixed(
                repo,
                &mut doc,
                MixedRevert {
                    expected_tip: tip_before,
                    expected_index: index_tree_before,
                    target_tip: tip_after,
                    target_index: index_tree_after,
                },
                "redo",
                label,
            )? {
                return Ok(UndoOutcome::Stale);
            }
        }
    }

    doc.redo.pop();
    doc.undo.push(record.clone());
    save(repo, &mut doc)?;
    Ok(UndoOutcome::Done {
        label: record.label().to_string(),
    })
}

/// Move the branch ref from `expected` to `target` and check it out. Returns
/// `false` (after clearing the now-stale stacks) when HEAD has drifted from
/// `expected` — history was changed outside git-tailor.
fn revert_ref(
    repo: &mut Git2Repo,
    doc: &mut JournalDoc,
    expected: &Oid,
    target: &Oid,
    verb: &str,
    label: &str,
) -> Result<bool> {
    if &repo.head_oid()? != expected {
        clear_stacks(repo, doc)?;
        return Ok(false);
    }
    repo.check_no_dirty_state()?;
    restore_tip(repo, target, verb, label)?;
    Ok(true)
}

/// Restore `target` index tree, expecting the index to currently hold
/// `expected`. Returns `false` (after clearing the now-stale stacks) when the
/// ref has drifted from `head` or the index no longer matches `expected` — the
/// user staged something else outside this undo history.
fn revert_index(
    repo: &mut Git2Repo,
    doc: &mut JournalDoc,
    head: &Oid,
    expected: &Oid,
    target: &Oid,
) -> Result<bool> {
    if &repo.head_oid()? != head || &current_index_tree(repo)? != expected {
        clear_stacks(repo, doc)?;
        return Ok(false);
    }
    restore_index(repo, target)
}

/// Soft-move the branch ref from `expected` to `target` (`reset --soft`),
/// leaving the index and working tree untouched, so a committed change reappears
/// as staged on undo. Returns `false` (after clearing the now-stale stacks) when
/// HEAD has drifted from `expected`.
fn revert_soft(
    repo: &mut Git2Repo,
    doc: &mut JournalDoc,
    expected: &Oid,
    target: &Oid,
    verb: &str,
    label: &str,
) -> Result<bool> {
    if &repo.head_oid()? != expected {
        clear_stacks(repo, doc)?;
        return Ok(false);
    }
    repo.advance_branch_ref(
        git2::Oid::from(target),
        &format!("git-tailor: {verb} {}", label.to_lowercase()),
    )?;
    Ok(true)
}

/// Where a mixed reset is coming from and going to.
struct MixedRevert<'a> {
    expected_tip: &'a Oid,
    expected_index: &'a Oid,
    target_tip: &'a Oid,
    target_index: &'a Oid,
}

/// Move the branch ref *and* the index (`reset --mixed`), leaving the working
/// tree alone. Returns `false` (after clearing the now-stale stacks) when either
/// the ref or the index has drifted — as for an index-only record, a mismatch
/// means the user changed things outside this history, and forcing the recorded
/// state over it would discard their work.
fn revert_mixed(
    repo: &mut Git2Repo,
    doc: &mut JournalDoc,
    revert: MixedRevert<'_>,
    verb: &str,
    label: &str,
) -> Result<bool> {
    if &repo.head_oid()? != revert.expected_tip
        || &current_index_tree(repo)? != revert.expected_index
    {
        clear_stacks(repo, doc)?;
        return Ok(false);
    }
    repo.advance_branch_ref(
        git2::Oid::from(revert.target_tip),
        &format!("git-tailor: {verb} {}", label.to_lowercase()),
    )?;
    restore_index(repo, revert.target_index)?;
    Ok(true)
}

fn clear_stacks(repo: &mut Git2Repo, doc: &mut JournalDoc) -> Result<()> {
    doc.undo.clear();
    doc.redo.clear();
    save(repo, doc)
}

/// Point the current branch at `target` and check it out.
fn restore_tip(repo: &mut Git2Repo, target: &Oid, verb: &str, label: &str) -> Result<()> {
    // The working tree currently reflects the tip we're moving away from, so
    // capture it before advancing — checkout_head needs it to remove files the
    // restored tip no longer contains.
    let prev_tip = repo.head_oid()?;
    let oid = git2::Oid::from(target);
    repo.advance_and_checkout(
        oid,
        &prev_tip,
        &format!("git-tailor: {verb} {}", label.to_lowercase()),
    )
}

/// Tree OID of the on-disk index, without mutating it. Used to snapshot the
/// staged state and to validate it before an index undo/redo.
pub(super) fn current_index_tree(repo: &Git2Repo) -> Result<Oid> {
    let mut index = repo.inner.index().context("failed to open index")?;
    index.read(true).context("failed to refresh index")?;
    Ok(index
        .write_tree()
        .context("failed to snapshot index tree")?
        .into())
}

/// Reset the index to `target` tree, leaving the branch ref and working tree
/// untouched. Always returns `Ok(true)` so callers can treat it as the
/// non-stale arm of `revert_index`.
fn restore_index(repo: &mut Git2Repo, target: &Oid) -> Result<bool> {
    repo.set_index_tree(git2::Oid::from(target))?;
    Ok(true)
}

/// Read the journal and classify it for the startup recovery flow.
pub(super) fn read(repo: &mut Git2Repo) -> JournalStatus {
    let path = journal_path(repo);
    let bytes = match durable_file::read(&path) {
        Ok(Some(b)) => b,
        Ok(None) => return JournalStatus::None,
        Err(e) => return JournalStatus::Corrupt(format!("{e:#}")),
    };

    // Check the version before parsing the payload so a newer schema is rejected
    // cleanly rather than mis-parsed.
    let header: VersionHeader = match serde_json::from_slice(&bytes) {
        Ok(h) => h,
        Err(e) => return invalid_json(&path, &e),
    };
    if header.version > JOURNAL_VERSION {
        return JournalStatus::NewerVersion(header.version);
    }

    // Older versions: read the version-specific shape and upgrade. In both cases
    // an operation the new schema cannot represent means we must NOT rewrite the
    // file — leaving it as-is lets an older git-tailor still finish the
    // operation — and we surface it as UpgradeInterrupted. Otherwise the upgrade
    // is lossless and the file is rewritten to the current version.
    // See CHANGELOG.
    if header.version < JOURNAL_VERSION {
        // v1's in-progress record is the old flat ConflictState, which no later
        // schema can express.
        if header.version < 2 {
            let old: JournalDocV1 = match serde_json::from_slice(&bytes) {
                Ok(d) => d,
                Err(e) => return invalid_json(&path, &e),
            };
            if let Some(op) = old.interrupted_op_label() {
                return JournalStatus::UpgradeInterrupted { op };
            }
            let upgraded = migrate_v1(old);
            let _ = write_doc(repo, &upgraded);
            return classify(upgraded);
        }

        // v2 shares v3's shape, so it parses directly; only an in-flight fold
        // means something different between them.
        let old: JournalDoc = match serde_json::from_slice(&bytes) {
            Ok(d) => d,
            Err(e) => return invalid_json(&path, &e),
        };
        match migrate_v2(old) {
            Ok(upgraded) => {
                let _ = write_doc(repo, &upgraded);
                return classify(upgraded);
            }
            Err(status) => return status,
        }
    }

    // An earlier build of this version parked a fold's row in the auto-stash
    // slot, which this one would reapply as an auto-stash. Probed untyped
    // because the field telling them apart is gone; left untouched.
    if parked_in_the_autostash_slot(&bytes) {
        return JournalStatus::UpgradeInterrupted {
            op: "a working-tree squash".to_string(),
        };
    }

    let doc: JournalDoc = match serde_json::from_slice(&bytes) {
        Ok(d) => d,
        Err(e) => return invalid_json(&path, &e),
    };
    classify(doc)
}

/// A journal whose bytes will not parse. Names the file, because the user is
/// being told to go and deal with it.
fn invalid_json(path: &std::path::Path, e: &serde_json::Error) -> JournalStatus {
    JournalStatus::Corrupt(format!("invalid JSON in {}: {e}", path.display()))
}

fn classify(doc: JournalDoc) -> JournalStatus {
    match interrupted_record_in(doc) {
        Some(record) => JournalStatus::Recovered(Box::new(record)),
        None => JournalStatus::None,
    }
}

/// The v1 journal shape, read only to migrate forward. `in_progress` (the old
/// flat `ConflictState`) is captured untyped purely to detect an interrupted
/// operation and name it; `undo`/`redo`/`autostash` — unchanged in v2 — carry
/// over when there is nothing paused.
#[derive(Deserialize, Default)]
#[serde(default)]
struct JournalDocV1 {
    in_progress: Option<serde_json::Value>,
    undo: Vec<UndoRecord>,
    redo: Vec<UndoRecord>,
    autostash: Option<AutostashRecord>,
}

impl JournalDocV1 {
    /// The label of an operation left paused in this v1 journal, if any. The v1
    /// in-progress record (a flat `ConflictState`, also used as the Edit marker)
    /// carries `operation_label`; fall back to a generic name if it is absent.
    fn interrupted_op_label(&self) -> Option<String> {
        let record = self.in_progress.as_ref()?;
        if record.is_null() {
            return None;
        }
        Some(
            record
                .get("operation_label")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("an operation")
                .to_string(),
        )
    }
}

/// Upgrade a v2 document, or refuse when it describes a fold this build would
/// finish differently.
///
/// v2 left the row the fold did not target on disk and restored it from the
/// trees recorded in [`LiftedRow`]; v3 sets it aside in the stash. Resuming a v2
/// fold here would look for a stash that was never taken and reset the working
/// tree over the changes v2 deliberately left sitting in it. The file is left
/// untouched so the build that started the fold can still finish it.
///
/// A paused bulk autofixup cannot carry over either: v3 resumes from the plan the
/// batch recorded when it started, and a v2 record has none.
///
/// Everything else — undo, redo, a paused conflict that is neither, an
/// auto-stash — means the same in both versions and carries over unchanged.
fn migrate_v2(old: JournalDoc) -> std::result::Result<JournalDoc, JournalStatus> {
    if old.worktree_source.is_some() {
        return Err(JournalStatus::UpgradeInterrupted {
            op: "a working-tree squash".to_string(),
        });
    }
    if let Some(InProgress::Conflict(state)) = &old.in_progress
        && state.autofixup_context.is_some()
    {
        return Err(JournalStatus::UpgradeInterrupted {
            op: "a bulk autofixup".to_string(),
        });
    }
    Ok(JournalDoc {
        version: JOURNAL_VERSION,
        ..old
    })
}

/// Whether a document has a fold's row in the auto-stash slot, the way an
/// earlier build of this version wrote it.
///
/// Untyped on purpose: `fold_temp_oid` is gone from the current record, so the
/// only way to see it is in the raw JSON.
fn parked_in_the_autostash_slot(bytes: &[u8]) -> bool {
    let Ok(doc) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return false;
    };
    !doc["autostash"]["fold_temp_oid"].is_null()
}

/// Upgrade a v1 document to the current schema, dropping any in-progress record.
fn migrate_v1(old: JournalDocV1) -> JournalDoc {
    JournalDoc {
        version: JOURNAL_VERSION,
        in_progress: None,
        undo: old.undo,
        redo: old.redo,
        undo_branch: None,
        autostash: old.autostash,
        parked: None,
        worktree_source: None,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::worktree_id;

    #[test]
    fn worktree_names_differing_only_in_invalid_bytes_get_distinct_ids() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        // Both decode to "wt<U+FFFD>", so a lossy id cannot tell them apart —
        // and two working trees sharing a pin prefix unpin each other's work.
        let one = OsStr::from_bytes(&[b'w', b't', 0xFE]);
        let other = OsStr::from_bytes(&[b'w', b't', 0xFF]);

        assert_ne!(worktree_id(one), worktree_id(other));
    }
}
