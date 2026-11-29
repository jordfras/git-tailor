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

use std::fmt;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::process::Command;

use anyhow::{Context, bail};

pub fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask sits inside the workspace")
}

pub enum Scope {
    Staged,
    /// Tracked changes and untracked files.
    WorkingTree,
}

/// Paths that differ from HEAD in `scope`.
pub fn changed_paths(scope: Scope) -> anyhow::Result<Vec<String>> {
    match scope {
        Scope::Staged => git_paths(&["diff", "--cached", "--name-only", "-z"]),
        Scope::WorkingTree => {
            let mut paths = git_paths(&["diff", "HEAD", "--name-only", "-z"])?;
            paths.extend(git_paths(&[
                "ls-files",
                "--others",
                "--exclude-standard",
                "-z",
            ])?);
            Ok(paths)
        }
    }
}

/// Whether a change to `path` can change what fmt, clippy or the tests report.
pub fn affects_checks(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.ends_with(".rs")
        || name.ends_with(".snap")
        || matches!(name, "Cargo.toml" | "Cargo.lock" | "rustfmt.toml")
}

pub fn head_subject() -> anyhow::Result<String> {
    Ok(
        String::from_utf8_lossy(&git(&["log", "-1", "--format=%s"])?)
            .trim()
            .to_owned(),
    )
}

/// Identifies the content of every file git would see, so a test result can
/// be reused until something changes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Fingerprint(u64);

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

impl Fingerprint {
    pub fn parse(hex: &str) -> Option<Self> {
        u64::from_str_radix(hex, 16).ok().map(Fingerprint)
    }
}

pub fn fingerprint() -> anyhow::Result<Fingerprint> {
    let mut paths = git_paths(&[
        "ls-files",
        "--cached",
        "--others",
        "--exclude-standard",
        "-z",
    ])?;
    paths.sort();
    paths.dedup();
    let mut hasher = DefaultHasher::new();
    for path in paths {
        let file = root().join(&path);
        // A tracked file deleted from the working tree is simply absent.
        if file.is_file() {
            path.hash(&mut hasher);
            fs::read(&file)
                .with_context(|| format!("reading {path}"))?
                .hash(&mut hasher);
        }
    }
    Ok(Fingerprint(hasher.finish()))
}

fn git(args: &[&str]) -> anyhow::Result<Vec<u8>> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root())
        .output()
        .context("running git")?;
    if !output.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(output.stdout)
}

fn git_paths(args: &[&str]) -> anyhow::Result<Vec<String>> {
    Ok(git(args)?
        .split(|&byte| byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_sources_manifests_and_snapshots_affect_the_checks() {
        for path in [
            "src/main.rs",
            "Cargo.toml",
            "xtask/Cargo.toml",
            "Cargo.lock",
            "rustfmt.toml",
            "tests/snapshots/tui__x.snap",
        ] {
            assert!(affects_checks(path), "{path}");
        }
    }

    #[test]
    fn documentation_does_not_affect_the_checks() {
        for path in [
            "TASKS.md",
            "CLAUDE.md",
            ".claude/settings.json",
            "doc/x.png",
        ] {
            assert!(!affects_checks(path), "{path}");
        }
    }

    #[test]
    fn a_fingerprint_survives_its_display() {
        let fingerprint = Fingerprint(0x00ab_cdef_0123_4567);
        assert_eq!(fingerprint.to_string(), "00abcdef01234567");
        assert!(Fingerprint::parse(&fingerprint.to_string()) == Some(fingerprint));
    }
}
