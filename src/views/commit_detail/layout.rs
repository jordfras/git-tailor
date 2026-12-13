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

//! Where the detail view's text and scrollbars go, and how far it scrolls.

use ratatui::{
    Frame,
    layout::Rect,
    text::Line,
    widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState},
};

use crate::app::ScrollState;

/// Geometry produced by [`compute_scroll_layout`].
pub(super) struct ScrollLayout {
    pub(super) text_area: Rect,
    pub(super) v_scrollbar_area: Rect,
    pub(super) h_scrollbar_area: Rect,
    pub(super) text_area_width: usize,
    pub(super) visible_height: usize,
    pub(super) max_scroll: usize,
    pub(super) max_h_scroll: usize,
}

impl ScrollLayout {
    /// Bound both axes by this layout, which clamps their offsets to it; see
    /// [`ScrollState::set_bounds`] for why that has to happen before anything
    /// reads them.
    pub(super) fn clamp_scrolling(&self, vertical: &mut ScrollState, horizontal: &mut ScrollState) {
        vertical.set_bounds(self.max_scroll, self.visible_height);
        horizontal.set_bounds(self.max_h_scroll, self.text_area_width);
    }
}

/// Compute scroll geometry for the content area given the current content lines.
pub(super) fn compute_scroll_layout(content_area: Rect, content: &[Line<'_>]) -> ScrollLayout {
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
pub(super) fn render_scrollbar(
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
