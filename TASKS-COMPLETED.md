# Completed Tasks

## CLI Reference Point
- [X] T002 P0 feat - Add git2 dependency to Cargo.toml
- [X] T003 P0 feat - Parse single CLI argument (commit-ish string)
- [X] T004 P0 feat - Open repo from current directory with git2
- [X] T005 P0 feat - Resolve CLI arg to Oid using revparse_single
- [X] T006 P0 feat - Get HEAD as Oid
- [X] T007 P0 feat - Call merge_base to find common ancestor
- [X] T008 P0 feat - Print reference commit hash to stdout
- [X] T009 P1 feat - Add integration test with TempDir fixture repo
- [X] T010 P1 feat - Test resolving branch name to ref point
- [X] T011 P1 feat - Test resolving tag to ref point
- [X] T012 P1 feat - Test resolving short hash to ref point
- [X] T013 P1 feat - Test resolving long hash to ref point

## TUI Commit List View
- [X] T014 P0 feat - Add ratatui and crossterm dependencies to Cargo.toml
 
- [X] T015 P0 feat - Create CommitInfo domain type (oid, summary, author, date)
  in lib.rs
- [X] T016 P0 feat - Implement list_commits(from_oid, to_oid) in library to get
  commits in range
- [X] T017 P0 feat - Create app module (src/app.rs) with AppState struct (Flags:

- [X] T018 P0 feat - Add commit list and selection index to AppState
- [X] T019 P0 feat - Implement methods for moving selection up/down in AppState
 
- [X] T020 P0 feat - Create event module (src/event.rs) for input handling
 
- [X] T021 P0 feat - Parse arrow keys and 'q' key in event module
- [X] T022 P0 feat - Create views module (src/views.rs) declaring commit_list
  submodule
- [X] T023 P0 feat - Create commit_list view (src/views/commit_list.rs) with
  render function
- [X] T024 P0 feat - Render table with "SHA" and "Title" column headers (Flags:

- [X] T025 P0 feat - Render commits oldest-to-newest with short SHA (7 chars)
  and summary
- [X] T026 P0 feat - Highlight selected row with different color/style (Flags:

- [X] T027 P0 feat - Update main.rs to initialize terminal with crossterm
  backend
- [X] T028 P0 feat - Implement main event loop: draw, handle input, update state
 
- [X] T029 P0 feat - Call list_commits with HEAD and reference point from CLI
  arg
- [X] T030 P0 feat - Handle 'q' key to exit and restore terminal
- [X] T031 P1 feat - Add integration test for list_commits returning correct
  order
- [X] T032 P1 feat - Add unit test for AppState selection movement
- [X] T033 P2 feat - Add TUI snapshot test with TestBackend for commit_list view
 

## TUI Enhancements
- [X] T035 P1 feat - Start application with HEAD commit selected instead of
  first commit
- [X] T036 P2 feat - Highlight table column headers with background color or
  style
- [X] T037 P1 feat - Make commit list scrollable when commits exceed screen
  height
- [X] T038 P1 feat - Render scrollbar for commit list when content exceeds
  visible area
- [X] T039 P1 feat - Add footer showing selected commit info (long SHA, commit
  position)
- [X] T040 P1 feat - Add clap dependency for CLI argument parsing
- [X] T041 P1 feat - Add --reverse flag to display commits in reverse order
 
- [X] T043 P2 feat - Remove Commits border from commit list table

## Fragmap — Diff Extraction
- [X] T044 P0 feat - Add diff domain types: FileDiff, Hunk, DiffLine, CommitDiff
 
- [X] T045 P0 feat - Add commit_diff(oid) function in repo.rs using git2 to
  extract CommitDiff for a single commit
- [X] T046 P1 feat - Add integration tests for commit_diff using fixture repos
 

## Fragmap — Span Extraction
- [X] T047 P0 feat - Add FileSpan type and extract_spans function in fragmap
  module
- [X] T048 P1 feat - Add unit tests for span extraction

## Fragmap — Matrix Generation
- [X] T049 P0 feat - Build fragmap matrix: commits x chunks with TouchKind
  cells, one column per hunk
- [X] T050 P1 feat - Add unit tests for matrix generation with fabricated
  CommitDiff data

## Fragmap — Conflict & Squashability Analysis
- [X] T051 P0 feat - Determine squashability between commit pairs sharing a
  column: yellow if trivial, red if conflicting
- [X] T052 P1 feat - Add unit tests for squashability logic

## Fragmap — TUI Rendering
- [X] T053 P0 feat - Compute fragmap data in main.rs and store in AppState
 
- [X] T054 P0 feat - Render fragmap grid right of commit title: white squares
  for touched chunks, colored lines between related commits
- [X] T055 P1 feat - Add snapshot tests for fragmap grid rendering
- [X] T056 P2 feat - Horizontal scrolling for fragmap columns exceeding
  available width
- [X] T057 P2 feat - Add horizontal scrollbar indicator for fragmap matrix
 
- [X] T058 P1 feat - Align fragmap matrix to the left, adjacent to title column
 
- [X] T059 P1 feat - Colorize SHA and title of commits where all touched
  clusters are squashable into the same single other commit
- [X] T060 P1 feat - Highlight related commits when a commit is selected: color
  SHA and title of squashable targets in yellow (COLOR_SQUASHABLE) and
  conflicting commits in red (COLOR_CONFLICTING), matching the vertical
  connector line colors

## Bugs
- [X] T042 P0 bug - Commit list shows commits from repo start to reference point
  instead of from HEAD to reference point

## Code Organization & Refactoring
- [X] T034 P2 feat - Move find_reference_point and list_commits from lib.rs to
  repo module

## Interactivity — Basic UI
- [X] T120 P2 fix - "Hunk groups" header label is truncated when the fragmap
  matrix has fewer columns than the label is wide: in `build_constraints` the
  third column uses `Constraint::Length(layout.fragmap_col_width)`, which clips
  the 11-character label to as few characters as there are cluster columns; fix
  by using `Constraint::Min(layout.fragmap_col_width)` (or
  `Constraint::Length(layout.fragmap_col_width.max(MIN_HEADER_WIDTH))`) for the
  fragmap column so the header always has enough room to display the full label
 
- [X] T121 P2 fix - Help dialog wraps long key-binding lines mid-text, splitting
  a single entry across two rows without indentation — making it hard to read;
  find the help text rendering in `views/help.rs` and ensure each entry either
  fits on one line or wraps with a hanging indent (e.g. align continuation lines
  under the description column) so no entry appears to be two separate bindings
 
- [X] T122 P2 fix - Dialogs that show multi-line body text (e.g. the "some
  conflicts are still unresolved" conflict dialog and similar) wrap long lines
  without preserving indentation: continuation lines start at column 0 inside
  the dialog instead of aligning with the start of the text on the first line;
  update `render_centered_dialog` (or the individual dialog callers) to apply a
  hanging indent when wrapping body lines, so wrapped text is visually grouped
  under its first line
- [X] T119 P1 fix - Handle Ctrl+C gracefully: always quit the application
  immediately regardless of the current mode; if the app is in `RebaseConflict`
  mode (i.e. a rebase is in progress with a half-applied working tree), call
  `rebase_abort` first to restore the branch to its original state before
  exiting, so the repo is never left in a broken state; for all other modes
  (including selection overlays like SquashSelect, MoveSelect, SplitSelect —
  none of which have touched the repo yet) simply quit directly; parse
  `KeyCode::Char('c')` with `KeyModifiers::CONTROL` in `AppMode::parse_key`, map
  it to a new `KeyCommand::ForceQuit`, and handle it in `main.rs` outside the
  per-mode dispatch so it cannot be shadowed; ensure raw mode and the alternate
  screen are properly restored before exit
- [X] T117 P2 feat - Allow the user to move the vertical separator bar between
  the commit list and the right panel (fragmap / commit detail) using Ctrl+Left
  and Ctrl+Right arrow keys; store the offset as a signed integer in `AppState`
  (e.g. `split_offset: i16`) defaulting to 0, clamp it so both sides keep a
  minimum width, parse `Ctrl+Left` / `Ctrl+Right` in `AppMode::parse_key` as new
  `KeyCommand` variants (`SplitLeft` / `SplitRight`), and apply the offset to
  the `split_x` constant in `render_main_view`


## Core Behavior & Constraints
- [X] T081 P0 feat - Exclude the reference point (merge-base) commit from the
  commit list and all operations — it is shared with the target branch and must
  not be squashed, moved, or split


## Interactivity — Basic UI
- [X] T061 P0 feat - Change exit key from 'q' to Esc
- [X] T062 P1 feat - Add vertical separator line between title column and hunk
  groups column
- [X] T063 P1 feat - Add help dialog on 'h' key showing all interactive
  keybindings (q=quit, i=info, s=split, m=move, h=help)
- [X] T085 P2 feat - Add 'r' key to reload: re-read the commit list from HEAD
  down to the originally calculated reference point (merge-base), refreshing
  after external git operations without restarting the tool
- [X] T086 P2 feat - Show staged and unstaged working-tree changes as synthetic
  rows at the top of the commit list (above HEAD), displayed with distinct
  labels ("staged" / "unstaged") and included in the fragmap matrix so their
  hunk overlap with commits is visible


## Interactivity — Fragmap View
- [X] T082 P1 feat - Improve selected row highlighting in the hunk group matrix;
  the current inverse-color style is hard to read — use a subtler approach such
  as a bold/bright foreground, a dim background tint, or a side marker (Flags:

- [X] T083 P2 feat - Add CLI flag `--no-dedup-columns` (or similar) to disable
  deduplication of identical hunk-group columns in the fragmap view, useful for
  debugging and understanding the raw cluster layout


## Interactivity — Commit Detail View
- [X] T064a P0 feat - Add DetailView app mode and 'i' key toggle, create basic
  commit_detail view module with placeholder rendering
- [X] T064b P0 feat - Display commit metadata in detail view: full message,
  author name, author date, commit date
- [X] T064c P0 feat - Add file list showing changed/added/removed files with
  status indicators
- [X] T064d P0 feat - Add complete diff rendering with +/- lines (plain text, no
  colors)
- [X] T065 P1 feat - Color diff output in commit detail view similar to tig:
  green for additions, red for deletions, cyan for hunk headers
- [X] T066 P1 feat - Support scrolling in commit detail view for long diffs
 
- [X] T067 P1 feat - Pressing 'i' again or Esc in detail view returns to the
  commit list with hunk groups


## Interactivity — Split Commit
- [X] T068 P0 feat - Add split mode on 's' key: prompt user to choose split
  strategy — one commit per file, per hunk, or per hunk cluster
- [X] T069 P0 feat - Implement per-file split: create N commits each applying
  one file's changes, using git2 cherry-pick/tree manipulation; refuse if
  staged/unstaged changes overlap (share file paths) with the commit being
  split, and report the conflicting file(s) to the user
- [X] T070 P1 feat - Implement per-hunk split: create one commit per hunk using
  git2 diff apply with filtered patches
- [X] T071 P1 feat - Implement per-hunk-cluster split: create one commit per
  fragmap cluster column
- [X] T072 P1 feat - Add numbering n/total to split commit messages in the
  subject line
- [X] T087 P2 feat - Before executing a split that would produce more than 5 new
  commits, show a yes/no confirmation dialog displaying the count and asking the
  user to confirm before proceeding


## Interactivity — Drop Commit
- [X] T084a P1 feat - Implement `drop_commit` on `GitRepo` trait: remove the
  selected commit by cherry-picking its descendants onto its parent. Return a
  `RebaseOutcome` that is either `Complete` on success or `Conflict` with enough
  state to resume or abort. Each cherry-pick step can conflict, so conflicts
  must be detected at every stage of the rebase.
- [X] T084b P1 feat - Implement `drop_commit_continue` and `drop_commit_abort`
  on `GitRepo` trait: after the user resolves conflicts in the working tree,
  `continue` stages the resolution and resumes cherry-picking the remaining
  descendants; `abort` restores the branch to its original state.
- [X] T084c P1 feat - Wire drop to 'd' key in the TUI: always prompt the user
  for confirmation before executing (Enter to confirm, Esc to cancel). (Flags:

- [X] T084d P1 feat - Handle conflict during drop: when `drop_commit` returns a
  conflict, prompt the user to resolve it in their working tree (Enter to
  continue as resolved, Esc to abort the drop).
- [X] T092 P2 fix - Wrap long commit summaries in the drop confirm and drop
  conflict dialogs so the title is never truncated when it exceeds the dialog
  width
- [X] T093 P2 feat - Show conflicting file paths in the drop conflict dialog:
  query the index for entries with conflict stage > 0 and list them inside the
  dialog so the user can see which files need to be resolved
- [X] T094 P1 fix - When `drop_commit_continue` is called with partially
  unresolved conflicts (some files still have conflict markers), detect the
  remaining conflicts, show them to the user inside the dialog, and keep the
  `DropConflict` mode active instead of returning an error and leaving the repo
  in a broken state
- [X] T095 P2 feat - When a merge conflict occurs during drop, offer to launch
  the user's configured merge tool (from `merge.tool` / `mergetool.<name>.cmd`
  git config) on each conflicted file. Suspend the TUI (disable raw mode, leave
  alternate screen), write the three index stages (base/ours/theirs) to temp
  files, invoke the tool and wait for it to exit (same contract as the commit
  message editor), then restore the TUI and re-read the index to refresh
  `conflicting_files`. If no merge tool is configured, leave the current
  behavior unchanged.


## Interactivity — Move Commit
- [X] T073 P0 feat - Add move mode on 'm' key: highlight selected commit and
  show a "move <short sha> here" insertion row navigable with arrow keys.
  Design: move `KeyCommand` enum and key parsing into `app.rs`, implement
  `AppMode::parse_key(event: Event) -> KeyCommand` so each mode resolves
  ambiguous keys ('m' → `MoveCommit` in `CommitList`, `Mergetool` in
  `RebaseConflict`), and delete the `event` module. UI: add
  `AppMode::MoveCommit { source_index: usize, insert_before: usize }`;
  `build_rows` injects a styled separator row (e.g. `▶ move here`) at the
  insertion point — same pattern as the existing squash source highlight. A thin
  line between rows is not feasible with ratatui's Table widget without
  reimplementing layout.
- [-] T074 P1 feat - Color the insertion row red with "move <short sha> here -
  likely conflict" when moving to a position that would cause a conflict (Flags:
  WONT DO)
- [X] T075 P0 feat - Execute the move via git2 cherry-pick rebase onto the new
  position, abort and notify user on conflict
- [X] T076 P2 feat - On conflict, tell the user whether the conflict is in the
  moved commit or in a commit rebased on top of it


## Interactivity — Squash Commit
- [X] T099 P1 feat - Generalize conflict handling for reuse by squash and future
  operations: rename `drop_commit_continue`/`drop_commit_abort` →
  `rebase_continue`/`rebase_abort` on the `GitRepo` trait and `Git2Repo` impl,
  rename `AppAction::ContinueDrop`/`AbortDrop` → `RebaseContinue`/`RebaseAbort`,
  rename `AppMode::DropConflict` → `RebaseConflict`, add an `operation_label`
  field to `ConflictState` so the conflict dialog title and success messages
  reflect the originating operation ("Drop Conflict" vs "Squash Conflict"),
  extract conflict dialog code (`handle_conflict_key`, `render_drop_conflict`)
  from `views/drop.rs` into a new `views/conflict.rs`, and update all references
  in `main.rs`, `app.rs`, `AppMode::background()`, tests, and help text (Flags:

- [X] T101 P1 feat - Remap split key from 's' to 'p' (sPlit) in the commit list
  view and help dialog, freeing 's' for squash which matches git's interactive
  rebase keybindings
- [X] T077 P0 feat - Add squash mode on 's' key: enter a `SquashSelect` app mode
  where the selected commit is the "source" and the user navigates with arrow
  keys to pick a squash target; the source is squashed *into* the target (target
  keeps its position, source is removed, their changes are combined); pressing
  Enter confirms the target, Esc cancels back to CommitList; block the key when
  the selected row is a staged/unstaged synthetic entry
- [X] T078 P1 feat - Color squash target candidates in SquashSelect mode: yellow
  if squashable without conflict, red if the squash would likely conflict
  (overlapping fragmap clusters), white/dim if unrelated (no shared hunks and no
  conflict)
- [X] T079 P0 feat - Implement `squash_commits` on the `GitRepo` trait: given
  source and target OIDs plus `head_oid`, create a combined tree by
  cherry-picking the target then the source onto the target's parent, then
  cherry-pick all remaining descendants (commits between target and source
  exclusive, plus commits after source) onto the result using
  `cherry_pick_chain` — return `RebaseOutcome` so conflicts during the
  descendant rebase are handled by the generalized conflict infrastructure
 
- [X] T100 P0 feat - Wire squash execution in the TUI: after the user picks a
  target in SquashSelect, open the editor (reuse `edit_message_in_editor`) with
  both commit messages concatenated — target message first, then a blank line,
  then source message, matching git's interactive-rebase squash format; if the
  user saves an unchanged or non-empty message, call `squash_commits`; on
  `RebaseOutcome::Conflict` enter `RebaseConflict` mode (reusing the generalized
  conflict dialog, continue, abort, and mergetool flows from T099); on success
  reload commits and show a confirmation message
- [x] T080 P2 feat - Handle squash-time conflict (source changes conflict with
  target changes): when creating the combined tree itself fails due to
  overlapping edits in the source and target commits, write the conflict to the
  working tree and enter `RebaseConflict` mode so the user can resolve,
  continue, abort, or launch the mergetool — same flow as descendant rebase
  conflicts
- [X] T102 P1 feat - Replace the SquashSelect overlay dialog with a footer-based
  context line: remove `squash_select::render()` and its centered dialog, and
  instead show a footer message in `render_footer` when in SquashSelect mode —
  e.g. `Squash: select target for <short_oid> "<summary>" · Enter confirm · Esc
  cancel` — so the commit list is never obscured while picking a squash target;
  the source commit's magenta highlight and candidate coloring already provide
  sufficient visual context
- [X] T103 P1 feat - Restrict SquashSelect cursor to earlier commits only: in
  `squash_select::handle_key`, clamp navigation so the cursor cannot move to
  commits later than (above) the source commit — squashing into a later commit
  is not supported; also dim the rows above the source in the commit list when
  in SquashSelect mode to visually indicate they are unreachable targets (Flags:

- [X] T104 P1 feat - Add fixup mode on 'f' key: works identically to squash
  ('s') — enters `SquashSelect`, uses the same target-picking UI, candidate
  coloring, and conflict handling — but instead of opening the editor with both
  messages concatenated, it silently keeps the target commit's message as-is
  (the source commit's message is discarded); reuse `squash_try_combine`,
  `squash_commits`, and `squash_finalize` with the target's message passed
  directly, skipping `edit_message_in_editor`; update the footer context line to
  say "Fixup" instead of "Squash" and add 'f' to the help dialog


## Interactivity — Reword Commit
- [X] T088 P1 feat - Implement `resolve_editor()` helper: walk GIT_EDITOR env
  var → core.editor git config → VISUAL env var → EDITOR env var → "vi"
  fallback, matching git's own editor resolution order
- [X] T089 P1 feat - Implement general `edit_message_in_editor(repo, message)`
  utility: write message to a tempfile, suspend TUI (disable raw mode, leave
  alternate screen), spawn the resolved editor with inherited stdio and the
  tempfile as argument, wait for exit, restore TUI (enable raw mode, re-enter
  alternate screen), read and return the edited message; works for both
  terminal-UI editors (e.g. `vim`, `emacs -nw`) and GUI editors that open their
  own window (e.g. `code --wait`) — this function is intentionally general so it
  can be reused when editing commit messages during squash
- [X] T090 P1 feat - Change reload key from 'r' to 'u' (update) in commit list
  view and help dialog, to free 'r' for reword
- [X] T091 P1 feat - Add 'r' reword key in commit list view: invoke
  `edit_message_in_editor` with the selected commit's message, then use git2 to
  recreate the commit with the same tree and parents but the new message; if the
  commit is not HEAD, cherry-pick all descendants onto the new commit chain
  (same approach as split) — no conflict risk since only the message changes and
  the tree content is identical at every step, so staged/unstaged working-tree
  changes are unaffected and do not need to block this operation; block the key
  (show an error) only when the selected row is a staged or unstaged synthetic
  entry


## CLI Output & Compatibility
- [X] T109 P2 feat - Add `--static` CLI flag to output the commit SHA/title list
  and fragmap matrix to stdout without launching the interactive TUI, mimicking
  the behavior of the original fragmap tool; format each row as: short SHA in
  cyan, commit title truncated to 26 chars (gray if the commit is fully
  squashable, normal otherwise), then one character per cluster column — `.` for
  empty, a white-background space (`\x1b[47m \x1b[0m`) for a direct hunk-group
  touch (regardless of squash status), a yellow-background space
  (`\x1b[43m \x1b[0m`) for a squashable connector between two touching commits,
  and a red-background space (`\x1b[41m \x1b[0m`) for a conflicting connector;
  skip staged/unstaged synthetic rows (not present in original fragmap output);
  then exit
- [X] T110 P3 feat - Add `--no-color` CLI flag to disable all color output when
  used with `--static` from T109, producing plain text output suitable for
  piping or automated processing; ensure this works correctly with the fragmap
  symbols and commit list formatting

## Refactoring — TUI Architecture
- [X] T096 P1 feat - Refactor event loop to mode-first dispatch: flip the main
  match from action-first to mode-first so there is one small match on `AppMode`
  delegating to a `handle_action(action, app)` function in each view module
  (co-located with `render()`). Each handler returns an `ActionResult` enum
  (Handled, ExecuteSplit, ExecuteDrop, Quit, etc.) so view modules stay free of
  git/terminal dependencies and `main.rs` only interprets the result
- [X] T097 P2 feat - Extract shared dialog rendering helper: create
  `views/dialog.rs` with a `render_centered_dialog(frame, config)` utility that
  handles centering, clearing, bordering and wrapping — then refactor drop
  confirm, drop conflict, split select, split confirm and help dialogs to use
  it, eliminating the duplicated layout/clear/border code
- [X] T098 P2 feat - Formalize the overlay concept: add an
  `AppMode::background()` method that returns the underlying mode to render
  first for overlay modes (SplitSelect, SplitConfirm, DropConfirm, DropConflict,
  Help), then simplify the render dispatch in `main.rs` to call
  `render_mode(background)` then `render_mode(foreground)` instead of
  hand-coding the layering for each overlay variant
- [X] T123 P2 feat - Extract render_main_view from main.rs into
  views/main_view.rs: move the split-panel orchestrator (separator clamping,
  left/right area computation, fragmap hide/restore, commit_list + commit_detail
  coordination) out of main.rs into a proper view module
- [X] T124 P2 feat - Extract fragmap rendering helpers into
  views/hunk_groups.rs: move build_fragmap_cell, fragmap_cell_content,
  fragmap_connector_content, cluster_relation, commit_text_style, fragmap color
  constants, and render_horizontal_scrollbar out of commit_list.rs into a
  dedicated module. commit_list.rs calls into hunk_groups for the third table
  column
- [X] T125 P3 feat - Move SeparatorLeft/Right handling out of main event loop:
  instead of the event loop doing
  `if action == SeparatorLeft { ... continue; }`, handle separator_offset
  mutation inside the view handle_key (main_view or commit_list), returning
  AppAction::Handled

## CLI Output & Compatibility — continued
- [X] T128 P2 feat - Adapt title column width to terminal width in `--static`
  output: the original fragmap tool sets the title column width dynamically so
  that the SHA + title + hunk-group matrix fills the available terminal width;
  investigate the original Python implementation
  (https://github.com/amollberg/fragmap) to understand the exact layout
  algorithm (how many columns it reserves for SHA, separators, and the matrix,
  and how it clamps the title width), then implement the same or equivalent
  logic in `static_views::fragmap::render` — the title currently uses a fixed
  26-character truncation; instead, detect the terminal width (via
  `crossterm::terminal::size()` or a passed-in width, falling back to 80),
  compute `title_width = terminal_width − sha_width − separators − matrix_width`
  clamped to a sensible minimum, and truncate/pad the title to that width
 
- [X] T126 P2 feat - Add `--squashable-scope <commit|group>` CLI argument
  controlling what the squashable connector color/symbol means: `group` (default
  in TUI) — a connector in a column is squashable when *that hunk-group pair
  alone* has no intervening touches (current per-group behavior); `commit`
  (default in `--static`) — a connector is squashable only when the *entire
  lower commit* is fully squashable into the same single upper commit (i.e.
  `fragmap.is_fully_squashable()` is true and `squash_target()` points to that
  upper commit), matching the original fragmap tool's stricter rule; the
  argument must be valid in both TUI and `--static` modes; store the choice in
  `AppState` and thread it through the fragmap connector rendering logic in both
  `static_views::fragmap::render` and the TUI fragmap widget
- [X] T127 P2 fix - Respect the `-r` / `--reverse` flag when `--static` is used:
  currently `--static` always outputs commits in the order returned by
  `list_commits` (newest-first); when `--reverse` is also passed the rows should
  be printed oldest-first, matching the interactive TUI behavior
- [x] T111 P3 feat - Replace the current example application in `examples/` with
  a compatibility tool that takes a commit-ish as its argument, uses it to find
  the merge-base (same as `--static`), then builds a `Fragmap` object in the
  normal way and also runs the original `fragmap` binary (if installed) on the
  same repository/ref; the tool renders git-tailor's result through the static
  view and compares the two outputs column-by-column (columns may be in any
  order); if the same commit-cluster relationships are present in both it prints
  "OK"; otherwise it prints the `fragmap` output, then git-tailor's static
  output, plus a short summary explaining what differs

## Build & CI — continued
- [X] T114 P2 feat - Write comprehensive README.md documentation: describe what
  the tool does (interactive git commit browser with fragmap visualization and
  rebase operations), installation instructions, basic usage guide with key
  bindings, attribution to original fragmap tool (reference NOTICE file), note
  that the entire tool is AI-generated, and include a prominent data safety
  disclaimer warning users to push their changes before using the tool since any
  bugs may cause permanent data loss — author takes no responsibility for data
  loss under any circumstances, see Apache 2.0 license text
- [X] T115 P2 feat - Add CHANGELOG.md following keepachangelog.com format:
  create initial changelog with sections for Unreleased, version entries (Added,
  Changed, Deprecated, Removed, Fixed, Security), and update AGENTS.md to
  instruct AI agents to ask users whether changes should be noted in the
  changelog when completing tasks that add user-visible features or fix bugs
 

## Bug Fixes — continued
- [X] T129 P1 bug - Fix move/drop/fixup/squash/split losing working-tree and
  index changes: currently these rebase operations discard any uncommitted
  changes (both staged and unstaged) that exist in the working tree when the
  operation is applied; `reword` already preserves them correctly, so audit how
  `reword` saves and restores the working-tree and index state and apply the
  same stash-and-restore (or equivalent) pattern to `move_commit`,
  `drop_commit`, `squash_commit`, `fixup_commit`, and `split_commit` in the
  rebase engine; add integration tests in the `tests/` directory covering all
  five operations with both staged changes (files added to the index but not
  committed) and unstaged changes (modified tracked files not yet staged),
  asserting that after the operation completes the working tree and index
  reflect the same content that was present before the operation started (Flags:


## Interactivity — Auto-detection
- [X] T130 P2 feat - Auto-detect the repository default branch when no `<BASE>`
  is provided on the command line: resolve `origin/HEAD` via
  `git rev-parse --abbrev-ref origin/HEAD` (libgit2: look up the symbolic target
  of `refs/remotes/origin/HEAD`) and use the resulting branch as the base; fall
  back to the current hard-coded default if `origin/HEAD` is not set.

## Bug Fixes — Windows Compatibility
- [X] T136 P1 bug - Error messages disappear instantly on Windows: on Windows,
  crossterm fires both a key-down and a key-release event for a single
  keystroke; error messages shown after an invalid operation (e.g. attempting a
  move or squash with unstaged changes) are dismissed immediately because the
  key-release event is treated as the user acknowledgment key press, making the
  message unreadable; filter out `KeyEventKind::Release` (and
  `KeyEventKind::Repeat` if appropriate) events in the input handling layer so
  that only `KeyEventKind::Press` events are acted upon, matching the Linux
  behavior where only press events are emitted
- [X] T137 P2 bug - First commit always excluded when browsing complete history:
  when the user passes the very first (root) commit of the repository as the
  positional `base` argument, that commit is never shown in the commit list; the
  root cause is that `main.rs` always filters out the reference-point commit
  (`filter(|c| c.oid != reference_oid)`) because in the normal branch-workflow
  the merge-base is shared history that should not be editable; for
  complete-repository history this invariant does not hold and the root commit
  must be included; the fix should detect the root-commit / no-parent case (or
  add an `--all` flag) to skip the exclusion filter so that all commits from
  HEAD down to and including the first commit are shown and can be reordered,
  squashed, or split; the rebase engine's `reference_oid` concept (the "parent"
  onto which cherry-picks land) also needs to handle the case where there is no
  parent commit — likely by cherry-picking onto an empty tree for the first
  commit in the new sequence

## Bug Fixes — Squash & Fixup
- [X] T131 P1 bug - Fixup conflict resolution incorrectly opens commit message
  editor: when a fixup operation causes a conflict in the squash tree itself and
  the user resolves it, `RebaseContinue` in `main.rs` always opens the editor
  for the commit message (via `squash_finalize`) regardless of whether the
  operation was a squash or a fixup; the `SquashContext` needs an `is_fixup`
  field (or equivalent) so that the editor is skipped and the target message is
  used as-is when finalizing a fixup, mirroring the non-conflict path in
  `PrepareSquash`
- [X] T132 P1 bug - Fixup conflict falsely reported as still unresolved: after
  the user resolves a conflict during a fixup (either manually or via mergetool)
  and presses Enter to continue, `rebase_continue` in `git2_impl.rs` re-reads
  the index with `index.read(true)` and calls `index.has_conflicts()`, which
  returns true even though the working-tree file has been correctly resolved and
  staged; investigate whether libgit2's in-memory index is not being refreshed
  from disk before the `has_conflicts()` check, or whether deleted-file
  conflicts leave behind phantom stage entries, and fix so that a genuinely
  resolved index is not incorrectly treated as unresolved
- [X] T133 P1 bug - Aborting a fixup after a conflict leaves dirty working tree:
  `rebase_abort` in `git2_impl.rs` resets the branch ref and calls
  `checkout_head()`, but this does not clean up untracked files or staged
  deletions that were left behind by the failed cherry-pick (e.g. a file that
  was deleted in the conflict appears as a staged deletion and also as an
  untracked file after the abort); the abort should additionally clean untracked
  files and reset the index so the working tree matches HEAD, similar to what
  `git checkout -f HEAD` followed by `git clean -fd` would do (fixed by T130:
  libgit2's `checkout_head(force)` already resets both the index and workdir to
  HEAD, including files absent from HEAD's tree; the dirty-workdir symptom was a
  consequence of T130's `stage_file` bug leaving the index in a corrupt state;
  integration test added to confirm)
- [X] T134 P1 bug - External editor conflict resolution not detected during
  squash/fixup: when a conflict occurs during squash or fixup and the user
  resolves it by editing the conflicted file in an external editor (e.g. VS
  Code) and saving, git-tailor does not detect the resolution; opening the
  built-in mergetool afterward still shows the original conflict markers as if
  the external edits were ignored; resolving via the built-in mergetool works
  correctly; the likely cause is that git-tailor reads the file content from
  git2's in-memory state or a cached copy rather than re-reading from the
  working tree on disk when checking conflict status or launching the mergetool

## Bug Fixes — Split
- [X] T147 P1 bug - Segfault when splitting a submodule-change commit per file:
  calling "split per file" on a commit that updates a submodule revision causes
  a segfault; the split-per-file path in `git2_impl.rs` iterates over the
  commit's diff entries and builds per-file patches using `Diff::apply_to_tree`,
  but a submodule change produces a delta whose old/new objects are commit OIDs
  rather than blob OIDs; attempting to treat a submodule entry as a regular blob
  (e.g. passing it to `Blob::lookup` or building a patch from it) likely
  triggers a null dereference or invalid memory access inside libgit2; the fix
  should detect submodule deltas (delta kind `GIT_DELTA_*` where the object mode
  is `GIT_FILEMODE_COMMIT`, i.e. `0o160000`) and handle them explicitly — either
  by applying the submodule pointer update as a tree-level operation instead of
  a blob diff, or by grouping all submodule deltas into a single synthesised
  commit so the split result is well-formed; add an integration test using a
  `TempDir` repo with a real submodule to reproduce the crash and verify the fix
- [X] T148 P2 bug - Split commits lose the original commit message body: all
  three split strategies (per-file, per-hunk, per-hunk-group) construct the
  message for each new commit using only `commit.summary()` (the first line),
  appending a `(n/total)` counter; a commit whose message has a multi-line body
  or a detailed description will have that body silently discarded; the fix
  should use `commit.message()` instead, replacing just the first line with the
  summary + counter so the full body is retained in all split commits (or at
  least in the last one, mirroring what `git commit --amend` and `git rebase` do
  by default); all three `format!` message expressions in `git2_impl.rs` need
  updating
- [X] T150 P2 bug - Splitting the root commit in `--all` mode fails with "Can
  only split a commit with exactly one parent": `split_commit_per_file`,
  `split_commit_per_hunk`, and `split_commit_per_hunk_group` in `git2_impl.rs`
  all reject commits with `parent_count != 1`; the fix should apply the same
  pattern used for `move_commit` — build the first split-piece commit as a new
  orphan root (applying its diff onto an empty tree with no parents), then
  cherry-pick the remaining split pieces and any later commits on top

## Bug Fixes — Move Commit
- [X] T149 P2 bug - Moving a commit to the earliest position places it second
  instead of first: when using `gt --all` (or any case where the oldest visible
  commit is also the root commit), selecting a commit and choosing to move it
  before the first commit in the list results in the commit being placed
  immediately after the root commit rather than before it; the status message
  reports success; the root cause is likely that `move_commit` in `git2_impl.rs`
  resolves the "insert before first commit" target as "insert after merge-base /
  root", but for `--all` the root commit is included in the editable list which
  makes this the wrong reference point; the fix should ensure that when the
  target position is before the first commit, the entire cherry-pick chain is
  rebuilt with the root commit cherry-picked onto an empty tree first, the same
  way T137 handled the no-parent case for the initial rebase

## Interactivity — Conflict Resolution
- [X] T135 P2 feat - Add option to open the configured editor when resolving a
  conflict: the conflict view currently offers a key binding to launch the
  mergetool (`core.mergetool` / `merge.tool`); add a second key binding (e.g.
  `e`) that instead opens the conflicted file in the user's configured editor
  (`core.editor`, falling back to `$VISUAL`, then `$EDITOR`, then a sensible
  default such as `vi`); after the editor exits, re-check the file for conflict
  markers and update the conflict view state accordingly, the same way the
  mergetool path does

## Interactivity — Fragmap View
- [X] T105 P2 feat - Add glyph-weight focus highlighting to the fragmap matrix:
  clusters related to the focus commit (selected commit in CommitList, source
  commit in SquashSelect/MoveSelect) use heavy glyphs — `█` for touched squares
  and `┃` for connectors — while unrelated clusters use light glyphs — `▪` for
  touched squares and `┆` for connectors. Colors stay unchanged (white for
  conflicting squares, gray for squashable squares, red/yellow for connectors).
  This makes it immediately scannable which hunk groups the focus commit
  participates in without introducing new colors. "Related" means the cluster
  column contains a touch from the focus commit. Implement as a `FocusTheme`
  behind the `FragmapTheme` trait from T106.
- [X] T106 P2 feat - Refactor fragmap cell rendering into a `FragmapTheme` trait
  with four methods keyed by two enums: `SquareRole` (`Current` = the focus
  commit's own square, `Related` = another commit's square in a focus-cluster
  column, `Unrelated` = any square in a non-focus-cluster column),
  `ConnectorRole` (`Related` = the column is a focus cluster, `Unrelated` =
  otherwise), and `RelationType` (`Conflict` | `Squashable`); the trait methods
  are `square_symbol(SquareRole, RelationType) -> char`,
  `square_style(SquareRole, RelationType) -> Style`,
  `connector_symbol(ConnectorRole, RelationType) -> char`, and
  `connector_style(ConnectorRole, RelationType) -> Style`; implement
  `PlainTheme` reproducing the current uniform heavy-glyph behavior (no focus
  distinction); replace the inline constant lookups in `fragmap_cell_content`,
  `fragmap_connector_content`, and `build_fragmap_cell` with calls through the
  trait so that adding new themes (T105, T107) doesn't require scattering
  conditionals throughout the rendering functions
- [X] T107 P3 feat - Add `--theme <THEME>` CLI option to select the fragmap
  rendering theme; three themes are supported: `plain` (the current uniform
  heavy-glyph rendering with no focus-related highlighting, equivalent to
  DefaultTheme from T106), `highlight` (glyph-weight focus highlighting from
  T105 where clusters related to the selected commit use heavy glyphs and
  unrelated clusters use light glyphs), and `classic` (identical rendering to
  `--static`, reproducing the traditional fragmap tool appearance); store the
  selected theme in `AppState` and select the appropriate `FragmapTheme`
  implementation at startup; `plain` should be the default
- [X] T108 P1 fix - Fix fragmap relations not following file renames: when a
  file is renamed across commits, spans should cluster together if they overlap
  the same logical content, but currently they are treated as separate files and
  don't form clusters. Investigate the original fragmap Python implementation
  (https://github.com/amollberg/fragmap) to see how rename detection is handled
  in span clustering, and adapt the SPG logic in `src/fragmap/spg.rs` to
  properly track renamed files so that overlapping spans across renames are
  correctly clustered together

## Interactivity — Commit Detail View
- [X] T139 P3 feat - Add text search in commit detail view: add an incremental
  search mode activated by `/` (vim convention) that opens a search input bar at
  the bottom of the commit detail view; as the user types, highlight all matches
  in the visible diff content and scroll to the first match; support `n` / `N`
  to jump to next / previous match; `Escape` dismisses the search bar; the
  search should operate over the rendered diff text (file paths, hunk headers,
  and diff lines) and wrap around at the end of the content

## Build & CI
- [X] T112 P3 feat - Set up cargo-deny with configuration to check dependency
  licenses are compatible with Apache 2.0: install cargo-deny, create
  `deny.toml` config allowing Apache-compatible licenses (Apache-2.0, MIT,
  BSD-2-Clause, BSD-3-Clause, ISC, etc.), deny copyleft licenses (GPL, LGPL,
  AGPL), and add `cargo deny check` command to verify no license violations in
  the dependency tree
- [X] T113 P3 feat - Add cargo-deny to GitHub Actions CI: create or update
  `.github/workflows/ci.yml` to run `cargo deny check licenses` alongside
  existing format/clippy/test checks, failing the build if any dependency
  license conflicts are detected; ensure this runs on pull requests and main
  branch pushes

## Refactoring — TUI Architecture
- [X] T151 P3 fix - Eliminate duplication between `AppState::new()` and
  `AppState::with_commits()`: both functions repeat the same ~30 field
  initializations verbatim; implement `Default` for `AppState` containing all
  the zero-values, then have `with_commits` construct via `AppState { commits,
  selection_index, ..Default::default() }` and `new` delegate to `Default`;
  remove the duplicate field lists entirely
- [X] T152 P3 fix - Extract repeated `head_oid` fetch pattern in `main.rs`: the
  block `match git_repo.head_oid() { Ok(oid) => oid, Err(e) => {
  app.set_error_message(...); continue; } }` appears five times in the
  `AppAction` dispatch arms (PrepareSplit, PrepareDropConfirm, PrepareReword,
  PrepareSquash, ExecuteMove); extract a local macro or inline helper
  `get_head_oid!(git_repo, app)` that encapsulates the error path so each call
  site is a single expression
- [X] T153 P3 fix - Add `CommitInfo::is_synthetic()` helper to replace scattered
  inline checks: the expression `commit.oid == "staged" || commit.oid ==
  "unstaged"` is repeated in five or more places across `app.rs` and
  `commit_list.rs`; add a `pub fn is_synthetic(&self) -> bool` method to
  `CommitInfo` in `lib.rs` and replace every inline occurrence with a call to it
- [X] T154 P3 fix - Introduce `Oid` / `VirtualOid` types: replace raw `String`
  OIDs throughout the codebase with a newtype `Oid(String)` (short()/long()
  accessors, Display, From<String>, From<&str>, From<git2::Oid>) and a
  `VirtualOid` enum (`Real(Oid)`, `Staged`, `Unstaged`) for commit-list entries
  that may be synthetic working-tree pseudo-commits; add
  `CommitInfo::is_synthetic()`, `From<&Oid> for git2::Oid`, and update all
  call sites, tests, and snapshots
- [X] T155 P3 fix - Extract common split-commit preamble into a shared helper:
  `split_commit_per_file`, `split_commit_per_hunk`, and
  `split_commit_per_hunk_group` in `git2_impl.rs` each begin with ~20 identical
  lines (parse OID, find commit, bail on merge commit, compute `parent_tree`
  handling the root-commit case, get `commit_tree`); extract a private helper
  `fn load_split_commit(repo, oid) -> Result<SplitCommitParts>` returning the
  shared values, and apply the same extraction to the three `count_split_*`
  methods which duplicate the same setup
- [X] T156 P3 fix - Remove redundant `visible_clusters` double-iteration in
  `compute_layout`: `commit_list.rs::compute_layout` iterates the fragmap matrix
  twice with identical predicate logic — once to compute `visible_cluster_count`
  for the scrollbar decision, then again to build
  `visible_clusters: Vec<usize>`; compute the `Vec` first and derive the count
  from `visible_clusters.len()` to eliminate the duplicate pass
- [X] T157 P3 fix - Split `src/repo/git2_impl.rs` (2238 lines) into focused
  sub-modules under `src/repo/git2_impl/`: `reads.rs` (head_oid, list_commits,
  commit_diff, staged/unstaged_diff, default_branch, root_commit_oid,
  get_config_string), `split.rs` (the three split_commit_per_* methods +
  count_split_per_* + the load_split_commit helper from T155), `squash.rs`
  (squash_try_combine, squash_finalize, squash_commits), `move_drop.rs`
  (move_commit, drop_commit, reword_commit), `conflict.rs` (rebase_continue,
  rebase_abort, collect_conflict_files, write_conflicts_to_workdir,
  auto_stage_resolved_conflicts, read_conflicting_files), and `hunks.rs` (the
  pure free-function helpers: apply_single_hunk_to_tree, apply_hunk_to_content,
  apply_multiple_hunks_to_content, apply_selected_hunks_to_tree,
  apply_gitlink_delta_to_tree, split_lines_keep_eol); the `Git2Repo` struct
  stays in `git2_impl.rs` and each sub-module adds its `impl Git2Repo` /
  `impl GitRepo for Git2Repo` block; preserves the existing public API
- [X] T158 P3 fix - Move the inline `#[cfg(test)] mod tests` block (~1600 lines)
  out of `src/fragmap.rs` (2387 lines) into a separate `src/fragmap/tests.rs`
  file gated by `#[cfg(test)] mod tests;` in `fragmap.rs`; production code drops
  to ~700 lines and the file becomes navigable; no behavioral change
- [X] T159 P2 fix - Extract `AppState::reload_preserving_selection(&impl
  GitRepo)` to replace the five-times-repeated pattern `let saved_index =
  app.selection_index; reload_commits(&git_repo, &mut app); app.selection_index
  = saved_index.min(app.commits.len().saturating_sub(1));` in `main.rs` (drop,
  move, squash, squash_finalize, rebase_continue); each call site becomes a
  single line
- [X] T160 P2 fix - Extract a `handle_rebase_outcome` helper (free fn or
  AppState method) in `main.rs` to consolidate the repeated `match outcome
  { Ok(RebaseOutcome::Complete) => { reload + preserve_selection +
  set_success_message }, Ok(RebaseOutcome::Conflict(state)) =>
  app.enter_rebase_conflict(*state), Err(e) => app.set_error_message(format!
  ("{label} failed: {e}")) }` block; called by ExecuteDrop, ExecuteMove,
  PrepareSquash, RebaseContinue, and the squash finalize path; reduces ~80
  lines of boilerplate
- [X] T161 P3 fix - Extract a `run_external_tool<T>(terminal, kb_enhanced, f)`
  helper in `main.rs` that wraps the `with_external_process(kb_enhanced, f) +
  terminal.clear()?` pattern; used by editor invocations (PrepareReword,
  squash-message editor, conflict-finalize editor) and the mergetool/editor
  conflict-resolution paths; the four current call sites collapse from 4 lines
  each to 1
- [X] T162 P2 fix - Decompose `main.rs::main()` (~530 lines) into focused
  helpers: `load_initial_commits(&git_repo, &cli)` returning `(Vec<CommitInfo>,
  String, bool)` (extracts lines 222–254), `setup_terminal()` returning a RAII
  `TerminalGuard` that owns raw mode + alternate screen + keyboard enhancement
  and restores them on Drop (extracts lines 285–303 and 743–748),
  `init_app_state(commits, &cli, &git_repo)` returning the configured `AppState`
  with synthetic rows (extracts lines 305–320), and split the giant `AppAction`
  dispatch `match` into `dispatch_action(action, &mut app, &git_repo, terminal,
  kb_enhanced) -> Result<()>` so `main` reads as a clear setup → loop → teardown
  flow under 50 lines
- [X] T163 P3 fix - Decompose `views/commit_detail.rs::render` (~290 lines) into
  focused helpers: `build_metadata_lines(commit) -> Vec<Line>` (oid, message,
  author, dates), `build_file_list_lines(diff) -> Vec<Line>` (the "Changed
  Files:" section with status indicators), `build_diff_lines(diff) -> Vec<Line>`
  (file headers + hunk headers + colored +/- lines), and
  `compute_scroll_layout(content_area, content) -> ScrollLayout` (returns
  text_area, scrollbar areas, max_scroll, max_h_scroll); render becomes a
  composition of these helpers + the search-highlight pass + widget calls
- [X] T164 P3 fix - Decompose `views/commit_list.rs::build_rows` (~190 lines)
  by extracting `fn row_text_style(app, focus_ctx: FocusContext, commit_idx,
  is_selected, is_synthetic) -> Style` to replace the 60-line nested
  if/else-if chain that picks the foreground style based on
  squash/move/normal mode; introduce a small `FocusContext` enum (`Squash {
  source_idx }`, `Move { source_idx }`, `Normal`) to make the dispatch
  explicit; also add `AppState::fragmap_index(visual_idx) -> usize` to remove
  the three repeated `if app.reverse { len-1-idx } else { idx }`
  expressions in build_rows

## Refactoring — Integration Tests
- [X] T190 P1 feat - Move duplicated `file_content_at` and `commits_from_head`
  helpers into `tests/common.rs`: identical 8-line and 13-line definitions
  appear at `tests/split_commit.rs:20`, `tests/squash_commit.rs:23`,
  `tests/drop_commit.rs:23`, `tests/move_commit.rs:23` (and the matching
  `commits_from_head` at `:31`/`:34`/`:34`/`:34`). Move both to
  `tests/common.rs` as `pub fn file_content_at(...)` /
  `pub fn commits_from_head(...)` and remove the four local copies; ~80 LOC of
  duplication eliminated and ~80 call sites stay readable via
  `common::file_content_at(...)` / `common::commits_from_head(...)`.
- [X] T191 P1 feat - Move duplicated `NoOpRepo` GitRepo stub into
  `tests/common.rs`: the `struct NoOpRepo` plus its ~120-line `GitRepo` impl
  (every method `unimplemented!()`/panics) is defined identically at
  `tests/tui_main_view.rs:30` and `tests/tui_commit_detail.rs:33`. Promote to
  `pub struct NoOpRepo;` in `tests/common.rs` and import from both files;
  eliminates ~120 LOC of risky copy-paste that has to stay in sync with the
  `GitRepo` trait.
- [X] T192 P1 feat - Add `assert_complete!` / `assert_conflict!` macros for
  `RebaseOutcome`: the patterns
  `assert!(matches!(result, RebaseOutcome::Complete), …)` and `match outcome {
  RebaseOutcome::Complete => panic!("expected conflict"),
  RebaseOutcome::Conflict(state) => *state }` recur 40+ times across
  `tests/{drop,squash,move}_commit.rs` and `tests/mergetool.rs`. Add two macros
  to `tests/common.rs`: `assert_complete!(outcome)` and
  `expect_conflict!(outcome) -> ConflictState` (returns the boxed state,
  panicking otherwise). Call sites become one line each and read as intent
  rather than as a match-on-an-enum.
- [X] T193 P2 feat - Add `assert_history!(repo, base, &["msg1", "msg2"])`
  helper: the pattern "walk commits from HEAD back to base, assert count, then
  per-commit assert summary contains/equals X" is repeated 15+ times across
  `tests/{split,squash,drop,move}_commit.rs` with bespoke loops. Add a helper in
  `tests/common.rs`: `pub fn assert_history(repo: &git2::Repository, base:
  git2::Oid, expected_summaries: &[&str])` that verifies the count and each
  summary in oldest-to-newest order with descriptive panic messages. Each test
  then asserts the post-rebase commit graph in a single line.
- [X] T194 P2 feat - Add `assert_file_contents!` macro: the pattern
  `assert_eq!(file_content_at(&test.repo, head_oid, "a.txt"), "alpha2\n");`
  appears 30+ times across the rebase-op tests. Add
  `assert_file_contents!(&test.repo, head_oid, "a.txt", "alpha2\n")` in
  `tests/common.rs` so call sites read declaratively and produce better failure
  messages including the file path. Build on T190 so the macro can call
  `common::file_content_at` directly.
- [X] T195 P2 feat - Build a `TuiTestHarness` to consolidate
  backend/terminal/draw/snapshot boilerplate: every TUI test repeats ~6 lines —
  create `TestBackend`, wrap in `Terminal`, call `terminal.draw(|f| ...)`, clone
  the buffer, snapshot. Repeated 20+ times across `tests/tui_*.rs`. Add
  `pub struct TuiTestHarness` to `tests/common.rs` with `new(width, height)`,
  `render(|frame| { ... }) -> Buffer`, and a `snapshot()` convenience that
  delegates to `insta::assert_debug_snapshot!`. Reduces each TUI test to: `let
  mut h = TuiTestHarness::std(); let buf = h.render(|f|
  views::commit_list::render(&mut app, f)); h.snapshot();`.
- [X] T196 P3 feat - Introduce terminal-dimension constants for tests:
  `TestBackend::new(80, 24)` / `(120, 20)` / `(80, 10)` / `(60, 10)` /
  `(80, 12)` are scattered across 25+ TUI test sites
  (`tests/tui_squash_select.rs`, `tui_move_select.rs`, `tui_main_view.rs`,
  `tui_commit_detail.rs`, `tui_theme.rs`, `tui_fragmap.rs`). Define a small set
  of named constants in `tests/common.rs` —
  `TERMINAL_STD: (u16, u16) = (80, 24)`,
  `TERMINAL_WIDE: (u16, u16) = (120, 20)`,
  `TERMINAL_SHORT: (u16, u16) = (80, 10)`,
  `TERMINAL_NARROW: (u16, u16) = (60, 10)`,
  `TERMINAL_PICKER: (u16, u16) = (80, 12)` — and replace the magic numbers.
  Pairs naturally with T195's `TuiTestHarness::std()` / `wide()` / `short()`
  constructors.
- [X] T197 P3 feat - Generalize the 3-commit TUI fixture into
  `common::create_n_commit_app(&[...])`: the helper `make_app_in_squash_select`
  / `make_app_in_move_select` and similar in 6+ TUI test files all build an
  `AppState` whose `commits` field is a hand-rolled
  `vec![common::create_test_commit("aaa111…", "Oldest"), ...]`. Add `pub fn
  create_n_commit_app(summaries: &[&str]) -> AppState` to `tests/common.rs` that
  synthesises deterministic OIDs from the index and populates `commits`.
  Per-file helpers shrink to one or two lines and adding a 4th/5th commit to a
  test no longer requires inventing a fake OID.
- [X] T198 P3 feat - Add `common::create_drop_conflict(&TestRepo) ->
  ConflictState` fixture: the same 3-commit setup that triggers a drop conflict
  (base → adds line → depends on dropped line) appears at
  `tests/mergetool.rs:119` and a couple of places in `tests/drop_commit.rs`
  (e.g. lines 185–210). Extract a helper that returns the resulting
  `ConflictState` so tests focused on conflict resolution start with a one-line
  setup and read more like specifications.
- [X] T199 P3 feat - Centralize stub `GitRepo` variants (NoOpRepo + FakeDiffRepo
  + a builder) in `tests/common.rs`: TUI tests need `GitRepo` instances that
  either panic on every call (`NoOpRepo`, see T191) or return a canned
  `CommitDiff` for one method (`FakeDiffRepo` lives inline in
  `tests/tui_commit_detail.rs`). Once T191 lands, also lift `FakeDiffRepo` and
  add a small builder pattern (e.g.
  `StubRepoBuilder::new().with_commit_diff(diff)
  .build()`) so future TUI tests that need to mock another `GitRepo` method can
  do so without copying the giant impl block.
- [-] T200 P2 feat - Introduce file-path constants for tests: hardcoded
  `"a.txt"`, `"b.txt"`, `"c.txt"`, `"x.txt"`, `"y.txt"`, `"z.txt"`,
  `"root.txt"`, `"unrelated.txt"` appear 50+ times across
  `tests/{split,squash,drop,move}_commit.rs` and `tests/mergetool.rs`. Define
  `pub const FILE_A: &str = "a.txt";` (etc.) in `tests/common.rs` and use them;
  makes test file usage grep-able and lets a future rename touch one place.
  Pairs naturally with T194's `assert_file_contents!` macro. (Flags: WONT DO)
- [X] T201 P2 feat - Add `assert_file_contents_at_head!` macro: the pattern `let
  head_oid = test.repo.head().unwrap().target().unwrap();
  assert_file_contents!(&test.repo, head_oid, path, expected);` recurred 15+
  times at pure-HEAD assertion sites. Added
  `assert_file_contents_at_head!($repo, $path, $expected)` to
  `tests/common/assert.rs` (delegates to `assert_file_contents!`) and migrated
  all pure-HEAD call sites in `drop_commit`, `move_commit`, `split_commit`, and
  `squash_commit`. Sites where the raw `git2::Oid` is also used for
  `find_commit`, `revwalk`, `merge_base`, or `assert_eq` comparisons are left
  using `assert_file_contents!` directly.
- [-] T202 P2 feat - Add `TestRepo::file_at_head(path)` shorthand: the pattern
  of looking up HEAD and reading a file's tree contents appears 50+ times after
  T190 lands as `let head_oid = ...;
  assert_eq!(common::file_content_at(&test.repo, head_oid, "a.txt"),
  ...)`. Add `pub fn file_at_head(&self, path: &str) -> String` on `TestRepo` so
  call sites become `assert_eq!(test.file_at_head("a.txt"), "alpha2\n")`. Halves
  the noise of HEAD lookups in assertions. (Flags: WONT DO)
- [-] T203 P2 feat - Add `TestRepo::commits(&[(path, content, msg), ...])`
  bulk-creation helper: the 3-commit setup `let base = test.commit_file(...);
  let mid = test.commit_file(...); let head = test.commit_file(...);` recurs 20+
  times across `tests/{split,squash,drop,move}_commit.rs`. Add `pub fn
  commits(&self, configs: &[(&str, &str, &str)]) -> Vec<git2::Oid>` on
  `TestRepo` so tests can write `let [base, mid, head]: [git2::Oid; 3] =
  test.commits(&[(...), (...), (...)]).try_into().unwrap();` (or destructure
  however ergonomic). Reduces ~80 LOC of noisy commit setup. (Flags: WONT DO)
- [-] T204 P2 feat - Add `oid()` / `TestRepo::oid_of()` conversion helpers: the
  conversion `&Oid::from(commit_oid)` (where `commit_oid: git2::Oid`) appears
  30+ times across the rebase-op and mergetool tests, often clustered in the
  same call expression (e.g.
  `git_repo.drop_commit(&Oid::from(to_drop), &Oid::from(head))`). Add either a
  free `pub fn oid(v: git2::Oid) -> Oid` in `tests/common.rs` or a
  `TestRepo::oid_of(git2::Oid) -> Oid` method so call sites simplify to
  `.drop_commit(&oid(to_drop), &oid(head))`. Trivial wrapper but removes a lot
  of visual repetition. (Flags: WONT DO)
- [X] T205 P3 feat - Move `create_fragmap` and `simple_cluster` helpers into
  `tests/common.rs`: `tests/tui_fragmap.rs:19-45` defines `create_fragmap(...)`
  and a `simple_cluster(...)` helper used 10+ times in that file, and
  `tests/tui_squash_select.rs:255` re-defines its own near-identical
  `simple_cluster`. Promote both to `pub fn` in `tests/common.rs` (parameterised
  over path / line range / commit OIDs) and import from both files; future TUI
  tests that need synthetic fragmap state get the helpers for free.
- [X] T206 P3 feat - Split large test files into sub-modules for navigability:
  `tests/split_commit.rs` (1177 LOC), `tests/squash_commit.rs` (1046 LOC),
  `tests/drop_commit.rs` (737 LOC), and `tests/move_commit.rs` (476 LOC)
  currently use comment banners (`// --- Conflict tests ---`) to group related
  tests. Replace each with a thin entry-point that just declares sub-modules,
  e.g. `tests/squash_commit.rs` becomes `mod happy_path; mod conflict; mod
  dirty_state;` with the actual tests in `tests/squash_commit/happy_path.rs`,
  `tests/squash_commit/conflict.rs`, etc. Each sub-module declares `mod common;`
  (or uses a shared path attr). Improves IDE file-tree navigation, surfaces the
  test taxonomy in `cargo test` output, and creates natural homes for per-group
  fixtures. No logic changes.
- [X] T207 P3 feat - Add a `common::prelude` module re-exporting
  frequently used test imports: every rebase-op test starts with the
  same import block — `use git_tailor::repo::{Git2Repo, GitRepo,
  RebaseOutcome}; use git_tailor::Oid; use anyhow::Result;` plus
  `mod common;`. Add `pub mod prelude { pub use crate::*; pub use
  git_tailor::repo::{Git2Repo, GitRepo, RebaseOutcome}; pub use
  git_tailor::Oid; }` inside `tests/common.rs` (or as
  `tests/common/prelude.rs`) so each test file can write
  `use common::prelude::*;` and drop ~5 lines of repeated imports.
- [X] T208 P2 feat - Add `TestRepo::write_file`, `stage_file`, and `commit`
  helpers and rename `commit_file` to reflect what it does: `commit_file(path,
  content, message)` actually writes the file to disk, stages it, and creates a
  commit — three distinct operations. (1) Add `pub fn write_file(&self, path:
  &str, content: &str)` that just writes the file to the workdir (replacing the
  repeated `let workdir = test.repo.workdir().unwrap(); std::fs::write(...)` pair
  at ~25 call sites across `drop_commit/dirty_state.rs`,
  `squash_commit/dirty_state.rs`, `split_commit/dirty_state.rs`,
  `move_commit/dirty_state.rs`, `reword_commit.rs`, and others). (2) Add `pub
  fn stage_file(&self, path: &str)` that stages a single file (replacing the
  4-line `index.add_path` + `index.write` block at ~10 call sites in the same
  files, plus `drop_commit/continue_abort.rs`, `drop_commit/error_cases.rs`,
  `split_commit/per_file.rs`, `commit_diff.rs`). (3) Add `pub fn
  commit(&self, message: &str) -> git2::Oid` that commits whatever is currently
  staged (useful in `commit_diff.rs` where files are manually staged before
  committing, and as the building block for `commit_file`). (4) Rename
  `commit_file` → `write_stage_commit` (or a name the implementer prefers) so
  the name accurately describes the three-step operation; refactor its body to
  call `write_file` + `stage_file` + `commit`. Similarly refactor
  `commit_files` to delegate to the new primitives. No test-behavior changes —
  purely mechanical cleanup.

## Interactivity — Basic UI
- [X] T168 P2 bug - Commit detail view not shown when right panel is too narrow:
  when the terminal is narrow or the separator has been moved far right,
  entering commit detail mode ('i') keeps displaying the fragmap/chunk-group
  matrix instead of the commit detail content; the app state correctly reflects
  `CommitDetail` mode but the render path in `main_view.rs` calls
  `commit_detail::render` with a very small `right_width` — investigate whether
  `render_in_area_without_fragmap_cols` is painting over the right panel area,
  or whether the `right_width > 0` guard should have a higher minimum (e.g.
  `MIN_RIGHT`) before switching to the split layout, and fall back to
  full-screen commit detail when the right area is too narrow to show it
  usefully
- [X] T167 P3 feat - Show a persistent hint in the footer that `h` opens help:
  append a short hint such as `Press 'h' for key bindings` to the footer line
  rendered in `render_footer` so first-time users can discover the help overlay
  without prior knowledge; the hint should appear in all modes that display the
  footer (commit list, commit detail) and be visually subordinate (e.g. dim
  style) so it does not compete with status messages or commit position info;
  when a status or error message is shown the hint should be suppressed so the
  two do not overlap

## Interactivity — Terminal Integration
- [X] T142 P3 feat - Support Ctrl-Z to suspend the TUI and return to the shell
  (Unix only): in raw mode the kernel line discipline no longer converts Ctrl-Z
  into SIGTSTP automatically, so the keystroke arrives as a key event; handle
  `KeyCode::Char('z') + CONTROL` in the event loop by tearing down the TUI
  (disable raw mode, leave alternate screen — the same cleanup already done for
  the external editor/mergetool), then calling `libc::raise(libc::SIGTSTP)` to
  suspend the process; when the user runs `fg` the process receives SIGCONT,
  resumes after `raise` returns, and re-initializes raw mode and redraws; gate
  the entire feature on `#[cfg(unix)]` — on Windows the key event is silently
  ignored; the teardown/restore logic should be extracted into a shared helper
  to avoid duplication with editor.rs and mergetool.rs

## Refactoring — TUI Architecture
- [X] T116 P3 feat - Review codebase for refactoring opportunities: audit
  existing code for duplication, overly complex functions, inconsistent
  patterns, and areas where abstractions could simplify implementation; identify
  specific refactoring targets like extracting common dialog patterns,
  consolidating similar error handling, reducing parameter passing, and
  improving module boundaries; create follow-up tasks for the most impactful
  improvements
- [X] T169 P1 feat - Extract shared list-selector key handling for squash_select
  / move_select / split_select: the three modal pickers in
  `src/views/{squash_select,move_select,split_select}.rs` each implement
  near-identical `handle_key(KeyCommand, &mut AppState) -> AppAction` bodies
  (MoveUp/MoveDown/PageUp/PageDown with index clamping, Confirm, Quit,
  ShowHelp). Extract a `handle_list_navigation(action, cursor: &mut usize, len:
  usize, page_size: usize) -> ListNav` helper (or trait) in a new
  `views/list_nav.rs` (or inside `views/dialog.rs`) that returns `Moved`,
  `Confirmed`, `Canceled`, `Help`, or `Unhandled`; each picker then becomes a
  small wrapper that maps `Confirmed` to its mode-specific `AppAction`. Should
  remove ~100 LOC of near-duplication and make adding new pickers trivial.
- [X] T170 P1 feat - Reuse `build_conflict_state` across drop / move /
  conflict-continuation paths: `src/repo/git2_impl/squash_op.rs` already defines
  a `build_conflict_state(...)` helper, but `src/repo/git2_impl/drop_op.rs:65`,
  `src/repo/git2_impl/move_op.rs:82`, `src/repo/git2_impl/conflict.rs:41` and
  `src/repo/git2_impl/conflict.rs:87` each construct
  `RebaseOutcome::Conflict(Box::new(ConflictState { ... }))` inline with
  duplicated field-population logic. Promote `build_conflict_state` to
  `src/repo/git2_impl.rs` (or a new `repo/git2_impl/conflict_builder.rs`),
  generalize its parameters to cover all four call sites, and replace the inline
  constructions. Centralises conflict-state assembly so future fields (e.g.
  operation label for the conflict dialog header) only need to be added once.
- [X] T171 P1 feat - Consolidate `render_squash_footer` and `render_move_footer`
  into a single `render_action_footer`: `src/views/commit_list.rs:726` and
  `src/views/commit_list.rs:769` are ~85% identical — both truncate the
  source-commit summary to the available width, build a `Line` with key-hint
  spans (Enter / Esc), and apply the same dim/footer styling; only the action
  label and the instruction text differ. Replace both with a single
  `render_action_footer(frame, app, area, label: &str, source_oid, instructions:
  &[(&str, &str)])` helper and call it from both call sites (lines 684 and 693).
  Reduces ~40 LOC and ensures squash/move footers stay visually consistent.
- [X] T172 P1 feat - Split `dispatch_action` in main.rs into per-AppAction
  helper functions: `src/main.rs:248` defines `dispatch_action` as a ~290-line
  `match` over `AppAction` where each arm contains 20–40 lines of side-effect
  logic (PrepareSplit, ExecuteSplit, PrepareReword, PrepareSquash, PrepareMove,
  …). Extract each non-trivial arm into a private
  `fn handle_<action>(...) -> Result<LoopAction>` helper so `dispatch_action`
  becomes a thin dispatcher (~80 LOC) where each branch is one function call.
  Use the existing `LoopAction` / `get_head_oid_or_continue!` infrastructure; do
  not change behavior. Greatly improves navigability of the event loop and
  makes individual actions easier to reason about and test.
- [X] T173 P2 feat - Split `app.rs` into `app/state.rs` + `app/keymap.rs`:
  `src/app.rs` (876 lines) currently mixes three concerns — the `AppState`
  struct and its many helper methods (move_*, scroll_*, page_*, set_message, …),
  the `AppMode` state-machine enum and its transitions, and the `KeyCommand`
  enum together with `AppMode::parse_key` / `read_event`. Convert `app.rs` to a
  module declaration that owns `AppMode`, `AppAction`, and `SplitStrategy`, move
  `AppState` and its inherent impls to `src/app/state.rs`, and move
  `KeyCommand`, `parse_key`, and `read_event` to `src/app/keymap.rs`. Re-export
  so external callers (`main.rs`, `views/*`) need no import changes. No
  behavior change.
- [X] T174 P2 fix - Replace hand-rolled scrollbars in commit_detail and dialog
  with ratatui's built-in `Scrollbar` widget: `src/views/commit_detail.rs`
  contains two custom `Paragraph`-based implementations — `render_scrollbar`
  (vertical, ~45 LOC) and `render_h_scrollbar` (horizontal, ~40 LOC) — that
  manually build `"█"` / `"│"` / `"─"` character strings; `src/views/dialog.rs`
  has a third, `render_dialog_scrollbar` (~35 LOC), with the same approach.
  `commit_list.rs` and `hunk_groups.rs` already use
  `ratatui::widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState}`
  correctly. Replace the three custom implementations with the same ratatui
  widget (using `VerticalLeft`, `VerticalRight`, or `HorizontalBottom` as
  appropriate); the two-pass layout geometry in `commit_detail.rs` that
  determines scrollbar area sizes must be kept — only the rendering step
  changes. Removes ~120 LOC of duplicated thumb-sizing arithmetic and aligns all
  scrollbars on a single rendering path.
- [X] T175 P2 feat - Extract cherry-pick helpers from `repo/git2_impl.rs` into
  `repo/git2_impl/cherry_pick.rs`: `src/repo/git2_impl.rs` (517 lines) currently
  houses the trait impl plus `cherry_pick_chain` (line 433),
  `rebase_descendants` (line 333), `collect_descendants` (line 402), and the
  internal `CherryPickResult` type (line 510). These are the shared rebase
  primitives consumed by drop / move / squash / split ops and form a cohesive
  sub-module of their own. Move them (plus any required helpers) to a new
  `src/repo/git2_impl/cherry_pick.rs`, expose them through `pub(super)` items,
  and re-export from `git2_impl.rs`. Brings `git2_impl.rs` closer to its
  trait-impl role and improves the mental model around rebase orchestration.
- [x] T176 P2 feat - Introduce a `Dialog` builder to reduce dialog boilerplate:
  Added `Dialog` struct to `src/views/dialog.rs` with a fluent builder API:
  `blank()`, `title()`, `section()`, `styled_line()`, `plain()`, `wrapped()`,
  `wrapped_indent()`, `wrapped_styled()`, `wrapped_styled_bold()`,
  `key_binding()`, `instructions()`, `push_line()`, and `render()`. `title()`
  adds surrounding blank lines implicitly; `section()` adds only a leading
  blank; `render()` pads the border title with spaces automatically. Refactored
  `drop.rs`, `conflict.rs`, `help.rs`, and `split_select.rs` to use it, removing
  ~55 net lines of repetitive span/style construction.
- [X] T177 P3 feat - Move domain types from `lib.rs` into a `domain/` submodule
  tree: `src/lib.rs` currently mixes the public domain types (`CommitInfo`,
  `FileDiff`, `Hunk`, `DiffLine`, `CommitDiff`, `DeltaStatus`, `DiffLineKind`,
  `Oid`, `VirtualOid`) with the module declarations and re-exports. Split into
  `src/domain/commit.rs` (commit + oid types) and `src/domain/diff.rs`
  (diff/hunk/line types), then re-export from `lib.rs` so external imports
  remain unchanged. Keeps `lib.rs` focused on crate-level wiring.
- [-] T178 P3 feat - Extract `validate_operation_preconditions` for drop / move
  ops: `src/repo/git2_impl/drop_op.rs` and `src/repo/git2_impl/move_op.rs` both
  open with the same prelude — call `check_no_dirty_state`, parse the commit and
  head OIDs, look up the commit objects, validate parent count (single-parent
  only). Extract a `fn validate_single_parent_op(repo, commit_oid, head_oid) ->
  Result<(Commit, Commit)>` helper in `git2_impl.rs`. Saves ~10 LOC and removes
  a class of copy-paste hazards. (Flags: WONT DO)
- [-] T179 P3 feat - Extract list-view scroll/selection helpers shared by
  commit_list and commit_detail: `src/views/commit_list.rs` (832 lines)
  and `src/views/commit_detail.rs` (822 lines) both implement scroll-
  bound clamping, page-size-derived navigation, and selection /
  scroll-offset coupling. Introduce a small `views/list_view.rs` with
  `compute_scroll_bounds(content_height, visible_height) ->
  (max_scroll, clamped_offset)` and a `ListRenderContext { selection_idx,
  scroll_offset, visible_height }` helper used by both; sets the
  pattern for any future scrolling list view. (Flags: WONT DO)
- [X] T180 P2 feat - Extract `compute_page_size` helper in app.rs: the idiom
  `visible_height.saturating_sub(1).max(1)` (keep at least one line of overlap
  when paging) is repeated at `src/app.rs:485`, `:494`, `:501`, `:507`, `:737`,
  `:743` (the dialog variant uses `dialog_visible_height` but the same
  arithmetic). Extract a small free function
  `fn page_size(visible_height: usize) -> usize` (with a doc comment explaining
  the one-line overlap rule) and call it from all six sites; remove the inline
  `// Keep at least one line overlap` comments now that the name documents the
  intent.
- [-] T181 P2 feat - Extract scroll-offset clamping helper: the pattern
  `.min(max_scroll)` for keeping a scroll offset within bounds appears in
  `src/app.rs` and several places in `src/views/commit_detail.rs` (around lines
  179, 295, 431, 432) and dialog scroll handling. Add a
  `fn clamp_scroll(offset: usize, max: usize) -> usize` helper (or
  `AppState::clamp_*_scroll` methods that wrap the field accesses) and use at
  all clamping sites. Reduces the chance of forgetting the clamp on a new code
  path. (Flags: WONT DO — `.min(max)` is already idiomatic; a wrapper adds no
  semantic value unlike page_size() which encodes a non-obvious rule)
- [X] T182 P2 feat - Add `VirtualOid::expect_real_oid()` (or `real_oid_cloned`)
  to eliminate `.as_oid().unwrap().clone()` chains: the pattern
  `commit.oid.as_oid().unwrap().clone()` appears at
  `src/views/commit_list.rs:100`, `:112`, `src/views/squash_select.rs:92`,
  `:93`, and `src/views/move_select.rs:108`. Add a method on `VirtualOid` such
  as `pub fn expect_real_oid(&self, ctx: &str) -> Oid` that clones the inner
  `Oid` or panics with a clear message if the variant is synthetic. Replace all
  five call sites; provides a single, well-named audit point if
  synthetic-vs-real handling ever needs revisiting.
- [X] T183 P3 feat - Replace `forward: bool` parameter with a `SearchDirection`
  enum: `advance_search_match(app: &mut AppState, forward:
  bool)` at `src/views/commit_detail.rs:153` is called with raw `true` /
  `false`, losing meaning at the call site. Define
  `enum SearchDirection { Next, Prev }` (in `app.rs` or
  `views/commit_detail.rs`) and use it instead so call sites read
  `advance_search_match(app, SearchDirection::Next)`. Trivial change but
  improves grep-ability and readability.
- [X] T184 P3 feat - Extract `next_match_index` pure helper for search cycling:
  the wrap-around modulo arithmetic in `advance_search_match` at
  `src/views/commit_detail.rs:157-166` mixes cursor cycling logic with
  `AppState` mutation. Extract `fn next_match_index(current: Option<usize>, len:
  usize, dir: SearchDirection) -> usize` (combine with T183) as a pure function
  so the cycling logic can be unit tested independently from the AppState
  plumbing.
- [X] T185 P3 feat - Extract `diff_path_with_prefix` helper for diff file
  headers: `src/views/commit_detail.rs:569-575` repeats
  `path.map(|s| format!("X/{}", s)).unwrap_or_else(|| "/dev/null".to_string())`
  for both `a/` and `b/` prefixes when rendering the `--- a/foo.rs` /
  `+++ b/foo.rs` diff header lines. Extract `fn diff_path_with_prefix(path:
  Option<&str>, prefix: &str) -> String` and call it twice; also defines a
  single place to change the `/dev/null` sentinel if needed.
- [X] T186 P3 feat - Introduce `DIALOG_BORDER_HEIGHT` / `DIALOG_BORDER_WIDTH`
  constants in `views/dialog.rs`: hardcoded `saturating_sub(2)` / `+ 2`
  arithmetic representing the top+bottom (or left+right) border occupies dialog
  inner-area calculations at `src/views/dialog.rs:45`, `:46`, `:80`. Define
  `const DIALOG_BORDER_HEIGHT: u16 = 2;` (and width if applicable) at module top
  and replace the magic `2`s. Also a good template for future per-view layout
  constants.
- [X] T187 P3 feat - Replace `"staged"` / `"unstaged"` string literals in
  `VirtualOid` with named constants: the labels appear at `src/lib.rs:88` and
  `:98` (and in doc comments at lines 72-74) for `VirtualOid::Staged` /
  `VirtualOid::Unstaged` rendering. Define
  `const STAGED_LABEL: &str = "staged";` and `const UNSTAGED_LABEL: &str =
  "unstaged";` at the top of the relevant impl block (or near the `VirtualOid`
  definition) and reference them from both arms, ensuring the two methods cannot
  drift out of sync.
- [X] T188 P3 feat - Introduce `ORIGIN_HEAD_REF` constant in
  `repo/git2_impl/reads.rs`: the magic string `"refs/remotes/origin/HEAD"` is
  hardcoded inside `find_reference("refs/remotes/origin/HEAD")` at
  `src/repo/git2_impl/reads.rs:209`, while related doc comments in
  `src/repo.rs:362-369` and `src/cli.rs:32-33` reference the same ref shape. Add
  `const ORIGIN_HEAD_REF: &str = "refs/remotes/origin/HEAD";` at the top of
  `reads.rs` and use it; if the value ever needs to change (e.g. for a
  non-`origin` remote default), there is one place to update.
- [X] T189 P3 feat - Switch `AppState` to `#[derive(Default)]`: the hand-written
  `impl Default for AppState` at `src/app.rs:375-410` enumerates ~25 fields,
  almost all of which already have natural zero/empty defaults. The only
  obstacle is `reference_oid: Oid::from("")` — add `impl Default for Oid`
  (returning the empty-string variant with the existing semantics) so `AppState`
  can be derived. Reduces ~30 lines of mechanical boilerplate and means new
  fields with `Default` types no longer require touching the constructor.
- [x] T191 P2 feat - Replace `is_fixup: bool` parameter with a `SquashMode`
  enum: the boolean is threaded through `AppMode::SquashSelect`, `AppAction`,
  `handle_prepare_squash`, and `enter_squash_or_fixup_select`. Define
  `pub enum SquashMode { Squash, Fixup }` with methods `label() -> &str` and
  `keeps_target_message() -> bool`, then replace all `is_fixup` parameters.
  Improves type safety and makes call sites self-documenting.
- [x] T192 P2 feat - Extract synthetic-commit guard helper: the pattern `if
  commit.oid.is_synthetic() { app.set_error_message("Cannot X ..."); return ...
  }` appears 10+ times across `commit_list.rs`, `app/state.rs`,
  `move_select.rs`. Add `AppState::guard_real_commit(&mut self, action: &str) ->
  Option<&CommitInfo>` that returns `None` (with error message set) when the
  selected commit is synthetic, replacing the boilerplate at each call site.
- [x] T193 P3 feat - Consolidate dialog enter/cancel helpers:
  `enter_split_confirm`, `enter_drop_confirm`, `cancel_split_confirm`,
  `cancel_drop_confirm`, `cancel_squash_select`, `cancel_move_select` in
  `app/state.rs` all follow the same pattern (set mode + reset
  `dialog_scroll_offset` on enter, set mode to `CommitList` on cancel). Extract
  private `enter_dialog(mode)` and `exit_dialog()` helpers and delegate from all
  6+ methods.
- [-] T194 P3 feat - Extract squash message preparation into a pure function:
  `handle_prepare_squash` in `src/main.rs` is ~50 lines with 9 parameters
  (`#[allow(clippy::too_many_arguments)]`). Extract the message-construction
  logic (fixup vs squash, editor invocation decision) into a testable pure
  function
  `fn build_squash_message(is_fixup, source_msg, target_msg) -> String`. (Flags:
  WONT DO — after T191 the message logic is just two `keeps_target_message()`
  one-liners; not worth extracting)
- [x] T195 P3 feat - Split `compute_layout` in `commit_list.rs`: the function is
  ~83 lines computing fragmap dimensions, title widths, and layout areas. Break
  into 2-3 sub-functions (`compute_fragmap_dimensions`, `split_table_areas`)
  each handling one concern, with the main function as orchestrator.
- [x] T196 P3 feat - Restrict unnecessary `pub` visibility in `commit_list.rs`:
  `build_header`, `build_constraints`, `fragmap_index` and similar helper
  functions are marked `pub` but only used within the module. Remove `pub` to
  narrow their visibility.
- [x] T197 P3 feat - Replace magic `2` literals in `commit_list.rs` layout
  calculations with a named constant: the value represents the two column-gap
  characters (separator after SHA + separator before fragmap) and appears ~6
  times in `compute_column_widths` and `compute_layout`. Define
  `const COL_GAPS: u16 = 2;` alongside the existing `SHA_COL_WIDTH` /
  `MIN_TITLE_WIDTH` constants and replace all occurrences.

## Startup & Performance
- [x] T211 P2 feat - Start the TUI immediately and stream commits one-by-one
  with a live counter dialog: added `commit_walker` to `GitRepo` returning a
  boxed iterator so `Git2Repo` yields one commit at a time from the underlying
  `git2::Revwalk`; added `AppMode::Loading { title, message, count }` rendered
  by a new `views::loading` module as a centerd dialog overlay; the loading loop
  in the new `src/loader.rs` module renders at ~60 fps and polls for Ctrl-C with
  `crossterm::event::poll(Duration::ZERO)` between commits — no background
  thread needed; split `load_with_progress` into three private helpers:
  `walk_commits` (iterator loop), `confirm_matrix_build` (Y/N dialog for large
  repos), `build_hunk_group_matrix` (fragmap computation with progress title);
  loading dialog shows `"Loading Commits"` title during the walk and
  `"Hunk Group Matrix"` during matrix computation; dialog border color changed
  from `DarkGray` to `Cyan` to match other info dialogs; Y/N matrix confirm
  labels changed from `Compute`/`Skip` to `Yes`/`No`.
- [x] T213 P2 fix - Replace `FragMapBuilder` step loop with a single-callback
  `build_fragmap()` to fix unresponsiveness when one file's SPG takes too long:
  remove `FragMapBuilder` and its `step()` / `run_dedup()` / `finish_matrix()`
  methods; add a `FragMapProgress` enum with variants `ClusteringFile {
  files_done: usize, files_total: usize }`, `Deduplicating`, and
  `BuildingMatrix`; change `build_fragmap` signature to
  `build_fragmap(commit_diffs: &[CommitDiff], deduplicate: bool, progress: &mut
  impl FnMut(FragMapProgress) -> bool) -> Option<FragMap>` where the callback
  returns `true` to continue and `false` to interrupt (returning `None` from
  `build_fragmap`); thread the callback down through `build_file_clusters` →
  `build_file_clusters_and_assign_hunks` → `build_file_spg` (in `spg.rs`),
  calling it after each commit generation is processed inside `build_file_spg`'s
  main loop to ensure responsiveness even for a single large file; also call it
  at the outer file-loop boundary (updating `files_done`), before deduplication,
  and before matrix construction; update `build_hunk_group_matrix` in
  `loader.rs` to call `build_fragmap` with a closure that renders the loading
  view, polls crossterm for `s`/`S` (skip), and updates `app.mode` with the
  appropriate `AppMode::Loading` variant for each phase — the closure captures
  `terminal_guard` and `app` by mutable reference; `build_hunk_group_matrix`
  stays `Result<Option<FragMap>>` (the `Result` wraps terminal I/O errors from
  rendering); `build_fragmap` itself stays `Option<FragMap>` with no `Result`
  since it has no I/O; update `assign_hunk_groups` (used by split) to keep its
  current internal structure but accept an optional no-op progress callback if
  needed for consistency; add or update any tests that directly used
  `FragMapBuilder`.

## UI — Theming & Dialogs
- [x] T212 P3 feat - Introduce semantic dialog kinds and text roles to eliminate
  scattered `Color` literals from dialog call sites: add a `DialogKind` enum
  (`Info`, `Confirm`, `Danger`) whose variants map to a fixed border color
  (`Cyan`, `Yellow`, `Red` respectively — matching the existing conventions);
  change `Dialog::render` to accept `DialogKind` instead of a raw `Color` for
  the border; add a `TextRole` enum (`Normal`, `Highlight`, `Muted`, `Key`,
  `Danger`) and corresponding `Dialog` builder methods (`role_line`,
  `role_wrapped`, etc.) that resolve the role to a `Color` internally; update
  all call sites in `views/` (`drop.rs`, `conflict.rs`, `split_select.rs`,
  `help.rs`, `loading.rs`, `squash_select.rs`, `move_select.rs`) to use the
  new API; the `theme.rs` module (or a new `dialog_theme.rs` sibling) owns the
  `DialogKind → Color` and `TextRole → Color` mappings so a future theme
  switch only needs to touch one place.

## Interactivity — Commit List & Operations
- [X] T190 P2 feat - Support dropping the root commit: currently `drop_commit`
  bails with "Cannot drop a merge or root commit" when `commit.parent_count()`
  `== 0`; update `drop_op.rs` to handle the root case separately — collect all
  descendants, make the first descendant an orphan root commit (using its
  existing tree and metadata, reusing the `plan_move_root_to_later` pattern from
  `move_op.rs`), then cherry-pick the rest of the chain on top; split the
  parent-count guard into two branches: `parent_count > 1` bails with "Cannot
  drop a merge commit", `parent_count == 0` takes the root path, `parent_count
  == 1` is the existing fast path; also update `validate_single_parent_op` (or
  introduce a separate `validate_non_merge_op`) if the refactored helper from
  T178 makes the split guard awkward; add a test in
  `tests/drop_commit/root_commit.rs` that verifies the root commit is dropped
  and the history is correctly rewritten.
- [X] T214 P2 feat - Allow squash/fixup into the root commit: currently
  `squash_commits` (and fixup) bail when the target commit has no parent because
  the cherry-pick chain requires a base tree; handle the root case by squashing
  the source commit's diff directly onto the root's tree, then creating a new
  root commit (no parents) with the combined tree and message; the source commit
  should then be removed from the chain using the existing rebase logic; add
  tests in `tests/squash_commit/` covering squash-into-root and fixup-into-root.
- [X] T215 P1 bug - Fix spurious conflict when squashing across a rename: when
  squashing commit B into an earlier commit A where a file touched by both was
  renamed in a commit between them, the tool incorrectly reports a conflict and
  leaves both the old and new filename to resolve — even though `git rebase
  -i` completes cleanly; investigate how `squash_op.rs` builds the cherry-pick
  chain across renames (the intermediate rename commit changes the path, so the
  cherry-pick of A's diff onto the post-rename tree likely applies to the wrong
  path); compare with how `move_op.rs` handles rename tracking; the fix should
  make the squash cherry-pick chain path-aware — either by detecting the rename
  and rewriting the diff path before applying, or by using the post-rename path
  consistently throughout the chain; add a regression test in
  `tests/squash_commit/` with a rename between the squash source and target.
- [X] T217 P1 bug - Fix wrong highlight row in hunk group matrix during move
  commit (`m`): when the move-select dialog is open, the highlighted row in the
  fragmap / hunk group matrix is always two rows below the empty placeholder
  line that marks the insertion point; investigate how `move_select.rs` (or
  `main_view.rs`) computes the highlighted matrix row from `insert_before` and
  trace back to where the off-by-two offset originates; fix the index
  calculation so the highlighted row tracks the insertion-point placeholder
  exactly; add or update the `tui_move_select` snapshot tests to cover the
  highlighted-row position.
- [X] T218 P2 feat - Add a "split out file" split option for multi-file commits:
  extend the split strategy menu with an additional option that applies when a
  commit touches multiple files and allows the user to peel one file's changes
  out into its own commit while keeping the remaining file changes together in
  the original commit's replacement; selecting this option from the split menu
  should open a second dialog listing the changed files in the selected commit,
  let the user choose which file to split out, then execute the rewrite as a
  two-commit split (chosen file first or otherwise consistently ordered);
  update the split TUI state/mode flow, add the backend split operation and
  validation/counting logic, and cover the new menu/dialog flow with TUI tests
  plus repository tests in `tests/split_commit/`.
  (Note: T218 is a known duplicate task number — see the other T218 below,
  "Add undo/redo of history-rewriting operations". Both were merged long ago
  under this number; not worth renumbering now.)

## Interactivity — Commit Detail View
- [X] T143 P3 feat - Add half-page scrolling to the commit detail view: bind
  `Ctrl-D` / `Ctrl-U` (vim convention) and `Ctrl-PageDown` / `Ctrl-PageUp` to
  scroll approximately half the visible content area at a time; the scroll
  amount should be derived from the current panel height so it stays
  proportional regardless of terminal size
- [X] T144 P3 feat - Add jump-to-top/bottom keybindings in the commit detail
  view: bind `g` / `G` (less/vi convention) and `Home` / `End` to scroll to the
  very first or very last line of the diff content
- [X] T145 P3 feat - Add horizontal scroll-to-edge keybindings in the commit
  detail view: bind `0` / `$` (vi/less convention), `Ctrl-A` / `Ctrl-E` (emacs
  convention), and `Ctrl-Home` / `Ctrl-End` to scroll the diff content fully
  left (column 0) or fully right (rightmost position) respectively
- [X] T146 P3 feat - Make the help overlay context-sensitive: pressing `?` (or
  `h`) in the commit detail view should show only the keybindings relevant to
  that view (scrolling, search, navigation back), while pressing it in the
  commit list shows only commit-list bindings; the current single monolithic
  help window is becoming too long as new keybindings are added; implement by
  passing the current `AppMode` to the help renderer and selecting the
  appropriate subset of bindings to display
- [X] T165 P3 feat - Navigate between files in commit detail view by pressing
  `f`: pressing `f` should jump the scroll position to the start of the next
  file's diff block in the commit detail view; pressing `F` (shift) should jump
  to the previous file; the file boundary can be detected from the rendered line
  list (each `FileDiff` entry starts with a file header line); wrap around when
  reaching the end/beginning of the file list so the navigation is cyclic
- [X] T209 P2 feat - Add `Space` / `b` (less convention) and `Ctrl-F` / `Ctrl-B`
  (vi convention) page-scroll keybindings in the commit detail view: `Space` and
  `Ctrl-F` scroll one page down, `b` and `Ctrl-B` scroll one page up; the scroll
  amount should match the existing `PageDown`/`PageUp` behavior (one
  visible-area height, keeping one line of overlap)

## Architecture & Robustness
- [X] T216 P2 feat - Add a persistent operation journal for crash safety: the
  cherry-pick rebase operations (move, drop, squash, fixup, reword, split) hold
  their in-flight state only in memory — in particular `ConflictState`
  (`original_branch_oid`, `new_tip_oid`, `remaining_oids`, the conflicting commit
  and files, etc.) lives in `AppState` while the user resolves a conflict. By
  that point the branch ref has already been advanced to a partial tip and the
  working tree holds conflict markers, so if gt is killed mid-operation the
  remaining-work state is lost: the operation cannot be resumed and the repo is
  left mid-conflict. Persist operation state to a durable journal under `.git/`
  (e.g. `.git/git-tailor/journal` for the serialized `ConflictState`, plus a ref
  such as `refs/git-tailor/orig` recording the pre-operation tip so the original
  commits are pinned against `git gc`). Write/refresh the journal when a mutating
  operation starts and when it enters a conflict; clear it on successful
  completion or abort. On startup, detect a leftover journal entry (an
  interrupted operation) and offer the user a recovery dialog: **resume** the
  rebase from the persisted `ConflictState` / `remaining_oids`, or **abort** by
  restoring the branch ref to the recorded original tip and cleaning the working
  tree. Keep this git2-native — do NOT write or depend on git's private
  `.git/rebase-merge/` format, so `git rebase --continue` / `--abort` will not
  act on this journal (recovery is via gt); the reflog remains a manual fallback
  (`git reset --hard <branch>@{1}`). Add integration tests that build a
  `ConflictState`, persist the journal, drop and reopen the repo handle, and
  assert the interrupted operation is detected and that both resume and abort
  restore correct state.
  NOTE: replacing the cherry-pick engine with `git2::Rebase` was investigated
  and rejected — libgit2 only exposes the non-interactive, range-based rebase
  (`git_rebase_init` over `upstream..branch`) and cannot express git-tailor's
  reordering operations (move, non-adjacent squash), which require an arbitrary
  commit order; its in-memory mode also writes no on-disk recovery state. A
  native journal delivers the crash-safety goal for *all* operations and is the
  shared foundation for undo (T218).
- [X] T218 P2 feat - Add undo/redo of history-rewriting operations via an
  operation stack: because every gt mutation (move, drop, squash, fixup, reword,
  split) only builds new commits and advances the branch ref — the previous
  commits remain in the object database — undo needs no per-operation inverse; it
  simply restores the branch ref to the tip OID recorded before the operation and
  checks out. Maintain a stack of operation records `{ label, tip_before,
  tip_after }` persisted alongside the T216 journal; **undo** pops the top record
  and restores `tip_before`, **redo** restores `tip_after` and pushes it back,
  with multiple levels supported by walking the stack. Pin the recorded tips
  against `git gc` by writing refs under `refs/git-tailor/undo/<n>` (a plain file
  holding a SHA does not protect objects from gc — only refs/reflogs do). Bind
  undo and redo to free keys in the commit-list view (`u` is taken by reload and
  `r` by reword, so choose unused keys) and document them in the help dialog.
  Safety: run the same dirty-state guard the operations use before undoing (a
  hard reset would clobber uncommitted changes), and validate that HEAD still
  matches the expected `tip_after` before allowing undo — if the user rewrote
  history via external git the stack is stale and must be invalidated or trimmed.
  Add integration tests: perform each operation, undo and assert history/file
  contents match the pre-operation state, redo and assert they match the
  post-operation state, plus multi-level undo/redo and stale-stack invalidation.
  Depends on T216 (journal infrastructure).
  (Note: T218 is a known duplicate task number — see the other T218 above,
  "Add a 'split out file' split option". Both were merged long ago under this
  number; not worth renumbering now.)
- [X] T219 P2 feat - Add opt-in auto-stash so dirty-working-tree operations just
  work: operations that currently refuse when the working tree has staged or
  unstaged changes (`move`, `drop`, `squash`, `fixup` via `check_no_dirty_state`,
  and `undo`/`redo`, which hard-reset the tree) should, when auto-stash is
  enabled, automatically stash the dirty state, run the operation, then restore
  it afterwards instead of bailing. Gate it behind a new CLI flag `--autostash`
  with a `GT_AUTOSTASH` env binding (default off, mirroring `--reverse` /
  `GT_REVERSE`), matching git's own `rebase.autoStash` ergonomics. Requirements:
  * Preserve the staged/unstaged split exactly: changes staged before the
    operation must be staged again afterwards, and unstaged changes must come
    back unstaged. (git2 supports this via `stash_save` then
    `stash_apply`/`stash_pop` with `REINSTATE_INDEX`; alternatively unstage the
    index and take a second stash so the two sets restore independently.) Include
    untracked files so nothing is lost.
  * Conflict-bearing operations: when the operation enters `RebaseConflict` the
    working tree holds conflict markers and the stash cannot be popped yet —
    defer the unstash until the operation truly finishes (after
    `rebase_continue` completes) or is aborted (`rebase_abort`), restoring the
    original staged/unstaged state in both cases. Surface a clear error if the
    stash cannot be reapplied cleanly (it conflicts with the rebased result)
    rather than silently dropping it.
  * Crash safety: record the stash reference in the operation journal (T216) so
    that if gt is killed between stashing and restoring, the recovery flow can
    reapply (or at least point the user at) the stash instead of leaving work
    stranded in the stash list.
  * Undo/redo (T218): `undo` / `redo` reset the working tree, so with auto-stash
    on they must stash before and restore after, the same as forward operations,
    keeping the user's in-progress edits intact across an undo/redo. The
    dirty-state guard in `apply_undo` / `apply_redo` should defer to the
    auto-stash path when enabled.
  * Plumb the flag from `cli.rs` into `AppState` / the repo layer and thread it
    to every guarded operation; when disabled, behavior is unchanged (still
    refuse with the current message).
  Add integration tests covering: staged-only, unstaged-only, and mixed dirty
  state restored exactly after move/squash; the conflict path (stash reapplied
  after continue and after abort); untracked files preserved; and an
  undo-with-dirty-tree round trip. Depends on T216 (journal) and interacts with
  T218 (undo/redo).

## Interactivity — Staging & Committing
- [X] T220 P2 feat - Stage all unstaged changes from within git-tailor: add a
  key binding in the commit list (e.g. `a` for "add", currently unused) that
  stages every unstaged working-tree change — modifications, additions
  (untracked files), and deletions — equivalent to `git add -A`. Add a
  `stage_all` method to the `GitRepo` trait (git2: `Index::add_all(["*"], …)`
  plus `update_all` to capture deletions, then `Index::write`) and wire the key
  through `commit_list::handle_key` and a new `AppAction`, reloading afterwards
  so the synthetic "staged" / "unstaged" rows refresh. Show a status message,
  including a no-op message when there is nothing to stage. Document the key in
  the help dialog. Scope: staging *all* changes at once is enough for now —
  per-file or per-hunk staging is out of scope.
- [X] T221 P2 feat - Commit staged changes from within git-tailor: add a key
  binding in the commit list (e.g. `c` for "commit", currently unused) that
  creates a new commit from the currently staged changes. Open the configured
  editor (reuse `edit_message_in_editor`) for the commit message; if the message
  is non-empty, build a tree from the index and create a commit with the current
  HEAD as parent, advancing the branch ref (cancel on an empty message, as
  reword does). Add a `commit_staged(message)` method to the `GitRepo` trait, and
  refuse with a clear message when nothing is staged. Reload afterwards so the
  new commit appears and the "staged" synthetic row clears; document the key in
  help. Scope: committing all staged changes with an editor-provided message is
  enough for now. Decide how this interacts with undo/redo (T218): a plain commit
  is additive rather than history-rewriting, so it need not be undoable in this
  task — but record the decision rather than leaving it implicit.

## Architecture & Robustness
- [X] T223 P3 feat - Add a `--clean-journal` CLI option that wipes all
  git-tailor recovery state: delete the journal file
  (`<gitdir>/git-tailor/journal.json`, and the `git-tailor` dir if it ends up
  empty) and every ref git-tailor writes under `refs/git-tailor/*` — the undo
  pins (`refs/git-tailor/undo/*`) and the in-progress pin
  (`refs/git-tailor/orig`) — discovering refs by globbing `refs/git-tailor/*`
  rather than from the journal contents, so stray refs are removed even if the
  journal is missing, corrupt, or out of sync. This is a manual escape hatch for
  when recovery state gets stuck. The option must NOT start the TUI: it performs
  the cleanup and exits (like the static-output path), and is meant to run on its
  own — combining it with the normal browse arguments should be rejected with a
  clear error (or those args ignored). Write a short summary to stdout when
  finished (e.g. whether a journal file was removed and how many refs were
  deleted). Implementation: add the flag in `cli.rs`; branch early in `main.rs`
  before terminal setup; enumerate-and-delete the refs via `references_glob`
  (best-effort, continue past individual failures) and remove the journal file,
  reusing/extending the `journal` module rather than duplicating ref names. Add
  integration tests that seed a journal file plus undo/orig refs (including a
  stray `refs/git-tailor/undo/*` not referenced by the journal), run the
  cleanup, and assert the file and all refs are gone and the summary reports
  them.

## Interactivity — Commit List
- [X] T225 P3 feat - Scroll the commit list with `Ctrl-Up` / `Ctrl-Down` without
  moving the selection: bind `Ctrl-Up` / `Ctrl-Down` (currently unused —
  `Ctrl-Left`/`Right` adjust the separator and `Ctrl-PageUp`/`Down` half-page
  scroll) to scroll the list viewport by one row while keeping the selected
  commit highlighted, like vim's `Ctrl-Y` / `Ctrl-E`. Only scroll as far as the
  selection stays visible — the selected row must never leave the visible window.
  Today the scroll offset always follows the selection, so this needs an
  independent scroll offset clamped against `commit_list_visible_height` (and the
  fragmap/detail layout). Make it behave intuitively in reverse-order mode
  (`--reverse`) too, and document the keys in the help dialog.

## Interactivity — Commit Detail View
- [X] T224 P3 feat - Show diff context around staged/unstaged changes in the
  commit detail view: the synthetic Staged/Unstaged rows render their diff with
  no surrounding context, while real commits show the default context, so the
  detail view is inconsistent. `reads::staged_diff` / `unstaged_diff` set
  `context_lines(0)` (needed for tight fragmap span extraction), and the detail
  view reuses that same diff. Show the same amount of context as a commit diff
  (`commit_diff`, default 3) for the detail view while keeping the 0-context
  spans for the fragmap — e.g. thread a context-lines parameter through the
  synthetic-diff reads, or add a detail-specific variant mirroring the existing
  `commit_diff` vs `commit_diff_for_fragmap` split. Relates to T166 (adjustable
  context), which should then also apply to the staged/unstaged rows.

## CLI — Shell Completion
- [X] T140 P3 feat - Add shell completion for CLI options: use `clap_complete`
  to generate static completion scripts (bash, zsh, fish) for all flags and
  value_enum variants (e.g. `--squashable-scope`). NOTE: zero-setup completions
  require distribution via a package manager (apt, brew, etc.) that can deposit
  the script in the right system directory at install time; users installing via
  `cargo install` will still need a manual one-time setup step.
- [X] T141 P3 feat - Add branch/tag completion for the BASE argument: extend the
  completion mechanism from T140 so that the positional `base` argument offers
  branch and tag candidates by querying `git2` for local branches,
  remote-tracking refs, and tags; degrade gracefully if the current directory is
  not inside a git repository. Same distribution requirement as T140.
- [X] T210 P3 feat - Add `gt completions` subcommand to generate and install
  shell completion scripts: `gt completions --shell <bash|zsh|fish>` prints the
  generated script to stdout; adding `--install` writes it to the conventional
  user-local path without requiring root — bash:
  `~/.local/share/bash-completion/completions/gt`, zsh:
  `~/.local/share/zsh/site-functions/_gt`, fish:
  `~/.config/fish/completions/gt.fish`; print a hint after install explaining
  any shell-reload step needed (e.g. `source ~/.bashrc`); this removes the
  manual setup burden for `cargo install` users and makes T140/T141 completions
  self-contained without depending on a package manager
- [-] T138 P3 feat - Add syntax highlighting to diff code in commit detail view:
  use `syntect` (already a transitive dependency) to highlight the code portions
  of diff hunks based on the file extension / language; convert syntect's
  `(Style, &str)` token pairs to ratatui `Span`s with mapped foreground colors;
  diff-specific styling (green/red for added/removed lines, hunk headers) should
  remain and take precedence — syntax colors apply to the code content within
  those lines; add a `syntect::parsing::SyntaxSet` and
  `syntect::highlighting::ThemeSet` to the application state (loaded once at
  startup) so highlighting is performed per-hunk on demand without re-loading
  assets; consider caching highlighted output per commit to avoid
  re-highlighting on every render. (Flags: WONT DO — `syntect` is not actually a
  dependency and is heavy to add; the current solid-fg +/- line coloring cannot
  coexist with per-token syntax colors without a delta-style background-tint
  redesign; and correct highlighting needs full old/new file blobs we do not
  store. See plan `investigate-task-t138`.)
- [X] T166 P3 feat - Increase and decrease diff context lines in commit detail
  view with `+` and `-`: pressing `+` should increase the number of context
  lines shown around each hunk (default 3, matching git's default), and `-`
  should decrease it (minimum 0); store the context line count in `AppState` and
  pass it through to `commit_diff` (or re-render the cached diff with the new
  context); changing the value should trigger a re-fetch or re-render of the
  diff so the change is immediately visible; show the current context line count
  in the footer or status line so the user knows the active value
- [X] T226 P2 bug - Make the header/footer/separator chrome readable across
  terminal themes. `HEADER_STYLE`, `FOOTER_STYLE`, `SEPARATOR_STYLE` (in
  `commit_list.rs`) and the status bar in `main_view.rs` paint `fg White` on
  ANSI-indexed backgrounds (`bg Green` / `bg Blue` / `bg Cyan`), assuming those
  ANSI slots are dark enough for white text. On pastel themes that remap ANSI
  green/blue to light shades (e.g. Catppuccin Mocha: blue `#89b4fa`, green
  `#a6e3a1`) the white-on-light text washes out, as does the `DarkGray`
  "Press 'h' for help" hint on the footer. Make the chrome contrast-safe on any
  terminal palette — prefer self-consistent explicit RGB (or reverse-video) for
  the bars instead of inheriting ambiguous ANSI background slots, so it is
  readable by default. A separate opt-in flag for overall UI coloring
  (analogous to `--theme`, which today only styles the hunk-group matrix) could
  be a follow-up nicety but should not be the primary fix.

## Architecture & Robustness
- [X] T230 P2 refactor - Interface-segregate the `GitRepo` god trait (54 methods,
  `src/repo.rs`). Split it into focused traits: `RepoRead` (the 17 read/query
  methods) plus mutation traits (`SplitOps`, `SquashOps`, `RewriteOps` =
  drop/move/reword/edit, `RebaseOps`, `JournalOps`, `UndoOps`, `StagingOps`,
  `StashOps`), keeping a bundle `trait GitRepo: RepoRead + SplitOps + … {}` with a
  blanket impl so existing `&impl GitRepo` bounds keep compiling. `Git2Repo`'s impl
  is already a thin delegation layer, so the impl regroups rather than changes.
  Then narrow the read-only consumers (`loader.rs`, `views/commit_detail.rs`,
  `views/main_view.rs`, `editor.rs`) to `&impl RepoRead`, and shrink the test
  doubles: today 74 `unimplemented!()` stubs across `StubRepo`
  (`tests/common/fake.rs`, 49/54) and `MockRepo` (`src/dispatch/tests.rs`, 25/54)
  — `StubRepo` becomes a `RepoRead`-only stub. Orthogonal to T240 (the *lower*
  `GitBackend` seam below `GitRepo`, split out of T222); this segregates the
  surface *above* it. Pure refactor, behavior-preserving.
- [X] T231 P2 refactor - Factor repeated dispatch-handler scaffolding
  (`src/dispatch/*`). (a) The `autostash_save()`-guard block is copied verbatim 8×
  (commit_ops.rs, split.rs, edit.rs, autofixup.rs) → one helper. (b) The "suspend
  TUI + `$EDITOR` on a message + empty/unchanged match" appears 5× (commit_ops.rs
  commit-staged/reword/squash, conflict.rs squash-continue, autofixup.rs edit
  message) → a helper returning an `EditedMessage { Text | Empty | Unchanged }`.
  (c) `handle_run_mergetool` / `handle_run_editor` / `handle_run_stash_tool`
  (conflict.rs) are three near-identical "suspend → run tool → refresh
  conflicting-files → rebuild conflict-state → banner" flows (the stash one is
  already the merged `use_mergetool: bool` shape) → one `run_conflict_tool`
  parameterized by the tool closure and target-state builder. (d) drop/move
  handlers are line-for-line identical but the git call + labels → a shared
  wrapper. Pure refactor; MockRepo dispatch tests already cover these paths.
- [X] T232 P2 refactor - Factor the `cherry_pick_chain` "finish" wrappers
  (`src/repo/git2_impl/*`). The Complete/Conflict result match is inlined 6×
  (drop_op.rs:57, move_op.rs:79, cherry_pick.rs:258, squash_op.rs:318,
  conflict.rs:79, edit_op.rs:155); squash already extracted `replay_and_advance` —
  generalize it to `advance_and_finish(repo, chain_result, checkout_target,
  log_msg)` and route the other five through it. Also collapse the 3× `ConflictState`
  construction (cherry_pick.rs:167/225, squash_op.rs:281) into one builder, and the
  3× `revwalk push→collect→reverse` idiom (drop_op.rs:75, move_op.rs:101/155) and
  4× empty-tree build into small helpers. Pure refactor; covered by existing
  integration tests.
- [X] T233 P3 refactor - Replace the `ConflictState` fat union with honest per-op
  state (`src/repo.rs:103`). It carries the common conflict fields plus four
  op-specific optional payloads (`moved_commit_oid`, `squash_context`,
  `autofixup_context`, `edit_context`) + an `is_orphan_root` flag, with consumers
  branching on which is `Some`; it is also abused by `begin_edit` (edit_op.rs) to
  journal an in-progress edit that has *no conflict*. Move toward an
  enum-of-contexts and separate the "in-progress journal record" from "conflict
  awaiting resolution". Touches journal serialization + crash recovery → do TDD
  against `tests/undo.rs` and the edit/recovery tests. Higher risk.
- [X] T234 P3 refactor - Break up the `AppState` god-struct (`src/app/state.rs`, 34
  flat fields). Extract the repeated `(offset, max, visible_height)` scroll state —
  detail vertical, detail horizontal, and every dialog — into a reusable
  `ScrollState`, and group the detail-view, search and status fields into
  sub-structs. The commit-list fields are *not* a third scroll-triple: there is no
  `max` (the bound comes from `commits.len()`), the offset is an `Option` override,
  and the effective offset also needs `commits`/`reverse`/`selection_index`. Group
  those by cohesion instead — all five together in a `CommitListState` that owns
  the navigation, the scroll override and the row queries — so each becomes a real
  method rather than one reaching across four fields. The two row helpers that also
  set an error message keep their signatures on `AppState`, which composes list +
  status. Move `pending_autofixup_selection` off `AppState` entirely (the one
  transient-per-op field that leaks into cross-cutting state). Separately, lift the
  self-contained ~10-function detail search subsystem out of
  `views/commit_detail.rs` (929 lines) into its own module. Pure refactor.
- [X] T235 P3 refactor - Unify the two descendant-replay engines. `reword_op.rs`
  and `split_op.rs` (`finalize_split`) use their own `rebase_descendants`
  (cherry_pick.rs:28), which duplicates the cherry-pick mechanics of the
  conflict-aware `cherry_pick_chain` (drop/move/squash/edit) and differs only in
  what it does with a conflict. Share the step, but keep the distinction: split
  and reword replay onto a commit whose tree is identical to the original's, so
  the merge takes *theirs* at every path and the result equals the descendant's
  own tree — inductively down the chain, a conflict is impossible. Give that path
  a return type with no conflict variant, so callers are never made to handle an
  impossible case, and have it bail without journaling, writing the working tree
  or moving a ref. Two preconditions: per-file split must pin its last piece to
  the original tree (the one strategy where that invariant is emergent rather
  than structural), and both operations must reject merge commits in the replay
  range, which make the descendant revwalk unreliable. Cover with tree-identity
  assertions — a descendant-conflict test is unconstructible.
- [-] T236 P3 refactor - Split the two grab-bag files in the git2 layer
  (`git2_impl/journal.rs`, `git2_impl/reads.rs`) if they keep growing.
  WON'T DO — the trigger never fired and the "grab bag" premise is wrong.
  Both files are stable: `reads.rs` has been flat for two months (491 → 544 →
  512 — it shrank), and `journal.rs` grew 200 → 811 lines in its first 11 days
  then only +48 in the five weeks since, the last +43 of that being T233 refactor
  churn rather than new responsibility. `journal.rs` is also not a grab bag but a
  single persisted document (`JournalDoc`, one `journal.json`) with accessors:
  11 of its 15 `pub(super)` functions open with `load_doc` and 10 close with
  `save`; the supposed five concerns are four *fields* of that one struct;
  `is_empty` deliberately couples their lifecycles (the file is deleted only when
  all are empty at once); and the gc-pins are not state but a pure function of
  `undo`+`redo`, recomputed on every save. Splitting it would mean exposing
  `JournalDoc` and all its fields plus `load_doc`/`write_doc`/`save`/`UndoRecord`
  — an encapsulated core turned into a module-wide API to make one file shorter.
  (The original inventory also missed the in-progress/crash-record group, the
  most externally called cluster at 14 sites.) `reads.rs` is 25 functions
  averaging 16 lines, cohesive by role and clustered around shared private
  helpers that a split would cut across module boundaries.
  Re-open only if either file gains a genuinely independent concern — one with
  its own lifecycle, not another field of `JournalDoc`. Not on line count.
- [X] T237 P3 refactor - Reduce view-layer duplication. **Five** near-duplicate
  scroll-into-view helpers (operation_select, split_select, split_files_select,
  split_hunks_select, and autofixup — the last with variable-height items) →
  one `ScrollState::ensure_visible(start, height)`. The `reverse` up/down
  mirroring is duplicated across three modules (commit_list.rs handle_key with
  eight copies, list_nav.rs with four, move_select.rs folding it into
  `up ^ reverse`) → mirror the *key* once via
  `KeyCommand::with_vertical_mirroring`, so handlers reason in one direction and
  the display order is resolved in a single testable place. `ScrollListUp`/
  `ScrollListDown` must stay unmirrored: they move the viewport in display space
  and are already visual. Also collapse move_select's four near-identical
  navigation arms into one, and single-source the paging math on
  `app::scroll::page_size`. None of this had any test coverage — commit_list's
  handler had never been sent a navigation key — so land characterization tests
  first and require them to pass unchanged across every refactor.

## Interactivity — Split Commit
- [X] T227 P2 feat - Add a "split out hunk(s)" split option, mirroring T218's
  "split out file" at hunk granularity: peel one or more selected hunks
  (possibly across several files) out of a commit into their own commit while
  the rest stay together in the original commit's replacement. Selected from
  the split-strategy picker like every other strategy; since picking hunks
  needs the user to see the code (a bare file+line-range label isn't enough),
  confirming it opens a dedicated wide two-pane dialog
  (`AppMode::SplitHunksSelect`, `src/views/split_hunks_select.rs`) — a
  scrollable list of the commit's hunks (file path + old-side line range) on
  the left, a colored diff preview of the highlighted hunk on the right,
  mirroring how the main window splits the commit list from the detail view.
  `↑`/`↓` move the cursor, `v` toggle-selects the hunk in view, `Enter` splits
  out the marked hunks (falling back to just the hunk under the cursor when
  nothing is explicitly marked), `Esc` cancels. The backend operation
  (`GitRepo::split_commit_out_hunks`, `src/repo/git2_impl/split_op.rs`,
  reusing the existing hunk-application helpers in `hunks.rs`) identifies
  hunks as `(delta_idx, hunk_idx)` against the diff at a fixed context level
  (`repo::DEFAULT_CONTEXT_LINES`) — the same level the picker itself loads the
  commit's diff at, via `HunkPickerEntry` (`src/app.rs`), keeping the two
  consistent without needing a separate zero-context diff. Executes as a
  two-commit split via the existing "two-tree trick" (`split_commit_out_file`'s
  approach). Covered by repository tests in `tests/split_commit/out_hunks.rs`
  and TUI `handle_key`/snapshot tests in `tests/tui_split_hunks_select.rs`.

## Interactivity — Edit Commit
- [X] T228 P2 feat - Add an "Edit" operation (interactive-rebase's `edit`
  verb): pause on the selected commit with its tree checked out — as if
  `git rebase -i` had stopped there — and drop the user into a shell to
  freely edit files, `git add`, and `git commit` (including splitting into
  an arbitrary number of commits with custom boundaries, e.g. via
  `git add -p`); when the shell exits, continue. Reuse
  `src/external_tool.rs::with_tui_suspended` (today used for `$EDITOR` and
  the mergetool) to suspend/restore the TUI, spawning `$SHELL` (falling back
  to a sensible default, e.g. `/bin/sh`, if unset) instead; show an on-screen
  message before suspending explaining what to do and that exiting the shell
  continues. On resume, detect the resulting commit chain from the original
  parent to the new HEAD and splice it in place of the original commit,
  replaying descendants — reuse the exact `finalize_split` /
  `rebase_descendants` machinery `split_commit_per_*` already uses in
  `src/repo/git2_impl/split_op.rs` (Edit is architecturally a Split whose
  pieces are user-authored rather than computed). Needs a validation step
  before splicing — confirm the resulting HEAD still descends from the
  expected parent commit — and a clear, safe abort path if the user leaves
  the repo in an unexpected state (checked out elsewhere, a merge commit,
  etc.), in the spirit of the existing interrupted-operation journal/recovery
  system; a no-op (shell exited with no changes) should behave as a
  canceled operation, not a rewrite. Make the operation undo/redo-able like
  every other history-rewriting operation. Cover with repository tests
  (multi-commit output, no-op case, unexpected-state abort) and TUI tests for
  the suspend/resume flow.

## Interactivity — Squash Commit
- [X] T229 P2 feat - Add bulk "Autofixup" (mirrors `git rebase --autosquash`):
  a new action (not tied to a single selected commit) that scans the branch
  for `fixup!`/`squash!`-prefixed commits, matches each to the earlier commit
  whose summary line follows the prefix, and squashes/fixups each into its
  target in one bulk pass — bottom-up, respecting each target's position, so
  multiple fixups for the same target stack correctly. Reuse the existing
  squash/fixup backend (`src/repo/git2_impl/squash_op.rs`) as the primitive,
  looping it over the computed target pairing; show one confirmation dialog
  up front listing what will happen before running (the whole batch is a
  single undoable operation via the existing journal, like every other
  rewrite). Cover with repository tests (multiple fixups targeting the same
  commit, a fixup with no matching target, mixed fixup!/squash! prefixes)
  and a TUI test for the confirmation dialog.

## Demo & Promo Video
- [X] T238 P2 human - Watch the promo video end to end with fresh eyes and
  tighten whatever grates (Flags: HUMAN TASK). Every scene has been checked
  against its own narration and timings, but the whole thing has never been
  judged as one piece by someone not holding the numbers in their head. Render
  with `demo/build.sh video`; the pacing levers and what each is worth are in
  `demo/promo/README.md`.
- [X] T239 P2 human - Publish the promo video and link it from `README.md`
  (Flags: HUMAN TASK). Upload to YouTube, then link it as a **clickable
  thumbnail** — an image wrapped in a link. Do not embed `<video>` or an MP4:
  GitHub sanitises the tag out of rendered Markdown and crates.io ignores it, so
  an embed silently degrades to nothing on both.
  Done, minus the thumbnail: the video is published and the README's "## Videos"
  section links the playlist. The thumbnail requirement predates the decision to
  publish a *playlist* — a stable address, with individual videos replaced rather
  than updated when the interface changes — and was dropped rather than met. Not
  because a thumbnail would go stale: a committed local image wrapped in the
  playlist URL would not, only hotlinking `img.youtube.com/vi/<id>/…` would. It
  was dropped because the README already opens with `doc/demo.gif`, and a static
  thumbnail a few lines below would compete with an animated demo doing the same
  job better.

## Build & CI
- [X] T118 P2 feat - Set up GitHub Releases with pre-built binaries: create
  `.github/workflows/release.yml` that triggers on version tags (`v*`), builds
  the `gt` binary for `x86_64-unknown-linux-musl` (fully static, covers WSL2 and
  all Linux distros), `x86_64-pc-windows-msvc` (Windows native), and optionally
  `aarch64-unknown-linux-gnu` and `aarch64-apple-darwin`; use
  `taiki-e/upload-rust-binary-action` to strip, archive, and attach binaries to
  the GitHub Release automatically; the musl target should produce a zero
  shared-library binary (add `RUSTFLAGS=-C target-feature=+crt-static` if
  needed) so no system libs beyond the kernel are required
- [X] T247 P2 fix - Run the test suite on Windows and macOS in CI.
  `.github/workflows/rust.yml` was a single job on `ubuntu-latest`, while
  `release.yml` ships `x86_64-pc-windows-msvc` and `universal-apple-darwin`.
  Two of the three released binaries were *built* on their own runners but had
  never had a test executed on them — and the things that differ between these
  platforms are exactly what git-tailor leans on: path handling, file locking
  (`File::try_lock` for the session lock, which is what sets the MSRV),
  rename-over-existing semantics, and `fsync` meaning three different things
  across the three targets.
  Done — all three legs green. Two deviations and two findings worth keeping.
  Clippy went into the matrix rather than staying on Linux as planned: it lints
  what it compiles, and the `#[cfg(unix)]` / `#[cfg(not(unix))]` halves in
  `domain.rs` and `mergetool.rs` are different code per runner, so the non-Unix
  branches had never been linted at all. `--all-targets` builds the test
  binaries, so the separate build step went away. Split into `lint` (fmt,
  cargo-deny — genuinely platform-independent) and `test` (the matrix), with
  `fail-fast: false` so one platform breaking does not hide the others.
  The red first run was as predicted, and both failures were the same mistake in
  different clothes — a platform *assumed* rather than tested:
  * **macOS**, `EILSEQ` creating a non-UTF-8 filename. `#[cfg(unix)]` was the
    wrong axis: macOS is Unix, but APFS and HFS+ enforce UTF-8 in names. The
    axis that matters is whether the filesystem takes arbitrary bytes. Now
    `#[cfg(all(unix, not(target_os = "macos")))]` on the four tests that put
    such a path on disk; the in-memory round-trip tests stayed `#[cfg(unix)]`,
    because constructing one is fine there.
  * **Windows**, the session lock.
    `an_unavailable_lock_is_reported_as_such_not_as_busy` named
    `/proc/self/no/such/place`, relying on procfs refusing a directory. On
    Windows that is an ordinary relative path `create_dir_all` creates without
    complaint, so the lock was granted and the test fell through to `Ok`.
    Replaced with a path whose parent is a regular file, which no OS will create
    under. **macOS had been passing it by accident** — no procfs, `/` not
    writable — and would have started failing under a root CI container.
  Both were strengthened past the immediate fix: the lock test now asserts
  *which* step failed rather than only the refusal variant, since the variant
  alone would pass just as well if the directory were created and the error came
  from somewhere later.
  Also pinned `core.autocrlf=false` in `TestRepo::new`: Git for Windows sets it
  true globally at install and a repo inherits it, which would rewrite line
  endings under fixtures that assert on exact bytes.
- [X] T248 P2 fix - Stop `--clean-journal` quietly discarding uncommitted work.
  `journal::clean` scopes undo pins to this working tree but sweeps
  `refs/git-tailor/rescue/*` **repository-wide**, deliberately — rescue refs are
  content-addressed and have no other cleanup path. Those refs are the only
  thing keeping rescued uncommitted work reachable, and `run_clean_journal`
  reports just "removed N ref(s)". The CLI help (`cli.rs`) mentions only "undo
  pins and the in-progress pin", so nothing tells the user what they are about
  to lose.
  Two concrete ways this bites:
  * `main.rs` tells the user to run `gt --clean-journal` after an
    `UpgradeInterrupted`, which `migrate_v2` raises for any v2 fold — so
    following the tool's own advice unpins every rescued tree in the repository.
  * A second working tree running it deletes this one's rescue pins mid-run.
    The session lock is per working tree and does not prevent it.
  Scope, in order of how much it settles: say what is being removed (count the
  rescue refs separately, and name them, since each one is somebody's
  uncommitted work); decide whether rescue refs should be swept by this flag at
  all, or need their own opt-in; and fix the `UpgradeInterrupted` advice, which
  wants the journal discarded but not the rescues.
  Related: the fold's set-aside record has no in-app release either. Once a
  carry-back fails, `autostash_restore` steps aside, `abort_autostash` bails and
  `set_work_aside` refuses, so every later fold is refused with only a
  `git stash apply <oid>` to go on. Worth solving together — both are "the tool
  put work somewhere safe and gave the user no supported way to get it back".
  Done: rescue refs are kept by `--clean-journal` and counted, an
  in-flight fold is rescued before its pins go, and `--drop-rescued`
  lists each tree with the command that restores it.
- [X] T256 P2 refactor - Let the set-aside record say which lifecycle it has.
  One journal slot, `JournalDoc::autostash`, holds two things: an operation's
  `--autostash`, and the row a working-tree fold parked. `fold_temp_oid`
  discriminates them. Only one is ever live — `set_work_aside` refuses when the
  slot is taken, and the two writers are exclusive match arms in
  `dispatch/rewrite.rs` — so one slot is right; the discriminator is not.
  `pre_op_tip` is what breaks. For an auto-stash it is a real branch tip and
  `abort_autostash` hard-resets to it; for a fold it is the temporary commit,
  which must never be reset to. One field, two meanings, opposite safety
  properties — and four sites exist only to keep each consumer off the other's
  record: `autostash_restore` in `git2_impl.rs`, `abort_autostash` and
  `abort_work_aside` in `stash.rs`, and `finish` in `lift_op.rs`.
  The last one is the argument for doing this at all. `abort_work_aside` cannot
  check the branch its record names, because that name may belong to someone
  else's `--autostash` and would refuse an unwind that is perfectly in order.
  Sharing the slot cost a safety check rather than adding one.
  Replace `fold_temp_oid: Option<Oid>` with a sum type in the record —
  `Autostash { pre_op_tip }` / `FoldLeftover { temp_oid }` — keeping `stash`,
  `branch_refname` and `applied_with_conflict` alongside, which mean the same
  either way. `pre_op_tip` then exists only where it means a branch tip, the
  three "not mine" guards become match arms, and `abort_work_aside` can check
  the branch again.
  Two slots would be worse: two `Option`s of which at most one is ever `Some`
  states the invariant more weakly than one field does, makes every consumer
  check both, and still costs a journal migration — see `migrate_v2` for what
  those cost here.
  Do it with T248, whose "Related" paragraph is this slot getting stuck after a
  failed carry-back: the same record wanting a clearer owner.
  Done as a third journal slot rather than a sum type: `parked` is a
  sibling of `autostash`, so the six discrimination sites went instead
  of becoming match arms.
- [X] T241 P3 feat - Publish a Homebrew formula from a custom tap, updated
  automatically on each `v*` tag, so `brew install` works for people without a
  Rust toolchain. Create `jordfras/homebrew-tap` (the `homebrew-` prefix is what
  makes the short form resolve), giving users
  `brew install jordfras/tap/git-tailor`.
  Not homebrew-core, deliberately: core has a notability bar (roughly 75 stars /
  30 forks / 30 watchers, and this repo is at 3 / 0 / 0) and its formulae are
  bumped by PR, so "publish on every tag" is not a thing it does. Revisit only
  if the project ever clears that bar.
  A binary formula, not build-from-source — the release already produces exactly
  the assets it needs, with `.sha256` files alongside them:
  * `on_macos` is a single block: `universal-apple-darwin` covers Apple Silicon
    and Intel in one asset, so there is no `on_arm`/`on_intel` split to write.
  * `on_linux` needs both arches now that the release matrix builds
    `aarch64-unknown-linux-musl` as well as x86_64.
  * `def install` is just `bin.install "gt"`; the `test do` block can assert
    `gt --version`.
  Automation is a third job in `.github/workflows/release.yml`, after
  `upload-assets`: download the `.sha256` files from the release, render
  `git-tailor.rb` from a template, commit it to the tap repo. **The one real
  setup cost**: `GITHUB_TOKEN` is scoped to this repository, so pushing to a
  second repo needs a fine-grained PAT (contents-write on the tap) stored as a
  secret here.
  Considered and rejected: `cargo-dist` does tap publishing too, but adopting it
  means replacing the working `taiki-e` pipeline wholesale to gain one formula
  file. Also considered: self-tapping this repo via the two-argument
  `brew tap <user>/<name> <URL>` form, which works on any repo name and needs no
  second repo and no PAT — but leaves users a permanent two-command install
  instead of a one-liner. Worth falling back to if the PAT is the sticking
  point; if so, put the formula in `Formula/` (searched before
  `HomebrewFormula/`, then the repo root) and add it to `Cargo.toml`'s `exclude`
  so it does not ship inside the published crate.
  The Linux half of the formula can be tested locally — Homebrew is already
  installed on the dev machine.
  Done with a deploy key instead of a PAT: it does not expire and reaches only
  the tap. And with `if OS.mac?` / `elsif Hardware::CPU.arm?` instead of
  `on_macos`/`on_linux`, since `brew style` rejects `url` directly inside
  `on_macos`.

## Byte-Valued Domain Data
- [X] T249 P2 refactor - Give byte-valued domain data a type that refuses to be
  decoded by accident. Commit messages and repository paths are bytes to git,
  and the 3.1.0 work moved them to `&[u8]` at the trait boundary — correctly.
  Every bug found since has been a `String` reappearing at an *internal*
  boundary, because `Vec<u8>` -> `String` is one cheap call away and nothing in
  the type system objects: the autofixup editor decode (fixed), the lossy path
  key in T250, the lossy worktree-name hash in T251.
  `OsString` is not the answer and is worth recording as rejected: it models
  *platform* string semantics, so on Windows it is WTF-16 with no `from_vec` —
  a Latin-1 commit message has no representation there at all.
  Done with `bstr` for messages and `PathBuf` for paths, not the hand-rolled
  `Message`/`RepoPath` newtypes this task proposed. The two reasons recorded
  for rejecting `bstr` were both wrong. It is `MIT OR Apache-2.0` and its only
  required dependency is `memchr`, already in the tree via `regex`, so there
  was nothing to carry through `cargo-deny`. And the newtype's headline
  feature — no `Display`, so `format!("{msg}")` will not compile — guards the
  wrong thing: none of the three bugs came from a format string. All three
  came from an explicit `to_string_lossy()` at an *identity* boundary, which
  removing `Display` would not have caught. What stops those is a byte type
  that is `Hash + Eq` on its bytes and convenient enough to keep, which is
  what `BString` is.
  The rule the work settled on, and the one to apply next time:
  **decode at the render boundary, never before it.** `CommitInfo::summary`,
  `CommitInfo::message` and `DiffLine::content` stay lossy `String` — ratatui
  draws `&str`, and nothing rendered is written back. Map keys, hash inputs and
  anything that becomes a commit message or a tree path stay bytes.
  `bstr`'s `unicode` feature stays off: it pulls in `regex-automata`, and the
  only thing it was wanted for was `trim`, which `trim_ascii` covers.
  Scope was wider than the "~50 lines" this task estimated, because the path
  identity chain ran from `reads.rs` through `FileDiff`, the whole fragmap and
  `split_op`. That retyping is what closed T250, and needed no dependency.
- [X] T250 P3 bug - Split assigns hunks through a lossy path key.
  `fragmap.rs` keys `by_file: HashMap<String, Vec<HunkAssignment>>`, and
  `split_op.rs` builds those keys with `to_string_lossy()`. Every invalid byte
  becomes U+FFFD, so two distinct non-UTF-8 paths collapse to one key and split
  applies one file's hunk assignments to another — writing content to the wrong
  path, silently, since split does real tree surgery.
  The visible symptom turned out to be a refusal rather than silent corruption:
  the two files merge into one fragmap entry, so the commit looks like it has
  fewer hunk groups than it has and the split declines. The silent-corruption
  path is still reachable through the other split strategies.
  Fixed by retyping the identity chain to `PathBuf` — `FileDiff::old_path` /
  `new_path`, `build_rename_map`, `collect_file_commits`, `column_of`,
  `by_file`, `collect_commit_paths` — and writing index-entry paths through
  `domain::path_to_bytes` instead of refusing what would not decode.
- [X] T251 P3 bug - The per-working-tree journal prefix hashes a lossy name.
  `journal.rs` hashes `name.to_string_lossy()` to build `wt/<id>/`. Two linked
  worktrees whose names differ only in invalid bytes hash the same, so they
  share journal pins — quietly undoing the per-working-tree isolation added in
  3.1.0, whose whole point was that one tree's run must not unpin another's
  interrupted work. Hash the bytes instead.

## Architecture & Robustness
- [X] T254 P3 bug - Binary and mode-only changes slip past hunk-level splits.
  A binary file, an empty file and a mode-only change have no hunks, so every
  split that works by hunk had to place them deliberately and none did: they
  rode along in whatever piece took the original tree whole. Per-file splitting
  failed outright on a binary file that did not sort last.
  The rule settled on: a change with no hunk is as indivisible as a hunk.
  Split-out-hunks keeps it in the original commit (it cannot be picked), and
  its picker and "nothing would remain" guard count it as a remainder.
  Per-hunk gives each one its own piece after the hunks; per-hunk-group puts
  them together in one piece after the groups, since no fragmap column claims
  them. A mode change that comes with content changes travels with the file's
  first applied hunk. Per-file now writes each file's new side into the tree
  whole instead of patching it, which also covers gitlinks. Gitlink hunks in the
  hunk-level splits went to T258.
  Review turned up a second class: changes whose paths collide — a directory
  replaced by a file, a file by a directory, a binary file by a symlink, and
  renames onto or off such a path. No tree holds both sides, so splitting them
  apart failed, left empty pieces, or lost a file. Patching each strategy to
  skip the replaced deletion kept missing cases, so `SwapGroups`
  (`src/domain/swap.rs`) now gathers every set of colliding changes once per
  diff, and each strategy places a swap whole: one piece per file or per hunk,
  the earliest fragmap group of any of its hunks, and all of it when any part is
  picked for splitting out. The pickers' pre-checks count a swap as one through
  `SwapGroups::pickable`. Tree writes clear what a new path collides with
  themselves, since libgit2's `Index::add` keeps a replaced directory's entries
  when anything sorts before the file.
- [X] T258 P3 bug - Splitting by hunk mishandled submodule pointers.
  libgit2 shows a pointer change as one "Subproject commit" hunk, and the
  hunk-level splits applied it as text: split-out-hunks and split-per-hunk
  wrote a blob of that text under the gitlink mode, a corrupt pointer, or
  failed looking up the commit id as a blob. Applying a gitlink's hunk now
  writes the pointer whole. It keeps its one hunk rather than counting as
  hunkless, so the picker still offers it and its hunk numbering still lines up.
- [X] T253 P2 bug - Two files in one commit could collide onto one fragmap key.
  The fragmap keyed a file by its earliest name through a rename map that did
  not know when a rename happened, so a file added where another had been
  renamed from shared the renamed file's key. In one commit their hunks were
  concatenated, and splitting per hunk group read each file's hunks from the
  wrong list — refusing the split, or misrouting hunks.
  Settled rule: files are tracked as lineages (`src/fragmap/lineage.rs`), and
  each commit sees the files its first parent left — the parent its diff is
  against — taking what a merge brings in from the parent that has it. A rename
  carries a file to its new path; a copy, and a file added at a path a rename
  vacated, are new; a deleted file lies dormant and a later file at its path
  restores it; a file added where one is deleted in the same commit is new.
  Commits are walked parents first, as commit times need not grow from parent
  to child. A first attempt walked the list in date order with one global map
  and needed a rule per merge shape; review kept finding shapes it missed.
  The fragmap and split diffs detect renames only, ignoring `diff.renames`, so
  the matrix does not depend on a personal setting. No two changes in one
  commit are then one file, so `HunkGroupAssignment` is indexed per change of
  the split commit, the split refuses an assignment that does not match its
  diff, and nothing is looked up by path.
- [X] T252 P2 fix - Bound the span-propagation graph's path enumeration.
  `spg_enumerate_paths` (`src/fragmap/spg.rs`) enumerates every path through the
  graph eagerly and recursively with no cap. Measured: 34 commits produce
  149,931 deduped clusters in 4.1s release; a 2,000-commit disjoint file takes
  104s. `assign_hunk_groups` hardwires its `poll` closure to `|| true`, so none
  of it is interruptible — the event loop is simply gone for the duration, with
  no way to cancel and no progress shown.
  Two halves, and the second is worth doing even if the first is hard: cap or
  restructure the enumeration (the consumer only needs cluster membership, not
  the paths themselves, so a reachability computation may replace the
  enumeration outright), and thread a real `poll` through so a user can abort.
  Not a patch — the enumeration is the algorithm, which is why this is filed
  rather than fixed.
  Done in both halves. The hunk-group computation reports progress and can
  be canceled with Esc (`FragMapProgress`, `fragmap::Interrupted`,
  `progress_screen.rs`). The deduplicated matrix and split per hunk group no
  longer list paths: the matrix keeps, per node, the best suffix per commit
  set (`spg_columns`), and a split takes the best prefix and suffix through
  each of the commit's hunks (`spg_target_columns`) — exactly what the listing
  kept, checked against it by randomized oracle tests. With the listing gone
  the graph's own construction dominated, so its nodes are numbered rather
  than hashed, and `--static` draws from per-commit squash targets instead of
  rescanning columns per cell. On this repository: building the matrix for
  999 commits 8.2 s → 1.2 s, `--static` 58 s → 5.5 s, `--static --all` over
  1,231 commits from killed after five minutes and 4 GB to 18 s.
  `--full` still lists every path, since every distinct path is what it shows.
- [X] T255 P2 bug - A pure deletion belongs to no fragmap column.
  `spg::SpgSpan::from_new_hunk` and `attribution::hunk_new_span` both return the
  **empty** interval `[new_start+1, new_start+1)` when `new_lines == 0`, while
  `assign_hunk_groups`'s column probe (`fragmap.rs`, `column_of`) measures the
  same hunk as `[new_start, new_start + max(new_lines, 1))` and requires
  `overlap > 0`. An empty span can never satisfy that, so a deletion-only hunk
  gets `column_of == None`.
  Concrete symptom: split a commit that deletes lines in two unrelated files
  where neither region is touched by a neighbour. Both hunks key on `(None, [])`
  and collapse into one hunk group — the merge the comment above `column_of`
  says must never happen.
  **Do not fix this in `extract_spans`.** That function is `#[cfg(test)]` and
  documented "(legacy) ... Kept for tests"; an earlier attempt changed it, added
  a passing test, and shipped nothing. Its whole test block covers code the
  binary does not run, which is worth cleaning up separately.
  The fix is in the two production span builders or in the probe, and it is a
  change to the span-propagation algorithm's core: an empty interval for a
  deletion may be load-bearing for propagation arithmetic, where a zero-width
  point is not. Establish that before changing it.
  The concrete symptom above is not the bug: two deletions in untouched files
  both sit in the column only the split commit touches, so with the same
  relations they are one group by design. The bug is that a deletion's group
  disagreed with the matrix — split off from the hunks sharing its column, or
  merged with deletions in other columns. Fixed in the probe, not the spans:
  each hunk of the split commit is the graph node built from it, so its column
  is found by matching that node's span instead of by overlap, and a cut hunk's
  fragments take their hunk's column. Propagation and the matrix are
  untouched; on main~40, 93 of 544 commits regroup, all with deletions, and no
  other hunk's grouping changes.
- [X] T245 P3 bug - Work out what grafts and `refs/replace` do to the
  rewrite engine. 3.1.0 fixed a shallow clone's graft boundary being mistaken
  for a true root — rewriting it built a parentless commit and cut the branch
  off from everything upstream, and pushed, it would truncate shared history.
  Grafts (`.git/info/grafts`) and `refs/replace` have the same shape: a commit
  whose parentage is not what the object says. But `is_shallow()` does not
  report them, and libgit2's replace handling differs from git's own.
  Deliberately not chased at the time, because a guard written without
  understanding that difference would be guessing.
  Scope: first establish what libgit2 actually does — does `parent_ids()` follow
  a replacement? — then decide whether a guard is warranted and what it refuses.
  The answer may be that nothing is needed, which is a fine outcome to record.
  Established by experiment against libgit2 1.9.7 (git2 0.21): replace refs
  are not followed — `parent_ids()` gives the object's own parents — so
  git-tailor lists and rewrites the real history, and a rewritten commit simply
  stops being replaced. Nothing is lost; no guard. Grafts are followed, and
  rewriting a grafted commit (reachable with `--all`) wrote the fake parentage
  for real. The spike also found the shallow guard incomplete: reword and edit
  never called it, so rewording the boundary severed the branch. One check now
  covers both: `refuse_false_parents` compares each commit to be rebuilt —
  everything above what stays put, up to HEAD — with the `parent` lines in its
  own object, and refuses on a mismatch, naming the shallow clone or the graft.
  It replaced the `is_shallow()` root check. Moving a commit to root under
  `--all` in a shallow clone is now refused, as it rebuilds the boundary.
- [X] T244 P2 idea - Decide whether `--autostash` should invert to an opt-out
  `--strict` (Flags: HUMAN INPUT). The question that prompted the whole
  uncommitted-work-safety round, still unanswered. Squash/fixup on the Staged
  and Unstaged rows works on a dirty tree with no flag, while every other
  history rewrite refuses unless `--autostash` is passed.
  It is a cleaner decision than when it was first raised: both paths now park
  work the same way — a stash, tracked changes only, untracked files left where
  the user put them — so this is a choice about one behavior rather than a
  reconciliation of two. A product decision about defaults, not a mechanical
  one, which is why it carries HUMAN INPUT.
  Decided: auto-stash by default, covering the Staged and Unstaged folds;
  `--no-stash` (`GT_NO_STASH`) refuses instead, folds included, and
  `--autostash`, `-a` and `GT_AUTOSTASH` are gone.
- [X] T257 P3 bug - Autofixup identifies a target by its decoded summary.
  `AutofixupContext::message_overrides` is a `HashMap<String, BString>` keyed by
  the target's summary, and that summary is `CommitInfo::summary` — the lossy
  rendering built in `reads.rs` (`lossy(commit.summary_bytes())`). Two targets
  whose summaries differ only in bytes that do not decode render the same, so
  they collide: an override the user edited for one is written onto the other.
  `plan_autofixup`'s `fixup! <summary>` matching has the same exposure, and git
  itself does not — `--autosquash` matches subjects on their raw bytes.
  Same collision class as T250 and T251, but it did not go with them because
  the fix is not a retyping. **Keying on `Oid` is wrong** and the reason is
  recorded on the field: the OID is not stable across the batch's cascading
  rebases, which is precisely why the summary is the key. And the summary
  cannot simply become bytes — it is display data the whole TUI draws, searches
  and measures, and under the rule T249 settled on (decode at the render
  boundary, never before it) `CommitInfo::summary` staying a lossy `String` is
  correct.
  So this needs an identity for a target that is neither its OID nor its
  rendering: the summary's *bytes*, carried alongside the rendering through
  `AutofixupPair`, `AutofixupGroup` and the journal — a decision about what
  identifies a commit across a rebase, which is why it is filed rather than
  fixed.
  Narrow in practice: it needs two commits in range whose summaries differ only
  in undecodable bytes, and an edited override. The consequence is a message
  written to the wrong commit.
- [X] T259 P3 bug - An error part-way through an autofixup batch loses undo.
  `run_batch` (`autofixup_op.rs`) squashes the pairs one at a time with `?`,
  and the `journaled` wrapper records an undo entry only on `Ok`. So any error
  after the first pair has landed — a refused squash, a failed checkout, a
  journal write — leaves the earlier squashes on the branch with no undo entry
  and only an error to show for it. The false-parents guard is checked for the
  whole batch up front, so it no longer causes this, but nothing stops the next
  error that does. Likely shape: on `Err` after progress, record the undo entry
  for what landed (or restore the batch's original tip) before returning it.
- [X] T261 P3 bug - Squash, drop and move do not refuse a merge in the range
  they replay. They collect what to replay with `collect_descendants`, a plain
  revwalk that, by its own doc, can emit commits that are not descendants at
  all, or stop short of them, once a merge is in the range. Reword, split and
  edit refuse with `range_has_merge` first, and autofixup does since T257; the
  rest find out when libgit2's cherry-pick fails on the merge ("mainline branch
  is not specified"), or replay the wrong commits. Refuse the same way, with a
  message of our own.
- [X] T262 P3 bug - Every rewrite checks the branch against the tip read when
  its dialog opens, not the one the list was loaded from. Each `prepare_*`
  handler takes `head_oid` fresh (`get_head_oid_or_continue!`), so a commit made
  in another terminal between loading the list and choosing an operation passes
  `refuse_if_branch_moved`, and the rewrite acts on history the list never
  showed. The staleness tests only cover a move after that read. Keep the tip
  the list was loaded from in `AppState` and hand that to every operation.
- [X] T242 P1 fix - Make the journal durable: `write_doc`
  (`src/repo/git2_impl/journal.rs`) renames a temp file into place, which is
  atomic, but nothing is fsynced — not the temp file before the rename, not the
  containing directory after it. A power cut or kernel panic between the journal
  write and the ref move can leave the two disagreeing: a journal naming an
  operation the refs do not reflect, or refs that moved with no record saying
  what to undo. **The one open item that can still lose work** — everything the
  journal protects (undo/redo, the in-progress record that recovers a paused
  conflict, the auto-stash record naming a stash) depends on it being on disk
  when the process dies.
  Note which failure is worse. A journal that is **corrupt but present** comes
  back as `JournalStatus::Corrupt` and tells the user. A journal that is
  **missing** comes back from `load_doc` as `JournalDoc::default()` — "nothing
  was in progress" — so the refs have moved and nothing records what to undo.
  The silent one is the one to design for.
  Scope, in portability order:
  * `sync_all()` on the temp file before the rename. Portable — `fsync` on Unix,
    `FlushFileBuffers` on Windows — and it is what stops a half-written journal
    becoming visible.
  * fsync the containing directory after the rename, under `#[cfg(unix)]`. This
    is what makes the rename itself durable, and it has no portable form: a
    directory cannot be opened by `std::fs::File::open` on Windows at all
    (`CreateFile` needs `FILE_FLAG_BACKUP_SEMANTICS`, which std does not set).
  * Decide `F_FULLFSYNC` on macOS deliberately rather than by accident: plain
    `fsync` there does not flush the drive's own cache, so `sync_all()` means
    something weaker on macOS than on Linux.
  * Do **not** add a `windows-sys` dependency for `MOVEFILE_WRITE_THROUGH` (the
    Windows equivalent of the directory fsync, which `std::fs::rename` does not
    expose) on spec. Record the gap and revisit only with evidence.
  **Handle the Windows rename failure as part of this task**, not as a
  follow-up. `std::fs::rename` over an existing file fails on Windows when
  anything holds a handle to the destination, and antivirus and the search
  indexer take transient handles constantly. This is far more likely in practice
  than power loss, and nobody will report it — it surfaces as an occasional
  "failed to finalize journal" that looks like a fluke. The session lock keeps
  another git-tailor out; it does nothing about a scanner.
  Retry the rename with a short backoff, `#[cfg(windows)]`. Match on
  `raw_os_error()` — `ERROR_ACCESS_DENIED` (5) and `ERROR_SHARING_VIOLATION`
  (32) — rather than on `io::ErrorKind`, which does not distinguish these
  reliably across Rust versions. Cap the total wait low enough that a genuine
  permission error still fails promptly rather than hanging the TUI.
  **Measure the fsync cost first** — it sits on the path of every operation, and
  a sync per write may be noticeable on spinning disks or a network filesystem.
  If so, restrict it to the writes that immediately precede a ref move.
  Testing is the hard part and is honest to state: a crash between two writes is
  not reachable in-process. The `#[cfg(windows)]` retry will at least be
  compiled, linted and run now that CI covers all three targets (T247), which it
  would not have been before — but CI cannot manufacture a scanner holding a
  handle, so the retry's own behavior needs the helper exercised with an
  injected error. The rest is an audit that every write preceding a ref move is
  synced, recorded in the commit message.

- [X] T263 P1 bug - A journal that cannot be read is overwritten by the next
  thing that writes one, instead of being left alone. Eleven mutating helpers in
  `journal.rs` start from `load_doc(repo).unwrap_or_default()`, so a read or
  parse failure is indistinguishable from an empty document: the mutation lands
  on `JournalDoc::default()` and `save` writes that over the file. When the
  mutation is a *clear* — `set_worktree_source(None)`, `set_autostash(None)` —
  the result is empty, and `save` removes the journal outright.
  The loss: a journal holding an `autostash` record and a paused `in_progress`
  becomes unreadable, the next operation clears one field, and the stash naming
  the user's uncommitted changes is no longer referenced by anything. Nothing
  reapplies it and nothing says it is there.
  Reachable without exotic failures, and T242 made it the *remaining* way to
  lose work: startup reports a corrupt journal and carries on
  (`recovery.rs`, "Ignoring unreadable operation journal"), and the first
  operation after that warning is what destroys it. T242's own premise — that a
  corrupt-but-present journal "comes back as `JournalStatus::Corrupt` and tells
  the user" — is only true until something writes. Nor does it take
  corruption: on Windows, a scanner holding the file for longer than the read
  retries' 255 ms makes the read fail just the same.
  The decision this needs, which is why it is filed rather than fixed: a
  rewrite cannot proceed on a journal it cannot read, but refusing every
  operation until `--clean-journal` is run is a hard stop for what may be one
  stale byte. Likely shape: propagate the error from the mutating helpers
  (`load_doc(repo)?`) so the operation refuses and names the journal, and let
  `--clean-journal` remain the way out — but check what refuses *before* a
  rewrite starts, so a refusal lands where the user can still act on it rather
  than half-way through.
- [X] T265 P2 bug - `--clean-journal` destroys an interrupted fold's uncommitted
  work when the journal it is clearing cannot be read. `clean_journal`
  (`src/repo/git2_impl.rs`) finds the working tree to rescue through
  `journal::worktree_source(self).ok().flatten()`, so an unreadable journal skips
  the rescue silently, and `journal::clean` then sweeps the `wt/<id>/undo/*` pins
  that were the only things naming that tree. T263 made this the hatch gt sends
  the user to, which is what raises it from a corner to a hole: refuse to start,
  recommend `--clean-journal`, lose the work.
  The information is not gone. The pins are still there, and the tree-valued ones
  could be peeled into `refs/git-tailor/rescue/*` ahead of the sweep. A ref's own
  target has to be type-checked rather than peeled, since peeling a commit pin
  yields its tree and `rescued_trees` would then list it as rescued work. It
  over-keeps: `IndexChange` and `MixedReset` records pin index trees too, and
  nothing tells those from a fold's, so a repository with undo history would get
  a few extra rescue refs. That is the right side to err on, and
  `--list-rescued`/`--drop-rescued` already handle them.
  Autostash and parked stashes survive in `git stash list` either way, which the
  command's own output could say.
- [X] T266 P3 refactor - Take the event loop out of `main`. `fn main` is still
  some 270 lines, most of it the loop: the mode-to-handler `match` and the
  `Reload*` arm, which reloads, restores the selection and refreshes a detail
  view, together run to about 80 lines. Each could be a function taking
  `&mut AppState`, the repo and, for the reload, the terminal guard.
- [X] T243 P3 fix - Recognize a leftover fold commit before rewriting over it.
  A fold moves the branch onto a temporary "git-tailor: working-tree changes"
  commit and parks the other row in a stash. If its journal record goes before
  the fold finishes, the branch keeps that commit and the tree is clean, so the
  next rewrite treats the commit as the user's own. Nothing is lost: discarding
  the record first keeps the whole working tree in a rescue ref and drops the
  stash, or leaves the stash if keeping it failed.
  Only two paths get there, both after a crash. Startup unwinds an interrupted
  fold and offers a paused one for resuming; it discards the record only when
  the branch has moved since (`discard_stale`), e.g. a `git commit` on top of
  the temporary commit. Or `--clean-journal` with a fold interrupted or
  paused, which leaves the branch on the temporary commit. Auto-stash cannot
  produce a synthetic commit, and startup restores its leftover record itself.
  Done without an ownership model for parked work: every rewrite, a fold's
  included before it lifts, refuses one whose range holds a commit with exactly
  the temporary message, unless it is the fold in flight's own and the
  operation starts from it, or the rewrite drops that commit. The refusal says
  to drop it and points at `gt --list-rescued`, rather than giving a reset
  recipe. No warning when the list loads.
- [X] T267 P3 refactor - Move `render_mode` from `main.rs` to `views`, beside
  `views::handle_key`. Both are a `match` with one arm per `AppMode`, so a new
  mode needs an arm in each, and today one lives in the binary and the other in
  the library.

## Commit List Search
gitk-style search from the commit list: find commits whose message matches,
whose added/removed lines match, or which touch paths matching a glob; mark
them in the list and the hunk group matrix, step between them with `n`/`N`, and
carry the search into the detail view.
- [X] T268 P2 feat - Refactor: split the detail view's search into a shared
  part and a detail-specific part, so the list can reuse the first. Shared:
  the query string, input-active flag, raw key handling (`handle_search_event`
  — typing, Backspace, Enter, Esc, Ctrl-C) and the bar (`render_bar`: `/`,
  query, cursor, `[no matches]` / `[invalid pattern]` / `[i/n]`). Detail
  specific: matching rendered `Line`s, highlighting, scrolling to a match.
  `app.search` becomes the detail's instance; the list gets its own in T271.
  Pure refactor — no behavior change, existing tests pass unchanged.
- [X] T269 P2 feat - Refactor: keep the hunk group matrix diffs after loading.
  `walk_commits` already reads a zero-context `commit_diff_for_fragmap` for
  every commit, and `build_hunk_group_matrix` drops them; keep them, plus the
  staged/unstaged rows' diffs, so searching needs no git reads. They live with
  the commit list and are replaced together with it on every load and reload —
  not a parallel `Vec` on `AppState` that can drift from `app.list.commits`.
  Measured: ~0.8 MB for this repo's last 100 commits, ~19 MB for its whole
  history (1,439 commits), and no higher peak than today since the load holds
  them all at once anyway. If a huge `--all` ever needs it, pack each commit's
  lines into one buffer with offsets; not up front. Keep them also when the
  matrix build is skipped (`s`/`S`), so search works without the matrix.
- [X] T270 P2 feat - Domain-level commit search over the kept diffs, as pure
  functions returning the matching `CommitPos`es (and, for T276, the matching
  hunks), unit tested with fabricated `CommitDiff`s. Scopes:
  * message — regex over the full commit message;
  * diff — regex over added and removed lines (`git log -G` semantics; `-S`
    occurrence counting is deliberately left out);
  * paths — glob via `globset` (new dependency), matched against both old and
    new path, as bytes since paths need not be UTF-8. A pattern without `/`
    matches at any depth (`*.rs`), one with `/` is anchored at the repo root
    (`src/views/*.rs`), like `.gitignore`;
  * message + diff — the default, the union of the first two.
  Same regex flavor as the detail search (`regex` crate).
- [X] T271 P2 feat - Search bar in the commit list. `/` in `CommitList` opens
  it; raw keys are forwarded to it as `main.rs` does for the detail search. It
  takes the bottom row of the list area: full width in list-only mode, left of
  the separator in the split view (the detail's bar sits right of it). Matching
  runs in `dispatch` when the query changes, never in `render`. Enter leaves
  input mode and selects the first match at or after the selection, wrapping
  (as `less`); Esc dismisses. Shows the match counter. Measure typing latency
  on a large `--all` history; if live search lags, search on Enter instead.
  Update the help screen.
- [X] T272 P2 feat - Mark matching commits in the list. Matches are often in
  the diff rather than the summary, so a row-level marker is needed: e.g. a
  highlighted short-SHA cell for each match and a stronger style for the
  current one. When the summary itself matches, also highlight the matched
  text in the title, like the detail view does. Check it under every
  `--palette`, and that selection, squash/move marking and conflict coloring
  still read.
- [X] T273 P2 feat - `n`/`N` in the commit list move the selection to the
  next/previous matching commit, wrapping, keeping it on screen. Step from
  the selection, not from the last match, since `j`/`k` may have moved it.
  Typing already selects the current match, so the two agree until then.
  (Re-running the search on every reload already landed with T271, in
  `CommitListState::set_rows`.) In `SquashSelect`, `n`/`N` select the squash
  target instead (T279); `MoveSelect` leaves them unbound.
- [X] T274 P2 feat - Tab in the search bar cycles the scope (message + diff →
  message → diff → paths), shown as a tag in the bar (`[diff] /foo█ [3/17]`).
  Changing scope re-runs the search. An invalid glob in the paths scope shows
  `[invalid pattern]` like an invalid regex.
- [X] T275 P2 feat - Carry the list search into the detail view. Opening a
  commit while a regex-scope list search is active seeds the detail search
  with the same pattern, out of input mode, scrolled to its first match, so
  `n`/`N` work at once. The detail view shows context lines, so it may also
  stop on a matching context line — acceptable. For the paths scope there is no
  line regex: open at the first matching file instead (the file jump `f`
  uses). Leaving the detail view with a non-empty detail search carries it
  back as the list search (paths scope falls back to message + diff);
  otherwise the list search stays as it was, so search → open → leave → open
  another commit keeps seeding each one.
- [-] T276 P2 feat - Highlight the hunk group matrix columns holding a match:
  for the diff scope, the clusters whose hunks contain a matching line; for the
  paths scope, the clusters of matching files; none for the message scope.
  Shows *where* in the code the hits are, which gitk cannot. Map matching hunks
  to clusters through the fragmap, so T270 must report hunks, not only
  commits. Columns deduplicated away (without `--full`) must still light up
  through the column that represents them. (Flags: WONT DO — the matrix keeps
  no hunk → column link. Lighting the matching commit's columns per file is
  cheap but adds little; per hunk means enumerating every column through a
  hunk's node in the SPG, which is intricate and adds little more over the
  marked rows, `n`/`N` and the seeded detail view.)
- [-] T277 P3 idea - In the detail view, `n` past the last match (`N` before
  the first) moves on to the next (previous) commit matching the list search
  and opens it at its first (last) match, gitk-style. Only when the detail
  search was seeded from the list (T275). (Flags: WONT DO — overshooting the
  last match would leave the commit unasked; see T280 for a separate key.)
- [X] T278 P3 idea - Smart-case for both searches: case-insensitive unless the
  query contains an uppercase letter, as in vim's `smartcase` and ripgrep's
  `-S`. Applies to the list search and the detail search alike.
- [X] T279 P2 feat - In `SquashSelect`, `n`/`N` select the squash target: the
  commit `FragMap::squash_target` folds the source into without conflict, the
  row drawn green. There is at most one, since folding past a nearer related
  commit would conflict. Say so in the status bar when there is none, or when
  the matrix was skipped. Not for `MoveSelect`: jumping to the furthest
  conflict-free position was judged not worth a key.
- [X] T280 P3 idea - In the detail view, Ctrl-n / Ctrl-p open the next /
  previous commit matching the list search, at its first / last match: what
  leaving, `n` in the list and opening again do, in one key. Only while a list
  search is active; status message when there is no other match.

## Interactivity — Commit Detail View
- [X] T281 P3 fix - The detail search matches a line on its whole text but
  highlights each span on its own, so a match that crosses spans, such as
  `^Commit: aaa111` or `M  src/`, counts and is stepped to by `n` with
  nothing highlighted. Highlight from match positions in the joined line text
  (less a diff line's prefix span), mapped back onto the spans, so matching and
  highlighting cannot disagree. Already true on main.
- [X] T282 P2 bug - The detail view shows a moved file as a deletion and an
  addition (reported by a user). `commit_diff` and `staged_diff` in
  `repo/git2_impl/reads.rs` never call `find_renames`, and libgit2 does not
  pair renames by itself the way git's `diff.renames` does; only the
  `_for_fragmap` diffs pair them. The view already draws `R` for a rename, so
  pairing them should be enough. `dispatch/split.rs` reads `commit_diff` too:
  decide whether a split should also see the rename as one change rather than
  two, and test a moved file with and without edits in the detail view and in
  the split.

## Architecture & Robustness
- [X] T283 P2 bug - A rewritten commit keeps its original committer and commit
  date. `git rebase` keeps the author and author date but makes whoever runs it
  the committer, dated now; every rewrite here passes the original commit's
  `committer()` instead (`cherry_pick.rs`, `move_op.rs`, `squash_op.rs`,
  `split_op.rs`, `reword_op.rs`, `conflict.rs`). Use the repository's
  signature, as committing staged changes and lifting already do, and fail
  with a clear message when no identity is configured. Check whether git2
  exposes libgit2's `git_signature_default_from_env`, so
  `GIT_COMMITTER_NAME`/`_EMAIL`/`_DATE` are honored as git honors them.
  Copying the committer is also what makes replaying a commit onto its own
  parent reproduce the same OID; once the date is "now" that stops being true,
  so find any replay of commits git would leave alone (the unchanged prefix of
  a reorder, say) and keep those commits as they are, as git does.
- [X] T264 P2 fix - Decide whether libgit2 should flush what it writes. T242
  made the journal durable, but the objects and ref moves of a rewrite are
  still written without a flush, so a power cut can leave the journal naming a
  tip the refs never reached, or a ref naming an object that never reached the
  disk. The second is the one that loses work. libgit2 has
  `GIT_OPT_ENABLE_FSYNC_GITDIR` for it, which git2 does not wrap: turning it on
  means an unsafe call through `libgit2-sys`. It flushes every object, so
  measure a large split before and after; libgit2 also honors
  `core.fsyncObjectFiles` per repository, which may be enough to document.
  Decided: flush. `main` turns the option on at startup, unless `--no-fsync`
  is given; the journal is flushed either way. The config key was not enough:
  off by default, replaced by `core.fsync` in git, and setting it for gt alone
  needs a config file added to the handle. An 80-piece split replaying 20
  commits went from 0.31 s to 1.15 s on ext4 under WSL; on NTFS with an
  antivirus, about 4 ms more per commit. The same split on CI runners went
  from 0.06 s to 0.15 s on Ubuntu, 0.5 s to 0.7–1.2 s on macOS, and 1.1 s to
  3.6 s on Windows: about 25 ms per commit there, the case `--no-fsync` is for.
- [X] T246 P3 feat - Decide whether git-tailor should say which base it picked.
  The default range is HEAD back to the merge-base with the upstream default
  branch, auto-detected via `origin/HEAD` and falling back to `main` when that
  ref is not set. A missing or wrong `origin/HEAD` makes the visible range
  wrong, so an operation can span more history than the user believes it does.
  Not a mechanical bug — the code does what it documents — but a "what does the
  user think they are operating on" question, which is the kind that makes a
  correct rewrite feel like a destructive one.
  Scope: decide whether the chosen base and how it was found belong on screen,
  and whether an unresolvable `origin/HEAD` should be surfaced rather than
  silently falling back to `main`.

## Conflict Resolution
- [X] T284 P2 bug - The built-in kdiff3 merge command lacks `--auto`, so kdiff3
  opens its window even for conflicts it resolves on its own. Git's wrapper
  (`mergetools/kdiff3`) passes it: kdiff3 then resolves what it can, saves and
  exits without a window. Checked with `kdiff3 --auto` run headless: it resolves
  edits to adjacent lines, and the same edit on both sides where one side also
  changed the next line, without a window; git and libgit2 conflict on both.
  Fix in `builtin_cmd` (`src/mergetool.rs`).
  Same command: label the panes as git does, `$MERGED (Base)`, `$MERGED (Local)`
  and `$MERGED (Remote)`. Today the base pane is titled with the merged file's
  path, and the other two with temp file names.
  Related: `run_tool_for_file` stages the file whenever the tool exits 0, without
  checking for leftover conflict markers. Git trusts kdiff3's exit code
  (`exit_code_trustable` in its wrapper), but not that of every tool: without
  `trustExitCode` it checks whether `$MERGED` changed, and asks if not. Check
  `<<<<<<<`/`>>>>>>>` lines in `$MERGED` before staging, whatever the tool, and
  leave the file conflicted if any remain. For kdiff3 that is stricter than git.
- [X] T286 P2 bug - A conflict without markers is staged as resolved when nobody
  resolved it. `auto_stage_resolved_conflicts` stages any file without marker
  lines, and a binary conflict never has any: pressing Continue, or closing the
  merge tool without saving, accepts whatever is in the working tree. Git asks
  "Was the merge successful?" when a tool whose exit code it does not trust
  leaves the file unchanged. Find out which conflicts have no markers (binary,
  modify/delete, others?) and require a sign that the user chose: the file
  changed since the conflict was written, or an explicit confirmation. Must cover
  Continue as well as the merge tool.
- [X] T287 P3 bug - A non-zero exit from the merge tool is always a failure, and
  the remaining files are not opened. Git ignores the exit code of tools it does
  not trust (`meld`, `opendiff`) and checks whether `$MERGED` changed instead.
  Do the same for those, honor `mergetool.<name>.trustExitCode`, and consider
  going on to the next file after a failure.
- [X] T288 P3 bug - `opendiff` returns while FileMerge is still open, and the
  temp files it shows are then deleted. Git runs it as `opendiff ... | cat`,
  which waits for the window to close. Confirmed on a macOS runner: `opendiff`
  exits after 7-9 seconds, but a pipe from its stdout closes only with FileMerge.
  We launch tools without a shell, so read stdout through a pipe instead of
  `| cat`.
- [X] T289 P3 feat - Start `meld` from the base version, as git does:
  `meld --output=$MERGED $LOCAL $BASE $REMOTE`. Today the middle pane is the file
  with the conflict markers in it, which git does only for versions of meld
  without `--output`. Git's `--auto-merge` is opt-in
  (`mergetool.meld.useAutoMerge`); leave it out by default.
- [X] T290 P2 bug - `gt` refuses to start on a branch without commits of its own
  ("No commits to display"), before it looks at anything else. In 4.0.0 too.
  * An interrupted operation is not offered for recovery. Drop the first commit
    of a branch into a conflict and kill `gt`: the branch is parked on the
    merge-base, so restarting prints the message and exits. The original tip is
    only in the journal.
  * After dropping every commit and quitting, undo should be out of reach for
    the same reason. Confirm.
  * Staged and unstaged changes cannot be looked at or staged before the first
    commit.
  Start when there are staged or unstaged changes, an interrupted operation, or
  something to undo or redo. With none of them, keep the message and exit.
  `--static` stays as it is. The checks are in `resolve_oid_bounds`
  (`src/loader.rs`) and after loading in `src/tui.rs`.
  Every view and key must cope with a list without commits, or without any rows:
  navigation, the matrix, drop, squash, move, split and autofixup. First failing
  test: the recovery case.
- [X] T291 P2 bug - Undo and redo check the commit HEAD is on, but not the branch.
  Rewrite a branch, fast-forward `main` to it, switch to `main` and press `u`:
  `main` moves back to the history from before the rewrite. In 4.0.0 too. Record
  the branch the undo history belongs to, and discard the history on any other.
