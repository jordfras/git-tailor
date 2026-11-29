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

//! Development tasks for git-tailor, run as `cargo xtask <task>`. Today that
//! is the Claude Code hooks configured in `.claude/settings.json`.

mod checks;
mod hook;
mod invocation;
mod shell;
mod worktree;

use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let verdict = match args.as_slice() {
        ["hook", "stop"] => hook::stop::run(),
        ["hook", "commit"] => hook::commit::run(&hook::read_input()),
        _ => {
            eprintln!("usage: cargo xtask hook <stop|commit>");
            return ExitCode::FAILURE;
        }
    };
    verdict.into_exit_code()
}
