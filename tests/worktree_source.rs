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

//! Integration tests for turning a working-tree row into a temporary source
//! commit, the primitive behind squashing staged/unstaged changes into an
//! existing commit.

#[allow(dead_code)]
mod common;

#[path = "worktree_source/abort.rs"]
mod abort;
#[path = "worktree_source/folding.rs"]
mod folding;
#[path = "worktree_source/journal.rs"]
mod journal;
#[path = "worktree_source/refusals.rs"]
mod refusals;
#[path = "worktree_source/stash.rs"]
mod stash;

/// Paths touched by one of the synthetic working-tree rows.
fn row_paths(diff: Option<git_tailor::CommitDiff>) -> Vec<String> {
    diff.map(|d| {
        d.files
            .iter()
            .filter_map(|f| f.new_path.as_deref().or(f.old_path.as_deref()))
            .map(|p| p.display().to_string())
            .collect()
    })
    .unwrap_or_default()
}

/// The working-tree content of `path`.
fn workdir(test: &common::TestRepo, path: &str) -> String {
    std::fs::read_to_string(test.repo.workdir().unwrap().join(path)).unwrap()
}

fn stash_count(gitdir: &std::path::Path) -> usize {
    let mut repo = git2::Repository::open(gitdir).unwrap();
    let mut n = 0;
    repo.stash_foreach(|_, _, _| {
        n += 1;
        true
    })
    .unwrap();
    n
}

/// A repository with `a.txt` staged and `b.txt` modified but unstaged, on top
/// of a two-commit history.
fn mixed_state() -> common::TestRepo {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "a1\n", "first");
    test.commit_file("b.txt", "b1\n", "second");
    test.write_file("a.txt", "a2\n");
    test.stage_file("a.txt");
    test.write_file("b.txt", "b2\n");
    test
}
