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

//! The line below the commit list: a status message, the squash or move
//! being set up, or the selected commit's position.

use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};

use crate::app::{AppMode, AppState, StatusKind};

const FOOTER_STYLE: Style = Style::new().fg(Color::White).bg(Color::Blue);

/// Rows the footer takes in a frame of `area`: one, or as many as a status
/// message wraps to, up to a third of the frame so the list keeps the rest.
pub fn footer_height(app: &AppState, area: Rect) -> u16 {
    let Some(msg) = &app.status.message else {
        return 1;
    };
    let wrapped = status_paragraph(msg).line_count(status_text_width(area));
    let cap = (area.height / 3).max(1);
    u16::try_from(wrapped).unwrap_or(u16::MAX).clamp(1, cap)
}

/// A column of margin on each side of a status message, on every line it wraps
/// to.
fn status_text_width(area: Rect) -> u16 {
    area.width.saturating_sub(2)
}

fn status_paragraph(msg: &str) -> Paragraph<'_> {
    Paragraph::new(msg).wrap(Wrap { trim: false })
}

pub fn render_footer(frame: &mut Frame, app: &AppState, area: Rect) {
    if area.is_empty() {
        return;
    }
    if let Some(msg) = &app.status.message {
        render_status_footer(frame, app, msg, area);
    } else if let Some(footer) = ActionFooter::for_mode(&app.mode) {
        render_action_footer(frame, app, area, &footer);
    } else {
        render_position_footer(frame, app, area);
    }
}

fn render_status_footer(frame: &mut Frame, app: &AppState, msg: &str, area: Rect) {
    let (fg, bg) = match app.status.kind {
        StatusKind::Success => (Color::White, Color::Green),
        StatusKind::Error => (Color::White, Color::Red),
        StatusKind::Notice => (Color::White, Color::Blue),
    };
    let style = app.colors.resolve_style(Style::new().fg(fg).bg(bg));
    frame.render_widget(Paragraph::new("").style(style), area);
    let text_area = Rect {
        x: area.x + 1,
        width: status_text_width(area),
        ..area
    };
    let footer = status_paragraph(msg).style(style);
    let clipped = footer.line_count(text_area.width) > usize::from(text_area.height);
    frame.render_widget(footer, text_area);
    if clipped && !text_area.is_empty() {
        mark_cut_off(frame.buffer_mut(), text_area);
    }
}

/// The selected commit's full SHA and position, and the help hint or an
/// update notice.
fn render_position_footer(frame: &mut Frame, app: &AppState, area: Rect) {
    let footer_style = app.colors.resolve_style(FOOTER_STYLE);

    // When the background check found a newer release, the notice takes over the
    // right-hand hint slot (highlighted); otherwise show the usual help hint.
    let (hint, hint_style) = match &app.update_notice {
        Some(notice) => (
            notice.as_str(),
            footer_style
                .fg(app.colors.resolve(Color::Yellow))
                .add_modifier(Modifier::BOLD),
        ),
        None => (
            "Press 'h' for help",
            footer_style.add_modifier(Modifier::DIM),
        ),
    };
    let left = if app.list.rows().is_empty() {
        String::from("No commits")
    } else {
        let commit = &app.list.rows()[app.list.selection_index].commit;
        let position = app.list.rows().len() - app.list.selection_index;
        format!(
            " {} {}/{}",
            commit.oid.long(),
            position,
            app.list.rows().len()
        )
    };
    let width = area.width as usize;
    let left_len = left.len();
    let hint_len = hint.len();
    const MIN_GAP: usize = 2;
    const RIGHT_PAD: usize = 1;
    let line = if left_len + MIN_GAP + hint_len + RIGHT_PAD <= width {
        let padding = width - left_len - hint_len - RIGHT_PAD;
        Line::from(vec![
            Span::styled(left, footer_style),
            Span::styled(" ".repeat(padding), footer_style),
            Span::styled(hint, hint_style),
            Span::styled(" ".repeat(RIGHT_PAD), footer_style),
        ])
    } else {
        Line::from(Span::styled(left, footer_style))
    };
    let footer = Paragraph::new(line).style(footer_style);
    frame.render_widget(footer, area);
}

/// End the last line of `area` in an ellipsis, right after its text, or over
/// its last character when the line is full.
fn mark_cut_off(buf: &mut ratatui::buffer::Buffer, area: Rect) {
    let y = area.bottom() - 1;
    let Some((last, width)) = (area.left()..area.right()).rev().find_map(|x| {
        let width = Span::raw(buf[(x, y)].symbol()).width() as u16;
        (buf[(x, y)].symbol().trim() != "").then_some((x, width))
    }) else {
        buf[(area.left(), y)].set_symbol("\u{2026}");
        return;
    };
    let at = if last + width < area.right() {
        last + width
    } else {
        // A wide character's trailing cell must not keep half a glyph.
        for x in last + 1..area.right() {
            buf[(x, y)].set_symbol(" ");
        }
        last
    };
    buf[(at, y)].set_symbol("\u{2026}");
}

const ACTION_FOOTER_STYLE: Style = Style::new().fg(Color::White).bg(Color::Cyan);

const ACTION_FOOTER_ACCENT: Style = Style::new().fg(Color::Gray).bg(Color::Cyan);

/// The footer of a squash or move being set up: what it is, the commit it
/// takes, and the keys that finish it.
struct ActionFooter {
    label: &'static str,
    source_index: usize,
    /// Follows the quoted summary, such as " into…".
    after_summary: &'static str,
    hints: &'static [(&'static str, &'static str)],
}

impl ActionFooter {
    fn for_mode(mode: &AppMode) -> Option<Self> {
        match *mode {
            AppMode::SquashSelect {
                source_index,
                squash_mode,
            } => Some(ActionFooter {
                label: squash_mode.label(),
                source_index,
                after_summary: " into\u{2026}",
                hints: &[
                    ("n", " target \u{b7} "),
                    ("Enter", " confirm \u{b7} "),
                    ("Esc", " cancel"),
                ],
            }),
            AppMode::MoveSelect { source_index, .. } => Some(ActionFooter {
                label: "Move",
                source_index,
                after_summary: "",
                hints: &[
                    ("\u{2191}/\u{2193}", " pick position \u{b7} "),
                    ("Enter", " confirm \u{b7} "),
                    ("Esc", " cancel"),
                ],
            }),
            _ => None,
        }
    }
}

fn render_action_footer(frame: &mut Frame, app: &AppState, area: Rect, footer: &ActionFooter) {
    let &ActionFooter {
        label,
        source_index,
        after_summary,
        hints,
    } = footer;
    let Some(source) = app.list.rows().get(source_index).map(|row| &row.commit) else {
        return;
    };

    let footer_style = app.colors.resolve_style(ACTION_FOOTER_STYLE);
    let accent_style = app.colors.resolve_style(ACTION_FOOTER_ACCENT);

    let short_oid = source.oid.short();

    // Counted in characters, like the summary below: the separator and the
    // arrow keys in the hints are multi-byte, so a byte length over-counts a
    // budget that is really terminal columns and truncates earlier than needed.
    let hints_len: usize = " \u{b7} ".chars().count()
        + hints
            .iter()
            .map(|(k, d)| k.chars().count() + d.chars().count())
            .sum::<usize>();
    let max_summary_len = (area.width as usize)
        .saturating_sub(label.chars().count() + 2)
        .saturating_sub(short_oid.chars().count())
        .saturating_sub(3 + after_summary.chars().count())
        .saturating_sub(hints_len);

    // Counted and cut in characters, not bytes. `max_summary_len` is a budget of
    // terminal columns, so measuring a summary in bytes both truncates accented
    // text earlier than it needs to and cuts inside a multi-byte character,
    // which panics.
    let summary = if source.summary.chars().count() > max_summary_len && max_summary_len > 3 {
        let kept: String = source.summary.chars().take(max_summary_len - 1).collect();
        format!("{kept}\u{2026}")
    } else {
        source.summary.clone()
    };

    let mut spans = vec![
        Span::styled(format!(" {label} "), footer_style),
        Span::styled(short_oid.to_string(), accent_style),
        Span::styled(format!(" \"{summary}\"{after_summary}"), footer_style),
        Span::styled(" \u{b7} ", footer_style),
    ];

    for (key, description) in hints {
        spans.push(Span::styled(key.to_string(), accent_style));
        spans.push(Span::styled(description.to_string(), footer_style));
    }

    let footer = Paragraph::new(Line::from(spans)).style(footer_style);
    frame.render_widget(footer, area);
}
