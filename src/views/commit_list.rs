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

// Commit list view rendering

mod search;

pub use search::handle_search_event;

use super::hunk_groups;
use crate::VirtualOid;
use crate::app::search::SearchDirection;
use crate::app::{AppAction, AppMode, AppState, KeyCommand, StatusKind, is_noop_move};
use crate::fragmap::{CommitPos, TouchKind};
use crate::views::palette::Colors;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Cell, Paragraph, Row, Scrollbar, ScrollbarOrientation, ScrollbarState, Table, Wrap},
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
const FOOTER_STYLE: Style = Style::new().fg(Color::White).bg(Color::Blue);
const SEPARATOR_STYLE: Style = Style::new().fg(Color::White).bg(Color::Blue);

// Foreground color for synthetic working-tree rows (staged / unstaged).
// Applied when the row is not selected so they are visually distinct from commits.
const COLOR_SYNTHETIC_LABEL: Color = Color::Cyan;

// Colors shared across action modes (squash, move, …) for source, target, and insert-point rows.
const COLOR_ACTION_SOURCE_BG: Color = Color::Rgb(0, 120, 120);
const COLOR_ACTION_TARGET_BG: Color = Color::Rgb(0, 40, 50);
const COLOR_ACTION_INSERT_BG: Color = Color::Rgb(40, 40, 100);

/// Width of the SHA column in the commit table.
const SHA_COL_WIDTH: u16 = 10;

/// Number of single-character column gaps between SHA, title, and fragmap columns.
const COL_GAPS: u16 = 2;

/// Minimum title column width reserved when computing natural fragmap space.
const MIN_TITLE_WIDTH: u16 = 20;

/// Maximum width for the title column, keeping fragmap adjacent to titles.
const MAX_TITLE_WIDTH: u16 = 60;

/// Pre-computed layout information shared between rendering functions.
struct LayoutInfo {
    table_area: Rect,
    footer_area: Rect,
    h_scrollbar_area: Option<Rect>,
    search_bar_area: Option<Rect>,
    available_height: usize,
    /// Rows the commit list itself may draw: `available_height`, less the row a
    /// move separator takes.
    commit_rows: usize,
    has_v_scrollbar: bool,
    visible_clusters: Vec<usize>,
    display_clusters: Vec<usize>,
    fragmap_col_width: u16,
    title_width: u16,
    fragmap_available_width: usize,
    h_scroll_offset: usize,
    visual_selection: usize,
    scroll_offset: usize,
}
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

/// Split the frame into vertical areas: table, optional h-scrollbar, optional
/// search bar, and footer.
fn split_vertical_areas(
    frame_area: Rect,
    needs_h_scrollbar: bool,
    needs_search_bar: bool,
    footer_height: u16,
) -> (Rect, Option<Rect>, Option<Rect>, Rect) {
    let [table, h_scrollbar, search_bar, footer] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(u16::from(needs_h_scrollbar)),
        Constraint::Length(u16::from(needs_search_bar)),
        Constraint::Length(footer_height),
    ])
    .areas(frame_area);
    (
        table,
        needs_h_scrollbar.then_some(h_scrollbar),
        needs_search_bar.then_some(search_bar),
        footer,
    )
}

/// The widths of the title and fragmap columns, for one measurement of the
/// frame.
struct ColumnWidths {
    title_width: u16,
    fragmap_available_width: usize,
    /// `app.separator_offset` clamped to *this* measurement's bounds. Only the
    /// first measurement's belongs in the state.
    separator_offset: i16,
}

impl ColumnWidths {
    fn compute(app: &AppState, effective_width: u16, visible_clusters: &[usize]) -> Self {
        // Establish the natural (separator_offset=0) baseline: title is whatever
        // fits after allocating maximum fragmap space.
        let natural_fragmap_w =
            effective_width.saturating_sub(SHA_COL_WIDTH + COL_GAPS + MIN_TITLE_WIDTH) as usize;
        let natural_h_scroll = app.fragmap_scroll_offset.min(
            visible_clusters
                .len()
                .saturating_sub(natural_fragmap_w.max(1)),
        );
        let natural_frag_col_w: u16 = if visible_clusters.is_empty() {
            0
        } else {
            let end = (natural_h_scroll + natural_fragmap_w).min(visible_clusters.len());
            end.saturating_sub(natural_h_scroll) as u16
        };
        let natural_title = effective_width
            .saturating_sub(SHA_COL_WIDTH + COL_GAPS + natural_frag_col_w)
            .min(MAX_TITLE_WIDTH);

        // Apply separator_offset on top of the natural baseline, reporting what
        // it clamped to so reversing direction takes effect without delay.
        let max_title = effective_width.saturating_sub(SHA_COL_WIDTH + COL_GAPS + 1) as i32;
        let min_title: i32 = 10;
        let (title_width, separator_offset): (u16, i16) = if max_title >= min_title {
            let w =
                (natural_title as i32 + app.separator_offset as i32).clamp(min_title, max_title);
            (w as u16, (w - natural_title as i32) as i16)
        } else {
            (0, 0)
        };

        // Derive fragmap width from title_width so the table constraints
        // (SHA + title + fragmap) always sum to effective_width.
        let fragmap_available_width =
            effective_width.saturating_sub(SHA_COL_WIDTH + COL_GAPS + title_width) as usize;

        Self {
            title_width,
            fragmap_available_width,
            separator_offset,
        }
    }
}

/// The areas and widths that follow from `frame_area` once it is known whether
/// a row goes to the horizontal scrollbar.
struct Geometry {
    table_area: Rect,
    h_scrollbar_area: Option<Rect>,
    search_bar_area: Option<Rect>,
    footer_area: Rect,
    available_height: usize,
    has_v_scrollbar: bool,
    columns: ColumnWidths,
}

fn measure_geometry(
    app: &AppState,
    frame_area: Rect,
    visible_clusters: &[usize],
    with_h_scrollbar: bool,
    footer_height: u16,
) -> Geometry {
    let (table_area, h_scrollbar_area, search_bar_area, footer_area) = split_vertical_areas(
        frame_area,
        with_h_scrollbar,
        app.list.search.state.active,
        footer_height,
    );

    let available_height = table_area.height.saturating_sub(1) as usize;
    let has_v_scrollbar = !app.list.rows().is_empty() && app.list.rows().len() > available_height;
    let effective_width = if has_v_scrollbar {
        table_area.width.saturating_sub(1)
    } else {
        table_area.width
    };

    Geometry {
        table_area,
        h_scrollbar_area,
        search_bar_area,
        footer_area,
        available_height,
        has_v_scrollbar,
        columns: ColumnWidths::compute(app, effective_width, visible_clusters),
    }
}

/// Whether `MoveSelect` is showing its separator row, which spends one of the
/// table's rows on something other than a commit.
///
/// Decided from the mode alone rather than from whether the separator is on
/// screen: the viewport is settled against the separator's own position, so
/// asking would be circular. It is always on screen when it exists, because
/// `MoveSelect` pins the cursor beside it on every move and binds no
/// viewport-scroll key. Over-reserving a row would only cost a row of context;
/// under-reserving clips the commit the separator has to be drawn before.
fn reserves_move_separator_row(mode: &AppMode) -> bool {
    Focus::of(mode).move_separator().is_some()
}

/// Compute all layout dimensions, scroll offsets, and visible cluster indices.
fn compute_layout(app: &mut AppState, frame_area: Rect, footer_height: u16) -> LayoutInfo {
    let visible_clusters: Vec<usize> = if let Some(ref fragmap) = app.fragmap {
        (0..fragmap.clusters.len())
            .filter(|&ci| fragmap.matrix.iter().any(|row| row[ci] != TouchKind::None))
            .collect()
    } else {
        vec![]
    };

    // Whether the columns fit is only known from the title width, which in
    // turn depends on whether a row went to the scrollbar — so measure without
    // one and reserve the row only if the columns overflow. The second
    // measurement cannot reverse that answer: spending the row can only
    // shorten the table, which can only add the vertical scrollbar, which can
    // only narrow the matrix further.
    let mut geometry = measure_geometry(app, frame_area, &visible_clusters, false, footer_height);
    // Read before the second measurement and stored after it, because the next
    // frame's first measurement starts from whatever is in the state. Storing
    // what the second clamped to a narrower title would send that measurement
    // to a different answer, and the layout would move with nothing to prompt
    // it.
    let offset_for_next_frame = geometry.columns.separator_offset;
    if visible_clusters.len() > geometry.columns.fragmap_available_width {
        geometry = measure_geometry(app, frame_area, &visible_clusters, true, footer_height);
    }
    app.separator_offset = offset_for_next_frame;
    let fragmap_available_width = geometry.columns.fragmap_available_width;

    let h_scroll_offset = app.fragmap_scroll_offset.min(
        visible_clusters
            .len()
            .saturating_sub(fragmap_available_width.max(1)),
    );
    app.fragmap_scroll_offset = h_scroll_offset;

    let display_clusters: Vec<usize> = if visible_clusters.is_empty() {
        vec![]
    } else {
        let end = (h_scroll_offset + fragmap_available_width).min(visible_clusters.len());
        visible_clusters[h_scroll_offset..end].to_vec()
    };

    let fragmap_col_width = display_clusters.len() as u16;

    let visual_selection = app.list.visual_selection();

    let commit_rows = if reserves_move_separator_row(&app.mode) {
        geometry.available_height.saturating_sub(1)
    } else {
        geometry.available_height
    };
    app.list.follow_selection(commit_rows);
    let scroll_offset = app.list.scroll.offset;

    LayoutInfo {
        table_area: geometry.table_area,
        footer_area: geometry.footer_area,
        h_scrollbar_area: geometry.h_scrollbar_area,
        search_bar_area: geometry.search_bar_area,
        available_height: geometry.available_height,
        commit_rows,
        has_v_scrollbar: geometry.has_v_scrollbar,
        visible_clusters,
        display_clusters,
        fragmap_col_width,
        title_width: geometry.columns.title_width,
        fragmap_available_width,
        h_scroll_offset,
        visual_selection,
        scroll_offset,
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
enum Focus {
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
    fn of(mode: &AppMode) -> Self {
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
    fn move_separator(self) -> Option<usize> {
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
fn build_rows<'a>(app: &AppState, layout: &LayoutInfo) -> Vec<Row<'a>> {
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
