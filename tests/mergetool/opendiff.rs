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

//! `opendiff` hands the files to FileMerge and exits while its window is open.

use crate::common;
use crate::common::prelude::*;
use git_tailor::mergetool;
use std::os::unix::fs::PermissionsExt;

/// Exits at once, and leaves a process behind that saves the file later.
const STAND_IN: &str = r#"#!/bin/sh
(sleep 1; cp "$1" "$2") &
"#;

#[test]
fn the_file_is_resolved_when_filemerge_saves_it_after_opendiff_exited() {
    let test = common::TestRepo::new();
    let state = test.make_drop_conflict();
    let bin = tempfile::tempdir().unwrap();
    let opendiff = bin.path().join("opendiff");
    std::fs::write(&opendiff, STAND_IN).unwrap();
    std::fs::set_permissions(&opendiff, std::fs::Permissions::from_mode(0o755)).unwrap();
    test.set_config("merge.tool", "opendiff");
    test.set_config(
        "mergetool.opendiff.cmd",
        &format!("'{}' $LOCAL $MERGED", opendiff.display()),
    );

    mergetool::run_mergetool(&mut test.git_repo(), &state.conflicting_files).unwrap();

    assert!(test.git_repo().read_conflicting_files().is_empty());
}
