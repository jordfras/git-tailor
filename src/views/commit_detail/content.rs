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

//! The detail view's text: the commit's metadata, the files it changes,
//! and its diff.

use ratatui::{
    style::{Color, Style},
    text::{Line, Span},
};
use std::path::Path;

use crate::app::AppState;
use crate::views::palette::Colors;

/// File status indicator for changed files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
}

impl FileStatus {
    fn of(file: &crate::FileDiff) -> Self {
        use crate::DeltaStatus;
        match file.status {
            DeltaStatus::Added => FileStatus::Added,
            DeltaStatus::Deleted => FileStatus::Deleted,
            DeltaStatus::Renamed | DeltaStatus::Copied => FileStatus::Renamed,
            _ => FileStatus::Modified,
        }
    }

    /// The letter the file list shows for it.
    fn letter(self) -> &'static str {
        match self {
            FileStatus::Added => "A",
            FileStatus::Modified => "M",
            FileStatus::Deleted => "D",
            FileStatus::Renamed => "R",
        }
    }

    fn color(self) -> Color {
        match self {
            FileStatus::Added => Color::Green,
            FileStatus::Modified => Color::Blue,
            FileStatus::Deleted => Color::Red,
            FileStatus::Renamed => Color::Cyan,
        }
    }
}

/// The selected commit's lines: its metadata, then for a diff with files the
/// file list and the diff. Records where each file's diff starts, and returns
/// the lines with the indices of those drawn with a diff prefix.
pub(super) fn build(app: &mut AppState) -> (Vec<Line<'static>>, Vec<usize>) {
    let selected = &app.list.rows()[app.list.selection_index].commit;
    let mut content = build_metadata_lines(selected, app.colors);
    let mut file_start_lines = Vec::new();
    let mut prefixed_lines = Vec::new();
    if let Some(diff) = &app.detail.diff
        && !diff.files.is_empty()
    {
        content.extend(build_file_list_lines(&diff.files, app.colors));
        let section = DiffSection::build(&diff.files, app.colors);
        let diff_start = content.len();
        file_start_lines = section
            .file_starts
            .iter()
            .map(|&o| diff_start + o)
            .collect();
        prefixed_lines = section
            .prefixed_lines
            .iter()
            .map(|&o| diff_start + o)
            .collect();
        content.extend(section.lines);
    }
    app.detail.file_start_lines = file_start_lines;
    (content, prefixed_lines)
}

/// Build the metadata section: OID, full message, author, dates, committer.
fn build_metadata_lines(commit: &crate::CommitInfo, colors: Colors) -> Vec<Line<'static>> {
    let label = Style::default().fg(colors.resolve(Color::Yellow));
    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled("Commit: ", label),
            Span::raw(commit.oid.long().to_string()),
        ]),
        Line::from(""),
    ];

    for line in commit.message.lines() {
        lines.push(Line::from(Span::styled(
            line.to_string(),
            Style::default().fg(colors.resolve(Color::White)),
        )));
    }

    lines.push(Line::from(""));

    if let (Some(author), Some(author_email)) = (&commit.author, &commit.author_email) {
        lines.push(Line::from(vec![
            Span::styled("Author: ", label),
            Span::raw(format!("{} <{}>", author, author_email)),
        ]));

        let fmt = time::macros::format_description!(
            "[year]-[month]-[day] [hour]:[minute]:[second] [offset_hour sign:mandatory][offset_minute]"
        );

        if let Some(author_date) = &commit.author_date {
            let formatted = author_date
                .format(&fmt)
                .unwrap_or_else(|_| String::from("Invalid date"));
            lines.push(Line::from(vec![
                Span::styled("Author Date: ", label),
                Span::raw(formatted),
            ]));
        }

        if let (Some(committer), Some(committer_email)) =
            (&commit.committer, &commit.committer_email)
        {
            lines.push(Line::from(""));
            lines.push(Line::from(vec![
                Span::styled("Committer: ", label),
                Span::raw(format!("{} <{}>", committer, committer_email)),
            ]));
        }

        if let Some(commit_date) = &commit.commit_date {
            let formatted = commit_date
                .format(&fmt)
                .unwrap_or_else(|_| String::from("Invalid date"));
            lines.push(Line::from(vec![
                Span::styled("Commit Date: ", label),
                Span::raw(formatted),
            ]));
        }
    }

    lines
}

/// Build the "Changed Files:" section listing each file with a status indicator.
fn build_file_list_lines(files: &[crate::FileDiff], colors: Colors) -> Vec<Line<'static>> {
    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            "Changed Files:",
            Style::default().fg(colors.resolve(Color::Yellow)),
        )),
        Line::from(""),
    ];

    for file in files {
        let status = FileStatus::of(file);
        lines.push(Line::from(vec![
            Span::styled(
                format!("  {} ", status.letter()),
                Style::default().fg(colors.resolve(status.color())),
            ),
            Span::raw(file.display_path()),
        ]));
    }

    lines
}

/// What to show in place of the hunks for a delta that has none, so a changed
/// file never renders as a bare `---`/`+++` header pair with nothing under it.
///
/// A non-binary delta with no hunks has no lines on either side: for an
/// added or deleted file that means the file is empty, otherwise only the
/// mode or the path changed.
pub(in crate::views) fn hunkless_marker(file: &crate::FileDiff) -> &'static str {
    use crate::DeltaStatus;
    if file.is_binary {
        "Binary file differs"
    } else if matches!(file.status, DeltaStatus::Added | DeltaStatus::Deleted) {
        "(empty file)"
    } else {
        "(no content changes)"
    }
}

/// The "Diff:" section: each file's `---`/`+++` header, then its hunks.
struct DiffSection {
    lines: Vec<Line<'static>>,
    /// Where each file's `--- ` header is in `lines`.
    file_starts: Vec<usize>,
    /// The lines in `lines` drawn with a `+`, `-` or ` ` prefix.
    prefixed_lines: Vec<usize>,
}

impl DiffSection {
    fn build(files: &[crate::FileDiff], colors: Colors) -> Self {
        let mut section = DiffSection {
            lines: vec![
                Line::from(""),
                Line::from(Span::styled(
                    "Diff:",
                    Style::default().fg(colors.resolve(Color::Yellow)),
                )),
                Line::from(""),
            ],
            file_starts: Vec::new(),
            prefixed_lines: Vec::new(),
        };
        for file in files {
            section.push_file(file, colors);
        }
        section
    }

    fn push_file(&mut self, file: &crate::FileDiff, colors: Colors) {
        let header = Style::default().fg(colors.resolve(Color::White));
        let old_path = diff_path_with_prefix(file.old_path.as_deref(), "a");
        let new_path = diff_path_with_prefix(file.new_path.as_deref(), "b");
        self.file_starts.push(self.lines.len());
        self.lines
            .push(Line::from(Span::styled(format!("--- {old_path}"), header)));
        self.lines
            .push(Line::from(Span::styled(format!("+++ {new_path}"), header)));

        if file.hunks.is_empty() {
            self.lines.push(Line::from(Span::styled(
                hunkless_marker(file),
                Style::default().fg(colors.resolve(Color::DarkGray)),
            )));
        }
        for hunk in &file.hunks {
            self.push_hunk(hunk, colors);
        }
        self.lines.push(Line::from(""));
    }

    fn push_hunk(&mut self, hunk: &crate::Hunk, colors: Colors) {
        self.lines.push(Line::from(Span::styled(
            format!(
                "@@ -{},{} +{},{} @@",
                hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines
            ),
            Style::default().fg(colors.resolve(Color::Cyan)),
        )));
        for diff_line in &hunk.lines {
            let (prefix, style) = diff_line_style(diff_line.kind, colors);
            let content = diff_line.content.trim_end_matches(['\n', '\r']);
            self.prefixed_lines.push(self.lines.len());
            self.lines.push(Line::from(vec![
                Span::styled(prefix, style),
                Span::styled(content.to_string(), style),
            ]));
        }
    }
}

/// The prefix a diff line is drawn with, and its color.
fn diff_line_style(kind: crate::DiffLineKind, colors: Colors) -> (&'static str, Style) {
    use crate::DiffLineKind;
    let (prefix, color) = match kind {
        DiffLineKind::Addition => ("+", Color::Green),
        DiffLineKind::Deletion => ("-", Color::Red),
        DiffLineKind::Context => (" ", Color::White),
    };
    (prefix, Style::default().fg(colors.resolve(color)))
}

/// Format a diff file path with the given prefix, falling back to `/dev/null`
/// when the path is absent (e.g. for added or deleted files).
fn diff_path_with_prefix(path: Option<&Path>, prefix: &str) -> String {
    path.map(|p| format!("{prefix}/{}", p.display()))
        .unwrap_or_else(|| "/dev/null".to_string())
}
