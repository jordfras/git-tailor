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

use crate::shell::{self, SimpleCommand};

const PREFIXES: [&str; 7] = ["feat", "fix", "test", "refactor", "docs", "chore", "tasks"];

/// Short options of `git commit` that take a value, which ends a cluster such
/// as `-am`: everything after the `m` is the message, not more flags.
const TAKES_VALUE: [char; 5] = ['m', 'F', 'C', 'c', 't'];

/// What a `git commit` in a shell line will do, as far as the hooks care.
#[derive(Debug, PartialEq)]
pub struct CommitInvocation {
    /// The same line stages files (`git add`, `commit -a`), which happens only
    /// after the hook has looked at the index.
    pub stages_files: bool,
    pub amend: bool,
    /// The message's conventional-commit prefix, such as `test`.
    pub prefix: Option<&'static str>,
}

pub fn find_git_commit(line: &str) -> Option<CommitInvocation> {
    let commands = shell::simple_commands(line);
    let (commit, args) = commands
        .iter()
        .find_map(|command| git_args(command, "commit").map(|args| (command, args)))?;
    let stages_files = stages_all(args)
        || commands
            .iter()
            .any(|command| git_args(command, "add").is_some());
    // A message from `-F -` arrives in a heredoc, which the splitter sees as
    // the lines after the command.
    let message = message_arg(args).unwrap_or(&line[commit.start..]);
    Some(CommitInvocation {
        stages_files,
        amend: args.iter().any(|arg| arg == "--amend"),
        prefix: conventional_prefix(message),
    })
}

/// The prefix of the first line in `text` that starts with one. Earlier lines
/// are skipped, so a message wrapped in `$(cat <<'EOF'` still yields its
/// subject's prefix.
pub fn conventional_prefix(text: &str) -> Option<&'static str> {
    text.lines().find_map(|line| {
        let (head, _) = line.trim().split_once(':')?;
        PREFIXES.into_iter().find(|prefix| *prefix == head)
    })
}

/// The arguments after `git <subcommand>`, if `command` runs that subcommand.
fn git_args<'a>(command: &'a SimpleCommand, subcommand: &str) -> Option<&'a [String]> {
    let mut words = command
        .words
        .iter()
        .enumerate()
        .skip_while(|(_, word)| precedes_program(word));
    if words.next()?.1 != "git" {
        return None;
    }
    while let Some((i, word)) = words.next() {
        match word.as_str() {
            "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace" => {
                words.next();
            }
            option if option.starts_with('-') => {}
            name => return (name == subcommand).then(|| &command.words[i + 1..]),
        }
    }
    None
}

/// Whether `word` can stand before a command's program, like `VAR=value`,
/// `{` or `then`.
fn precedes_program(word: &str) -> bool {
    let is_assignment = word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    });
    is_assignment || matches!(word, "{" | "!" | "then" | "do" | "else" | "time")
}

fn stages_all(args: &[String]) -> bool {
    args.iter()
        .any(|arg| arg == "--all" || short_flags(arg).any(|flag| flag == 'a'))
}

/// The flags of a short-option cluster such as `-am`, up to and including the
/// first that takes a value.
fn short_flags(arg: &str) -> impl Iterator<Item = char> + '_ {
    let cluster = arg
        .strip_prefix('-')
        .filter(|rest| !rest.starts_with('-'))
        .unwrap_or_default();
    let mut ended = false;
    cluster.chars().take_while(move |flag| {
        let take = !ended;
        ended = TAKES_VALUE.contains(flag);
        take
    })
}

/// The first message given as `-m <msg>`, `-m<msg>`, `--message <msg>` or
/// `--message=<msg>`.
fn message_arg(args: &[String]) -> Option<&str> {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--message" {
            return args.next().map(String::as_str);
        }
        if let Some(message) = arg.strip_prefix("--message=") {
            return Some(message);
        }
        let flags: String = short_flags(arg).collect();
        if flags.ends_with('m') {
            let attached = &arg[1 + flags.len()..];
            return match attached {
                "" => args.next().map(String::as_str),
                attached => Some(attached),
            };
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(line: &str) -> CommitInvocation {
        find_git_commit(line).expect("a git commit")
    }

    #[test]
    fn a_plain_commit_takes_the_prefix_from_its_message() {
        assert_eq!(
            commit(r#"git commit -m "feat: Add x""#),
            CommitInvocation {
                stages_files: false,
                amend: false,
                prefix: Some("feat")
            }
        );
    }

    #[test]
    fn mentions_of_git_commit_that_do_not_run_it_are_ignored() {
        for line in [
            r#"echo "git add x && git commit -m 'feat: x'""#,
            r#"git log --grep "git commit""#,
            "git commit-tree HEAD^{tree}",
            "grep -r commit .",
        ] {
            assert_eq!(find_git_commit(line), None, "{line}");
        }
    }

    #[test]
    fn a_commit_anywhere_in_the_line_is_found() {
        for line in [
            r#"cd x; git commit -m "docs: d""#,
            r#"cargo fmt && GIT_EDITOR=true git commit -m "docs: d""#,
            r#"git -C repo -c user.name=x commit -m "docs: d""#,
        ] {
            assert_eq!(commit(line).prefix, Some("docs"), "{line}");
        }
    }

    #[test]
    fn staging_in_the_same_line_is_noticed() {
        assert!(commit(r#"git add a.rs && git commit -m "fix: y""#).stages_files);
        assert!(commit(r#"git commit -am "fix: y""#).stages_files);
        assert!(commit(r#"git commit --all -m "fix: y""#).stages_files);
        assert!(!commit("git commit -ma").stages_files);
    }

    #[test]
    fn a_message_attached_to_its_flag_is_read() {
        assert_eq!(commit("git commit -mtest:x").prefix, Some("test"));
        assert_eq!(commit("git commit -amtest:x").prefix, Some("test"));
        assert_eq!(commit("git commit --message=test:x").prefix, Some("test"));
        assert_eq!(commit("git commit --message test:x").prefix, Some("test"));
    }

    #[test]
    fn a_heredoc_message_yields_its_subject_prefix() {
        let substituted = "git commit -m \"$(cat <<'EOF'\ntest: Add probe\n\nBody: x\nEOF\n)\"";
        assert_eq!(commit(substituted).prefix, Some("test"));
        let from_stdin = "git commit -q -F - <<'EOF'\nchore: Tidy\nEOF";
        assert_eq!(commit(from_stdin).prefix, Some("chore"));
    }

    #[test]
    fn an_amend_without_a_message_has_no_prefix() {
        let amend = commit("git commit --amend --no-edit");
        assert!(amend.amend);
        assert_eq!(amend.prefix, None);
    }

    #[test]
    fn an_unknown_prefix_is_not_one() {
        assert_eq!(conventional_prefix("wip: x"), None);
        assert_eq!(conventional_prefix("Fix the thing"), None);
    }
}
