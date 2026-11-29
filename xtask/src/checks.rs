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

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, bail};

use crate::worktree::{self, Fingerprint};

const TAIL_LINES: usize = 60;

/// nextest's exit code when tests ran and some failed. Any other failure means
/// the run never got that far.
const NEXTEST_TESTS_FAILED: i32 = 100;

pub fn format() -> anyhow::Result<()> {
    require("cargo fmt failed", &["fmt", "--all"])
}

pub fn format_check() -> anyhow::Result<()> {
    require(
        "cargo fmt --check failed; run cargo fmt and commit again",
        &["fmt", "--all", "--", "--check"],
    )
}

pub fn clippy() -> anyhow::Result<()> {
    require(
        "cargo clippy failed",
        &[
            "clippy",
            "--quiet",
            "--workspace",
            "--all-targets",
            "--message-format=short",
            "--",
            "-D",
            "warnings",
        ],
    )
}

pub enum TestOutcome {
    Passed,
    /// The end of the run's output.
    Failed(String),
    DidNotRun(String),
}

pub struct TestRun {
    pub outcome: TestOutcome,
    /// The outcome was recorded earlier for the same working tree.
    pub reused: bool,
}

/// Runs the workspace tests, or reuses the outcome recorded for the same
/// working tree, so the Stop and commit hooks never run the suite twice for
/// one state.
pub fn tests() -> TestRun {
    let fingerprint = worktree::fingerprint().ok();
    if let Some(outcome) = fingerprint.and_then(recorded_outcome) {
        return TestRun {
            outcome,
            reused: true,
        };
    }
    let outcome = run_tests();
    if let Some(fingerprint) = fingerprint {
        // Losing the record only costs a rerun.
        let _ = record_outcome(fingerprint, &outcome);
    }
    TestRun {
        outcome,
        reused: false,
    }
}

fn run_tests() -> TestOutcome {
    let args = [
        "nextest",
        "run",
        "--cargo-quiet",
        "--workspace",
        "--no-fail-fast",
        "--status-level",
        "fail",
        "--final-status-level",
        "fail",
    ];
    match cargo(&args) {
        Ok((Some(0), _)) => TestOutcome::Passed,
        Ok((Some(NEXTEST_TESTS_FAILED), output)) => TestOutcome::Failed(output),
        Ok((_, output)) => TestOutcome::DidNotRun(output),
        Err(error) => TestOutcome::DidNotRun(format!("{error:#}")),
    }
}

fn record_file() -> PathBuf {
    let target = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| worktree::root().join("target"));
    target.join("xtask").join("test-outcome")
}

/// The first line holds the fingerprint and `passed` or `failed`; a failure's
/// output follows.
fn recorded_outcome(fingerprint: Fingerprint) -> Option<TestOutcome> {
    let record = fs::read_to_string(record_file()).ok()?;
    let (header, output) = record.split_once('\n').unwrap_or((&record, ""));
    let (recorded, result) = header.split_once(' ')?;
    if Fingerprint::parse(recorded)? != fingerprint {
        return None;
    }
    match result {
        "passed" => Some(TestOutcome::Passed),
        "failed" => Some(TestOutcome::Failed(output.to_owned())),
        _ => None,
    }
}

fn record_outcome(fingerprint: Fingerprint, outcome: &TestOutcome) -> anyhow::Result<()> {
    let record = match outcome {
        TestOutcome::Passed => format!("{fingerprint} passed\n"),
        TestOutcome::Failed(output) => format!("{fingerprint} failed\n{output}"),
        // A run that could not start says nothing about this tree.
        TestOutcome::DidNotRun(_) => return Ok(()),
    };
    let file = record_file();
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(file, record)?;
    Ok(())
}

fn require(summary: &str, args: &[&str]) -> anyhow::Result<()> {
    match cargo(args)? {
        (Some(0), _) => Ok(()),
        (_, output) => bail!("{summary}:\n{output}"),
    }
}

/// Runs cargo in the workspace root, returning its exit code and the end of
/// its combined output.
fn cargo(args: &[&str]) -> anyhow::Result<(Option<i32>, String)> {
    // `cargo xtask` sets CARGO to the cargo it was started with, which keeps
    // a rustup toolchain override in effect.
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .args(args)
        .current_dir(worktree::root())
        .env("CARGO_TERM_COLOR", "never")
        .output()
        .with_context(|| format!("running cargo {}", args.join(" ")))?;
    let text = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    Ok((output.status.code(), tail(&text)))
}

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n")
}
