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

//! The commit list view: what its keys do, and drawing it from the parts its
//! submodules lay out, build and render.

mod footer;
mod layout;
mod rows;
mod search;

pub use footer::{footer_height, render_footer};
pub use search::handle_search_event;

use layout::{LayoutInfo, SHA_COL_WIDTH, compute_layout};
use rows::build_rows;

use super::hunk_groups;
use crate::VirtualOid;
use crate::app::search::SearchDirection;
use crate::app::{AppAction, AppState, KeyCommand};
use crate::views::palette::Colors;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Cell, Paragraph, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Table},
};

/// Handle an action while in CommitList mode.
pub fn handle_key(action: KeyCommand, app: &mut AppState) -> AppAction {
    // Resolve the display order once, so every arm below moves the selection
    // toward the oldest or newest commit without restating the mirroring.
    match action.with_vertical_mirroring(app.list.reverse) {
        KeyCommand::MoveUp => {
            app.list.move_up();
            AppAction::Handled
        }
        KeyCommand::MoveDown => {
            app.list.move_down();
            AppAction::Handled
        }
        KeyCommand::PageUp => {
            app.list.select_page_up();
            AppAction::Handled
        }
        KeyCommand::PageDown => {
            app.list.select_page_down();
            AppAction::Handled
        }
        KeyCommand::HalfPageUp => {
            app.list.select_half_page_up();
            AppAction::Handled
        }
        KeyCommand::HalfPageDown => {
            app.list.select_half_page_down();
            AppAction::Handled
        }
        KeyCommand::JumpToTop => {
            app.list.jump_to_first();
            AppAction::Handled
        }
        KeyCommand::JumpToBottom => {
            app.list.jump_to_last();
            AppAction::Handled
        }
        KeyCommand::ScrollLeft => {
            app.scroll_fragmap_left();
            AppAction::Handled
        }
        KeyCommand::ScrollRight => {
            app.scroll_fragmap_right();
            AppAction::Handled
        }
        KeyCommand::ScrollToLeftEdge => {
            app.scroll_fragmap_to_left();
            AppAction::Handled
        }
        KeyCommand::ScrollToRightEdge => {
            app.scroll_fragmap_to_right();
            AppAction::Handled
        }
        KeyCommand::NavFileNext | KeyCommand::NavFilePrev | KeyCommand::TogglePickerItem => {
            AppAction::Handled
        }
        KeyCommand::ToggleDetail | KeyCommand::Confirm => {
            app.toggle_detail_view();
            AppAction::LoadDetailDiff
        }
        KeyCommand::ShowHelp => {
            app.toggle_help();
            AppAction::Handled
        }
        KeyCommand::OperationMenu => {
            app.enter_operation_select();
            AppAction::Handled
        }
        KeyCommand::Split => {
            app.enter_split_select();
            AppAction::Handled
        }
        KeyCommand::Squash => {
            app.enter_squash_select();
            AppAction::Handled
        }
        KeyCommand::Fixup => {
            app.enter_fixup_select();
            AppAction::Handled
        }
        KeyCommand::Autofixup => AppAction::PrepareAutofixupConfirm,
        KeyCommand::Drop => {
            let Some(commit) = app.selected_real_commit("drop") else {
                return AppAction::Handled;
            };
            AppAction::PrepareDropConfirm {
                commit_oid: commit.oid.expect_real_oid(),
                commit_summary: commit.summary.clone(),
            }
        }
        KeyCommand::Reword => {
            let Some(commit) = app.selected_real_commit("reword") else {
                return AppAction::Handled;
            };
            AppAction::PrepareReword {
                commit_oid: commit.oid.expect_real_oid(),
            }
        }
        KeyCommand::Edit => {
            let Some(commit) = app.selected_real_commit("edit") else {
                return AppAction::Handled;
            };
            AppAction::ExecuteEdit {
                commit_oid: commit.oid.expect_real_oid(),
                commit_summary: commit.summary.clone(),
            }
        }
        KeyCommand::Refresh => AppAction::ReloadCommits,
        KeyCommand::Quit => {
            if app.list.search.state.active {
                app.list.search.clear();
                AppAction::Handled
            } else {
                AppAction::Quit
            }
        }
        KeyCommand::Search => {
            app.list.start_search();
            AppAction::Handled
        }
        KeyCommand::SearchNext => {
            app.list.step_search(SearchDirection::Next);
            AppAction::Handled
        }
        KeyCommand::SearchPrev => {
            app.list.step_search(SearchDirection::Prev);
            AppAction::Handled
        }
        KeyCommand::Move => {
            app.enter_move_select();
            AppAction::Handled
        }
        KeyCommand::StageAll => {
            if app.selected_synthetic_row_is(VirtualOid::Unstaged, "stage all tracked changes") {
                AppAction::StageAll
            } else {
                AppAction::Handled
            }
        }
        KeyCommand::UnstageAll => {
            if app.selected_synthetic_row_is(VirtualOid::Staged, "unstage all changes") {
                AppAction::UnstageAll
            } else {
                AppAction::Handled
            }
        }
        KeyCommand::CommitStaged => {
            if app.selected_synthetic_row_is(VirtualOid::Staged, "commit staged changes") {
                AppAction::PrepareCommitStaged
            } else {
                AppAction::Handled
            }
        }
        KeyCommand::ScrollListUp => {
            app.list.scroll_up();
            AppAction::Handled
        }
        KeyCommand::ScrollListDown => {
            app.list.scroll_down();
            AppAction::Handled
        }
        KeyCommand::Undo => AppAction::Undo,
        KeyCommand::Redo => AppAction::Redo,
        KeyCommand::Mergetool
        | KeyCommand::OpenEditor
        | KeyCommand::None
        | KeyCommand::ForceQuit
        | KeyCommand::Suspend
        | KeyCommand::NextMatchingCommit
        | KeyCommand::PrevMatchingCommit
        | KeyCommand::IncreaseContext
        | KeyCommand::DecreaseContext => AppAction::Handled,
        KeyCommand::SeparatorLeft => {
            app.separator_offset = app.separator_offset.saturating_sub(4);
            AppAction::Handled
        }
        KeyCommand::SeparatorRight => {
            app.separator_offset = app.separator_offset.saturating_add(4);
            AppAction::Handled
        }
    }
}

const HEADER_STYLE: Style = Style::new().fg(Color::White).bg(Color::Green);

const SEPARATOR_STYLE: Style = Style::new().fg(Color::White).bg(Color::Blue);

/// Render the commit list view.
///
/// Takes application state and renders the commit list to the terminal frame.
/// If `area` is provided, uses that instead of the full frame area.
pub fn render(app: &mut AppState, frame: &mut Frame) {
    render_in_area(app, frame, frame.area());
}

/// Render the commit list view in a specific area, without showing fragmap columns
/// or the footer. The fragmap is still used for row coloring; only the column
/// display is suppressed. Used by the detail-panel split view where fragmap
/// columns would be out of place, and whose footer spans both panels.
pub fn render_in_area_without_fragmap_cols(app: &mut AppState, frame: &mut Frame, area: Rect) {
    // Hide fragmap only for layout (column sizing) so no fragmap columns appear;
    // restore it before build_rows so commit_text_style still gets fragmap colors.
    let saved_fragmap = app.fragmap.take();
    let layout = compute_layout(app, area, 0);
    app.fragmap = saved_fragmap;
    render_in_area_with_layout(app, frame, layout);
}

/// Returns the x-coordinate of the fragmap "│" separator as it would be
/// rendered when the commit list occupies `area`, or `None` when no fragmap
/// clusters are visible (no data to split on).
///
/// As a side effect, updates `app.separator_offset` to the clamped value for
/// this area — the same value that `render_in_area` would produce. The
/// viewport is explicitly *not* a side effect: this layout is measured with
/// the fragmap present, while the split view draws the list without it, so the
/// two disagree about the horizontal scrollbar's row and this one's height
/// belongs to a frame that is never drawn.
pub fn compute_fragmap_sep_x(app: &mut AppState, area: Rect) -> Option<u16> {
    app.fragmap.as_ref()?;
    let saved_viewport = app.list.viewport_snapshot();
    let layout = compute_layout(app, area, footer_height(app, area));
    app.list.restore_viewport(saved_viewport);
    if layout.fragmap_col_width == 0 {
        return None;
    }
    let content_x = if layout.has_v_scrollbar {
        area.x + 1
    } else {
        area.x
    };
    Some(content_x + SHA_COL_WIDTH + 1 + layout.title_width)
}

/// Render the commit list view in a specific area.
pub fn render_in_area(app: &mut AppState, frame: &mut Frame, area: Rect) {
    let layout = compute_layout(app, area, footer_height(app, area));
    render_in_area_with_layout(app, frame, layout);
}

fn render_in_area_with_layout(app: &mut AppState, frame: &mut Frame, layout: LayoutInfo) {
    let header = build_header(&layout, app.colors);
    let rows = build_rows(app, &layout);

    let constraints = build_constraints(&layout);

    let (scrollbar_area, content_area) = if layout.has_v_scrollbar {
        let [sb, content] = Layout::horizontal([Constraint::Length(1), Constraint::Min(0)])
            .areas(layout.table_area);
        (Some(sb), content)
    } else {
        (None, layout.table_area)
    };

    let table = Table::new(rows, constraints).header(header);
    frame.render_widget(table, content_area);

    let sep_x = content_area.x + SHA_COL_WIDTH + 1 + layout.title_width;

    if layout.fragmap_col_width > 0 {
        let sep_height = if layout.h_scrollbar_area.is_some() {
            content_area.height + 1
        } else {
            content_area.height
        };
        let sep_area = Rect {
            x: sep_x,
            y: content_area.y,
            width: 1,
            height: sep_height,
        };
        let sep_style = app.colors.resolve_style(SEPARATOR_STYLE);
        let sep_lines: Vec<Line> = (0..sep_height)
            .map(|_| Line::from(Span::styled("│", sep_style)))
            .collect();
        frame.render_widget(Paragraph::new(sep_lines), sep_area);
    }

    if let Some(sb_area) = scrollbar_area {
        render_vertical_scrollbar(frame, sb_area, &layout, app.list.rows().len());
    }

    render_footer(frame, app, layout.footer_area);

    if let Some(search_bar_area) = layout.search_bar_area {
        search::render_bar(frame, app, search_bar_area);
    }

    if let Some(hs_area) = layout.h_scrollbar_area {
        hunk_groups::render_horizontal_scrollbar(
            frame,
            hs_area,
            sep_x + 1,
            layout.fragmap_col_width,
            layout.visible_clusters.len(),
            layout.fragmap_available_width,
            layout.h_scroll_offset,
        );
    }
}

fn build_header(layout: &LayoutInfo, colors: Colors) -> Row<'static> {
    let cells = if layout.fragmap_col_width > 0 {
        vec![
            Cell::from("SHA"),
            Cell::from("Title"),
            Cell::from("Hunk groups"),
        ]
    } else {
        vec![Cell::from("SHA"), Cell::from("Title")]
    };
    Row::new(cells).style(colors.resolve_style(HEADER_STYLE))
}

fn build_constraints(layout: &LayoutInfo) -> Vec<Constraint> {
    if layout.fragmap_col_width > 0 {
        vec![
            Constraint::Length(SHA_COL_WIDTH),
            Constraint::Length(layout.title_width),
            Constraint::Min(layout.fragmap_col_width),
        ]
    } else {
        // Min(0) for title: SHA's Length(10) always wins over the title column
        // so the SHA is never squished when the panel is narrow (e.g. the left
        // sub-panel in CommitDetail view).
        vec![Constraint::Length(SHA_COL_WIDTH), Constraint::Min(0)]
    }
}

fn render_vertical_scrollbar(
    frame: &mut Frame,
    sb_area: Rect,
    layout: &LayoutInfo,
    commit_count: usize,
) {
    let mut state =
        ScrollbarState::new(commit_count.saturating_sub(1)).position(layout.visual_selection);

    let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalLeft)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(Some("│"));

    let data_area = Rect {
        y: sb_area.y + 1,
        height: layout.available_height as u16,
        ..sb_area
    };
    frame.render_stateful_widget(scrollbar, data_area, &mut state);
}
