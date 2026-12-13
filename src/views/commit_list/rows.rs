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

//! The commit list's table rows, and the styles that tell the selection,
//! the source of a squash or move, and its candidates apart.

use ratatui::{
    style::{Color, Style},
    text::Span,
    widgets::{Cell, Row},
};

use super::layout::LayoutInfo;
use super::search;
use crate::app::{AppMode, AppState, is_noop_move};
use crate::fragmap::CommitPos;
use crate::views::hunk_groups;

// Foreground color for synthetic working-tree rows (staged / unstaged).
// Applied when the row is not selected so they are visually distinct from commits.
const COLOR_SYNTHETIC_LABEL: Color = Color::Cyan;

// Colors shared across action modes (squash, move, …) for source, target, and insert-point rows.
const COLOR_ACTION_SOURCE_BG: Color = Color::Rgb(0, 120, 120);

const COLOR_ACTION_TARGET_BG: Color = Color::Rgb(0, 40, 50);

const COLOR_ACTION_INSERT_BG: Color = Color::Rgb(40, 40, 100);

/// Convert a visual row index (0 = top of list) to the fragmap matrix index.
/// When the list is in reverse order the index is mirrored.
fn fragmap_index(app: &AppState, visual_idx: usize) -> usize {
    if app.list.reverse {
        app.list
            .rows()
            .len()
            .saturating_sub(1)
            .saturating_sub(visual_idx)
    } else {
        visual_idx
    }
}

/// The commit the rows are drawn against: the selection, or the source of a
/// squash or move being set up.
#[derive(Clone, Copy)]
pub(super) enum Focus {
    Normal,
    Squash {
        source_idx: usize,
    },
    Move {
        source_idx: usize,
        insert_before: usize,
    },
}

impl Focus {
    pub(super) fn of(mode: &AppMode) -> Self {
        match *mode {
            AppMode::SquashSelect { source_index, .. } => Focus::Squash {
                source_idx: source_index,
            },
            AppMode::MoveSelect {
                source_index,
                insert_before,
            } => Focus::Move {
                source_idx: source_index,
                insert_before,
            },
            _ => Focus::Normal,
        }
    }

    /// The commit a squash or move would take, if one is being set up.
    fn source(self) -> Option<usize> {
        match self {
            Focus::Normal => None,
            Focus::Squash { source_idx } | Focus::Move { source_idx, .. } => Some(source_idx),
        }
    }

    /// The text style a row's role decides outright, before its fragmap
    /// relation to the focused commit gets a say.
    fn role_style(self, commit_idx: usize, is_selected: bool, is_synthetic: bool) -> Option<Style> {
        match self {
            Focus::Squash { source_idx } if commit_idx == source_idx => {
                Some(Style::new().fg(Color::White))
            }
            // Later commits are out of reach, and a working-tree row is not
            // something another row's changes can be folded into.
            Focus::Squash { source_idx } if commit_idx > source_idx || is_synthetic => {
                Some(Style::new().fg(Color::DarkGray))
            }
            Focus::Move { source_idx, .. } if commit_idx == source_idx => {
                Some(Style::new().fg(Color::DarkGray))
            }
            Focus::Normal if is_selected => Some(Style::default()),
            _ if is_synthetic => Some(Style::new().fg(COLOR_SYNTHETIC_LABEL)),
            _ => None,
        }
    }

    /// Where the move separator row goes, unless the position would leave
    /// the commit where it is.
    pub(super) fn move_separator(self) -> Option<usize> {
        match self {
            Focus::Move {
                source_idx,
                insert_before,
            } if !is_noop_move(source_idx, insert_before) => Some(insert_before),
            _ => None,
        }
    }
}

/// Build all visible table rows.
pub(super) fn build_rows<'a>(app: &AppState, layout: &LayoutInfo) -> Vec<Row<'a>> {
    let display_commits: Vec<&crate::CommitInfo> = if app.list.reverse {
        app.list.commits().rev().collect()
    } else {
        app.list.commits().collect()
    };
    let end = (layout.scroll_offset + layout.commit_rows).min(display_commits.len());
    let visible_commits = &display_commits[layout.scroll_offset.min(end)..end];

    let focus = Focus::of(&app.mode);
    let rows_builder = RowBuilder {
        app,
        layout,
        focus,
        focus_idx_in_fragmap: fragmap_index(
            app,
            focus.source().unwrap_or(app.list.selection_index),
        ),
    };
    let separator = focus.move_separator();

    let mut rows: Vec<Row<'a>> = Vec::new();
    for (visible_index, commit) in visible_commits.iter().enumerate() {
        let visual_index = layout.scroll_offset + visible_index;
        if separator == Some(fragmap_index(app, visual_index)) {
            rows.push(rows_builder.move_separator_row());
        }
        rows.push(rows_builder.commit_row(commit, visual_index));
    }
    // Moving to the very end puts the separator after the last commit.
    if separator.is_some_and(|at| {
        at >= layout.scroll_offset + visible_commits.len() && at == app.list.rows().len()
    }) {
        rows.push(rows_builder.move_separator_row());
    }
    rows
}

/// What every row of one frame is built against.
struct RowBuilder<'s> {
    app: &'s AppState,
    layout: &'s LayoutInfo,
    focus: Focus,
    /// Fragmap index of the commit whose clusters the fragmap cells highlight.
    focus_idx_in_fragmap: usize,
}

impl RowBuilder<'_> {
    fn commit_row<'a>(&self, commit: &crate::CommitInfo, visual_index: usize) -> Row<'a> {
        let app = self.app;
        let commit_idx_in_fragmap = fragmap_index(app, visual_index);
        // In MoveSelect mode the separator row is the visual "selection"; commit
        // rows must never receive is_selected so the fragmap cell highlight
        // tracks the separator, not the scroll anchor.
        let is_selected = !matches!(self.focus, Focus::Move { .. })
            && visual_index == self.layout.visual_selection;
        let text_style = self.text_style(
            commit_idx_in_fragmap,
            is_selected,
            commit.oid.is_synthetic(),
        );
        let text_cell_style = app.colors.resolve_style(self.highlight(
            text_style,
            commit_idx_in_fragmap,
            is_selected,
        ));

        let row_match = search::row_match_style(app, CommitPos(commit_idx_in_fragmap));
        let mut cells = vec![
            Cell::from(Span::styled(
                commit.oid.short().to_string(),
                row_match.unwrap_or(text_cell_style),
            )),
            Cell::from(search::summary_line(
                app,
                commit,
                text_cell_style,
                row_match,
            )),
        ];
        if let Some(ref fragmap) = app.fragmap
            && !self.layout.display_clusters.is_empty()
        {
            cells.push(hunk_groups::build_fragmap_cell(
                fragmap,
                commit_idx_in_fragmap,
                self.focus_idx_in_fragmap,
                &self.layout.display_clusters,
                is_selected,
                app.theme.as_theme(),
                app.colors,
            ));
        }
        Row::new(cells)
    }

    /// The text style of a commit row before its highlight: what its role
    /// decides, or else how its fragmap relates it to the focused commit.
    fn text_style(&self, commit_idx: usize, is_selected: bool, is_synthetic: bool) -> Style {
        let app = self.app;
        self.focus
            .role_style(commit_idx, is_selected, is_synthetic)
            .unwrap_or_else(|| {
                let anchor = self.focus.source().unwrap_or(app.list.selection_index);
                app.fragmap.as_ref().map_or(Style::default(), |fm| {
                    hunk_groups::commit_text_style(fm, anchor, commit_idx, app.theme.as_theme())
                })
            })
    }

    /// The source of a squash or move gets a teal background; the selection
    /// gets reversed, over a subtle target tint while picking a squash target.
    fn highlight(
        &self,
        text_style: Style,
        commit_idx_in_fragmap: usize,
        is_selected: bool,
    ) -> Style {
        if self.focus.source() == Some(commit_idx_in_fragmap) {
            text_style.fg(Color::White).bg(COLOR_ACTION_SOURCE_BG)
        } else if !is_selected {
            text_style
        } else if matches!(self.focus, Focus::Squash { .. }) {
            text_style.bg(COLOR_ACTION_TARGET_BG).reversed()
        } else {
            text_style.reversed()
        }
    }

    /// The styled "▶ move here" separator row for MoveSelect mode.
    fn move_separator_row<'a>(&self) -> Row<'a> {
        let app = self.app;
        let source = self
            .focus
            .source()
            .and_then(|idx| app.list.rows().get(idx))
            .map(|row| &row.commit);
        let short_oid = source.map(|c| c.oid.short()).unwrap_or("?");

        let style = app
            .colors
            .resolve_style(Style::new().fg(Color::White).bg(COLOR_ACTION_INSERT_BG));
        let label = format!("▶ move {} here", short_oid);

        let mut cells = vec![
            Cell::from(Span::styled("", style)),
            Cell::from(Span::styled(label, style)),
        ];
        if !self.layout.display_clusters.is_empty() {
            cells.push(Cell::from(Span::styled("", style)).style(style));
        }
        Row::new(cells)
    }
}
