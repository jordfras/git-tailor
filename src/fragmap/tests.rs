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

/// A commit whose oid is `oid`, with placeholder details.
fn make_commit_info(oid: &str) -> CommitInfo {
    let date = time::OffsetDateTime::from_unix_timestamp(123456789).unwrap();
    CommitInfo {
        oid: VirtualOid::Real(Oid::from(oid)),
        summary: format!("Commit {oid}"),
        summary_key: bstr::BString::from(format!("Commit {oid}")),
        author: Some("Test Author".to_string()),
        date: Some("123456789".to_string()),
        parent_oids: vec![],
        message: format!("Commit {oid}"),
        author_email: Some("test@example.com".to_string()),
        author_date: Some(date),
        committer: Some("Test Committer".to_string()),
        committer_email: Some("committer@example.com".to_string()),
        commit_date: Some(date),
    }
}

impl Hunk {
    /// A hunk without lines, from its header in git's notation: `-3,3 +3,4` is
    /// three lines from line 3 becoming four.
    fn from_header(header: &str) -> Self {
        let parse = |side: Option<&str>, sign: char| -> Option<(u32, u32)> {
            let (start, lines) = side?.strip_prefix(sign)?.split_once(',')?;
            Some((start.parse().ok()?, lines.parse().ok()?))
        };
        let mut sides = header.split(' ');
        let (Some((old_start, old_lines)), Some((new_start, new_lines)), None) = (
            parse(sides.next(), '-'),
            parse(sides.next(), '+'),
            sides.next(),
        ) else {
            panic!("not a hunk header: {header:?}");
        };
        Hunk {
            old_start,
            old_lines,
            new_start,
            new_lines,
            lines: vec![],
        }
    }
}

fn file_diff(
    old_path: Option<&Path>,
    new_path: Option<&Path>,
    status: crate::DeltaStatus,
    hunk: Hunk,
) -> FileDiff {
    FileDiff {
        old_path: old_path.map(Path::to_path_buf),
        new_path: new_path.map(Path::to_path_buf),
        status,
        is_binary: false,
        hunks: vec![hunk],
    }
}

impl FileDiff {
    fn and_hunk(mut self, hunk: Hunk) -> Self {
        self.hunks.push(hunk);
        self
    }
}

fn modified(path: impl AsRef<Path>, hunk: Hunk) -> FileDiff {
    let path = path.as_ref();
    file_diff(Some(path), Some(path), crate::DeltaStatus::Modified, hunk)
}

fn added(path: impl AsRef<Path>, hunk: Hunk) -> FileDiff {
    file_diff(None, Some(path.as_ref()), crate::DeltaStatus::Added, hunk)
}

fn deleted(path: impl AsRef<Path>, hunk: Hunk) -> FileDiff {
    file_diff(Some(path.as_ref()), None, crate::DeltaStatus::Deleted, hunk)
}

fn renamed(old_path: impl AsRef<Path>, new_path: impl AsRef<Path>, hunk: Hunk) -> FileDiff {
    file_diff(
        Some(old_path.as_ref()),
        Some(new_path.as_ref()),
        crate::DeltaStatus::Renamed,
        hunk,
    )
}

fn make_commit_diff(oid: &str, files: Vec<FileDiff>) -> CommitDiff {
    CommitDiff {
        commit: make_commit_info(oid),
        files,
    }
}
