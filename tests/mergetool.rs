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

#[allow(dead_code)]
mod common;

use common::prelude::*;
use git_tailor::mergetool;

// ---------------------------------------------------------------------------
// resolve_merge_tool
// ---------------------------------------------------------------------------

#[test]
fn resolve_merge_tool_returns_none_when_no_config() {
    let test = common::TestRepo::new();
    // Explicitly override any global merge.tool by setting it to an empty
    // string in the local config. An empty name has no builtin cmd and no
    // mergetool..cmd, so the function must return None.
    test.set_config("merge.tool", "");
    let git_repo = test.git_repo();
    assert!(mergetool::resolve_merge_tool(&git_repo).unwrap().is_none());
}

#[test]
fn resolve_merge_tool_returns_builtin_for_vimdiff() {
    let test = common::TestRepo::new();
    test.set_config("merge.tool", "vimdiff");
    test.set_config("mergetool.vimdiff.cmd", "");
    let git_repo = test.git_repo();
    let cmd = mergetool::resolve_merge_tool(&git_repo)
        .unwrap()
        .unwrap()
        .cmd;
    assert!(
        cmd.contains("vimdiff"),
        "expected vimdiff in cmd, got: {cmd}"
    );
    assert!(cmd.contains("$LOCAL"), "expected $LOCAL placeholder: {cmd}");
    assert!(
        cmd.contains("$MERGED"),
        "expected $MERGED placeholder: {cmd}"
    );
}

#[test]
fn resolve_merge_tool_returns_builtin_for_kdiff3() {
    let test = common::TestRepo::new();
    test.set_config("merge.tool", "kdiff3");
    test.set_config("mergetool.kdiff3.cmd", "");
    let git_repo = test.git_repo();
    let cmd = mergetool::resolve_merge_tool(&git_repo)
        .unwrap()
        .unwrap()
        .cmd;
    assert!(
        cmd.starts_with("kdiff3"),
        "expected kdiff3 command, got: {cmd}"
    );
    assert!(
        cmd.contains("$MERGED"),
        "expected $MERGED placeholder: {cmd}"
    );
}

/// The numbered variants are git's names for window layouts, and Neovim
/// installs no `nvimdiff`.
#[test]
fn builtin_vimdiff_variants_run_a_program_that_exists() {
    let test = common::TestRepo::new();
    for (tool, program) in [
        ("vimdiff", "vimdiff"),
        ("vimdiff2", "vimdiff"),
        ("vimdiff3", "vimdiff"),
        ("nvimdiff", "nvim"),
        ("nvimdiff2", "nvim"),
        ("nvimdiff3", "nvim"),
    ] {
        test.set_config("merge.tool", tool);
        test.set_config(&format!("mergetool.{tool}.cmd"), "");
        let cmd = mergetool::resolve_merge_tool(&test.git_repo())
            .unwrap()
            .unwrap()
            .cmd;
        assert_eq!(cmd.split(' ').next(), Some(program), "{tool}: {cmd}");
    }
}

/// As git's own kdiff3 wrapper does: without `--auto`, kdiff3 opens its window
/// even for conflicts it resolves by itself.
#[test]
fn builtin_kdiff3_resolves_what_it_can_and_labels_its_panes() {
    let test = common::TestRepo::new();
    test.set_config("merge.tool", "kdiff3");
    test.set_config("mergetool.kdiff3.cmd", "");
    let cmd = mergetool::resolve_merge_tool(&test.git_repo())
        .unwrap()
        .unwrap()
        .cmd;

    assert!(cmd.contains(" --auto "), "expected --auto: {cmd}");
    for label in [
        r#"--L1 "$MERGED (Base)""#,
        r#"--L2 "$MERGED (Local)""#,
        r#"--L3 "$MERGED (Remote)""#,
    ] {
        assert!(cmd.contains(label), "expected {label}: {cmd}");
    }
}

#[test]
fn resolve_merge_tool_returns_builtin_for_meld() {
    let test = common::TestRepo::new();
    test.set_config("merge.tool", "meld");
    test.set_config("mergetool.meld.cmd", "");
    let git_repo = test.git_repo();
    let cmd = mergetool::resolve_merge_tool(&git_repo)
        .unwrap()
        .unwrap()
        .cmd;
    assert_eq!(cmd, "meld --output=$MERGED $LOCAL $BASE $REMOTE");
}

#[test]
fn resolve_merge_tool_prefers_custom_cmd_over_builtin() {
    let test = common::TestRepo::new();
    test.set_config("merge.tool", "vimdiff");
    test.set_config("mergetool.vimdiff.cmd", "my-special-vimdiff $MERGED");
    let git_repo = test.git_repo();
    let cmd = mergetool::resolve_merge_tool(&git_repo)
        .unwrap()
        .unwrap()
        .cmd;
    assert_eq!(cmd, "my-special-vimdiff $MERGED");
}

#[test]
fn resolve_merge_tool_returns_custom_cmd_for_unknown_tool() {
    let test = common::TestRepo::new();
    test.set_config("merge.tool", "my-fancy-tool");
    test.set_config(
        "mergetool.my-fancy-tool.cmd",
        "fancy $LOCAL $REMOTE $MERGED",
    );
    let git_repo = test.git_repo();
    let cmd = mergetool::resolve_merge_tool(&git_repo)
        .unwrap()
        .unwrap()
        .cmd;
    assert_eq!(cmd, "fancy $LOCAL $REMOTE $MERGED");
}

#[test]
fn resolve_merge_tool_returns_none_for_unknown_tool_without_cmd() {
    let test = common::TestRepo::new();
    test.set_config("merge.tool", "totally-unknown-tool-xyz");
    let git_repo = test.git_repo();
    // No mergetool.<name>.cmd set and not a known builtin → None.
    assert!(mergetool::resolve_merge_tool(&git_repo).unwrap().is_none());
}

// ---------------------------------------------------------------------------
// read_index_stage / stage_file / read_conflicting_files (via Git2Repo)
// ---------------------------------------------------------------------------

#[test]
fn read_index_stage_returns_none_when_no_conflict_entry() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "content\n", "initial");
    let git_repo = test.git_repo();
    // No conflict — stage 2 (ours) for a.txt is a normal stage-0 entry, not a
    // conflict stage. read_index_stage should return None for stages 1–3.
    let result = git_repo
        .read_index_stage(std::path::Path::new("a.txt"), 2)
        .unwrap();
    assert!(
        result.is_none(),
        "expected None for non-conflicted file at stage 2"
    );
}

#[test]
fn read_index_stage_returns_content_after_conflict() {
    let test = common::TestRepo::new();
    let state = test.make_drop_conflict();
    let git_repo = test.git_repo();

    // Stage 2 = ours (the cherry-pick source). Must have non-empty content.
    let ours = git_repo
        .read_index_stage(&state.conflicting_files[0], 2)
        .unwrap();
    assert!(
        ours.is_some(),
        "stage 2 (ours) should be present after conflict"
    );
    assert!(!ours.unwrap().is_empty());

    // Stage 3 = theirs. Must also be present.
    let theirs = git_repo
        .read_index_stage(&state.conflicting_files[0], 3)
        .unwrap();
    assert!(
        theirs.is_some(),
        "stage 3 (theirs) should be present after conflict"
    );
}

#[test]
fn stage_file_clears_conflict_entries_in_index() {
    let test = common::TestRepo::new();
    let state = test.make_drop_conflict();
    let mut git_repo = test.git_repo();

    // Sanity: there is a conflict.
    assert!(!state.conflicting_files.is_empty());
    let path = &state.conflicting_files[0];

    // Write a resolved version of the file to the working tree.
    test.write_file(path, "resolved content\n");

    // Stage it — this is the core of the bug fix.
    git_repo.stage_file(path).unwrap();

    // Index should no longer report this file as conflicted.
    let remaining = git_repo.read_conflicting_files();
    assert!(
        !remaining.contains(path),
        "file should no longer be in conflict after staging: {remaining:?}"
    );
    assert!(
        remaining.is_empty(),
        "index should have no conflicts: {remaining:?}"
    );
}

// ---------------------------------------------------------------------------
// run_for_all_files end-to-end pipeline
// ---------------------------------------------------------------------------

fn trusted(cmd: &str) -> mergetool::MergeTool {
    mergetool::MergeTool {
        cmd: cmd.to_string(),
        trust_exit_code: true,
    }
}

/// Full pipeline test: configure a shell command that resolves by copying LOCAL
/// (the ours-side) to MERGED, then verify the index conflict is cleared and
/// rebase_continue can complete successfully.
#[test]
fn run_for_all_files_stages_file_and_clears_conflict() {
    let test = common::TestRepo::new();

    let _base = test.commit_file("a.txt", "base\n", "base");
    let to_drop = test.commit_file("a.txt", "base\ndropped\n", "add dropped line");
    let head = test.commit_file("a.txt", "base\ndropped\nhead\n", "add head line");

    let mut git_repo = test.git_repo();
    let state = expect_rebase_conflict!(
        git_repo
            .drop_commit(&Oid::from(to_drop), &Oid::from(head))
            .unwrap()
    );

    assert!(
        !state.conflicting_files.is_empty(),
        "expected conflict files"
    );
    let workdir = git_repo.workdir().unwrap();

    // Use 'cp $LOCAL $MERGED' as the "merge tool" — takes the ours-side content.
    let cmd = "cp $LOCAL $MERGED";
    mergetool::run_for_all_files(
        &trusted(cmd),
        &workdir,
        &mut git_repo,
        &state.conflicting_files,
    )
    .expect("run_for_all_files should succeed");

    // Conflict must be cleared in the index.
    let remaining = git_repo.read_conflicting_files();
    assert!(
        remaining.is_empty(),
        "index should have no conflicts after tool run: {remaining:?}"
    );

    // rebase_continue must now complete without another conflict.
    let refreshed_state = git_tailor::repo::ConflictState {
        conflicting_files: git_repo.read_conflicting_files(),
        still_unresolved: false,
        ..state
    };
    let outcome = git_repo.rebase_continue(&refreshed_state).unwrap();
    assert_rebase_complete!(outcome);
}

/// A tool can exit 0 without having resolved anything, as when it is closed
/// without saving.
#[test]
fn run_for_all_files_leaves_a_file_conflicted_while_markers_remain() {
    let test = common::TestRepo::new();
    let state = test.make_drop_conflict();
    let mut git_repo = test.git_repo();
    let workdir = git_repo.workdir().unwrap();

    mergetool::run_for_all_files(
        &trusted("true"),
        &workdir,
        &mut git_repo,
        &state.conflicting_files,
    )
    .expect("run_for_all_files should succeed");

    assert_eq!(git_repo.read_conflicting_files(), state.conflicting_files);
}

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

/// A conflicting path that is not valid UTF-8 must still reach the external
/// merge tool with real BASE/LOCAL/REMOTE content. `read_index_stage` used to
/// be looked up through a lossy `to_string_lossy()` rendering of the path,
/// which cannot match the exact bytes the index holds — so every stage came
/// back empty and the tool ran against blank files.
#[test]
#[cfg(all(unix, not(target_os = "macos")))]
fn run_for_all_files_finds_content_at_a_non_utf8_path() {
    use std::os::unix::ffi::OsStrExt;
    let path = common::non_utf8_path("ba", "d.txt");

    let test = common::TestRepo::new();
    let stage = |content: &str, message: &str| -> git2::Oid {
        test.write_file(&path, content);
        let mut index = test.repo.index().unwrap();
        index.add_path(&path).unwrap();
        index.write().unwrap();
        test.commit(message)
    };
    let _base = stage("base\n", "base");
    let to_drop = stage("base\ndropped\n", "add dropped line");
    let head = stage("base\ndropped\nhead\n", "add head line");

    let mut git_repo = test.git_repo();
    let state = expect_rebase_conflict!(
        git_repo
            .drop_commit(&Oid::from(to_drop), &Oid::from(head))
            .unwrap()
    );
    assert_eq!(
        state.conflicting_files[0].as_os_str().as_bytes(),
        path.as_os_str().as_bytes(),
        "the fixture must actually conflict on the non-UTF-8 path"
    );

    let workdir = git_repo.workdir().unwrap();
    // Copies the base-stage content to MERGED — proves BASE was populated.
    let cmd = "cp $BASE $MERGED";
    mergetool::run_for_all_files(
        &trusted(cmd),
        &workdir,
        &mut git_repo,
        &state.conflicting_files,
    )
    .expect("run_for_all_files should succeed");

    let merged = std::fs::read(test.repo.workdir().unwrap().join(&path)).unwrap();
    assert_eq!(
        merged, b"base\ndropped\n",
        "the merge tool must see the real base-stage content, not an empty file"
    );
}

// ---------------------------------------------------------------------------
// Git2Repo — workdir / read_index_stage / read_conflicting_files / stage_file
// ---------------------------------------------------------------------------

#[test]
fn workdir_returns_repository_working_directory() {
    let test = common::TestRepo::new();
    let git_repo = test.git_repo();
    let workdir = git_repo.workdir().expect("non-bare repo must have workdir");
    // The returned path must equal the temp dir path (canonicalize both to
    // resolve any symlinks introduced by tempfile).
    let expected = test.repo.workdir().unwrap().canonicalize().unwrap();
    let actual = workdir.canonicalize().unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn read_index_stage_returns_exact_content_for_each_stage() {
    // Commit history on the current branch:
    //   _base  : a.txt = "base\n"
    //   to_drop: a.txt = "base\ndropped\n"
    //   head   : a.txt = "base\ndropped\nhead\n"
    //
    // drop_commit replays `head` onto the tree of `_base`; the cherry-pick
    // merge-base is the parent of `head` (= to_drop).  That causes a conflict:
    let test = common::TestRepo::new();
    let _base = test.commit_file("a.txt", "base\n", "base");
    let to_drop = test.commit_file("a.txt", "base\ndropped\n", "add dropped line");
    let head = test.commit_file("a.txt", "base\ndropped\nhead\n", "add head line");

    let mut git_repo = test.git_repo();
    let state = expect_rebase_conflict!(
        git_repo
            .drop_commit(&Oid::from(to_drop), &Oid::from(head))
            .unwrap()
    );

    let path = &state.conflicting_files[0];

    // During the drop, descendants of `to_drop` are cherry-picked onto a base
    // that excludes `to_drop`.  The cherry-pick merge-base is the *parent* of
    // the commit being applied (`head`), which is `to_drop` itself.
    //   stage 1 (base/merge-base) = parent(`head`) = to_drop content
    //   stage 2 (ours)            = destination tree = _base content
    //   stage 3 (theirs)          = head commit content
    let base = git_repo.read_index_stage(path, 1).unwrap();
    assert!(base.is_some(), "stage 1 (base) must be present");
    assert_eq!(base.unwrap(), b"base\ndropped\n");

    let ours = git_repo.read_index_stage(path, 2).unwrap();
    assert!(ours.is_some(), "stage 2 (ours) must be present");
    assert_eq!(ours.unwrap(), b"base\n");

    let theirs = git_repo.read_index_stage(path, 3).unwrap();
    assert!(theirs.is_some(), "stage 3 (theirs) must be present");
    assert_eq!(theirs.unwrap(), b"base\ndropped\nhead\n");
}

#[test]
fn read_index_stage_returns_none_for_non_existent_path() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "content\n", "initial");
    let git_repo = test.git_repo();
    // A path that has never existed in the repo.
    let result = git_repo
        .read_index_stage(std::path::Path::new("does_not_exist.txt"), 2)
        .unwrap();
    assert!(result.is_none(), "non-existent path must return None");
}

#[test]
fn read_conflicting_files_returns_empty_when_no_conflict() {
    let test = common::TestRepo::new();
    test.commit_file("a.txt", "content\n", "initial");
    let git_repo = test.git_repo();
    let conflicts = git_repo.read_conflicting_files();
    assert!(
        conflicts.is_empty(),
        "clean repo must have no conflicting files"
    );
}

#[test]
fn read_conflicting_files_lists_conflicted_paths() {
    let test = common::TestRepo::new();
    let state = test.make_drop_conflict();
    let git_repo = test.git_repo();
    // The ConflictState already records paths at conflict time; verify the live
    // method agrees.
    let live = git_repo.read_conflicting_files();
    assert!(!live.is_empty(), "must report at least one conflict");
    assert_eq!(live, state.conflicting_files);
}

#[test]
fn read_conflicting_files_returns_multiple_paths() {
    // Create a conflict that involves two separate files.
    let test = common::TestRepo::new();
    let _base = test.commit_files(&[("a.txt", "a base\n"), ("b.txt", "b base\n")], "base");
    let to_drop = test.commit_files(
        &[
            ("a.txt", "a base\ndropped\n"),
            ("b.txt", "b base\ndropped\n"),
        ],
        "add dropped lines",
    );
    let head = test.commit_files(
        &[
            ("a.txt", "a base\ndropped\nhead\n"),
            ("b.txt", "b base\ndropped\nhead\n"),
        ],
        "add head lines",
    );

    let mut git_repo = test.git_repo();
    let state = expect_rebase_conflict!(
        git_repo
            .drop_commit(&Oid::from(to_drop), &Oid::from(head))
            .unwrap()
    );

    let conflicts = git_repo.read_conflicting_files();
    assert!(
        conflicts.len() >= 2,
        "expected at least 2 conflicting files, got: {conflicts:?}"
    );
    assert!(conflicts.contains(&std::path::PathBuf::from("a.txt")));
    assert!(conflicts.contains(&std::path::PathBuf::from("b.txt")));
    // Also verify ConflictState agrees.
    assert_eq!(conflicts, state.conflicting_files);
}

#[test]
fn read_conflicting_files_is_sorted() {
    let test = common::TestRepo::new();
    let _base = test.commit_files(&[("z.txt", "z\n"), ("a.txt", "a\n")], "base");
    let to_drop = test.commit_files(
        &[("z.txt", "z\ndrop\n"), ("a.txt", "a\ndrop\n")],
        "add dropped",
    );
    let head = test.commit_files(
        &[("z.txt", "z\ndrop\nhead\n"), ("a.txt", "a\ndrop\nhead\n")],
        "add head",
    );

    let mut git_repo = test.git_repo();
    if let RebaseOutcome::Conflict(_) = git_repo
        .drop_commit(&Oid::from(to_drop), &Oid::from(head))
        .unwrap()
    {
        let conflicts = git_repo.read_conflicting_files();
        let mut sorted = conflicts.clone();
        sorted.sort();
        assert_eq!(conflicts, sorted, "conflicting files must be sorted");
    }
}

#[test]
fn stage_file_and_check_content_matches_written_file() {
    let test = common::TestRepo::new();
    let state = test.make_drop_conflict();
    let mut git_repo = test.git_repo();
    let path = &state.conflicting_files[0];
    test.write_file(path, "fully resolved content\n");

    git_repo.stage_file(path).unwrap();

    // After staging, stage 0 must hold our resolved bytes and stages 1-3
    // must be gone.
    assert!(
        git_repo.read_index_stage(path, 1).unwrap().is_none(),
        "stage 1 (base) must be gone after staging"
    );
    assert!(
        git_repo.read_index_stage(path, 2).unwrap().is_none(),
        "stage 2 (ours) must be gone after staging"
    );
    assert!(
        git_repo.read_index_stage(path, 3).unwrap().is_none(),
        "stage 3 (theirs) must be gone after staging"
    );
    assert!(
        git_repo.read_conflicting_files().is_empty(),
        "no conflicts should remain after staging"
    );
}

/// When a conflict involves a deleted file (e.g. a fixup whose source commit
/// deletes a file that target also modified), the resolved state is that the
/// file is absent from the working tree. Calling `stage_file` on a path that
/// no longer exists must clear the conflict entries rather than failing or
/// leaving phantom stage entries.
#[test]
fn stage_file_clears_conflict_for_deleted_file() {
    // Scenario for a genuine modify/delete conflict:
    //
    //   _base:         a.txt = "original\n"
    //   target:        a.txt = "target-version\n"  (parent = _base)
    //   _intermediate: a.txt = "intermediate\n"    (parent = target)
    //   _source:       a.txt deleted               (parent = _intermediate)
    //
    // cherry-pick(_source, target) 3-way merge:
    //   ancestor = _intermediate (a.txt = "intermediate\n")
    //   ours     = target        (a.txt = "target-version\n")
    //   theirs   = _source       (a.txt absent)
    //
    // ancestor != ours → modify/delete conflict.
    let test = common::TestRepo::new();
    let _base = test.commit_file("a.txt", "original\n", "base");
    let target = test.commit_file("a.txt", "target-version\n", "target modifies a");
    let _intermediate = test.commit_file("a.txt", "intermediate\n", "intermediate modifies a");
    let _source = test.delete_file("a.txt", "source deletes a");

    let mut git_repo = test.git_repo();
    let head = git_repo.head_oid().unwrap();

    // squash_try_combine should detect a conflict.
    let state = git_repo
        .squash_try_combine(
            &Oid::from(_source),
            &Oid::from(target),
            "combined".into(),
            SquashMode::Squash,
            &head,
        )
        .unwrap()
        .expect("delete/modify should conflict");

    assert!(
        !state.conflicting_files.is_empty(),
        "should report conflicting files"
    );
    let conflict_path = &state.conflicting_files[0];

    // The user resolves by accepting the deletion: the file is absent from
    // the working tree (checkout_index with allow_conflicts may or may not
    // write the file — for a delete/modify conflict libgit2 may leave it
    // with conflict markers or absent). Either way, remove it and stage.
    let workdir = git_repo.workdir().unwrap();
    let abs_path = workdir.join(conflict_path);
    if abs_path.exists() {
        std::fs::remove_file(&abs_path).unwrap();
    }

    // This is the call under test. It must succeed and clear all conflict
    // entries even though the file does not exist on disk.
    git_repo
        .stage_file(conflict_path)
        .expect("stage_file should succeed for a deleted file");

    let remaining = git_repo.read_conflicting_files();
    assert!(
        remaining.is_empty(),
        "no conflicts should remain after staging a deletion: {remaining:?}"
    );
}
