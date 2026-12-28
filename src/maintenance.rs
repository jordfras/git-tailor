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

//! The commands that look after what git-tailor keeps for recovery, and run
//! instead of the TUI: `--clean-journal`, `--list-rescued` and
//! `--drop-rescued`.

use anyhow::Result;
use git_tailor::repo::{DiscardedOperation, RepoWrite, RestoreAdvice};

use crate::cli::Cli;
use crate::{open_repo, session_lock};

/// Wipe all git-tailor recovery state (`--clean-journal`) and report what was
/// removed on stdout.
///
/// Takes the session lock: discarding recovery state while another instance
/// is relying on it is exactly what the lock is for.
pub fn clean_journal(cli: &Cli) -> Result<()> {
    let mut git_repo = open_repo(cli)?;
    let _session = session_lock::acquire_or_exit(git_repo.git_dir())?;
    let summary = git_repo.clean_journal()?;
    let journal_note = if summary.journal_removed {
        " and the journal file"
    } else {
        ""
    };
    println!(
        "Cleaned git-tailor state: removed {} ref(s){journal_note}.",
        summary.refs_removed
    );
    if let Some(discarded) = &summary.discarded_operation {
        println!("{}", way_back(discarded));
    }
    // Ahead of the count below, which the kept trees are part of: this is what
    // says where they came from. Only when there are some: a journal whose
    // record could not be used but pinned nothing has cost the user nothing,
    // and saying so would contradict the `--clean-journal` instruction that
    // sent them here.
    if summary.trees_rescued.is_some_and(|trees| trees > 0) {
        println!(
            "What the journal recorded could not be used, so the refs it still \
             pinned stood in for it. `git stash list` holds anything it had set \
             aside."
        );
    }
    if summary.rescue_refs_kept > 0 {
        println!(
            "Kept {} rescued working tree(s) — uncommitted work git-tailor saved when \
             it had to discard a record. See them with `gt --list-rescued`.",
            summary.rescue_refs_kept
        );
    }
    Ok(())
}

/// How to undo what a discarded operation had done to its branch.
fn way_back(discarded: &DiscardedOperation) -> String {
    let DiscardedOperation {
        operation,
        branch,
        original_tip,
        restore_advice,
    } = discarded;
    match restore_advice {
        RestoreAdvice::ResetBranch => format!(
            "Discarded an interrupted {operation}, which left {branch} part-way rewritten: \
             commits may be missing from it. To go back to where it was, check out \
             {branch} and run this, which also discards uncommitted changes:\n    \
             git reset --hard {original_tip}"
        ),
        RestoreAdvice::CompareFirst => format!(
            "Discarded an interrupted {operation}. Commits may be missing from {branch}, \
             which may also have new ones since. Compare it with where it was before:\n    \
             git log {original_tip}"
        ),
        RestoreAdvice::RecreateBranch => format!(
            "Discarded an interrupted {operation} on {branch}, which has been deleted or \
             renamed. To have {branch} back as it was before:\n    \
             git branch {branch} {original_tip}"
        ),
    }
}

/// Show every rescued working tree (`--list-rescued`) and return.
///
/// No session lock: reading what was rescued changes nothing, and should not
/// be refused because a TUI happens to be open — least of all when the user
/// is trying to find out what a running git-tailor kept.
pub fn list_rescued(cli: &Cli) -> Result<()> {
    let git_repo = open_repo(cli)?;
    let rescued = git_repo.rescued_trees()?;
    if rescued.is_empty() {
        println!("No rescued working trees.");
        return Ok(());
    }
    println!(
        "{} rescued working tree(s). Each holds uncommitted work git-tailor kept \
         when it had to discard a record — this is the only copy.\n",
        rescued.len()
    );
    print_rescued(&rescued);
    println!("\nRemove them with `gt --drop-rescued`.");
    Ok(())
}

fn print_rescued(rescued: &[git_tailor::repo::RescuedTree]) {
    for rescue in rescued {
        // Two different failures, so never both lines: a tree whose contents
        // would not walk still has a tree to restore, where a ref that is not a
        // tree at all has nothing and no count to give.
        match (&rescue.tree, rescue.file_count) {
            (Some(tree), Some(n)) => {
                println!("  {}  {n} file(s)", rescue.refname);
                // `:/` rather than `.`, which git scopes to the current
                // directory — restoring part of the tree, with the ref gone.
                println!("    restore with: git checkout {tree} -- :/");
            }
            (Some(tree), None) => {
                println!("  {}  (contents unreadable)", rescue.refname);
                println!("    restore with: git checkout {tree} -- :/");
            }
            (None, _) => {
                println!("  {}", rescue.refname);
                println!("    does not resolve to a tree; nothing to restore");
            }
        }
    }
}

/// Remove every rescued working tree (`--drop-rescued`), listing each first.
///
/// No prompt — `--list-rescued` is the read-only way to look first. Listed
/// before anything goes, so the tree oids stay in the user's scrollback.
pub fn drop_rescued(cli: &Cli) -> Result<()> {
    let mut git_repo = open_repo(cli)?;
    let _session = session_lock::acquire_or_exit(git_repo.git_dir())?;
    let rescued = git_repo.rescued_trees()?;
    if rescued.is_empty() {
        println!("No rescued working trees.");
        return Ok(());
    }

    println!(
        "{} rescued working tree(s) to remove. Each holds uncommitted work \
         git-tailor kept when it had to discard a record — this is the only copy.\n",
        rescued.len()
    );
    print_rescued(&rescued);
    println!();

    let refnames: Vec<String> = rescued.iter().map(|t| t.refname.clone()).collect();
    let removed = git_repo.drop_rescued_trees(&refnames)?;
    println!("Removed {removed} ref(s).");
    Ok(())
}
