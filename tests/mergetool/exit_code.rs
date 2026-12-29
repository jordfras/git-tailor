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

//! When a merge tool counts as having failed, and what happens to the other
//! files then.

use crate::common;
use crate::common::prelude::*;
use git_tailor::mergetool;

/// Resolves the file, then exits as a failure.
const RESOLVES_BUT_FAILS: &str = r#"sh -c 'cp "$1" "$2"; exit 1' sh $LOCAL $MERGED"#;

/// Run `cmd` as the configured tool `name` over the conflicts of `state`.
fn run_configured(
    test: &common::TestRepo,
    state: &git_tailor::repo::ConflictState,
    name: &str,
    cmd: &str,
) -> anyhow::Result<bool> {
    test.set_config("merge.tool", name);
    test.set_config(&format!("mergetool.{name}.cmd"), cmd);
    mergetool::run_mergetool(&mut test.git_repo(), &state.conflicting_files)
}

/// Git goes by whether the file changed, for a tool it does not know to report
/// success in its exit code.
#[test]
fn the_exit_code_of_an_untrusted_tool_does_not_matter_once_it_wrote_the_file() {
    for name in ["meld", "opendiff", "my-tool"] {
        let test = common::TestRepo::new();
        let state = test.make_drop_conflict();

        run_configured(&test, &state, name, RESOLVES_BUT_FAILS).unwrap();

        assert!(
            test.git_repo().read_conflicting_files().is_empty(),
            "{name}"
        );
    }
}

#[test]
fn an_untrusted_tool_that_fails_without_writing_the_file_is_reported() {
    let test = common::TestRepo::new();
    let state = test.make_drop_conflict();
    assert!(run_configured(&test, &state, "meld", "false").is_err());
}

#[test]
fn the_exit_code_of_a_trusted_tool_decides() {
    for name in ["kdiff3", "vimdiff", "nvimdiff3"] {
        let test = common::TestRepo::new();
        let state = test.make_drop_conflict();

        assert!(run_configured(&test, &state, name, RESOLVES_BUT_FAILS).is_err());

        assert_eq!(
            test.git_repo().read_conflicting_files(),
            state.conflicting_files,
            "{name}"
        );
    }
}

#[test]
fn trust_exit_code_overrides_what_is_known_about_the_tool() {
    for (name, trusted) in [("kdiff3", "no"), ("meld", "yes")] {
        let test = common::TestRepo::new();
        let state = test.make_drop_conflict();
        test.set_config(&format!("mergetool.{name}.trustExitCode"), trusted);

        let result = run_configured(&test, &state, name, RESOLVES_BUT_FAILS);

        assert_eq!(result.is_err(), trusted == "yes", "{name}: {result:?}");
    }
}

/// Or a file the user cannot resolve yet would keep them from the others.
#[test]
fn a_failure_on_one_file_does_not_keep_the_tool_from_the_next() {
    let test = common::TestRepo::new();
    let versions = |content| [("a.txt", content), ("b.txt", content)];
    test.commit_files(&versions("base\n"), "base");
    let dropped = Oid::from(test.commit_files(&versions("base\ndropped\n"), "dropped"));
    let head = Oid::from(test.commit_files(&versions("base\ndropped\nhead\n"), "head"));
    let state = expect_rebase_conflict!(test.git_repo().drop_commit(&dropped, &head).unwrap());
    let fails_on_a =
        r#"sh -c 'case "$2" in *a.txt) exit 1;; esac; cp "$1" "$2"' sh $LOCAL $MERGED"#;

    let error = run_configured(&test, &state, "kdiff3", fails_on_a).unwrap_err();

    let error = format!("{error:#}");
    assert!(
        error.contains("a.txt") && !error.contains("b.txt"),
        "{error}"
    );
    assert_eq!(
        test.git_repo().read_conflicting_files(),
        [std::path::PathBuf::from("a.txt")]
    );
}
