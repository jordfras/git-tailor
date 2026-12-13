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

//! The commit detail view: what its keys do, loading the selected commit's
//! diff, and drawing it from the text and layout its submodules build.

use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Paragraph, ScrollbarOrientation},
};

use crate::VirtualOid;
use crate::app::search::SearchDirection;
use crate::app::{AppAction, AppState, KeyCommand};
use crate::repo::RepoRead;
use crate::views::search_bar::SearchBarInfo;
use layout::{compute_scroll_layout, render_scrollbar};

pub(super) mod content;
mod layout;
mod search;

pub use search::handle_search_event;

const HEADER_STYLE: Style = Style::new().fg(Color::White).bg(Color::Green);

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
    let (content, prefixed_lines) = content::build(app);
    let layout = compute_scroll_layout(area, &content);
    layout.clamp_scrolling(&mut app.detail.v, &mut app.detail.h);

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
