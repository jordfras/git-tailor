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
use crossterm::event::Event;
use git_tailor::app::{self, AppMode, AppState, KeyCommand};
use git_tailor::repo::{Git2Repo, RepoWrite};
use git_tailor::views::{self, palette::Colors};

use crate::cli::Cli;
use crate::dispatch::{
    LoopAction, PendingAutofixupSelection, dispatch_action, load_undecided_files,
};
#[cfg(unix)]
use crate::external_tool::with_tui_suspended;
use crate::loader::{
    OidBounds, has_nothing_to_show, load_with_progress, print_no_commits_beyond, reload,
    resolve_oid_bounds,
};
use crate::recovery::{check_journal_recovery, journal_refusal};
use crate::terminal_guard::{TerminalGuard, setup_terminal};
use crate::update_check::UpdatePoller;
use crate::{open_repo, session_lock};

/// A transient footer status is dismissed only by a real key press. Non-key
/// events (resize, focus) still flow through `read_event` so the loop can
/// redraw on resize, but they must not wipe a status message before it can be
/// read.
fn event_dismisses_status(event: &Event) -> bool {
    matches!(event, Event::Key(_))
}

/// The interactive TUI: load the branch's commits, then run until the user
/// quits.
pub fn run(cli: &Cli) -> Result<()> {
    let mut git_repo = open_repo(cli)?;
    // The TUI can rewrite history, so it runs alone.
    let _session = session_lock::acquire_or_exit(git_repo.git_dir())?;

    // Checked while the terminal is still in its normal mode, so the message
    // is readable. `--clean-journal` never comes here, so it can always clear
    // what this refuses.
    if let Some(why) = journal_refusal(&mut git_repo)? {
        eprintln!("{why}");
        std::process::exit(1);
    }

    // Bounds first, which is fast, so the TUI starts immediately.
    let bounds = resolve_oid_bounds(&git_repo, cli)?;
    if let Some(base) = &bounds.no_commits_beyond
        && has_nothing_to_show(&mut git_repo, &bounds)?
    {
        if let Some(note) = bounds.fallback_note {
            eprintln!("{note}");
        }
        print_no_commits_beyond(base);
        return Ok(());
    }

    let colors = cli.resolve_palette()?;
    let mut app = initial_state(cli, colors);
    check_journal_recovery(&mut git_repo, &mut app);
    // Recovery may have moved the branch.
    let bounds = resolve_oid_bounds(&git_repo, cli)?;
    let mut tui = Tui::start(git_repo, app)?;
    if !tui.load(&bounds, cli.full)? {
        return tui.shutdown();
    }
    // What recovery had to say matters more.
    if tui.app.status.message.is_none()
        && let Some(notice) = base_notice(bounds)
    {
        tui.app.status.set_notice(notice);
    }

    tui.event_loop()?;
    tui.shutdown()
}

/// What the user should know about the base the list was loaded from.
fn base_notice(bounds: OidBounds) -> Option<String> {
    bounds.fallback_note.or_else(|| {
        bounds
            .no_commits_beyond
            .map(|base| format!("The branch has no commits beyond {base}"))
    })
}

/// The app state before anything is loaded, set up as the flags ask.
fn initial_state(cli: &Cli, colors: Colors) -> AppState {
    let mut app = AppState::new();
    app.list.reverse = cli.reverse;
    app.list.scroll_margin = cli.scroll_margin;
    app.theme = cli.matrix_theme.unwrap_or_default();
    app.set_search_case(cli.search_case);
    app.colors = colors;
    app.full_fragmap = cli.full;
    app
}

/// Whether the event loop goes on after an event.
#[derive(PartialEq, Eq)]
enum Flow {
    Continue,
    Quit,
}

/// What the TUI works on, from the first frame to the last.
struct Tui {
    git_repo: Git2Repo,
    terminal_guard: TerminalGuard,
    app: AppState,
    update_poller: UpdatePoller,
    /// Outlives any one event: an autofixup batch can pause for several
    /// conflict rounds, and the index must survive every one of them.
    pending_autofixup: PendingAutofixupSelection,
    kb_enhanced: bool,
    /// Only Ctrl-Z needs it again, to take the terminal back on resume.
    #[cfg(unix)]
    terminal_background: Option<(u8, u8, u8)>,
}

impl Tui {
    fn start(git_repo: Git2Repo, app: AppState) -> Result<Self> {
        let terminal_background = app.colors.terminal_background();
        let terminal_guard = setup_terminal(terminal_background)?;
        Ok(Tui {
            git_repo,
            kb_enhanced: terminal_guard.kb_enhanced(),
            terminal_guard,
            app,
            // Started before loading so the crates.io check runs meanwhile; its
            // result is surfaced on a later keypress.
            update_poller: UpdatePoller::new(),
            pending_autofixup: PendingAutofixupSelection::default(),
            #[cfg(unix)]
            terminal_background,
        })
    }

    /// Load the commits in `bounds` behind a progress screen, under the dialog
    /// recovery may have opened. False when the user canceled it.
    fn load(&mut self, bounds: &OidBounds, full: bool) -> Result<bool> {
        self.app.reference_oid = bounds.reference_oid.clone();
        self.app.include_reference_oid = bounds.include_reference_oid;
        let opened = self.app.mode.clone();
        let loaded = load_with_progress(
            &self.git_repo,
            &mut self.terminal_guard,
            &mut self.app,
            &bounds.head_oid,
            &bounds.reference_oid,
            bounds.include_reference_oid,
            full,
        )?;
        if loaded {
            self.app.mode = opened;
        }
        Ok(loaded)
    }

    fn event_loop(&mut self) -> Result<()> {
        loop {
            load_undecided_files(&self.git_repo, &mut self.app);
            self.draw()?;
            let event = app::read_event()?;
            if self.handle(event)? == Flow::Quit {
                return Ok(());
            }
        }
    }

    fn shutdown(self) -> Result<()> {
        self.terminal_guard.shutdown()
    }

    fn draw(&mut self) -> Result<()> {
        let app = &mut self.app;
        self.terminal_guard.terminal().draw(|frame| {
            // Paint the palette's base background first so every cell that sets
            // no background of its own adopts it (a no-op for --palette terminal).
            frame.render_widget(
                ratatui::widgets::Block::new().style(app.colors.base_style()),
                frame.area(),
            );
            let mode = app.mode.clone();
            views::render(&mode, app, frame);
        })?;
        Ok(())
    }

    fn handle(&mut self, event: Event) -> Result<Flow> {
        let dismiss_status = event_dismisses_status(&event);
        if let Some(version) = self.update_poller.poll() {
            self.app.update_notice = Some(format!("Version {version} available"));
        }

        if let Some(handle_search_event) = self.search_taking_input(&event) {
            if dismiss_status {
                self.app.clear_status_message();
            }
            handle_search_event(event, &mut self.app);
            return Ok(Flow::Continue);
        }

        let action = self.app.mode.parse_key(event);
        if dismiss_status {
            self.app.clear_status_message();
        }
        match action {
            KeyCommand::ForceQuit => {
                self.force_quit();
                return Ok(Flow::Quit);
            }
            #[cfg(unix)]
            KeyCommand::Suspend => {
                self.suspend()?;
                return Ok(Flow::Continue);
            }
            _ => {}
        }

        let result = views::handle_key(action, &mut self.app);
        let loop_action = dispatch_action(
            result,
            &mut self.app,
            &mut self.git_repo,
            &mut self.pending_autofixup,
            &mut self.terminal_guard,
            self.kb_enhanced,
        )?;
        Ok(self.finish(loop_action))
    }

    /// The search bar that takes raw key events instead of `parse_key`, if one
    /// is typing. Not for Ctrl-C and Ctrl-Z, which still quit and suspend.
    fn search_taking_input(&self, event: &Event) -> Option<fn(Event, &mut AppState)> {
        let handler: fn(Event, &mut AppState) = match self.app.mode {
            AppMode::CommitDetail if self.app.detail.search.input_active => {
                views::commit_detail::handle_search_event
            }
            AppMode::CommitList if self.app.list.search.state.input_active => {
                views::commit_list::handle_search_event
            }
            _ => return None,
        };
        let passes_through = matches!(
            self.app.mode.parse_key(event.clone()),
            KeyCommand::ForceQuit | KeyCommand::Suspend
        );
        (!passes_through).then_some(handler)
    }

    /// Ctrl-C: abort any rebase in progress, and put auto-stashed changes back
    /// so the user's work is not stranded.
    fn force_quit(&mut self) {
        if let AppMode::RebaseConflict(ref state) = self.app.mode {
            let _ = self.git_repo.rebase_abort(state);
        }
        let _ = self.git_repo.autostash_restore();
    }

    /// Ctrl-Z: suspend the process, and take the terminal back when resumed.
    #[cfg(unix)]
    fn suspend(&mut self) -> Result<()> {
        with_tui_suspended(
            self.terminal_guard.terminal(),
            self.kb_enhanced,
            self.terminal_background,
            || {
                // SAFETY: raise() is async-signal-safe; SIGTSTP is POSIX.
                unsafe { libc::raise(libc::SIGTSTP) };
            },
        )?;
        // The user may have worked on them in the shell meanwhile.
        self.app.undecided_files = None;
        Ok(())
    }

    /// Carry out what dispatch asked of the loop.
    fn finish(&mut self, loop_action: LoopAction) -> Flow {
        let select = match loop_action {
            // No quit check: only `AppAction::Quit` sets `should_quit`, and
            // dispatch answers it with `Proceed`.
            LoopAction::Continue => return Flow::Continue,
            LoopAction::Proceed => None,
            LoopAction::Reload => Some(None),
            LoopAction::ReloadPreserving => Some(Some(self.app.list.selection_index)),
            LoopAction::ReloadSelecting(index) => Some(Some(index)),
        };
        if let Some(select) = select {
            reload(
                &self.git_repo,
                &mut self.terminal_guard,
                &mut self.app,
                select,
            );
        }
        if self.app.should_quit {
            Flow::Quit
        } else {
            Flow::Continue
        }
    }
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
