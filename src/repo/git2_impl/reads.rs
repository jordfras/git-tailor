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

//! Read-only repository queries: HEAD/reference resolution, commit listing,
//! diff extraction (committed, staged, unstaged), index/config inspection.

use anyhow::{Context, Result};
use bstr::BString;

use std::path::PathBuf;

use super::{Git2Repo, conflict, interrupted_operation, journal, split_op};
use crate::fragmap::FragMapProgress;
use crate::repo::{CommitRange, RepoRead};

const ORIGIN_HEAD_REF: &str = "refs/remotes/origin/HEAD";
use crate::{CommitDiff, CommitInfo, DiffLine, DiffLineKind, FileDiff, Hunk, Oid, VirtualOid};

impl RepoRead for Git2Repo {
    fn head_oid(&self) -> Result<Oid> {
        Ok(Oid::from(
            self.inner
                .head()
                .context("Failed to get HEAD")?
                .target()
                .context("HEAD is not a direct reference")?,
        ))
    }

    fn head_branch(&self) -> Result<String> {
        self.current_branch_refname()
    }

    fn find_reference_point(&self, commit_ish: &str) -> Result<Oid> {
        let target_object = self
            .inner
            .revparse_single(commit_ish)
            .context(format!("Failed to resolve '{}'", commit_ish))?;
        let target_oid = target_object.id();

        let head = self.inner.head().context("Failed to get HEAD")?;
        let head_oid = head.target().context("HEAD is not a direct reference")?;

        let reference_oid = self
            .inner
            .merge_base(head_oid, target_oid)
            .context("Failed to find merge base")?;

        Ok(Oid::from(reference_oid))
    }

    fn list_commits(&self, from_oid: &Oid, to_oid: &Oid) -> Result<Vec<CommitInfo>> {
        list_oids(self, from_oid, to_oid)?
            .iter()
            .map(|oid| commit_info_from(&self.inner.find_commit(git2::Oid::from(oid))?))
            .collect()
    }

    fn commit_message_bytes(&self, commit_oid: &Oid) -> Result<BString> {
        Ok(self
            .inner
            .find_commit(git2::Oid::from(commit_oid))
            .context("failed to read the commit")?
            .message_bytes()
            .into())
    }

    fn commit_diff(&self, oid: &Oid, context_lines: u32) -> Result<CommitDiff> {
        let (commit, new_tree, parent_tree) = commit_trees(self, oid)?;

        let mut opts = git2::DiffOptions::new();
        opts.context_lines(context_lines);
        let diff = diff_trees(self, parent_tree.as_ref(), &new_tree, &mut opts)?;

        extract_commit_diff(&diff, &commit)
    }

    fn commit_diff_for_fragmap(&self, oid: &Oid) -> Result<CommitDiff> {
        let (commit, new_tree, parent_tree) = commit_trees(self, oid)?;

        let mut opts = fragmap_diff_opts();
        let diff = diff_trees(self, parent_tree.as_ref(), &new_tree, &mut opts)?;

        extract_commit_diff(&diff, &commit)
    }

    /// Staged changes (index vs HEAD) with `context_lines` of context, for the
    /// detail view.
    fn staged_diff(&self, context_lines: u32) -> Result<Option<CommitDiff>> {
        let mut opts = git2::DiffOptions::new();
        opts.context_lines(context_lines);
        let diff = diff_head_to_index(self, &mut opts)?;
        build_synthetic_diff(&diff, VirtualOid::Staged, "(staged changes)")
    }

    /// Staged changes with 0-context tight spans, for the fragmap matrix.
    fn staged_diff_for_fragmap(&self) -> Result<Option<CommitDiff>> {
        let diff = diff_head_to_index(self, &mut fragmap_diff_opts())?;
        build_synthetic_diff(&diff, VirtualOid::Staged, "(staged changes)")
    }

    /// Unstaged changes (workdir vs index) with `context_lines` of context, for the
    /// detail view.
    fn unstaged_diff(&self, context_lines: u32) -> Result<Option<CommitDiff>> {
        let mut opts = git2::DiffOptions::new();
        opts.context_lines(context_lines);
        let diff = self.inner.diff_index_to_workdir(None, Some(&mut opts))?;
        build_synthetic_diff(&diff, VirtualOid::Unstaged, "(unstaged changes)")
    }

    /// Unstaged changes with 0-context tight spans, for the fragmap matrix.
    fn unstaged_diff_for_fragmap(&self) -> Result<Option<CommitDiff>> {
        let mut opts = fragmap_diff_opts();
        let diff = self.inner.diff_index_to_workdir(None, Some(&mut opts))?;
        build_synthetic_diff(&diff, VirtualOid::Unstaged, "(unstaged changes)")
    }

    fn get_config_string(&self, key: &str) -> Result<Option<String>> {
        let config = self.inner.config()?;
        match config.get_string(key) {
            Ok(value) => Ok(Some(value)),
            Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(None),
            Err(err) => Err(err.into()),
        }
    }

    fn get_config_bool(&self, key: &str) -> Result<Option<bool>> {
        match self.inner.config()?.get_bool(key) {
            Ok(value) => Ok(Some(value)),
            Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(None),
            Err(err) => Err(err.into()),
        }
    }

    fn workdir(&self) -> Option<std::path::PathBuf> {
        self.inner.workdir().map(|p| p.to_path_buf())
    }

    fn is_worktree_dirty(&self) -> Result<bool> {
        // Calls the inherent `Git2Repo::is_worktree_dirty` (inherent methods
        // take resolution priority over trait methods), not itself.
        Git2Repo::is_worktree_dirty(self)
    }

    fn read_index_stage(&self, path: &std::path::Path, stage: i32) -> Result<Option<Vec<u8>>> {
        let mut index = self.inner.index().context("failed to read index")?;
        index
            .read(true)
            .context("failed to refresh index from disk")?;
        let Some(entry) = index.get_path(path, stage) else {
            return Ok(None);
        };
        let blob = self
            .inner
            .find_blob(entry.id)
            .context("failed to find blob for index stage")?;
        Ok(Some(blob.content().to_vec()))
    }

    fn read_conflicting_files(&self) -> Vec<PathBuf> {
        conflict::read_conflicting_files(self)
    }

    fn undecided_conflicts(&self) -> Result<Vec<crate::repo::UndecidedConflict>> {
        conflict::undecided_conflicts(self)
    }

    fn root_commit_oid(&self) -> Result<Oid> {
        let mut revwalk = self.inner.revwalk()?;
        revwalk.push_head()?;
        for oid_result in revwalk {
            let oid = oid_result?;
            let commit = self.inner.find_commit(oid)?;
            if commit.parent_count() == 0 {
                return Ok(Oid::from(oid));
            }
        }
        anyhow::bail!("No root commit found reachable from HEAD")
    }

    fn default_branch(&self) -> Result<Option<String>> {
        let reference = match self.inner.find_reference(ORIGIN_HEAD_REF) {
            Ok(reference) => reference,
            Err(err) if err.code() == git2::ErrorCode::NotFound => return Ok(None),
            Err(err) => return Err(err.into()),
        };
        let target = reference.symbolic_target()?;
        Ok(target.and_then(|value| value.strip_prefix("refs/remotes/").map(str::to_string)))
    }

    fn has_reference(&self, full_name: &str) -> Result<bool> {
        // A symbolic ref whose target is gone is found but names nothing.
        match self
            .inner
            .find_reference(full_name)
            .and_then(|reference| reference.resolve())
        {
            Ok(_) => Ok(true),
            Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(false),
            Err(err) => Err(err.into()),
        }
    }

    fn commit_walker<'a>(
        &'a self,
        from_oid: &Oid,
        to_oid: &Oid,
    ) -> Result<Box<dyn Iterator<Item = Result<CommitInfo>> + 'a>> {
        let (revwalk, to_commit_oid) = revwalk_between(self, from_oid, to_oid)?;

        Ok(Box::new(CommitWalkerIter {
            repo: &self.inner,
            revwalk,
            to_commit_oid,
            done: false,
        }))
    }

    fn count_split_per_file(&self, commit_oid: &Oid) -> Result<usize> {
        split_op::count_split_per_file(self, commit_oid)
    }

    fn count_split_per_hunk(&self, commit_oid: &Oid) -> Result<usize> {
        split_op::count_split_per_hunk(self, commit_oid)
    }

    fn count_split_per_hunk_group(
        &self,
        commit_oid: &Oid,
        range: CommitRange<'_>,
        progress: &mut dyn FnMut(FragMapProgress) -> bool,
    ) -> Result<usize> {
        split_op::count_split_per_hunk_group(self, commit_oid, range, progress)
    }

    fn pending_undo_skips_autostash(&self) -> Result<bool> {
        journal::pending_undo_skips_autostash(self)
    }

    fn pending_redo_skips_autostash(&self) -> Result<bool> {
        journal::pending_redo_skips_autostash(self)
    }

    fn has_journal_entries(&self) -> Result<bool> {
        journal::has_entries(self)
    }

    fn interrupted_operation(&self) -> Result<Option<crate::repo::InterruptedOperation>> {
        interrupted_operation::find_interrupted_operation(self)
    }
}

/// Resolve our hex-string `Oid` to the `git2::Oid` of the object it names.
fn resolve_oid(repo: &Git2Repo, oid: &Oid) -> Result<git2::Oid> {
    Ok(repo
        .inner
        .revparse_single(oid.long())
        .context(format!("Failed to resolve '{}'", oid))?
        .id())
}

/// A revwalk pushed from `from_oid`, plus the resolved `to_oid` that callers
/// stop at once they reach it.
fn revwalk_between<'a>(
    repo: &'a Git2Repo,
    from_oid: &Oid,
    to_oid: &Oid,
) -> Result<(git2::Revwalk<'a>, git2::Oid)> {
    let from_commit_oid = resolve_oid(repo, from_oid)?;
    let to_commit_oid = resolve_oid(repo, to_oid)?;

    let mut revwalk = repo.inner.revwalk()?;
    revwalk.push(from_commit_oid)?;

    Ok((revwalk, to_commit_oid))
}

struct CommitWalkerIter<'a> {
    repo: &'a git2::Repository,
    revwalk: git2::Revwalk<'a>,
    to_commit_oid: git2::Oid,
    done: bool,
}

impl<'a> Iterator for CommitWalkerIter<'a> {
    type Item = Result<CommitInfo>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let oid = match self.revwalk.next() {
            None => return None,
            Some(Err(e)) => return Some(Err(anyhow::Error::from(e))),
            Some(Ok(oid)) => oid,
        };
        if oid == self.to_commit_oid {
            self.done = true;
        }
        Some(match self.repo.find_commit(oid) {
            Ok(commit) => commit_info_from(&commit),
            Err(err) => Err(anyhow::Error::from(err)),
        })
    }
}

/// The commits [`list_commits`] lists, by OID alone: from `from_oid` back to
/// `to_oid` inclusive, oldest first.
pub(super) fn list_oids(repo: &Git2Repo, from_oid: &Oid, to_oid: &Oid) -> Result<Vec<Oid>> {
    let (revwalk, to_commit_oid) = revwalk_between(repo, from_oid, to_oid)?;

    let mut oids = Vec::new();
    for oid_result in revwalk {
        let oid = oid_result?;
        oids.push(Oid::from(oid));
        if oid == to_commit_oid {
            break;
        }
    }

    oids.reverse();
    Ok(oids)
}

/// The commit `oid` names, its tree, and its first parent's tree — `None` for a
/// root commit, which diffs against nothing. The base of every commit diff.
fn commit_trees<'a>(
    repo: &'a Git2Repo,
    oid: &Oid,
) -> Result<(git2::Commit<'a>, git2::Tree<'a>, Option<git2::Tree<'a>>)> {
    let commit = repo
        .inner
        .revparse_single(oid.long())
        .context(format!("Failed to resolve '{}'", oid))?
        .peel_to_commit()
        .context("Resolved object is not a commit")?;

    let new_tree = commit.tree().context("Failed to get commit tree")?;
    let parent_tree = if commit.parent_count() > 0 {
        Some(commit.parent(0)?.tree()?)
    } else {
        None
    };

    Ok((commit, new_tree, parent_tree))
}

/// A commit's diff from `old` to `new`, renames paired. The detail view, the
/// fragmap and the split all read a commit through here: the split picks
/// changes by the positions the other two give them.
pub(super) fn diff_trees<'r>(
    repo: &'r Git2Repo,
    old: Option<&git2::Tree<'_>>,
    new: &git2::Tree<'_>,
    opts: &mut git2::DiffOptions,
) -> Result<git2::Diff<'r>> {
    let mut diff = repo.inner.diff_tree_to_tree(old, Some(new), Some(opts))?;
    pair_deletions_with_additions(&mut diff)?;
    Ok(diff)
}

/// Join each deleted file in `diff` with the added file it resembles into one
/// rename. Nothing else is detected, whatever git's `diff.renames` says: with
/// `copies` a new file would be shown as a copy of the file it resembles
/// rather than whole, and what git-tailor shows and splits must not depend on
/// a personal setting. The unstaged row leaves untracked files out, so it has
/// no addition to pair.
fn pair_deletions_with_additions(diff: &mut git2::Diff<'_>) -> Result<()> {
    let mut opts = git2::DiffFindOptions::new();
    opts.renames(true);
    diff.find_similar(Some(&mut opts))?;
    Ok(())
}

/// HEAD's tree, or `None` on an unborn branch (no commits yet).
fn head_tree(repo: &Git2Repo) -> Result<Option<git2::Tree<'_>>> {
    match repo.inner.head() {
        Ok(head) => Ok(Some(head.peel_to_tree()?)),
        Err(err)
            if matches!(
                err.code(),
                git2::ErrorCode::NotFound | git2::ErrorCode::UnbornBranch
            ) =>
        {
            Ok(None)
        }
        Err(err) => Err(err.into()),
    }
}

/// Tight-span diff options (no surrounding context, no inter-hunk merging) used
/// when extracting fragmap spans.
fn fragmap_diff_opts() -> git2::DiffOptions {
    let mut opts = git2::DiffOptions::new();
    opts.context_lines(0);
    opts.interhunk_lines(0);
    opts
}

/// Wrap a git2 diff into a synthetic `CommitDiff`, or `None` when it is empty.
fn build_synthetic_diff(
    diff: &git2::Diff,
    oid: VirtualOid,
    summary: &str,
) -> Result<Option<CommitDiff>> {
    let files = extract_files_from_diff(diff)?;
    // Emptiness is "no deltas", not "no hunks": an empty file, a binary file or
    // a mode-only change is a real delta that carries no hunks, and the row must
    // still appear for it.
    if files.is_empty() {
        return Ok(None);
    }
    Ok(Some(CommitDiff {
        commit: synthetic_commit_info(oid, summary),
        files,
    }))
}

/// The staged changes, renames paired as `diff_trees` pairs them, so the row
/// reads as the commit made from it will.
fn diff_head_to_index<'r>(
    repo: &'r Git2Repo,
    opts: &mut git2::DiffOptions,
) -> Result<git2::Diff<'r>> {
    let head = head_tree(repo)?;
    let mut diff = repo
        .inner
        .diff_tree_to_index(head.as_ref(), None, Some(opts))?;
    pair_deletions_with_additions(&mut diff)?;
    Ok(diff)
}

/// List local and remote-tracking branch names plus tag names, for shell
/// completion of the base argument. Names are returned as written by git
/// (e.g. `main`, `origin/main`, `v1.0.0`).
pub(super) fn list_ref_names(repo: &Git2Repo) -> Result<Vec<String>> {
    let mut names = Vec::new();

    for branch in repo.inner.branches(None)? {
        let (branch, _kind) = branch?;
        if let Some(name) = branch.name()? {
            names.push(name.to_string());
        }
    }

    let tags = repo.inner.tag_names(None)?;
    for tag in tags.iter() {
        if let Some(name) = tag? {
            names.push(name.to_string());
        }
    }

    Ok(names)
}

/// Build the display-side view of a commit.
///
/// Every string here is decoded lossily rather than with `?`. git stores
/// messages, names and emails as bytes, and a commit that predates everyone
/// agreeing on UTF-8 is still a commit the user has to be able to see: failing
/// the read means git-tailor refuses to open the repository at all.
///
/// Lossy is safe *because* it is display-only. Nothing here is ever written
/// back — a rewrite takes the original bytes straight from the commit through
/// [`Git2Repo::commit_preserving_message`], so the replacement characters a
/// reader sees never reach an object.
pub(super) fn commit_info_from(commit: &git2::Commit) -> Result<CommitInfo> {
    let author_time = commit.author().when();
    let commit_time = commit.time();
    let author = commit.author();
    let committer = commit.committer();
    let lossy = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let encoding = commit.message_encoding().ok().flatten();
    let summary = as_git_reads(commit.summary_bytes().unwrap_or_default(), encoding);

    Ok(CommitInfo {
        oid: VirtualOid::Real(Oid::from(commit.id())),
        summary: lossy(&summary),
        summary_key: summary,
        author: Some(lossy(author.name_bytes())),
        date: Some(commit.time().seconds().to_string()),
        parent_oids: commit.parent_ids().map(Oid::from).collect(),
        message: lossy(&as_git_reads(commit.message_bytes(), encoding)),
        author_email: Some(lossy(author.email_bytes())),
        author_date: Some(git_time_to_offset_datetime(author_time)),
        committer: Some(lossy(committer.name_bytes())),
        committer_email: Some(lossy(committer.email_bytes())),
        commit_date: Some(git_time_to_offset_datetime(commit_time)),
    })
}

/// Message text as git reads it — for `git log`, and for matching subjects in
/// `git rebase --autosquash`: decoded to UTF-8 through the commit's `encoding`
/// header, and left as stored where there is no header or it cannot be honored.
fn as_git_reads(text: &[u8], encoding: Option<&str>) -> BString {
    encoding
        .and_then(|label| encoding_rs::Encoding::for_label(label.as_bytes()))
        .filter(|&encoding| encoding != encoding_rs::UTF_8)
        .and_then(|encoding| {
            let (decoded, had_errors) = encoding.decode_without_bom_handling(text);
            (!had_errors).then(|| BString::from(decoded.into_owned()))
        })
        .unwrap_or_else(|| BString::from(text))
}

pub(super) fn synthetic_commit_info(oid: VirtualOid, summary: &str) -> CommitInfo {
    CommitInfo {
        oid,
        summary: summary.to_string(),
        summary_key: BString::from(summary),
        author: None,
        date: None,
        parent_oids: vec![],
        message: summary.to_string(),
        author_email: None,
        author_date: None,
        committer: None,
        committer_email: None,
        commit_date: None,
    }
}

fn extract_commit_diff(diff: &git2::Diff, commit: &git2::Commit) -> Result<CommitDiff> {
    Ok(CommitDiff {
        commit: commit_info_from(commit)?,
        files: extract_files_from_diff(diff)?,
    })
}

pub(super) fn delta_status(status: git2::Delta) -> crate::DeltaStatus {
    match status {
        git2::Delta::Unmodified => crate::DeltaStatus::Unmodified,
        git2::Delta::Added => crate::DeltaStatus::Added,
        git2::Delta::Deleted => crate::DeltaStatus::Deleted,
        git2::Delta::Modified => crate::DeltaStatus::Modified,
        git2::Delta::Renamed => crate::DeltaStatus::Renamed,
        git2::Delta::Copied => crate::DeltaStatus::Copied,
        git2::Delta::Ignored => crate::DeltaStatus::Ignored,
        git2::Delta::Untracked => crate::DeltaStatus::Untracked,
        git2::Delta::Typechange => crate::DeltaStatus::Typechange,
        git2::Delta::Unreadable => crate::DeltaStatus::Unreadable,
        git2::Delta::Conflicted => crate::DeltaStatus::Conflicted,
    }
}

fn extract_files_from_diff(diff: &git2::Diff) -> Result<Vec<FileDiff>> {
    let mut files: Vec<FileDiff> = Vec::new();

    for delta_idx in 0..diff.deltas().len() {
        let delta = diff.get_delta(delta_idx).expect("delta index in range");

        let old_path = delta.old_file().path().map(std::path::Path::to_path_buf);
        let new_path = delta.new_file().path().map(std::path::Path::to_path_buf);

        let status = delta_status(delta.status());

        let patch = git2::Patch::from_diff(diff, delta_idx)?
            .context("Failed to extract patch from diff")?;

        // Taken from the patch, not the diff: libgit2 only sets the binary flag
        // once the patch has loaded the file contents.
        let is_binary = patch.delta().flags().is_binary();

        let mut hunks = Vec::new();
        for hunk_idx in 0..patch.num_hunks() {
            let (hunk_header, _num_lines) = patch.hunk(hunk_idx)?;

            let mut lines = Vec::new();
            for line_idx in 0..patch.num_lines_in_hunk(hunk_idx)? {
                let line = patch.line_in_hunk(hunk_idx, line_idx)?;
                let kind = match line.origin() {
                    '+' => DiffLineKind::Addition,
                    '-' => DiffLineKind::Deletion,
                    _ => DiffLineKind::Context,
                };
                let content = String::from_utf8_lossy(line.content()).to_string();
                lines.push(DiffLine { kind, content });
            }

            hunks.push(Hunk {
                old_start: hunk_header.old_start(),
                old_lines: hunk_header.old_lines(),
                new_start: hunk_header.new_start(),
                new_lines: hunk_header.new_lines(),
                lines,
            });
        }

        files.push(FileDiff {
            old_path,
            new_path,
            status,
            is_binary,
            hunks,
        });
    }

    Ok(files)
}

fn git_time_to_offset_datetime(git_time: git2::Time) -> time::OffsetDateTime {
    let offset_seconds = git_time.offset_minutes() * 60;
    let utc_offset =
        time::UtcOffset::from_whole_seconds(offset_seconds).unwrap_or(time::UtcOffset::UTC);

    time::OffsetDateTime::from_unix_timestamp(git_time.seconds())
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH)
        .to_offset(utc_offset)
}

#[cfg(test)]
mod tests {
    use super::{as_git_reads, git_time_to_offset_datetime};

    #[test]
    fn latin1_reads_as_utf8() {
        assert_eq!(as_git_reads(b"Fix f\xf6r", Some("ISO-8859-1")), "Fix för");
    }

    #[test]
    fn text_without_a_header_reads_as_stored() {
        assert_eq!(as_git_reads(b"Fix f\xf6r", None), &b"Fix f\xf6r"[..]);
    }

    #[test]
    fn an_encoding_nobody_knows_leaves_the_text_as_stored() {
        assert_eq!(
            as_git_reads(b"Fix f\xf6r", Some("x-no-such-encoding")),
            &b"Fix f\xf6r"[..]
        );
    }

    #[test]
    fn utc_epoch_stays_at_zero() {
        let t = git2::Time::new(0, 0);
        let dt = git_time_to_offset_datetime(t);
        assert_eq!(dt.unix_timestamp(), 0);
        assert_eq!(dt.offset(), time::UtcOffset::UTC);
    }

    #[test]
    fn positive_offset_applied_correctly() {
        // 60-minute (UTC+1) offset: same instant, but hour should read as 1.
        let t = git2::Time::new(0, 60);
        let dt = git_time_to_offset_datetime(t);
        assert_eq!(dt.unix_timestamp(), 0);
        let expected_offset = time::UtcOffset::from_whole_seconds(3600).unwrap();
        assert_eq!(dt.offset(), expected_offset);
        assert_eq!(dt.hour(), 1);
    }

    #[test]
    fn negative_offset_applied_correctly() {
        // −300-minute (UTC−5) offset: same instant, hour reads as 19 on previous day.
        let t = git2::Time::new(0, -300);
        let dt = git_time_to_offset_datetime(t);
        assert_eq!(dt.unix_timestamp(), 0);
        let expected_offset = time::UtcOffset::from_whole_seconds(-18000).unwrap();
        assert_eq!(dt.offset(), expected_offset);
        assert_eq!(dt.hour(), 19);
    }
}
