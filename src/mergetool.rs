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
use std::process::ExitStatus;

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
    let base_content = repo
        .read_index_stage(file_path, 1)
        .context("failed to read base stage")?
        .unwrap_or_default();
    let ours_content = repo
        .read_index_stage(file_path, 2)
        .context("failed to read ours stage")?
        .unwrap_or_default();
    let theirs_content = repo
        .read_index_stage(file_path, 3)
        .context("failed to read theirs stage")?
        .unwrap_or_default();

    // Include the original file extension so tools can apply syntax highlighting.
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();

    let mut base_tmp = tempfile::Builder::new()
        .suffix(&format!(".BASE{ext}"))
        .tempfile()
        .context("failed to create BASE temp file")?;
    let mut local_tmp = tempfile::Builder::new()
        .suffix(&format!(".LOCAL{ext}"))
        .tempfile()
        .context("failed to create LOCAL temp file")?;
    let mut remote_tmp = tempfile::Builder::new()
        .suffix(&format!(".REMOTE{ext}"))
        .tempfile()
        .context("failed to create REMOTE temp file")?;

    base_tmp
        .write_all(&base_content)
        .context("failed to write BASE temp file")?;
    local_tmp
        .write_all(&ours_content)
        .context("failed to write LOCAL temp file")?;
    remote_tmp
        .write_all(&theirs_content)
        .context("failed to write REMOTE temp file")?;

    // Flush before the child process opens the files.
    base_tmp.flush().context("failed to flush BASE temp file")?;
    local_tmp
        .flush()
        .context("failed to flush LOCAL temp file")?;
    remote_tmp
        .flush()
        .context("failed to flush REMOTE temp file")?;

    let merged_path = workdir.join(file_path);

    // Split the command template into program + args, then substitute the
    // well-known variables so the tool can be launched directly without a shell.
    // This works on all platforms and handles paths with spaces correctly.
    let mut parts = shell_words::split(&tool.cmd)
        .with_context(|| format!("failed to parse merge tool command `{}`", tool.cmd))?;
    if parts.is_empty() {
        anyhow::bail!("merge tool command is empty");
    }
    let substitute = |s: String| -> std::ffi::OsString {
        substitute_vars(
            &s,
            base_tmp.path(),
            local_tmp.path(),
            remote_tmp.path(),
            &merged_path,
        )
    };
    let prog = substitute(parts.remove(0));
    let args: Vec<std::ffi::OsString> = parts.into_iter().map(substitute).collect();

    let content_before = std::fs::read(&merged_path).ok();
    let status = std::process::Command::new(&prog)
        .args(&args)
        .status()
        .with_context(|| format!("failed to launch merge tool `{}`", prog.to_string_lossy()))?;

    // Temp files are kept alive (not dropped) until here, ensuring the child
    // can read them for the full duration of its execution.
    drop(base_tmp);
    drop(local_tmp);
    drop(remote_tmp);

    let wrote_file = || std::fs::read(&merged_path).ok() != content_before;
    if !status.success() && (tool.trust_exit_code || !wrote_file()) {
        return Ok(ToolVerdict::Failed(status));
    }

    // Exiting 0 does not mean the tool resolved the file: one closed without
    // saving may do so too.
    repo.auto_stage_resolved_conflicts(&[file_path.to_path_buf()])
        .with_context(|| format!("failed to stage resolved file '{}'", file_path.display()))?;

    Ok(ToolVerdict::Finished)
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
