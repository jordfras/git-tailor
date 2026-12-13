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

//! `gt`: picks the way this command line runs, and hands over to it.

mod cli;
mod completions;
mod dispatch;
mod external_tool;
mod loader;
mod maintenance;
#[cfg(test)]
mod mock_repo;
mod progress_screen;
mod recovery;
mod session_lock;
mod static_output;
mod terminal_guard;
mod tui;
mod update_check;

use anyhow::Result;
use clap::{CommandFactory, Parser};
use git_tailor::repo::Git2Repo;

use crate::cli::{Cli, RunMode};

fn main() -> Result<()> {
    // Dynamic shell completion: when invoked as a completion request (the
    // COMPLETE env var is set), compute candidates and exit. Must run before
    // anything writes to stdout or opens the repository. `bin("gt")` pins the
    // registration to the `gt` binary (the clap command is named "git-tailor").
    clap_complete::CompleteEnv::with_factory(Cli::command)
        .bin("gt")
        .complete();

    let cli = Cli::parse();
    // Completions and the update check work outside a git repository; every
    // other mode opens one.
    match cli.run_mode() {
        RunMode::Completions { shell, install } => completions::run(shell, install),
        // Unlike the background check, reports why a check failed.
        RunMode::CheckUpdate => update_check::run_once(),
        RunMode::CleanJournal => maintenance::clean_journal(&cli),
        RunMode::ListRescued => maintenance::list_rescued(&cli),
        RunMode::DropRescued => maintenance::drop_rescued(&cli),
        RunMode::Static => static_output::run(&cli),
        RunMode::Tui => tui::run(&cli),
    }
}

/// The repository around the current directory, set up as the flags ask.
fn open_repo(cli: &Cli) -> Result<Git2Repo> {
    if !cli.no_fsync {
        Git2Repo::enable_flushing_writes_to_disk()?;
    }
    let mut git_repo = Git2Repo::open(std::env::current_dir()?)?;
    git_repo.set_autostash(!cli.no_stash);
    Ok(git_repo)
}
