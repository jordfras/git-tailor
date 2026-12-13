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

//! The interactive TUI: starting it on the branch's commits, and the event
//! loop that runs until the user quits.

use anyhow::Result;
use git_tailor::app::{self, AppMode, AppState};
use git_tailor::repo::RepoWrite;
use git_tailor::views;

use crate::cli::Cli;
use crate::dispatch::{LoopAction, PendingAutofixupSelection, dispatch_action};
#[cfg(unix)]
use crate::external_tool::with_tui_suspended;
use crate::loader::{OidBounds, load_with_progress, reload, resolve_oid_bounds};
use crate::recovery::{check_journal_recovery, journal_refusal};
use crate::terminal_guard::setup_terminal;
use crate::update_check;
use crate::{acquire_session_lock, open_repo};

/// A transient footer status is dismissed only by a real key press. Non-key
/// events (resize, focus) still flow through `read_event` so the loop can
/// redraw on resize, but they must not wipe a status message before it can be
/// read.
fn event_dismisses_status(event: &crossterm::event::Event) -> bool {
    matches!(event, crossterm::event::Event::Key(_))
}

/// The interactive TUI: load the branch's commits, then run until the user
/// quits.
pub fn run(cli: &Cli) -> Result<()> {
    let mut git_repo = open_repo(cli)?;
    // The TUI can rewrite history, so it runs alone.
    let _session = acquire_session_lock(&git_repo)?;

    // Checked while the terminal is still in its normal mode, so the message
    // is readable. `--clean-journal` never comes here, so it can always clear
    // what this refuses.
    if let Some(why) = journal_refusal(&mut git_repo)? {
        eprintln!("{why}");
        std::process::exit(1);
    }

    // Bounds first, which is fast, so the TUI starts immediately.
    let Some(OidBounds {
        head_oid: from_oid,
        reference_oid,
        include_reference_oid,
        fallback_note,
    }) = resolve_oid_bounds(&git_repo, cli)?
    else {
        return Ok(());
    };

    let colors = cli.resolve_palette()?;
    let terminal_bg = colors.terminal_background();
    let mut terminal_guard = setup_terminal(terminal_bg)?;
    let kb_enhanced = terminal_guard.kb_enhanced();

    // Kick off the crates.io update check immediately so it can run during the
    // loading phase; its result is surfaced on a later keypress (see the loop).
    let mut update_poller = update_check::UpdatePoller::new();

    let mut app = AppState::new();
    app.list.reverse = cli.reverse;
    app.list.scroll_margin = cli.scroll_margin;
    app.theme = cli.matrix_theme.unwrap_or_default();
    app.set_search_case(cli.search_case);
    app.colors = colors;
    app.reference_oid = reference_oid.clone();
    app.include_reference_oid = include_reference_oid;
    app.full_fragmap = cli.full;

    if !load_with_progress(
        &git_repo,
        &mut terminal_guard,
        &mut app,
        &from_oid,
        &reference_oid,
        include_reference_oid,
        cli.full,
    )? {
        terminal_guard.shutdown()?;
        return Ok(());
    }

    // Working-tree rows alone are nothing to rewrite.
    if app.list.commits().all(|c| c.oid.as_oid().is_none()) {
        terminal_guard.shutdown()?;
        if let Some(note) = fallback_note {
            eprintln!("{note}");
        }
        eprintln!("No commits to display.");
        return Ok(());
    }

    // Before recovery, whose message matters more and replaces it.
    if let Some(note) = fallback_note {
        app.status.set_notice(note);
    }
    check_journal_recovery(&mut git_repo, &mut app);

    // Outlives the loop: an autofixup batch can pause for several conflict
    // rounds, and the index must survive every one of them.
    let mut pending_autofixup = PendingAutofixupSelection::default();

    loop {
        terminal_guard.terminal().draw(|frame| {
            // Paint the palette's base background first so every cell that sets
            // no background of its own adopts it (a no-op for --palette terminal).
            frame.render_widget(
                ratatui::widgets::Block::new().style(app.colors.base_style()),
                frame.area(),
            );
            let mode = app.mode.clone();
            views::render(&mode, &mut app, frame);
        })?;

        let event = app::read_event()?;
        let dismiss_status = event_dismisses_status(&event);

        if let Some(version) = update_poller.poll() {
            app.update_notice = Some(format!("Version {version} available"));
        }

        // While a search bar takes input, forward raw key events to it instead
        // of routing them through parse_key.
        let typing_search: Option<fn(crossterm::event::Event, &mut AppState)> = match app.mode {
            AppMode::CommitDetail if app.detail.search.input_active => {
                Some(views::commit_detail::handle_search_event)
            }
            AppMode::CommitList if app.list.search.state.input_active => {
                Some(views::commit_list::handle_search_event)
            }
            _ => None,
        };
        // Ctrl-C and Ctrl-Z still quit and suspend while typing, through the
        // handling below.
        if let Some(handle_search_event) = typing_search
            && !matches!(
                app.mode.parse_key(event.clone()),
                app::KeyCommand::ForceQuit | app::KeyCommand::Suspend
            )
        {
            if dismiss_status {
                app.clear_status_message();
            }
            handle_search_event(event, &mut app);
            continue;
        }

        let action = app.mode.parse_key(event);

        if dismiss_status {
            app.clear_status_message();
        }

        // Ctrl+C: abort any in-progress rebase then quit immediately.
        if action == app::KeyCommand::ForceQuit {
            if let AppMode::RebaseConflict(ref state) = app.mode {
                let _ = git_repo.rebase_abort(state);
            }
            // Restore any auto-stashed changes so the user's work is not stranded.
            let _ = git_repo.autostash_restore();
            break;
        }

        // Ctrl-Z (Unix only): suspend the process, then redraw when resumed.
        #[cfg(unix)]
        if action == app::KeyCommand::Suspend {
            with_tui_suspended(terminal_guard.terminal(), kb_enhanced, terminal_bg, || {
                // SAFETY: raise() is async-signal-safe; SIGTSTP is POSIX.
                unsafe { libc::raise(libc::SIGTSTP) };
            })?;
            continue;
        }

        let result = views::handle_key(action, &mut app);

        let dispatch_result = dispatch_action(
            result,
            &mut app,
            &mut git_repo,
            &mut pending_autofixup,
            &mut terminal_guard,
            kb_enhanced,
        )?;

        match dispatch_result {
            LoopAction::Continue => continue,
            LoopAction::Proceed => {}
            LoopAction::Reload => reload(&git_repo, &mut terminal_guard, &mut app, None),
            LoopAction::ReloadPreserving => {
                let select = Some(app.list.selection_index);
                reload(&git_repo, &mut terminal_guard, &mut app, select);
            }
            LoopAction::ReloadSelecting(index) => {
                reload(&git_repo, &mut terminal_guard, &mut app, Some(index));
            }
        }

        if app.should_quit {
            break;
        }
    }

    terminal_guard.shutdown()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_key_events_dismiss_transient_status() {
        use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

        let key_press = Event::Key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE));
        assert!(event_dismisses_status(&key_press));

        // A Repeat key event still counts as a keypress.
        let mut repeat = KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE);
        repeat.kind = KeyEventKind::Repeat;
        assert!(event_dismisses_status(&Event::Key(repeat)));

        // Non-key events still reach the loop (so it can redraw on resize) but must
        // NOT wipe the status message before it is read.
        assert!(!event_dismisses_status(&Event::Resize(80, 24)));
        assert!(!event_dismisses_status(&Event::FocusGained));
        assert!(!event_dismisses_status(&Event::FocusLost));
    }
}
