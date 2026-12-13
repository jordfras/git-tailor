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

// Commit detail view — metadata and diff

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState},
};
use std::path::Path;

const HEADER_STYLE: Style = Style::new().fg(Color::White).bg(Color::Green);

use crate::VirtualOid;
use crate::app::search::SearchDirection;
use crate::app::{AppAction, AppState, KeyCommand, ScrollState};
use crate::repo::RepoRead;
use crate::views::palette::Colors;
use crate::views::search_bar::SearchBarInfo;

mod search;

pub use search::handle_search_event;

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

/// Handle an action while in CommitDetail mode.
pub fn handle_key(action: KeyCommand, app: &mut AppState) -> AppAction {
    match action {
        KeyCommand::MoveUp => {
            app.detail.v.step_back();
            AppAction::Handled
        }
        KeyCommand::MoveDown => {
            app.detail.v.step_forward();
            AppAction::Handled
        }
        KeyCommand::PageUp => {
            app.detail.v.page_back();
            AppAction::Handled
        }
        KeyCommand::PageDown => {
            app.detail.v.page_forward();
            AppAction::Handled
        }
        KeyCommand::HalfPageUp => {
            app.detail.v.half_page_back();
            AppAction::Handled
        }
        KeyCommand::HalfPageDown => {
            app.detail.v.half_page_forward();
            AppAction::Handled
        }
        KeyCommand::JumpToTop => {
            app.detail.v.to_start();
            AppAction::Handled
        }
        KeyCommand::JumpToBottom => {
            app.detail.v.to_end();
            AppAction::Handled
        }
        KeyCommand::ScrollLeft => {
            app.detail.h.step_back();
            AppAction::Handled
        }
        KeyCommand::ScrollRight => {
            app.detail.h.step_forward();
            AppAction::Handled
        }
        KeyCommand::ScrollToLeftEdge => {
            app.detail.h.to_start();
            AppAction::Handled
        }
        KeyCommand::ScrollToRightEdge => {
            app.detail.h.to_end();
            AppAction::Handled
        }
        KeyCommand::NavFileNext => {
            app.detail.jump_to_next_file();
            AppAction::Handled
        }
        KeyCommand::NavFilePrev => {
            app.detail.jump_to_prev_file();
            AppAction::Handled
        }
        KeyCommand::ToggleDetail | KeyCommand::Confirm => {
            app.toggle_detail_view();
            AppAction::Handled
        }
        KeyCommand::ShowHelp => {
            app.toggle_help();
            AppAction::Handled
        }
        KeyCommand::Search => {
            app.detail.search.activate();
            AppAction::Handled
        }
        KeyCommand::SearchNext => {
            search::next_match(app);
            AppAction::Handled
        }
        KeyCommand::SearchPrev => {
            search::prev_match(app);
            AppAction::Handled
        }
        KeyCommand::NextMatchingCommit => open_matching_commit(app, SearchDirection::Next),
        KeyCommand::PrevMatchingCommit => open_matching_commit(app, SearchDirection::Prev),
        KeyCommand::IncreaseContext => {
            app.detail.increase_context_lines();
            AppAction::LoadDetailDiff
        }
        KeyCommand::DecreaseContext => {
            app.detail.decrease_context_lines();
            AppAction::LoadDetailDiff
        }
        KeyCommand::Refresh => AppAction::ReloadCommits,
        KeyCommand::Quit => {
            if app.detail.search.active {
                app.detail.search.clear();
            } else {
                app.toggle_detail_view();
            }
            AppAction::Handled
        }
        KeyCommand::SeparatorLeft => {
            app.separator_offset = app.separator_offset.saturating_sub(4);
            AppAction::Handled
        }
        KeyCommand::SeparatorRight => {
            app.separator_offset = app.separator_offset.saturating_add(4);
            AppAction::Handled
        }
        _ => AppAction::Handled,
    }
}

fn open_matching_commit(app: &mut AppState, dir: SearchDirection) -> AppAction {
    if app.open_matching_commit(dir) {
        AppAction::LoadDetailDiff
    } else {
        AppAction::Handled
    }
}

/// Read the selected row's diff into the detail view.
///
/// Deliberately not called from the render path: a `commit_diff` costs a tree
/// walk and blob decompression, so paying it per frame rather than per opened
/// view made scrolling and resizing lag on slower filesystems.
pub fn load_diff(repo: &impl RepoRead, app: &mut AppState) {
    let Some(selected) = app.list.selected() else {
        app.detail.diff = None;
        return;
    };
    let context_lines = app.detail.context_lines.0;
    let loaded = match selected.oid.clone() {
        VirtualOid::Staged => repo
            .staged_diff(context_lines)
            .map_err(|err| format!("Failed to load staged diff: {err}")),
        VirtualOid::Unstaged => repo
            .unstaged_diff(context_lines)
            .map_err(|err| format!("Failed to load unstaged diff: {err}")),
        VirtualOid::Real(oid) => repo
            .commit_diff(&oid, context_lines)
            .map(Some)
            .map_err(|err| format!("Failed to load commit diff: {err}")),
    };
    app.detail.diff = match loaded {
        Ok(diff) => diff,
        Err(message) => {
            app.set_error_message(message);
            None
        }
    };
}

/// Scroll to the header of the first file the list's path search matches.
fn scroll_to_first_matching_file(app: &mut AppState) {
    let (Some(query), Some(diff)) = (app.list.search.compiled(), &app.detail.diff) else {
        return;
    };
    let first_file = query.first_matching_path(&diff.files);
    if let Some(&line) = first_file.and_then(|change| app.detail.file_start_lines.get(change.0)) {
        app.detail.v.scroll_to(line);
    }
}

/// Render the commit detail view.
///
/// Displays commit metadata and diff in the right panel.
pub fn render(frame: &mut Frame, app: &mut AppState, area: Rect) {
    let footer_height = super::commit_list::footer_height(app, area);
    render_with_footer(frame, app, area, footer_height);
}

/// [`render`] without the footer, for the split view whose footer spans both
/// panels.
pub fn render_without_footer(frame: &mut Frame, app: &mut AppState, area: Rect) {
    render_with_footer(frame, app, area, 0);
}

fn render_with_footer(frame: &mut Frame, app: &mut AppState, area: Rect, footer_height: u16) {
    // When search is active the search bar takes the row above the footer.
    let search_bar_height: u16 = if app.detail.search.active { 1 } else { 0 };
    let [header_area, content_area, search_bar_area, footer_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(search_bar_height),
        Constraint::Length(footer_height),
    ])
    .areas(area);

    render_header(frame, app, header_area);
    let search_info = if app.list.rows().is_empty() {
        let placeholder = Paragraph::new("No commits")
            .style(Style::default().fg(app.colors.resolve(Color::DarkGray)));
        frame.render_widget(placeholder, content_area);
        None
    } else {
        render_content(frame, app, content_area)
    };
    if app.detail.search.active {
        super::search_bar::render(
            frame,
            &app.detail.search,
            None,
            search_info,
            app.colors,
            search_bar_area,
        );
    }
    super::commit_list::render_footer(frame, app, footer_area);
}

/// The title on the left, and the diff's context lines on the right.
fn render_header(frame: &mut Frame, app: &AppState, area: Rect) {
    let title = "Commit information";
    let context = format!("context: {} ", app.detail.context_lines.0);
    let pad = (area.width as usize).saturating_sub(title.len() + context.len());
    let header_line = Line::from(vec![
        Span::raw(title.to_string()),
        Span::raw(" ".repeat(pad)),
        Span::raw(context),
    ]);
    let header = Paragraph::new(header_line).style(app.colors.resolve_style(HEADER_STYLE));
    frame.render_widget(header, area);
}

/// The selected commit's metadata and diff, scrollable both ways and
/// searched. Returns what the search bar reports.
fn render_content(frame: &mut Frame, app: &mut AppState, area: Rect) -> Option<SearchBarInfo> {
    let (content, prefixed_lines) = build_content(app);
    let layout = compute_scroll_layout(area, &content);

    // Record the bounds — and with them clamp the stored offsets, which
    // matters when the content shrinks (e.g. reducing the diff context
    // lines) so the offset snaps to the new bottom instead of leaving the
    // user stuck unable to scroll up. Search runs after, and needs the
    // clamped offsets to judge whether the current match is on screen.
    app.detail
        .v
        .set_bounds(layout.max_scroll, layout.visible_height);
    app.detail
        .h
        .set_bounds(layout.max_h_scroll, layout.text_area_width);

    if app.detail.scroll_to_matching_path {
        app.detail.scroll_to_matching_path = false;
        scroll_to_first_matching_file(app);
    }

    let (content, search_info) = search::apply(app, content, &prefixed_lines);
    let paragraph =
        Paragraph::new(content).scroll((app.detail.v.offset as u16, app.detail.h.offset as u16));
    frame.render_widget(paragraph, layout.text_area);

    if layout.max_scroll > 0 && layout.visible_height > 0 {
        render_scrollbar(
            frame,
            layout.v_scrollbar_area,
            app.detail.v,
            ScrollbarOrientation::VerticalLeft,
        );
    }
    if layout.max_h_scroll > 0 && layout.text_area_width > 0 {
        render_scrollbar(
            frame,
            layout.h_scrollbar_area,
            app.detail.h,
            ScrollbarOrientation::HorizontalBottom,
        );
    }
    search_info
}

/// The selected commit's lines: its metadata, then for a diff with files the
/// file list and the diff. Records where each file's diff starts, and returns
/// the lines with the indices of those drawn with a diff prefix.
fn build_content(app: &mut AppState) -> (Vec<Line<'static>>, Vec<usize>) {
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
pub(super) fn hunkless_marker(file: &crate::FileDiff) -> &'static str {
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

/// Geometry produced by [`compute_scroll_layout`].
struct ScrollLayout {
    text_area: Rect,
    v_scrollbar_area: Rect,
    h_scrollbar_area: Rect,
    text_area_width: usize,
    visible_height: usize,
    max_scroll: usize,
    max_h_scroll: usize,
}

/// Compute scroll geometry for the content area given the current content lines.
fn compute_scroll_layout(content_area: Rect, content: &[Line<'_>]) -> ScrollLayout {
    let max_line_width = content.iter().map(|l| l.width()).max().unwrap_or(0);
    let total_lines = content.len();

    // Pass 1: tentative v-scrollbar width (before knowing h-scrollbar height)
    let v_scrollbar_width_tentative: u16 = if total_lines > content_area.height as usize {
        1
    } else {
        0
    };
    let text_area_width = content_area
        .width
        .saturating_sub(v_scrollbar_width_tentative) as usize;
    let max_h_scroll = max_line_width.saturating_sub(text_area_width);
    let h_scrollbar_height: u16 = if max_h_scroll > 0 { 1 } else { 0 };

    let visible_height = content_area.height.saturating_sub(h_scrollbar_height) as usize;
    let max_scroll = total_lines.saturating_sub(visible_height);

    let v_scrollbar_width: u16 = if max_scroll > 0 { 1 } else { 0 };

    let v_scrollbar_area = Rect {
        x: content_area.x,
        y: content_area.y,
        width: v_scrollbar_width,
        height: content_area.height.saturating_sub(h_scrollbar_height),
    };
    let text_area = Rect {
        x: content_area.x + v_scrollbar_width,
        y: content_area.y,
        width: content_area.width.saturating_sub(v_scrollbar_width),
        height: content_area.height.saturating_sub(h_scrollbar_height),
    };
    let h_scrollbar_area = Rect {
        x: content_area.x + v_scrollbar_width,
        y: content_area.y + content_area.height.saturating_sub(h_scrollbar_height),
        width: content_area.width.saturating_sub(v_scrollbar_width),
        height: h_scrollbar_height,
    };

    ScrollLayout {
        text_area,
        v_scrollbar_area,
        h_scrollbar_area,
        text_area_width,
        visible_height,
        max_scroll,
        max_h_scroll,
    }
}

/// A scrollbar for `scroll`, whose bounds the render pass has already set.
fn render_scrollbar(
    frame: &mut Frame,
    area: Rect,
    scroll: ScrollState,
    orientation: ScrollbarOrientation,
) {
    if area.is_empty() {
        return;
    }
    let track = match orientation {
        ScrollbarOrientation::VerticalLeft | ScrollbarOrientation::VerticalRight => "│",
        ScrollbarOrientation::HorizontalBottom | ScrollbarOrientation::HorizontalTop => "─",
    };
    let mut state = ScrollbarState::new(scroll.max).position(scroll.offset);
    let scrollbar = Scrollbar::new(orientation)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(Some(track));
    frame.render_stateful_widget(scrollbar, area, &mut state);
}

/// Format a diff file path with the given prefix, falling back to `/dev/null`
/// when the path is absent (e.g. for added or deleted files).
fn diff_path_with_prefix(path: Option<&Path>, prefix: &str) -> String {
    path.map(|p| format!("{prefix}/{}", p.display()))
        .unwrap_or_else(|| "/dev/null".to_string())
}
