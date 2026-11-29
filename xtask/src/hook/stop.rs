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

use super::Verdict;
use crate::checks::{self, TestOutcome};
use crate::worktree::{self, Scope};

/// Runs when Claude ends a turn. With changes that affect the build, it
/// formats the code and refuses to stop until clippy is clean.
///
/// Failing tests block only when this stop ran them rather than reusing a
/// recorded result. A TDD red step then costs one explanation, and stopping
/// again with the tree unchanged goes through.
pub fn run() -> Verdict {
    Verdict::from_check(check())
}

fn check() -> anyhow::Result<()> {
    let changed = worktree::changed_paths(Scope::WorkingTree)?;
    if !changed.iter().any(|path| worktree::affects_checks(path)) {
        return Ok(());
    }
    checks::format()?;
    checks::clippy()?;

    let tests = checks::tests();
    match tests.outcome {
        TestOutcome::Passed => Ok(()),
        TestOutcome::Failed(_) if tests.reused => Ok(()),
        TestOutcome::Failed(output) => bail!(
            "Tests fail. If this is a TDD red step, name the new failing test \
             and stop again; otherwise fix them:\n{output}"
        ),
        TestOutcome::DidNotRun(output) => bail!("cargo nextest run did not run:\n{output}"),
    }
}
