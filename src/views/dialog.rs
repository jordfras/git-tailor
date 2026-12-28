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

// Shared dialog rendering utilities for centered overlay dialogs.

/// Semantic dialog kind that determines the border color.
///
/// Centralises the border-color convention so all overlay dialogs are
/// consistent and a single edit here changes every dialog of that kind.
pub enum DialogKind {
    /// Informational / status dialog — Cyan border.
    Info,
    /// Confirmation dialog before a non-destructive action — Yellow border.
    Confirm,
    /// Destructive or error dialog — Red border.
    Danger,
}

impl DialogKind {
    pub fn border_color(&self) -> Color {
        match self {
            DialogKind::Info => Color::Cyan,
            DialogKind::Confirm => Color::Yellow,
            DialogKind::Danger => Color::Red,
        }
    }
}

/// Semantic text role for dialog content lines.
///
/// All role → color mappings live here so a future theme change only needs to
/// touch `TextRole::color`.
pub enum TextRole {
    /// Default text — White.
    Normal,
    /// Highlighted / emphasized text — Yellow.
    Highlight,
    /// Muted / secondary text — DarkGray.
    Muted,
    /// Key name or short identifier — Cyan.
    Key,
    /// Error or destructive text — Red.
    Danger,
}

impl TextRole {
    pub fn color(&self) -> Color {
        match self {
            TextRole::Normal => Color::White,
            TextRole::Highlight => Color::Yellow,
            TextRole::Muted => Color::DarkGray,
            TextRole::Key => Color::Cyan,
            TextRole::Danger => Color::Red,
        }
    }
}

/// Left + right border columns (one column each side).
const BORDER_WIDTH: u16 = 2;
/// Top + bottom border rows (one row each side).
const BORDER_HEIGHT: u16 = 2;

use crate::app::{AppState, KeyCommand, ScrollState};
use crate::repo::ConflictState;
use crate::repo::{ConflictSide, UndecidedConflict, UnmarkedCause};
use crate::views::palette::Colors;
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{
        Block, Borders, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap,
    },
};

/// Handle scroll keys for a scrollable dialog overlay.
///
/// Returns `true` if the action was consumed. Maps `MoveUp`/`MoveDown` to
/// line scrolling and `PageUp`/`PageDown` to page scrolling.
pub fn handle_dialog_scroll(action: KeyCommand, scroll: &mut ScrollState) -> bool {
    match action {
        KeyCommand::MoveUp => {
            scroll.step_back();
            true
        }
        KeyCommand::MoveDown => {
            scroll.step_forward();
            true
        }
        KeyCommand::PageUp => {
            scroll.page_back();
            true
        }
        KeyCommand::PageDown => {
            scroll.page_forward();
            true
        }
        _ => false,
    }
}

/// Compute the usable inner width for content inside a dialog.
///
/// Returns the number of character columns available between the borders,
/// accounting for the terminal width constraint.
pub fn inner_width(preferred_width: u16, area_width: u16) -> usize {
    preferred_width
        .min(area_width.saturating_sub(BORDER_WIDTH * 2))
        .saturating_sub(BORDER_WIDTH) as usize
}

/// Shorten `path` to roughly `inner_width` columns, keeping its tail behind a
/// leading ellipsis (`" …tail"`). Truncates on a character boundary, so a
/// non-ASCII path never panics; for ASCII input the result is unchanged.
pub fn truncate_path_tail(path: &str, inner_width: usize) -> String {
    if path.len() + 3 > inner_width {
        let keep = inner_width.saturating_sub(3);
        let skip = path.chars().count().saturating_sub(keep);
        let tail: String = path.chars().skip(skip).collect();
        format!(" \u{2026}{tail}")
    } else {
        path.to_string()
    }
}

/// Shorten `text` to at most `width` columns, marking the cut with a trailing
/// ellipsis. Truncates on a character boundary, so non-ASCII input never panics.
///
/// The counterpart of [`truncate_path_tail`], which keeps the *end* instead:
/// what identifies a path is its filename, what identifies a commit is the
/// opening words of its summary.
pub fn truncate_summary(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let head: String = text.chars().take(width - 1).collect();
    format!("{head}\u{2026}")
}

/// Lead a conflict dialog with why the last attempt to finish it failed.
///
/// Placed directly under the heading, above the operation's own prose: it has
/// to be the first thing read, and anything below the file list can scroll out
/// of view — taking the instructions that say how to get out with it.
///
/// `what_is_left` is the way out while `paused` still has its branch checked
/// out on the commit it paused at. Otherwise both ways out refuse, so that
/// text would be untrue.
pub fn push_resume_failure(
    mut dialog: Dialog,
    app: &AppState,
    iw: usize,
    what_is_left: &str,
    paused: &ConflictState,
) -> Dialog {
    let Some(failure) = &app.resume_failure else {
        return dialog;
    };
    let what_is_left = if failure.branch_moved {
        let branch = paused
            .branch_refname
            .strip_prefix("refs/heads/")
            .unwrap_or("the branch");
        format!(
            "Enter and Esc both refuse until {branch} is checked out on {} again — or quit and run gt --clean-journal to drop the operation.",
            paused.new_tip_oid.short()
        )
    } else {
        what_is_left.to_string()
    };
    // The operation is still paused, which is not obvious from a dialog that
    // otherwise looks exactly as it did before the attempt.
    dialog = dialog
        .wrapped_styled_bold(
            " ! Could not finish — nothing was lost",
            iw.saturating_sub(1),
            TextRole::Danger,
        )
        .wrapped(&failure.why, iw.saturating_sub(1))
        .blank()
        .wrapped(&what_is_left, iw.saturating_sub(1));
    dialog
}

/// What the conflict dialog needs to know about the conflict it is showing,
/// as opposed to how to draw it.
pub struct ConflictView<'a> {
    /// Paths still carrying markers.
    pub files: &'a [std::path::PathBuf],
    /// Markers remain after the user said they were done.
    pub still_unresolved: bool,
    /// What the two sides of the conflict are, to someone reading the dialog.
    pub sides: SideNames,
    /// An attempt to finish the conflict failed. The markers are already
    /// resolved in this state, so a merge tool or editor has nothing to open.
    pub resume_failed: bool,
}

/// Names for the sides of a conflict, fit to follow "from" or "in".
pub struct SideNames {
    pub ours: String,
    pub theirs: String,
}

impl SideNames {
    /// Why `file` has no markers, whose version it is, and what the choice is.
    fn explain(&self, file: &UndecidedConflict) -> String {
        let (kept, lost) = match file.on_disk {
            ConflictSide::Ours => (&self.ours, &self.theirs),
            ConflictSide::Theirs => (&self.theirs, &self.ours),
        };
        let kind = match file.cause {
            UnmarkedCause::Binary => "Binary file",
            UnmarkedCause::Symlink => "Symbolic link",
            UnmarkedCause::OneSided => {
                return format!("Exists in {kept} but not in {lost}. Keep it, or delete it.");
            }
        };
        format!(
            "{kind}, so it has no markers. This is the version from {kept}; replace it to use the one from {lost}."
        )
    }
}

/// List the conflicting files: first those the dialog asks about, each
/// explained, then those with markers.
fn push_conflicting_files(
    mut dialog: Dialog,
    conflict: &ConflictView<'_>,
    undecided: &[UndecidedConflict],
    iw: usize,
) -> Dialog {
    // Re-stringified every frame rather than cached: truncated to the current
    // frame width, which a resize changes.
    let name = |path: &std::path::Path| truncate_path_tail(&path.display().to_string(), iw);
    dialog = dialog
        .blank()
        .styled_line("Conflicting files:", TextRole::Highlight);
    // All of them, however many: pressing Enter again accepts them.
    for file in undecided {
        dialog = dialog
            .styled_line(name(&file.path), TextRole::Danger)
            .wrapped_indent(
                &format!("   {}", conflict.sides.explain(file)),
                iw.saturating_sub(1),
            );
    }

    const MAX_MARKED: usize = 5;
    let marked: Vec<_> = conflict
        .files
        .iter()
        .filter(|path| undecided.iter().all(|file| file.path != **path))
        .collect();
    for path in marked.iter().take(MAX_MARKED) {
        dialog = dialog.styled_line(name(path), TextRole::Danger);
    }
    let extra = marked.len().saturating_sub(MAX_MARKED);
    if extra > 0 {
        dialog = dialog.styled_line(format!("... {extra} more"), TextRole::Muted);
    }
    dialog
}

/// Why continuing came back to the dialog, if it did.
fn unresolved_warning(app: &AppState, conflict: &ConflictView<'_>) -> Option<&'static str> {
    if app.asks_to_keep_undecided(conflict.still_unresolved, conflict.files) {
        Some(
            " ! Not decided yet: change or delete the files explained below, or \
             press Enter again to keep them as they are",
        )
    } else if conflict.still_unresolved {
        Some(" ! Still unresolved — fix all conflicts below before continuing")
    } else {
        None
    }
}

/// Append the shared conflict-dialog tail to `dialog` — the "still unresolved"
/// warning, the list of conflicting files, and the `Enter`/`m`/`e`/`Esc`
/// instructions — then render it under `title`.
///
/// Shared by the rebase-conflict and auto-stash-conflict dialogs so the two look
/// and behave identically; only the heading and body (already built into
/// `dialog` by the caller) differ.
pub fn render_conflict_dialog(
    app: &mut AppState,
    frame: &mut Frame,
    mut dialog: Dialog,
    conflict: ConflictView<'_>,
    preferred_width: u16,
    title: &str,
) {
    let iw = inner_width(preferred_width, frame.area().width);
    let undecided = app.undecided_files.as_deref().unwrap_or_default();
    // Above the files, which may push whatever follows them off the screen.
    if let Some(warning) = unresolved_warning(app, &conflict) {
        dialog = dialog
            .blank()
            .wrapped_styled_bold(warning, iw, TextRole::Danger);
    }
    if !conflict.files.is_empty() && !conflict.resume_failed {
        dialog = push_conflicting_files(dialog, &conflict, undecided, iw);
    }
    dialog = dialog.blank();
    // A failed resume got past the markers — `read_conflicting_files` was empty,
    // which is why it tried to finish at all — so a merge tool or editor would
    // open over nothing. What is left is retrying once whatever blocked it is
    // cleared, or giving up.
    let instructions: &[(&str, Color, &str)] = if conflict.resume_failed {
        &[
            ("Enter", Color::Green, "Try again"),
            ("Esc", Color::Red, "Abort"),
        ]
    } else {
        &[
            ("Enter", Color::Green, "Continue"),
            ("m", Color::Cyan, "Mergetool"),
            ("e", Color::Cyan, "Editor"),
            ("Esc", Color::Red, "Abort"),
        ]
    };
    dialog = dialog.instructions(instructions).blank();

    let (max_scroll, visible_height) =
        dialog.render(frame, title, preferred_width, app.dialog.offset);
    app.dialog.set_bounds(max_scroll, visible_height);
}

/// Incremental builder for a centered overlay dialog.
///
/// Chain content methods, then call [`render`][Dialog::render] to draw and
/// return `(max_scroll, visible_height)` for scroll management.
///
/// # Example
///
/// ```ignore
/// Dialog::new(DialogKind::Confirm, colors)
///     .heading("Drop this commit?", TextRole::Highlight)
///     .styled_line(format!("{short_oid}"), TextRole::Key)
///     .instructions(&[("Enter", Color::Cyan, "Confirm"), ("Esc", Color::Cyan, "Cancel")])
///     .blank()
///     .render(frame, "Confirm Drop", 60, 0);
/// ```
pub struct Dialog {
    kind: DialogKind,
    colors: Colors,
    lines: Vec<Line<'static>>,
}

impl Dialog {
    pub fn new(kind: DialogKind, colors: Colors) -> Self {
        Self {
            kind,
            colors,
            lines: Vec::new(),
        }
    }

    /// Push an empty blank line.
    pub fn blank(mut self) -> Self {
        self.lines.push(Line::from(""));
        self
    }

    /// Push a bold heading line colored by `role`, surrounded by blank lines above and below.
    ///
    /// The leading space is added automatically — pass the text without it.
    pub fn heading(mut self, text: impl Into<String>, role: TextRole) -> Self {
        self.lines.push(Line::from(""));
        self.lines.push(Line::from(Span::styled(
            format!(" {}", text.into()),
            Style::default()
                .fg(self.colors.resolve(role.color()))
                .add_modifier(Modifier::BOLD),
        )));
        self.lines.push(Line::from(""));
        self
    }

    /// Push a bold yellow section header preceded by a blank line.
    ///
    /// Unlike [`heading`][Dialog::heading], no blank is added after — the
    /// content lines follow immediately.
    pub fn section(mut self, text: impl Into<String>) -> Self {
        self.lines.push(Line::from(""));
        self.lines.push(Line::from(Span::styled(
            text.into(),
            Style::default()
                .fg(self.colors.resolve(Color::Yellow))
                .add_modifier(Modifier::BOLD),
        )));
        self
    }

    /// Push a line with the color resolved from `role` (no bold).
    ///
    /// A single leading space is added automatically as a left margin.
    pub fn styled_line(mut self, text: impl Into<String>, role: TextRole) -> Self {
        self.lines.push(Line::from(Span::styled(
            format!(" {}", text.into()),
            Style::default().fg(self.colors.resolve(role.color())),
        )));
        self
    }

    /// Push a plain unstyled line.
    pub fn plain(mut self, text: impl Into<String>) -> Self {
        self.lines.push(Line::from(Span::raw(text.into())));
        self
    }

    /// Wrap `text` and push each chunk as a raw line prefixed with a single space.
    pub fn wrapped(mut self, text: &str, width: usize) -> Self {
        for chunk in wrap_text(text, width) {
            self.lines.push(Line::from(Span::raw(format!(" {chunk}"))));
        }
        self
    }

    /// Wrap `text` with indent preservation and push each chunk as a plain
    /// raw line (leading indent preserved on continuation lines).
    pub fn wrapped_indent(mut self, text: &str, width: usize) -> Self {
        for chunk in wrap_text_indent(text, width) {
            self.lines.push(Line::from(Span::raw(chunk)));
        }
        self
    }

    /// Wrap `text` with indent preservation and push each chunk with the color resolved from `role`.
    pub fn wrapped_styled(mut self, text: &str, width: usize, role: TextRole) -> Self {
        let color = self.colors.resolve(role.color());
        for chunk in wrap_text_indent(text, width) {
            self.lines
                .push(Line::from(Span::styled(chunk, Style::default().fg(color))));
        }
        self
    }

    /// Like [`wrapped_styled`][Dialog::wrapped_styled] but also applies the `BOLD` modifier.
    pub fn wrapped_styled_bold(mut self, text: &str, width: usize, role: TextRole) -> Self {
        let color = self.colors.resolve(role.color());
        for chunk in wrap_text_indent(text, width) {
            self.lines.push(Line::from(Span::styled(
                chunk,
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            )));
        }
        self
    }

    /// Push a two-span key-binding line: `key` rendered in Cyan, `desc` in
    /// the default color.
    pub fn key_binding(mut self, key: &str, desc: &str) -> Self {
        self.lines.push(Line::from(vec![
            Span::styled(
                key.to_string(),
                Style::default().fg(self.colors.resolve(Color::Cyan)),
            ),
            Span::raw(desc.to_string()),
        ]));
        self
    }

    /// Push a centered line of key-hint pairs `(key, color, desc)`.
    ///
    /// Each hint is rendered as a colored `key ` span followed by a raw `desc`
    /// span; consecutive hints are separated by three spaces.
    pub fn instructions(mut self, hints: &[(&str, Color, &str)]) -> Self {
        let mut spans = Vec::new();
        for (i, &(key, color, desc)) in hints.iter().enumerate() {
            spans.push(Span::styled(
                format!("{key} "),
                Style::default().fg(self.colors.resolve(color)),
            ));
            if i + 1 < hints.len() {
                spans.push(Span::raw(format!("{desc}   ")));
            } else {
                spans.push(Span::raw(desc.to_string()));
            }
        }
        self.lines
            .push(Line::from(spans).alignment(Alignment::Center));
        self
    }

    /// Push an arbitrary pre-built line (escape hatch for complex multi-span
    /// lines not covered by the other methods).
    pub fn push_line(mut self, line: Line<'static>) -> Self {
        self.lines.push(line);
        self
    }

    /// Render the dialog as a centered overlay and return `(max_scroll,
    /// visible_height)` for scroll management.
    pub fn render(
        self,
        frame: &mut Frame,
        title: &str,
        preferred_width: u16,
        scroll_offset: usize,
    ) -> (usize, usize) {
        let border_color = self.colors.resolve(self.kind.border_color());
        let bg_color = self.colors.resolve(Color::Black);
        let area = frame.area();
        let dialog_width = preferred_width.min(area.width.saturating_sub(BORDER_WIDTH * 2));

        let padded_title = format!(" {title} ");
        let paragraph = Paragraph::new(self.lines)
            .block(
                Block::default()
                    .title(padded_title.as_str())
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(border_color))
                    .style(Style::default().bg(bg_color)),
            )
            .alignment(Alignment::Left)
            .wrap(Wrap { trim: false });

        // Measure the content *after* wrapping at the inner width. Using the
        // logical line count would undercount any line wider than the dialog
        // (it occupies several rows once wrapped), which previously left the
        // lower rows clipped by the border and unreachable by scrolling.
        // `line_count` shares the renderer's word-wrapper and includes the
        // block's top/bottom border rows, so subtract them for the bare height.
        let inner_width = dialog_width.saturating_sub(BORDER_WIDTH);
        let content_height = paragraph
            .line_count(inner_width)
            .saturating_sub(BORDER_HEIGHT as usize);

        let dialog_height =
            (content_height as u16 + BORDER_HEIGHT).min(area.height.saturating_sub(BORDER_HEIGHT));
        let inner_height = dialog_height.saturating_sub(BORDER_HEIGHT) as usize;
        let max_scroll = content_height.saturating_sub(inner_height);
        let scroll_offset = scroll_offset.min(max_scroll);

        let dialog_x = area.x + (area.width.saturating_sub(dialog_width)) / 2;
        let dialog_y = area.y + (area.height.saturating_sub(dialog_height)) / 2;
        let dialog_area = Rect {
            x: dialog_x,
            y: dialog_y,
            width: dialog_width,
            height: dialog_height,
        };

        frame.render_widget(Clear, dialog_area);
        frame.render_widget(paragraph.scroll((scroll_offset as u16, 0)), dialog_area);

        if max_scroll > 0 && dialog_height > BORDER_HEIGHT {
            let scrollbar_area = Rect {
                x: dialog_area.x + dialog_area.width.saturating_sub(1),
                y: dialog_area.y + 1,
                width: 1,
                height: dialog_area.height.saturating_sub(BORDER_HEIGHT),
            };
            render_dialog_scrollbar(
                frame,
                scrollbar_area,
                scroll_offset,
                content_height,
                inner_height,
            );
        }

        (max_scroll, inner_height)
    }
}

/// Draw a vertical scrollbar track+thumb inside a 1-column-wide area.
fn render_dialog_scrollbar(
    frame: &mut Frame,
    area: Rect,
    scroll_offset: usize,
    total_lines: usize,
    visible_height: usize,
) {
    if area.height == 0 || total_lines == 0 {
        return;
    }
    let max_scroll = total_lines.saturating_sub(visible_height);
    let mut state = ScrollbarState::new(max_scroll).position(scroll_offset);
    let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(Some("│"));
    frame.render_stateful_widget(scrollbar, area, &mut state);
}

/// Word-wrap `text` to at most `width` display columns per line.
///
/// Breaks at the last space within the allowed width; falls back to a hard
/// break at `width` characters when no space is found. Always returns at
/// least one element.
fn wrap_text(text: &str, width: usize) -> Vec<String> {
    if width == 0 || text.is_empty() {
        return vec![text.to_string()];
    }
    let mut result = Vec::new();
    let mut remaining = text;
    while remaining.chars().count() > width {
        let byte_limit = remaining
            .char_indices()
            .nth(width)
            .map(|(i, _)| i)
            .unwrap_or(remaining.len());
        let break_at = remaining[..byte_limit]
            .rfind(' ')
            .filter(|&p| p > 0)
            .unwrap_or(byte_limit);
        result.push(remaining[..break_at].to_string());
        remaining = remaining[break_at..].trim_start_matches(' ');
    }
    result.push(remaining.to_string());
    result
}

/// Like `wrap_text`, but preserves the leading whitespace of the first line
/// as a hanging indent on all continuation lines so wrapped text stays
/// visually grouped under its first line.
fn wrap_text_indent(text: &str, width: usize) -> Vec<String> {
    let unindented = text.trim_start_matches(' ');
    let indent = &text[..text.len() - unindented.len()];
    wrap_text(unindented, width.saturating_sub(indent.len()))
        .into_iter()
        .map(|chunk| format!("{indent}{chunk}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_indented_text_wraps_within_the_width() {
        assert_eq!(
            wrap_text_indent("  aaa bbb ccc ddd", 10),
            ["  aaa bbb", "  ccc ddd"]
        );
        for line in wrap_text_indent("   one two three four five six", 11) {
            assert!(line.len() <= 11, "{line:?}");
        }
    }
}
