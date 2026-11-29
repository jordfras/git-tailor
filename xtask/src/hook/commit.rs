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

use anyhow::bail;
use serde_json::Value;

use super::Verdict;
use crate::checks::{self, TestOutcome};
use crate::invocation::{self, CommitInvocation};
use crate::worktree::{self, Scope};

/// Runs before Claude's shell commands. A `git commit` that touches the build
/// must pass fmt and clippy. A `test:` commit is a TDD red step, so its tests
/// must fail; every other commit's tests must pass.
///
/// The checks see the working tree, not the staged snapshot: isolating the
/// index would mean stashing the user's unstaged work.
pub fn run(input: &Value) -> Verdict {
    let line = input["tool_input"]["command"].as_str().unwrap_or_default();
    match invocation::find_git_commit(line) {
        Some(commit) => Verdict::from_check(check(&commit)),
        None => Verdict::Allow,
    }
}

fn check(commit: &CommitInvocation) -> anyhow::Result<()> {
    let scope = if commit.stages_files {
        Scope::WorkingTree
    } else {
        Scope::Staged
    };
    if !worktree::changed_paths(scope)?
        .iter()
        .any(|path| worktree::affects_checks(path))
    {
        return Ok(());
    }

    let prefix = match commit.prefix {
        None if commit.amend => invocation::conventional_prefix(&worktree::head_subject()?),
        prefix => prefix,
    };
    let red_step = prefix == Some("test");

    checks::format_check()?;
    checks::clippy()?;
    match (checks::tests().outcome, red_step) {
        (TestOutcome::Passed, false) | (TestOutcome::Failed(_), true) => Ok(()),
        (TestOutcome::Passed, true) => bail!(
            "This is a test: commit, a TDD red step, but every test passes. \
             Its new test must fail before the fix lands."
        ),
        (TestOutcome::Failed(output), false) => bail!(
            "Tests fail. Only a test: commit, a TDD red step, may have failing tests:\n{output}"
        ),
        (TestOutcome::DidNotRun(output), _) => bail!("cargo nextest run did not run:\n{output}"),
    }
}
