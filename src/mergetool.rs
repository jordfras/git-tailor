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

// Launch the user-configured merge tool to resolve index conflicts.
//
// Git's merge tool contract:
//   - `merge.tool` names the tool
//   - `mergetool.<name>.cmd` is an optional shell command for that tool
//   - The shell command has access to $LOCAL (ours), $REMOTE (theirs),
//     $BASE (ancestor), and $MERGED (the working-tree file to save the result)
//   - git runs the cmd through a shell and waits for it to exit
//   - `mergetool.<name>.trustExitCode` says whether its exit code tells if the
//     file was resolved; if not, whether the file changed does
//
// We follow the same contract: write the three index stages to temp files,
// substitute the variables in Rust and launch the tool directly, then stage
// the file if no conflict markers are left in it. TUI suspend/restore is
// handled by the caller (main.rs).

use crate::repo::GitRepo;
use anyhow::{Context, Result};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use tempfile::NamedTempFile;

/// A merge tool and how to tell whether it succeeded.
pub struct MergeTool {
    /// The command line, with the variables above in it.
    pub cmd: String,
    pub trust_exit_code: bool,
}

/// As git has it, for the tools in [`builtin_cmd`]. A custom command for one of
/// them does not change it.
fn has_reliable_exit_code(name: &str) -> bool {
    name == "kdiff3" || name.starts_with("vimdiff") || name.starts_with("nvimdiff")
}

/// The merge tool that `merge.tool` names, with its command from
/// `mergetool.<name>.cmd` or else the built-in one.
///
/// Returns `None` when no merge tool is configured or the named tool is not
/// recognized and has no custom cmd.
pub fn resolve_merge_tool(repo: &impl GitRepo) -> Result<Option<MergeTool>> {
    let Some(name) = repo.get_config_string("merge.tool")? else {
        return Ok(None);
    };
    let name = name.trim();

    let custom_cmd = repo
        .get_config_string(&format!("mergetool.{name}.cmd"))?
        .map(|cmd| cmd.trim().to_string())
        .filter(|cmd| !cmd.is_empty());
    let Some(cmd) = custom_cmd.or_else(|| builtin_cmd(name)) else {
        return Ok(None);
    };
    let trust_exit_code = repo
        .get_config_bool(&format!("mergetool.{name}.trustExitCode"))?
        .unwrap_or_else(|| has_reliable_exit_code(name));
    Ok(Some(MergeTool {
        cmd,
        trust_exit_code,
    }))
}

/// Shell command for well-known built-in merge tools.
fn builtin_cmd(name: &str) -> Option<String> {
    match name {
        // `vimdiff2` and the like are names git gives to window layouts. The
        // program is Vim or Neovim, and the files passed to it make the layout.
        "vimdiff" | "vimdiff2" => Some("vimdiff -d $LOCAL $MERGED $REMOTE".to_string()),
        "vimdiff3" => Some("vimdiff -d $LOCAL $BASE $REMOTE $MERGED".to_string()),
        "nvimdiff" | "nvimdiff2" => Some("nvim -d $LOCAL $MERGED $REMOTE".to_string()),
        "nvimdiff3" => Some("nvim -d $LOCAL $BASE $REMOTE $MERGED".to_string()),
        // Without `--output` the middle pane would be the file with the markers.
        "meld" => Some("meld --output=$MERGED $LOCAL $BASE $REMOTE".to_string()),
        "kdiff3" => Some(
            "kdiff3 --auto --L1 \"$MERGED (Base)\" --L2 \"$MERGED (Local)\" \
             --L3 \"$MERGED (Remote)\" -o $MERGED $BASE $LOCAL $REMOTE"
                .to_string(),
        ),
        "opendiff" => Some("opendiff $LOCAL $REMOTE -ancestor $BASE -merge $MERGED".to_string()),
        _ => None,
    }
}

/// Launch the configured merge tool for every file in `conflicting_files`.
///
/// Suspends the TUI before the first tool invocation and restores it after the
/// last one, so each tool instance has full control of the terminal. The TUI is
/// always restored, even when a tool exits with a non-zero status. A tool that
/// fails on one file is still started for the ones after it.
///
/// Returns `true` when the tool was invoked for at least one file, or `false`
/// when no merge tool is configured (so the caller can show a hint).
pub fn run_mergetool(repo: &mut impl GitRepo, conflicting_files: &[PathBuf]) -> Result<bool> {
    let Some(tool) = resolve_merge_tool(repo)? else {
        return Ok(false);
    };

    if conflicting_files.is_empty() {
        return Ok(true);
    }

    let workdir = repo
        .workdir()
        .ok_or_else(|| anyhow::anyhow!("repository has no working directory"))?;

    run_for_all_files(&tool, &workdir, repo, conflicting_files)?;
    Ok(true)
}

/// Lower-level entry point that runs the tool against every file without
/// touching the TUI. Exposed for integration tests.
///
/// Use [`run_mergetool`] from application code — it handles TUI suspend/restore.
#[doc(hidden)]
pub fn run_for_all_files(
    tool: &MergeTool,
    workdir: &Path,
    repo: &mut impl GitRepo,
    files: &[PathBuf],
) -> Result<()> {
    let mut failures = Vec::new();
    for file_path in files {
        let verdict = run_tool_for_file(tool, workdir, repo, file_path)
            .with_context(|| format!("merge tool failed on '{}'", file_path.display()))?;
        if let ToolVerdict::Failed(status) = verdict {
            failures.push(format!("'{}' ({status})", file_path.display()));
        }
    }
    if !failures.is_empty() {
        anyhow::bail!("not resolved: {}", failures.join(", "));
    }
    Ok(())
}

/// Whether the tool counts as having failed on a file: by its exit code when
/// that is trusted, and otherwise only if it left the file unchanged as well.
enum ToolVerdict {
    /// The file may still have conflict markers in it.
    Finished,
    Failed(ExitStatus),
}

fn run_tool_for_file(
    tool: &MergeTool,
    workdir: &Path,
    repo: &mut impl GitRepo,
    file_path: &Path,
) -> Result<ToolVerdict> {
    let sides = ConflictSides::write(repo, file_path)?;
    let merged_path = workdir.join(file_path);

    let content_before = std::fs::read(&merged_path).ok();
    let status = launch(&tool.cmd, &sides, &merged_path)?;
    let succeeded = status.success()
        || !tool.trust_exit_code && std::fs::read(&merged_path).ok() != content_before;
    if !succeeded {
        return Ok(ToolVerdict::Failed(status));
    }

    // Exiting 0 does not mean the tool resolved the file: one closed without
    // saving may do so too.
    repo.auto_stage_resolved_conflicts(&[file_path.to_path_buf()])
        .with_context(|| format!("failed to stage resolved file '{}'", file_path.display()))?;

    Ok(ToolVerdict::Finished)
}

/// The three versions of a conflicting file, in temp files that are deleted when
/// this is dropped.
struct ConflictSides {
    base: NamedTempFile,
    local: NamedTempFile,
    remote: NamedTempFile,
}

impl ConflictSides {
    fn write(repo: &impl GitRepo, file_path: &Path) -> Result<Self> {
        Ok(Self {
            base: write_index_stage(repo, file_path, 1, "BASE")?,
            local: write_index_stage(repo, file_path, 2, "LOCAL")?,
            remote: write_index_stage(repo, file_path, 3, "REMOTE")?,
        })
    }
}

/// Write one index stage to a temp file, empty when the file has no such stage.
fn write_index_stage(
    repo: &impl GitRepo,
    file_path: &Path,
    stage: i32,
    name: &str,
) -> Result<NamedTempFile> {
    let content = repo
        .read_index_stage(file_path, stage)
        .with_context(|| format!("failed to read the {name} version"))?
        .unwrap_or_default();
    // Include the original file extension so tools can apply syntax highlighting.
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    let write = || -> std::io::Result<NamedTempFile> {
        let mut file = tempfile::Builder::new()
            .suffix(&format!(".{name}{ext}"))
            .tempfile()?;
        file.write_all(&content)?;
        file.flush()?;
        Ok(file)
    };
    write().with_context(|| format!("failed to write the {name} temp file"))
}

/// Run `cmd` until the user is done with the tool.
///
/// The template is split into program and arguments, and the variables then
/// substituted, so the tool is launched without a shell. This works on all
/// platforms and handles paths with spaces.
fn launch(cmd: &str, sides: &ConflictSides, merged_path: &Path) -> Result<ExitStatus> {
    let mut parts = shell_words::split(cmd)
        .with_context(|| format!("failed to parse merge tool command `{cmd}`"))?;
    if parts.is_empty() {
        anyhow::bail!("merge tool command is empty");
    }
    let substitute = |s: String| -> std::ffi::OsString {
        substitute_vars(
            &s,
            sides.base.path(),
            sides.local.path(),
            sides.remote.path(),
            merged_path,
        )
    };
    let prog = substitute(parts.remove(0));
    let mut command = Command::new(&prog);
    command.args(parts.into_iter().map(substitute));
    let status = if exits_before_its_window_closes(Path::new(&prog)) {
        wait_for_output_to_close(&mut command)
    } else {
        command.status()
    };
    status.with_context(|| format!("failed to launch merge tool `{}`", prog.to_string_lossy()))
}

/// `opendiff` only hands the files over to FileMerge.
fn exits_before_its_window_closes(prog: &Path) -> bool {
    prog.file_name().is_some_and(|name| name == "opendiff")
}

/// Run `command` until every process that inherited its stdout is done with it,
/// as git does with `opendiff ... | cat`. Not for a tool that draws in the
/// terminal, as its stdout is a pipe.
fn wait_for_output_to_close(command: &mut Command) -> std::io::Result<ExitStatus> {
    let mut child = command.stdout(Stdio::piped()).spawn()?;
    if let Some(mut output) = child.stdout.take() {
        std::io::copy(&mut output, &mut std::io::stdout())?;
    }
    child.wait()
}

/// Substitute the merge tool's `$BASE`/`$LOCAL`/`$REMOTE`/`$MERGED` variables
/// in a single command-line token.
///
/// `$MERGED` in particular names the real conflicting path, which need not be
/// valid UTF-8. Rendering it through `String::replace` would require a lossy
/// `&str` first, and the tool would then be told to write its result to a
/// path that does not match what is actually on disk — so the splice happens
/// in raw bytes on Unix instead.
#[cfg(unix)]
fn substitute_vars(
    template: &str,
    base: &Path,
    local: &Path,
    remote: &Path,
    merged: &Path,
) -> std::ffi::OsString {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};

    let vars: [(&str, &Path); 4] = [
        ("$BASE", base),
        ("$LOCAL", local),
        ("$REMOTE", remote),
        ("$MERGED", merged),
    ];

    let mut out: Vec<u8> = Vec::new();
    let mut rest = template;
    'scan: while !rest.is_empty() {
        for (var, path) in vars {
            if let Some(after) = rest.strip_prefix(var) {
                out.extend_from_slice(path.as_os_str().as_bytes());
                rest = after;
                continue 'scan;
            }
        }
        let mut chars = rest.chars();
        let ch = chars.next().expect("rest is non-empty");
        out.extend_from_slice(ch.encode_utf8(&mut [0u8; 4]).as_bytes());
        rest = chars.as_str();
    }
    std::ffi::OsString::from_vec(out)
}

#[cfg(not(unix))]
fn substitute_vars(
    template: &str,
    base: &Path,
    local: &Path,
    remote: &Path,
    merged: &Path,
) -> std::ffi::OsString {
    std::ffi::OsString::from(
        template
            .replace("$BASE", &base.to_string_lossy())
            .replace("$LOCAL", &local.to_string_lossy())
            .replace("$REMOTE", &remote.to_string_lossy())
            .replace("$MERGED", &merged.to_string_lossy()),
    )
}
