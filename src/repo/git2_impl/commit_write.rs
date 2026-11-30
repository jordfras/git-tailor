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

//! Writing commit objects: the identity a new commit is made as, and the
//! commit itself, with its message kept byte for byte.

use anyhow::{Context, Result};
use bstr::BStr;

use super::Git2Repo;

/// Which identity [`Git2Repo::identity_from_env`] resolves.
#[derive(Clone, Copy)]
enum Side {
    Author,
    Committer,
}

/// What [`Git2Repo::commit_preserving_message`] writes: everything in a commit
/// but its committer, which is always [`Git2Repo::committer`].
pub(super) struct NewCommit<'a> {
    pub author: &'a git2::Signature<'a>,
    pub message: &'a BStr,
    /// The `encoding` header, for a message that is not UTF-8.
    pub encoding: Option<&'a str>,
    pub tree: &'a git2::Tree<'a>,
    pub parents: &'a [&'a git2::Commit<'a>],
}

impl Git2Repo {
    // Not only a missing name: an unparseable `GIT_*_DATE` fails here too.
    const NO_IDENTITY: &str = "failed to build commit signature (check user.name / user.email \
                               and any GIT_AUTHOR_* / GIT_COMMITTER_* variables)";

    /// Whoever commits now: the configured user, dated now in the local time
    /// zone, with `GIT_COMMITTER_NAME`, `_EMAIL` and `_DATE` overriding them as
    /// they do for git. A rewritten commit gets this, as `git rebase` gives it,
    /// and keeps only its author.
    pub(super) fn committer(&self) -> Result<git2::Signature<'static>> {
        self.identity_from_env(Side::Committer)
    }

    /// The author of a commit made from scratch, as [`Self::committer`] is its
    /// committer, with `GIT_AUTHOR_*` in place of `GIT_COMMITTER_*`.
    pub(super) fn author(&self) -> Result<git2::Signature<'static>> {
        self.identity_from_env(Side::Author)
    }

    /// libgit2's `git_signature_default_from_env`, asked for `side` alone.
    ///
    /// Not git2's `committer_from_env` or `author_from_env`: each asks libgit2
    /// for both sides and keeps one, so the other leaks on every call and, when
    /// it cannot be resolved, fails a call that never needed it. A rewrite
    /// needs a committer only, as `git rebase` does.
    fn identity_from_env(&self, side: Side) -> Result<git2::Signature<'static>> {
        use git2::Binding;

        let mut signature = std::ptr::null_mut();
        let (author_out, committer_out) = match side {
            Side::Author => (&raw mut signature, std::ptr::null_mut()),
            Side::Committer => (std::ptr::null_mut(), &raw mut signature),
        };
        // SAFETY: the repository pointer is live for the call, and libgit2
        // leaves a NULL out-parameter alone.
        let code = unsafe {
            libgit2_sys::git_signature_default_from_env(author_out, committer_out, self.inner.raw())
        };
        if code < 0 {
            return Err(git2::Error::last_error(code)).context(Self::NO_IDENTITY);
        }
        // SAFETY: on success libgit2 hands over a signature the caller owns,
        // which `from_raw` frees on drop.
        Ok(unsafe { git2::Signature::from_raw(signature) })
    }

    /// Create a commit whose message is written **byte for byte**.
    ///
    /// git2 cannot: `Repository::commit` and `commit_create_buffer` both take
    /// `&str`, and `Commit::message` hands back an error rather than bytes when
    /// a message is not UTF-8. Reaching for `unwrap_or("")` at the call site
    /// turns "I cannot read this" into "it says nothing", and a rewrite then
    /// writes that back as the truth.
    ///
    /// So: let libgit2 build the object with an empty message — it knows how to
    /// format signatures, order parents and canonicalize the rest — then put the
    /// real bytes where the empty message was. The header block ends at the
    /// first blank line, which is also where `encoding` belongs if the original
    /// carried one. Nothing else is hand-serialized.
    ///
    /// Extra headers of the original, a `gpgsig` above all, are deliberately not
    /// carried over: the content is changing, so a signature over the old
    /// content would be a lie. `git rebase` drops them the same way.
    ///
    /// The committer is never taken from the original: see [`Self::committer`].
    pub(super) fn commit_preserving_message(&self, commit: NewCommit<'_>) -> Result<git2::Oid> {
        let NewCommit {
            author,
            message,
            encoding,
            tree,
            parents,
        } = commit;
        let buffer = self
            .inner
            .commit_create_buffer(author, &self.committer()?, "", tree, parents)
            .context("failed to build the commit object")?;

        // The header block runs up to the first blank line.
        let split = buffer
            .windows(2)
            .position(|pair| pair == b"\n\n")
            .map(|i| i + 1)
            .ok_or_else(|| anyhow::anyhow!("commit object has no header terminator"))?;

        let mut raw = Vec::with_capacity(buffer.len() + message.len() + 32);
        raw.extend_from_slice(&buffer[..split]);
        if let Some(encoding) = encoding {
            raw.extend_from_slice(format!("encoding {encoding}\n").as_bytes());
        }
        raw.extend_from_slice(b"\n");
        raw.extend_from_slice(message);

        self.inner
            .odb()
            .context("failed to open the object database")?
            .write(git2::ObjectType::Commit, &raw)
            .context("failed to write the commit object")
    }

    /// Tree of `commit`.
    pub(super) fn commit_tree_id(&self, commit: git2::Oid) -> Result<git2::Oid> {
        Ok(self
            .inner
            .find_commit(commit)
            .with_context(|| format!("failed to read commit {commit}"))?
            .tree_id())
    }

    /// The empty (no-entries) git tree — the three-way-merge base for building
    /// an orphan root (a commit with no parent to diff against).
    pub(super) fn empty_tree(&self) -> Result<git2::Tree<'_>> {
        let oid = self.inner.treebuilder(None)?.write()?;
        Ok(self.inner.find_tree(oid)?)
    }
}
