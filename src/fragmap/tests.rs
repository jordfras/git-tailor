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

//! The fragmap's unit tests, one submodule per part of it. The fixtures they
//! share are built here.

use super::*;
use crate::{CommitDiff, CommitInfo, FileDiff, Hunk, Oid, VirtualOid};
use std::path::{Path, PathBuf};

mod assignment;
mod clustering;
mod lineage;
mod matrix;
pub(super) mod random;
mod spans;
mod squash;

fn make_commit_info() -> CommitInfo {
    CommitInfo {
        oid: VirtualOid::Real(Oid::from("abc123")),
        summary: "Test commit".to_string(),
        summary_key: "Test commit".into(),
        author: Some("Test Author".to_string()),
        date: Some("123456789".to_string()),
        parent_oids: vec![],
        message: "Test commit".to_string(),
        author_email: Some("test@example.com".to_string()),
        author_date: Some(time::OffsetDateTime::from_unix_timestamp(123456789).unwrap()),
        committer: Some("Test Committer".to_string()),
        committer_email: Some("committer@example.com".to_string()),
        commit_date: Some(time::OffsetDateTime::from_unix_timestamp(123456789).unwrap()),
    }
}

fn make_commit_info_with_oid(oid: &str) -> CommitInfo {
    CommitInfo {
        oid: VirtualOid::Real(Oid::from(oid)),
        summary: format!("Commit {}", oid),
        summary_key: bstr::BString::from(format!("Commit {}", oid)),
        author: Some("Test Author".to_string()),
        date: Some("123456789".to_string()),
        parent_oids: vec![],
        message: format!("Commit {}", oid),
        author_email: Some("test@example.com".to_string()),
        author_date: Some(time::OffsetDateTime::from_unix_timestamp(123456789).unwrap()),
        committer: Some("Test Committer".to_string()),
        committer_email: Some("committer@example.com".to_string()),
        commit_date: Some(time::OffsetDateTime::from_unix_timestamp(123456789).unwrap()),
    }
}

fn make_file_diff(
    old_path: Option<&str>,
    new_path: Option<&str>,
    old_start: u32,
    old_lines: u32,
    new_start: u32,
    new_lines: u32,
) -> FileDiff {
    FileDiff {
        old_path: old_path.map(PathBuf::from),
        new_path: new_path.map(PathBuf::from),
        // Derived, not hardcoded: `determine_touch_kind` reads the status, so a
        // fixture that says `Modified` for every shape cannot exercise it. (A
        // real libgit2 add sets both paths *and* `Added`; what matters here is
        // that the two agree.)
        status: match (old_path, new_path) {
            (None, Some(_)) => crate::DeltaStatus::Added,
            (Some(_), None) => crate::DeltaStatus::Deleted,
            _ => crate::DeltaStatus::Modified,
        },
        is_binary: false,
        hunks: vec![Hunk {
            old_start,
            old_lines,
            new_start,
            new_lines,
            lines: vec![],
        }],
    }
}

fn make_commit_diff(oid: &str, files: Vec<FileDiff>) -> CommitDiff {
    CommitDiff {
        commit: make_commit_info_with_oid(oid),
        files,
    }
}
