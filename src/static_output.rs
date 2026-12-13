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

//! `--static`: the fragmap printed to stdout instead of the TUI.

use anyhow::Result;
use git_tailor::CommitDiff;
use git_tailor::repo::RepoRead;

use crate::cli::Cli;
use crate::loader::load_initial_commits;
use crate::open_repo;

/// Render the fragmap to stdout in static (non-TUI) mode and return.
///
/// No session lock: printing a fragmap changes nothing, and should not be
/// refused because a TUI happens to be open.
pub fn run(cli: &Cli) -> Result<()> {
    let git_repo = open_repo(cli)?;
    let Some((commits, _reference_oid, _include_reference_oid)) =
        load_initial_commits(&git_repo, cli)?
    else {
        return Ok(());
    };
    let mut commit_diffs: Vec<CommitDiff> = commits
        .iter()
        .map(|c| {
            c.oid
                .as_oid()
                .map(|oid| git_repo.commit_diff_for_fragmap(oid))
                .transpose()
        })
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect();
    if commit_diffs.len() != commits.len() {
        anyhow::bail!("Failed to load diffs for all commits");
    }
    if let Some(d) = git_repo.staged_diff_for_fragmap()? {
        commit_diffs.push(d);
    }
    if let Some(d) = git_repo.unstaged_diff_for_fragmap()? {
        commit_diffs.push(d);
    }
    print!(
        "{}",
        git_tailor::static_views::fragmap::render(
            &commit_diffs,
            cli.full,
            !cli.no_color,
            cli.reverse,
            crossterm::terminal::size().ok().map(|(w, _)| w),
        )
    );
    Ok(())
}
