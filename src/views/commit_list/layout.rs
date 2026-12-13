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

//! Where the commit list's parts go in a frame: the table, its columns,
//! the scrollbars, the search bar and the footer.

use ratatui::layout::{Constraint, Layout, Rect};

use super::rows::Focus;
use crate::app::{AppMode, AppState};
use crate::fragmap::TouchKind;

/// Width of the SHA column in the commit table.
pub(super) const SHA_COL_WIDTH: u16 = 10;

/// Number of single-character column gaps between SHA, title, and fragmap columns.
const COL_GAPS: u16 = 2;

/// Minimum title column width reserved when computing natural fragmap space.
const MIN_TITLE_WIDTH: u16 = 20;

/// Maximum width for the title column, keeping fragmap adjacent to titles.
const MAX_TITLE_WIDTH: u16 = 60;

/// Pre-computed layout information shared between rendering functions.
pub(super) struct LayoutInfo {
    pub(super) table_area: Rect,
    pub(super) footer_area: Rect,
    pub(super) h_scrollbar_area: Option<Rect>,
    pub(super) search_bar_area: Option<Rect>,
    pub(super) available_height: usize,
    /// Rows the commit list itself may draw: `available_height`, less the row a
    /// move separator takes.
    pub(super) commit_rows: usize,
    pub(super) has_v_scrollbar: bool,
    pub(super) visible_clusters: Vec<usize>,
    pub(super) display_clusters: Vec<usize>,
    pub(super) fragmap_col_width: u16,
    pub(super) title_width: u16,
    pub(super) fragmap_available_width: usize,
    pub(super) h_scroll_offset: usize,
    pub(super) visual_selection: usize,
    pub(super) scroll_offset: usize,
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
pub(super) fn compute_layout(
    app: &mut AppState,
    frame_area: Rect,
    footer_height: u16,
) -> LayoutInfo {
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
