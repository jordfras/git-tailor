# Changelog

All notable changes to this project will be documented in this file.

The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).


## [Unreleased]

### Changed

- `GT_REVERSE`, `GT_FULL`, `GT_NO_STASH` and `GT_NO_FSYNC` accept `1`/`0`,
  `yes`/`no` and `on`/`off` as well as `true`/`false`, instead of refusing to
  start on anything but the last two
- The built-in `meld` merge tool starts from the common ancestor in the middle
  pane, as under `git mergetool`, instead of the file with the conflict markers
  in it

### Fixed

- `gt` starts on a branch without commits of its own when there is something to
  show: staged or unstaged changes, an operation to undo or redo, or one that was
  interrupted. Killing `gt` in a conflict over the first commit of a branch left
  the branch without its commits and no way to recover them from `gt`
- Undo and redo only act on the branch the operations were made on. After
  fast-forwarding `main` to a branch rewritten in `gt`, undo on `main` moved it
  back to the history from before the rewrite
- An operation interrupted on one branch is no longer recovered from another.
  Starting `gt` there switched back to the branch of an interrupted edit and
  overwrote uncommitted changes. `gt` now says which branch is waiting, and
  starts no other operation until it is recovered
- Recovering an interrupted edit stashes uncommitted changes instead of
  discarding them, or, with `--no-stash`, refuses while there are any. No other
  operation starts until the edit is recovered, as it would replace the record of
  the commits to restore
- An interrupted operation is kept when its branch is renamed, and can be recovered
  once the branch has its name back
- Ctrl-C while an interrupted operation is still to be recovered no longer applies
  the changes stashed for it to whichever branch is checked out
- `gt --clean-journal` says so when the interrupted operation it discards has left
  commits off the branch, and prints the command that brings them back, or that
  shows them when the branch has moved since
- The commit list is up to date when `gt` has recovered an interrupted operation
  at startup, instead of showing the commits from before until reloaded
- `gt completions` refuses a flag or base branch given before it, such as
  `gt --clean-journal completions`, instead of running alone and silently
  ignoring it
- The built-in `kdiff3` merge tool resolves what it can on its own and opens its
  window only for the conflicts that are left, as under `git mergetool`. Its
  panes are titled Base, Local and Remote
- A conflicting file counts as resolved once no line starts with `<<<<<<<` or
  `>>>>>>>`. A file that only mentions a marker inside a line no longer stays
  conflicted, and a leftover closing marker is no longer missed
- A file stays conflicted when the merge tool exits successfully but leaves
  conflict markers in it, instead of being staged with the markers
- A merge tool that exits with an error after saving the file is no longer
  reported as failed, unless its exit code is known to be reliable, as for
  `kdiff3` and `vimdiff`. `mergetool.<name>.trustExitCode` overrides this, as
  under `git mergetool`
- When the merge tool fails on one file, it is still opened for the ones after it
- Setting `merge.tool` to `vimdiff2`, `vimdiff3`, `nvimdiff` or `nvimdiff2`
  works. These are git's names for window layouts in Vim and Neovim, but `gt`
  tried to run them as programs, which do not exist
- Continuing past a conflict that has no markers in the file (a binary file, a
  symlink, or a file one side deleted) no longer accepts whichever side happens
  to be in the working tree without asking. For uncommitted changes that also
  dropped the stash holding the other side. The conflict dialog explains why
  such a file has no markers and which version it holds, and pressing Enter a
  second time keeps it
- A conflicting file changed again after `gt` had staged it, while other files
  were still unresolved, is committed as it was last saved. The later change was
  left out of the commit and overwritten on disk
- A conflicting symlink to a directory can be resolved by pointing it elsewhere,
  and a conflicting file that cannot be read no longer keeps the other files
  unresolved
- A conflict over a file that used to be a submodule stays unresolved until the
  file is put in place, instead of being committed as a deletion
- The `opendiff` merge tool is waited for until FileMerge is closed. `gt` went on
  while it was still open, and left the file unresolved


## [4.0.0] - 2026-11-25

### Added

- Press `/` in the commit list to search commit messages and added or removed
  lines with a regex. Typing selects the first match at or below where the
  search started, every matching commit's SHA is marked, and a match in the
  title is highlighted. Enter keeps the selection, `n`/`N` step to the next
  or previous matching commit, and Esc dismisses the search and returns to
  where it started. Tab and Shift-Tab while typing switch between searching
  messages and changed lines, messages only, changed lines only, or changed
  paths by glob. Opening a commit during a search starts its detail search on
  the same pattern at the first match, or for a path glob at the first
  matching file, and a search made in the detail view carries back to the
  list when it is closed
- In squash and fixup target selection, `n` selects the commit the changes
  fold into without conflict, the one drawn green
- In the commit detail view, Ctrl-n and Ctrl-p open the next and previous
  commit matching the search, at its first or last match
- `--list-rescued` shows the working trees git-tailor kept when it had to
  discard the record naming them, each with how many files it holds and the
  `git checkout <tree> -- :/` that restores it. Until now nothing in git-tailor
  could show you one
- `--drop-rescued` removes them, listing them first. This is the only copy, so
  it is a separate command from both `--clean-journal` and `--list-rescued`
- `--scroll-margin` keeps rows visible past the cursor in the commit list, so
  there is always context in the direction you are moving. `auto` (the
  default) scales with the window height, a number sets it exactly, and `0`
  scrolls only once the cursor is at the edge, as before
- `--no-fsync`, or `GT_NO_FSYNC=true`, skips flushing each commit and branch
  move to disk as it is written, for large rewrites on a slow disk. The
  operation journal is still flushed
- Install with Homebrew on macOS or Linux, no Rust toolchain needed:
  `brew install jordfras/tap/git-tailor`. Each release updates the formula,
  so `brew upgrade` picks it up

### Changed

- Searches ignore case unless the pattern has an uppercase letter of its own
  (`\S` and the like do not count), in the detail view as well as the commit
  list. `-S sensitive` or `-S insensitive` (`--search-case`, or
  `GT_SEARCH_CASE`) changes that
- Uncommitted changes are now stashed around an operation by default, and put
  back afterwards, instead of the operation refusing to run. The new `--no-stash`
  flag, or `GT_NO_STASH=true`, turns that off — and with it, squashing the Staged
  or Unstaged row while the other row has changes, since that sets them aside
  in the stash too
- The hunk group matrix is computed much faster. On 1,000 commits it takes
  about a second at startup instead of eight, `--static` takes 5 seconds
  instead of 58, and `--all` on a 1,231-commit history finishes in 18 seconds
  where it ran for more than five minutes before
- The hunk group matrix follows renamed files whatever git's `diff.renames`
  setting says, staged renames included, and with that set to `copies` it now
  shows a copied file as the new file it is, rather than as more of the file
  it was copied from
- Squashing the Staged or Unstaged row now sets your *other* uncommitted
  changes aside in the stash while it works, instead of leaving them in your
  files. They come back when the fold finishes, and `git stash list` holds them
  if anything goes wrong — but a fold paused on a conflict will show an editor
  without them
- The journal format is now version 3. A fold or a bulk autofixup left in
  flight by 3.1.0 is handed back to that version to finish rather than being
  resumed here
- `--clean-journal` no longer removes rescued working trees. Those are
  uncommitted work git-tailor kept when it had to discard the record naming it,
  they belong to the whole repository rather than to one working tree, and this
  is the only copy. It now says how many it kept
- Every commit, stash and branch move an operation writes is now flushed to
  disk before anything points at it, as the operation journal already was, so
  a power cut can no longer leave a branch, the undo history or a stash naming
  something that never reached the disk. This costs a few milliseconds per
  commit written; `--no-fsync` turns it off
- Without a base argument and with `origin/HEAD` not set, the base is now the
  first of `origin/main`, `origin/master`, `main` and `master` that exists,
  instead of always the local `main`, which could be behind `origin/main` and
  list commits that are already upstream. A repository whose default branch is
  `master` now starts without a base argument too, and so does one whose
  `origin/HEAD` still names a default branch the remote has since renamed. gt
  says which base it picked, in a blue notice in the footer at startup, or on
  stderr with `--static`.

### Fixed

- A search in the commit detail view matches an added or removed line without
  its `+` or `-`, so `^fn` finds a line that starts with `fn`
- Ctrl and Alt key combinations pressed while typing a search are no longer
  added to it as letters
- Ctrl-C while typing a search puts auto-stashed changes back before quitting,
  as it does everywhere else, and Ctrl-Z suspends
- `gt --clean-journal` no longer destroys the uncommitted work of an interrupted
  squash of the Staged or Unstaged row when the journal it is discarding cannot
  be read. It could not tell which working tree the journal named, and removed
  the refs that were the only thing keeping it; it now keeps every one of them
  as a rescued working tree, and says so
- `gt` now refuses to start on an operation journal it cannot read, and says how
  to discard it, instead of starting and leaving it to be overwritten by the
  first thing that writes one. That overwrite could take an auto-stash record
  with it, leaving the stash holding your uncommitted changes referenced by
  nothing
- `gt` also refuses to start on a journal written by a newer git-tailor, rather
  than rewriting it as the current format with the first operation
- An operation is now refused up front when git-tailor cannot record it in the
  journal — before the editor a reword or commit opens, and before any history
  is rewritten. It used to go ahead and then report a failure the branch
  disagreed with, leaving the rewrite in place with no way to undo it
- A rewrite is refused when it would replay the temporary commit an
  interrupted squash of the Staged or Unstaged row left on the branch, once
  `--clean-journal` or a branch moved since has dropped the record of it. It
  used to go ahead and make that commit part of your history. Dropping the
  commit is still allowed, and `gt --list-rescued` has its changes
- A status message too long for one line wraps over several at the bottom of
  the screen, up to a third of its height, instead of being cut off at the edge
- The journal now survives the machine losing power. It was renamed into place
  but never flushed to disk, so a power cut or kernel panic could leave undo, a
  paused conflict, or the stash holding your uncommitted changes unrecorded
  while the branch had already moved
- Reading or writing the journal on Windows no longer fails when antivirus or
  the search indexer happens to be holding the file open; it is retried for a
  quarter of a second first. A failed read mattered most: an operation left
  paused was passed over at startup, with only a warning that the journal could
  not be read
- Rewording or editing the oldest commit of a shallow clone is refused, as
  dropping, moving, splitting and squashing it already were. It wrote a commit
  with no parents, cutting the branch off from the history behind it. Moving a
  commit to the very start of the branch with `--all` is refused there too,
  since that rebuilds the oldest commit as well
- A commit that `.git/info/grafts` gives other parents is no longer rewritten.
  Rewriting it made the graft permanent: a commit grafted to have no parents
  became a real root, and removing the graft no longer brought the history back
- Finishing an operation after resolving a conflict no longer leaves a renamed
  file under its old name. When the conflict was in a commit from before the
  rename, the old name stayed behind as an untracked file, and the next
  operation that would write it refused to go ahead
- Splitting a commit per hunk group puts a region the commit only deletes from
  in the group the matrix shows it with. Such a region belonged to no column,
  so it was cut off from the hunks sharing its column, or lumped in with
  unrelated deletions elsewhere
- Resuming a paused operation that gives up — the editor failed, or the
  message was empty — keeps the conflict dialog open and says why when the
  abort itself is refused. It used to report the operation aborted and put
  your stashed changes back on top of the conflict still on disk
- When a split, squash or fixup fails, or resuming a paused operation gives up,
  and the uncommitted changes set aside cannot be put back, that is now
  reported, with where they are. Only the operation's own failure used to be
  reported, leaving your changes in the stash unmentioned
- Splitting a commit per hunk group shows its progress, and Esc cancels it.
  On a long history the screen froze until it was done, with no way out
- Splitting a commit per hunk group now works when it adds a file where another
  was renamed away from. The two files' hunks were mixed up, so the split was
  refused or put hunks in the wrong pieces
- The hunk group matrix no longer relates commits that share no file when the
  commits shown include a merge. A rename the merge seemed to make was applied
  to the whole history, gluing two files' histories together
- Two linked working trees whose names differ only in bytes git-tailor cannot
  decode no longer share undo pins. One tree's run could unpin another tree's
  interrupted work
- Two files whose paths differ only in bytes git-tailor cannot decode are now
  kept apart. They shared one entry in the fragmap, so splitting a commit that
  touched both refused to run, or routed one file's hunks by the other's
- Splitting a commit whose message git-tailor cannot decode now works, and the
  pieces keep the original bytes and its encoding header. It used to refuse and
  tell you to reword first
- A split's "(file.txt)" summary suffix now names the file exactly, instead of
  putting a replacement character in any name that does not decode
- A split piece no longer inherits an `encoding` header that does not describe
  it. With `i18n.commitEncoding` set, a peeled-out commit's "(café.txt)" suffix
  came back mangled
- Editing a target's final message before a bulk autofixup now opens the
  editor on the commit's own bytes. It used to open on the message as drawn in
  the list, so saving replaced anything git-tailor cannot read
- Editing that message a second time now starts from what you wrote the first
  time, instead of reopening the commit's original and discarding your edit
- When resuming an operation after a conflict fails, the conflict dialog stays
  up and says what happened, that nothing was lost, and that the branch is still
  on the commit it paused at — with Enter to try again and Esc to abort. It used
  to drop back to the commit list with only a line in the status bar, showing
  history the branch had already moved off and no way back into the dialog
- Resuming an operation after resolving a conflict no longer refuses with
  "This would overwrite untracked files" about a file the operation itself left
  on disk. Pausing at a conflict rewinds to an older commit, and any file added
  after that commit was being left behind and then mistaken for yours
- An edited fixup or squash message that is not valid UTF-8 is committed
  exactly as typed. Bulk autofixup used to decode it lossily, replacing
  anything outside UTF-8 with a placeholder character
- A commit summary containing a non-ASCII character no longer crashes the
  squash and move footers, and such summaries are no longer shortened earlier
  than they need to be
- A terminal too narrow to show both panes no longer crashes the split view
- Splitting a commit per hunk removes a deleted file instead of leaving an
  empty one behind in the piece that deletes it. The final result was always
  right; the commit in the middle was not
- Splitting the root commit by hunk group works when browsing with `--all`.
  The split itself was fine — the count in front of it was what failed
- Retrying a squash after a failed resume keeps the commit message you wrote,
  instead of reopening the editor on the computed default
- Auto-stash now names the untracked file standing in the way when it cannot
  put your changes back, instead of reporting a generic failure. Nothing was at
  risk — the reapply was already stopped — but clearing the path was guesswork
- Splitting a commit now puts changes that have no hunk to pick (a binary
  file, an empty file, a mode change) somewhere deliberate. Splitting per hunk
  gives each one a piece of its own after the hunks, and splitting per hunk
  group puts them together in one piece after the groups; they used to ride
  along in whichever piece came last. "Split out hunk(s)" leaves them in the
  original commit instead of carrying them into the split-out one, so it now
  also opens for a commit with a single hunk beside such a change, and lets you
  pick every hunk. When a file's content and mode both change, the mode goes
  with the first piece that changes the file — in "Split out hunk(s)", with the
  hunks you leave behind — instead of whatever piece came last. Splitting per
  file no longer fails with "patch does not contain binary data" when a binary
  file does not sort last
- Splitting a commit by hunk now writes a submodule pointer change as the
  commit it points to. "Split out hunk(s)" and splitting per hunk applied it as
  text, leaving a corrupt pointer in history or failing outright. Like
  splitting per file, they no longer refuse because the submodule is checked
  out at another commit
- Splitting out hunks, or splitting per hunk group, no longer sometimes drops a
  file that replaced a symlink from the piece that should contain it, only for
  a later piece to add it back. Whether it happened varied from run to run
- Splitting a commit that replaces a directory with a file, or a file with a
  directory, keeps the swap together in one piece, renames into or out of it
  included. Picking any part of it in "Split out file(s)" or "Split out
  hunk(s)" takes all of it. Splitting per file and "Split out file(s)" failed
  on such a commit, and the other strategies could fail or end with an empty
  piece
- Moving up and down the commit list now behave the same. From the bottom the
  cursor was stuck on the last row and the list scrolled from the first
  keypress; it now travels inside the window first, as it already did going
  the other way
- Moving a commit to just before the last one now shows the "move here"
  marker. On a list taller than the window that one landing spot drew no
  marker at all, so there was nothing to confirm against
- `Ctrl-Up` and `Ctrl-Down` reach the first and last row of the commit list
  again. They scroll without moving the cursor, and the scroll margin was
  pulling the view back toward it, leaving the outermost rows unreachable
  until you moved the cursor as well
- An operation that fails after it has already moved the branch can now be
  undone, and the commit list shows where the branch ended up. A bulk autofixup
  stopped by an error kept the pairs it had squashed with no undo entry, and any
  rewrite whose final checkout failed left the branch moved with nothing to
  undo and the list showing the history from before
- Bulk autofixup matches a `fixup!` or `squash!` to its target the way
  `git rebase --autosquash` does: the commit with that exact summary, else the
  commit an abbreviated hash names, else the commit whose summary starts with
  the text. Where several commits answer to it, git takes the oldest; git-tailor
  leaves the fixup in place and lists it in the confirmation, to be named by
  hash instead. Summaries are compared as git reads them, decoded
  through the commit's `encoding` header. It used to take the nearest commit
  with the summary as decoded for display, so a fixup could fold into the wrong
  one of two lookalikes, a fixup written in UTF-8 never found a target committed
  in another encoding, and a hash or a shortened summary matched nothing
- A `fixup! fixup!` commit is folded into the original target. It used to be
  left behind once the fixup it named had folded in
- Two targets with the same summary each get their own group in the autofixup
  dialog, and a final message edited for one lands on that one. They shared a
  group, and the message went onto whichever got the last fixup
- The commit list and the commit details show a message as its `encoding`
  header says, as `git log` does, instead of with replacement characters
- Dropping, moving, squashing or editing a commit with a merge above it is
  refused up front, as rewording already was, and the refusal now names the
  merge. It used to stop part-way with libgit2's "mainline branch is not
  specified", or replay commits from the merged branch as if they were on this
  one — for an edit, only after the editing was done. Splitting refuses before
  building the pieces rather than after
- An operation chosen from the commit list is refused when the branch has
  moved since the list was loaded, or another branch has been checked out,
  before it opens an editor or stashes anything. It used to check against the
  branch as it stood when the operation was chosen, so a commit made in another
  terminal could be rewritten without the list ever showing it — and with
  another branch checked out on the same commit, that branch was rewritten
- Moving the separator bar with `Ctrl-←`/`Ctrl-→` now shows or hides the hunk
  group matrix's horizontal scrollbar, as resizing the window already did.
  Widening the titles clipped columns with nothing to say so, and narrowing
  them until every column fit left an empty row where the scrollbar had been
- The hunk group matrix's horizontal scrollbar now sits under the columns it
  scrolls. With a vertical scrollbar beside the commit list it was one column
  to the left, over the separator bar
- Squashing the Staged or Unstaged row is refused when git-tailor cannot keep
  the uncommitted work it lifts safe from `git gc`. It used to go ahead with
  nothing holding that work, so a `git gc` before the squash finished could
  delete it
- A reload that fails partway, after an operation or on `R`, now says why and
  goes back to the view it started from. It used to leave the loading dialog
  up, where every key but Ctrl-C was ignored
- `R` in the commit detail view refreshes it in place, on the same commit and
  scrolled where it was. It used to reload the list and drop back to it, with
  the selection back where gt starts it
- Canceling a reload with Ctrl-C now says the list may be out of date and that
  `R` reloads it. The list it kept on screen can name commits an operation has
  just rewritten
- Ctrl-C works while the hunk group matrix is being built and while a split
  works out its pieces. It used to be ignored there: now it quits at startup,
  cancels a reload, and cancels a split as `Esc` does
- The commit detail view shows a moved file as a rename, as `git show` does,
  rather than as a deletion and an addition. Splitting keeps a move together
  too: no piece is left without the file, and "Split out file(s)" and "Split
  out hunk(s)" list it under both names and take exactly what they show
- A rewritten commit is now committed by you, dated now, as `git rebase` does,
  instead of keeping its original committer and date. `GIT_COMMITTER_*` is
  honored, and so is `GIT_AUTHOR_*` when committing staged changes. Without an
  identity to commit as, a rewrite is now refused before it starts
- The commit detail search highlights a match that runs across differently
  colored parts of a line, such as `Commit: ` and the start of the hash, or a
  file's status letter and its path. Such a match used to be counted, and
  stepped to with `n`, with nothing highlighted
- A commit detail search for a pattern that matches no text, such as `^` or
  `x*`, finds nothing, instead of counting every line as a match with nothing
  highlighted

### Removed

- `--autostash` (`-a`) and the `GT_AUTOSTASH` environment variable. Auto-stash
  is now the default; `--no-stash`, or `GT_NO_STASH=true`, keeps refusing a dirty
  working tree as before


## [3.1.0] - 2026-09-12

### Added

- `gt --check-update` asks crates.io for the newest release and prints the
  result, including why a check failed. The background check the TUI runs
  stays silent, so this is how to tell "up to date" apart from "could not
  reach crates.io".
- Pre-built `gt` binaries for arm64 Linux (`aarch64-unknown-linux-musl`) are
  attached to each release, so an arm64 machine no longer needs a Rust
  toolchain to get one. Statically linked like the x86_64 build, so it runs on
  any distribution.

### Changed

- `--autostash` no longer stashes untracked files, only staged and unstaged
  changes. Sweeping them up was meant to stop a checkout landing on top of one,
  but it never fired in the case that mattered, and when it did fire it merely
  deferred the clash into the reapply — which merged the two and left conflict
  markers while reporting success. That collision is refused outright now, so
  untracked files stay where you put them

### Fixed

- `--autostash` no longer gives up when the changes it reapplies clash with the
  operation's result. It used to fail outright, leaving the rewrite done and
  your work only in `git stash list` with no way to resolve it; the clash is now
  raised as a normal conflict, with both sides on disk to choose between
- The new-version notification now works behind a TLS-inspecting corporate
  proxy, and checks on the first run after an install instead of staying
  quiet for a day
- An untracked file is no longer silently overwritten when an operation
  reintroduces a file at the same path (for example, dropping the commit that
  deleted it). git-tailor now refuses before touching anything and names the
  files, so content that was never in git cannot be lost
- The same refusal now covers a path where the two disagree on what lives
  there: an untracked directory where a file returns, and an untracked file
  standing where a directory returns. Both used to be replaced outright,
  reported as success
- Ending an edit without applying it no longer deletes your untracked files.
  Cancelling, aborting, or recovering an interrupted edit cleared every
  untracked file in the repository, not just what the edit itself had put
  there
- A rewrite that stops on a conflict is held to the same rule. Writing the
  half-finished merge out for you to resolve is still a checkout, and it used
  to go over an untracked file at a reintroduced path without a word
- Aborting — a conflicted operation or a clashing auto-stash reapply — is held
  to it too. Putting the earlier state back reintroduces every path the
  operation removed, and a file you had written at one of them was replaced
- A second working tree no longer costs the first its safety net. git-tailor
  keeps refs that stop `git gc` collecting what undo — and an interrupted
  fold's uncommitted changes — still need, and a run in one working tree
  cleared the refs belonging to every other one. `gt --clean-journal` is held
  to the same rule now, clearing only its own working tree's refs
- Commit messages that are not valid UTF-8 — Latin-1 history, anything with an
  `encoding` header — survive a rewrite byte for byte instead of being
  replaced with an empty message, and no longer stop git-tailor opening the
  repository at all
- Rewording or squashing such a commit keeps its message too. The editor is
  now seeded with the message as git stores it rather than with a rendering
  of it, so what you did not edit comes back unchanged. Bulk autofixup
  (`F`) is held to the same rule when it combines or carries a message forward
  on its own
- Committing staged changes no longer corrupts a message that is not valid
  UTF-8 as you type it. It used to be re-encoded before the commit was even
  created, replacing your own bytes with replacement characters
- Only one git-tailor runs in a working tree at a time. A second one started
  while the first sat on a conflict dialog read that paused operation as a
  crash and offered to recover it, rewinding the branch under the instance
  still working on it. It now says so and exits instead
- In a shallow clone, rewriting the oldest fetched commit is refused instead
  of silently cutting the branch off from the history behind the graft. That
  commit reports no parents locally but has plenty upstream, and every
  "is this the root?" test believed it — squashing into it now included
- An operation is refused when the repository moved after the commit list was
  read — something else committed, or HEAD was switched to another branch.
  A rewrite used to force-write the branch anyway, discarding a commit made
  elsewhere, and resuming or aborting a paused conflict could rewrite a
  branch it had nothing to do with. Finishing a squash after its conflict is
  resolved, and aborting a conflicting `--autostash` reapply, are now held to
  the same check
- Aborting a conflicted operation no longer deletes untracked files. The
  cleanup that removes what the conflict wrote took every untracked file with
  it, including notes you wrote while the operation sat paused; it now removes
  only the files the operation itself introduced
- A non-UTF-8 path left as an unresolved conflict is no longer treated as if
  everything were resolved. `--autostash` used to report the reapply as done
  and drop the stash while real conflict markers were still on disk under
  that path
- If the shell to edit a commit could not be launched and undoing the edit
  then also failed (say, an untracked file blocking it), git-tailor no longer
  reapplies the auto-stash anyway. It used to, onto a tree the stash no
  longer matched, producing conflicts that had nothing to do with the
  original problem
- Aborting a squash sourced from a staged or unstaged row no longer rewinds
  the branch when the restore is refused for a real untracked-file collision.
  It used to move the branch back first and only then discover the
  collision, leaving it pointing at the pre-fold tip with the working tree
  and journal still reflecting the in-progress fold
- A leftover auto-stash from an earlier crash that fails to restore at
  startup is now reported instead of passing in silence. Only a conflicting
  reapply was surfaced before; an outright restore failure looked like a
  clean start while the stashed work stayed stuck in `git stash list`
- Moving an ordinary commit to the very beginning of the branch (`--all`
  mode, inserting before the first visible entry) is no longer refused just
  because the repository happens to be a shallow clone. Only moving the
  graft boundary itself is refused now; every other commit was wrongly
  caught by the same check before
- A fixup or squash that keeps a commit's message untouched no longer
  silently drops its `encoding` header just because those exact bytes also
  happen to parse as UTF-8 under a different reading
- The external merge tool (`merge.tool`) now sees real BASE/LOCAL/REMOTE
  content and writes its result to the right place for a conflicting path
  that is not valid UTF-8. It used to run against blank files and stage the
  original conflict markers as if resolved
- Aborting a conflict no longer errors out when the tip being restored to
  lacks a submodule that got checked out while the conflict sat paused; the
  leftover directory is now left alone instead of the abort failing outright


## [3.0.0] - 2026-09-06

### Added

- Squash (`s`) and fixup (`f`) now work on the Staged and Unstaged rows, folding
  work-in-progress changes straight into an earlier commit without a throwaway
  commit first. Whatever is on the other row keeps its staged/unstaged state,
  and the whole fold is one undo step. No `--autostash` needed. If the fold
  hits a conflict, the other row's changes are carried onto your resolution.
- A file with no diff hunks now says what happened to it — `Binary file
  differs`, `(empty file)`, or `(no content changes)` for a mode- or path-only
  change — instead of a bare `---`/`+++` header pair with nothing under it.
  Shown in the commit detail view and in the split-out-file(s) preview.
- Shell completion for `bash`, `zsh`, and `fish`. It covers all flags and value
  options (e.g. `--matrix-theme`), and completes the base argument with branch
  and tag
  names from the current repository. Install it with
  `gt completions --shell <bash|zsh|fish> --install` (or omit `--install` to
  print the script) — no package manager required. Candidates are computed by
  `gt` at completion time, so they always match the installed version and the
  repository's current refs.
- Operation picker: press `Space` on any row to open a menu of the operations
  available for it, so you can run one without memorizing its shortcut key. The
  menu is filtered to the selected row — a real commit offers
  split/squash/fixup/reword/move/drop, the Staged row offers
  squash/fixup/commit/unstage, the Unstaged row offers squash/fixup/stage, and
  undo/redo are always available. Each entry
  shows its shortcut key, and pressing that key inside the dialog runs the
  operation directly. In the commit detail view `Space` still pages down.
- Adjust the diff context lines in the commit detail view with `+` and `-`
  (default 3, minimum 0). The diff updates immediately: increasing the context
  merges hunks whose surrounding lines overlap into one section, and decreasing
  it splits them apart again. The current count is shown in the detail header.
- `--palette` (env `GT_PALETTE`) chooses the color palette. The default
  `terminal` uses your terminal's own colors; `campbell` and `dark+` are
  built-in dark schemes rendered on any terminal, keeping the UI readable on
  light or pastel themes where it would otherwise wash out. Any other value is a
  path to a Windows Terminal color-scheme JSON file, so you can apply any custom
  scheme.
- Bulk "Autofixup" (`F`, or "Autofixup" in the operation picker), mirroring
  `git rebase --autosquash`: scans the branch for `fixup!`/`squash!`-prefixed
  commits, matches each to the earlier commit its summary names, and squashes
  them into their targets in one pass — so a stack of small fixup commits
  written while preparing a branch can be cleaned up with one keypress instead
  of squashing them in one at a time. Shows a confirmation dialog listing what
  will happen before running, and each target's final message can be edited
  there before the batch starts. The whole batch is a single undoable
  operation.
- "Split out hunk(s)" split strategy: pick one or more hunks — possibly across
  several files — from a commit and peel them into their own commit, leaving
  the rest behind under the original message. Choosing it from the split
  strategy menu opens a picker dialog listing the commit's hunks with a diff
  preview of the highlighted one, so you can see the code before selecting.
- "Edit" operation (`E`, or "Edit" in the operation picker), like
  interactive-rebase's `edit`: checks out the selected commit and drops you into
  a shell to change it by hand — fix a few lines and `git commit --amend`, or
  `git reset HEAD~` and re-commit in pieces to split it into several commits.
  Run `exit` when done (exit without changing the commit to cancel); git-tailor
  then replays the following commits onto your result. If you exit with
  uncommitted changes it re-opens the shell so nothing is ever silently
  discarded. The edit is undoable, and an interrupted edit is recovered on the
  next run. Requires a clean working tree unless `--autostash` is set.

### Changed

- The hunk-group matrix theme option was renamed from `--theme` to
  `--matrix-theme` (env `GT_THEME` → `GT_MATRIX_THEME`), to distinguish it from
  the new `--palette` color option. The old `--theme` name and `GT_THEME` are no
  longer accepted.
- git-tailor no longer falls back to `vi` when no editor is configured. If
  neither `core.editor` nor the `GIT_EDITOR`/`VISUAL`/`EDITOR` environment
  variables are set, it now reports a clear error asking you to configure one,
  instead of failing cryptically on systems without `vi` (such as Windows).
- "Split out file" is now "Split out file(s)": pick one or more changed files
  — not just one — from a commit and peel them into their own commit together.
  Choosing it from the split strategy menu opens a picker dialog listing the
  commit's changed files with a diff preview of the highlighted one, mirroring
  the "Split out hunk(s)" picker.
- The crash-recovery journal format changed (v1 → v2). A journal with no
  operation in flight is migrated automatically on first run and your undo/redo
  history is preserved. If git-tailor was left paused at a merge conflict (or in
  an in-progress "Edit" shell) at the moment you upgraded, the new version cannot
  resume that record: it tells you so and leaves the old journal untouched, so
  you can finish the operation with the previous git-tailor — or run
  `gt --clean-journal` to discard it and start fresh.

### Fixed

- Error messages in the status bar now include the underlying cause, not just
  the outermost summary — so a failed operation says what actually went wrong
  instead of only that it failed.
- Dropping, moving or undoing a commit that removes a submodule no longer fails
  with "Is a directory". The cleanup that follows a rewrite now leaves the
  submodule's directory alone, as git does.
- Aborting a merge conflict no longer rewinds the branch to an unrelated place
  when an earlier fold of working-tree changes left a record behind that could
  not be cleaned up.
- Rewording or splitting a commit is now refused, with an explanation, when a
  merge commit sits between it and the branch tip. Previously you got libgit2's
  raw "mainline branch is not specified" error — and because the walk that
  collects the commits to replay is unreliable across a merge, it could also
  stop early and replay the wrong set. Both operations now check up front and
  leave the branch untouched.
- Split per hunk group now separates hunks by the exact set of commits their
  lines relate to, computed directly from the diffs, and not only by the column
  they sit in — so for instance a change that a later commit reworks lands in
  the piece related to that commit. A commit whose hunks all share one column
  and one relation set is no longer refused (e.g. a single hunk overlapping two
  other commits' regions): that one hunk is sliced at the relation boundary to
  make the split possible. Hunks otherwise stay whole, so the resulting commits
  never become related to each other.
- Auto-stash (`--autostash`) no longer silently drops an unstaged edit that keeps
  a file's size unchanged (e.g. flipping a single character). libgit2's stash
  could treat such an edit as unmodified when its timestamp collided with the
  index's cached stat, discarding it; git-tailor now refreshes the index against
  the working tree before stashing so the change is preserved.
- Transient footer messages are no longer wiped before they can be read — for
  example, an error shown when your editor fails to launch during reword,
  commit, or squash. Such messages are now dismissed only by an actual key
  press, not by resize or focus events (which the terminal can emit, most
  notably on Windows, when the alternate screen is restored after an external
  tool).
- In the hunk group matrix, a square marking a commit that cannot be squashed
  into the earlier commit in its column is now red on every commit rather than
  only on the selected one. It used to be drawn white away from the selection,
  which said the opposite of the red connector leaving it, and left white
  meaning two different things: "nothing earlier to squash into" and "cannot be
  squashed, but not into the commit you have selected". White now means only the
  first. Columns the selected commit does not touch are still dimmed, and the
  selected commit's own row keeps a brighter red. Affects the default
  `highlight` theme; `plain` and `classic` are unchanged, since they exist to
  match an older look.
- The color legends in the README described a green or red square as a judgment
  about two commits' changes in that one column. It is a judgment about the
  whole commit: green means every column it touches leads back to the same
  earlier commit, so the commit can be squashed into that one. They also said
  every commit-list color is relative to the selected commit, which is not true
  of dim green — that marks a commit that can fold somewhere, whatever you have
  selected.
- The commit detail view no longer jumps to re-center a search match that is
  already on screen. This showed up when the diff got shorter while a search was
  active — pressing `-` to reduce the context lines, or making the terminal
  taller — and moved the view even though the highlighted match had not gone
  anywhere.
- Scrolling back up in a dialog no longer appears frozen after the dialog grows
  — for example when the terminal is made taller while the dialog is scrolled to
  the bottom. Previously the first several key presses did nothing, because the
  stored scroll position was left past the new end of the content and had to be
  walked back down before the view would move.
- Redrawing is much faster on Windows, where moving the cursor could visibly
  paint a row in pieces.
- Scrolling and searching the commit detail view are much faster in large
  repositories. The diff is now read when the view is opened and when `+` / `-`
  changes the context width, instead of on every redraw.
- Staging all changes (`a` on the Unstaged row) no longer picks up new,
  untracked files. It now stages only what the Unstaged row's diff actually
  shows — modifications and deletions of tracked files — so files you never saw
  cannot end up in a commit.
- The Staged and Unstaged rows no longer disappear when the only change is one
  that carries no diff hunks — a new empty file, a binary file, or a mode-only
  change such as `chmod +x`. Previously such a change was invisible unless
  something else was staged alongside it.


## [2.0.0] - 2026-07-02

### Added

- Undo and redo of history-rewriting operations. Press `u` to undo the last
  drop, move, squash, fixup, reword, or split, and `Ctrl-r` to redo it; multiple
  levels are supported and the stack persists across restarts. Undo restores the
  branch to the exact state before the operation — no per-operation inverse is
  needed, since the old commits are kept and pinned against `git gc`. It refuses
  when the working tree has uncommitted changes, and discards the stack if the
  branch was changed outside git-tailor.
- Crash safety for rebase operations. While a drop, move, squash, or fixup is
  paused on an unresolved conflict, git-tailor now records the operation to a
  journal under `.git/git-tailor/`. If the tool is killed (or the terminal
  closed) before the conflict is resolved, the next launch detects the
  interrupted operation and offers to resume it or abort back to the original
  branch tip — which is pinned with a ref so its commits survive `git gc`.
  Previously this state lived only in memory and was lost on exit, leaving the
  repository stuck mid-conflict.
- `--clean-journal` flag that removes all git-tailor recovery state — the journal
  file under `.git/git-tailor/` and every ref under `refs/git-tailor/*` (undo
  pins and the in-progress pin) — then exits without launching the TUI and prints
  a summary. A manual escape hatch for when recovery state gets stuck; refs are
  found by namespace, so stray ones are cleared even if the journal is missing or
  out of sync.
- Commit the staged changes without leaving git-tailor. With the Staged row
  selected, press `c` to open your editor for a commit message and create a
  commit from the index. The commit is undoable: `u` soft-resets it (the changes
  reappear as staged, your working-tree edits untouched) and `Ctrl-r` re-commits.
- Stage and unstage all working-tree changes without leaving git-tailor. With the
  Unstaged row selected, press `a` to stage every change (modifications, new
  files, and deletions, like `git add -A`); with the Staged row selected, press
  `A` to unstage everything back to HEAD. Both are undoable and redoable with
  `u` / `Ctrl-r`.
- Opt-in auto-stash via the `--autostash` flag (or `GT_AUTOSTASH` env var). When
  enabled, operations that need a clean working tree — split, move, drop, squash,
  fixup, undo, and redo — automatically stash your staged, unstaged, and
  untracked changes, run the operation, and restore the exact staged/unstaged
  split afterwards, instead of refusing to run. The stash is recorded in the
  operation journal so it survives a crash or a conflict pause. If reapplying the
  changes conflicts with the result, the same resolution dialog used for
  cherry-pick conflicts opens — resolve with the merge tool (`m`) or editor
  (`e`) and continue, or press Esc to abort the whole operation and get your
  changes back unchanged. Disabled by default, matching git's own
  `rebase.autoStash` behavior.
- Scroll the commit list without moving the selection. `Ctrl-Up` / `Ctrl-Down`
  scroll the list one row at a time while keeping the selected commit
  highlighted, stopping before it would scroll off screen.

### Changed

- Refreshing the commit list moved from `u` to `R` / `F5`, freeing `u` for undo
  (the vim convention). "Refresh" replaces the previous "update" wording.

### Fixed

- The Staged / Unstaged detail view now shows the same surrounding diff context
  as commits (git's default) instead of only the changed lines, so they are no
  longer harder to read than a commit's diff.
- Dropping, moving, or squashing past a commit that added a file no longer leaves
  that file behind as an untracked leftover in the working tree. git-tailor now
  removes exactly the files the rewrite removed (matching `git rebase`), while
  leaving your own untracked files in place.
- A panic now restores the terminal and prints its message instead of leaving a
  blank screen. Previously the terminal teardown wiped the panic output, so a
  crash appeared to exit with no information at all.
- Moving a commit toward the end of the list (e.g. two or three positions
  "down") no longer crashes. Navigating the insertion cursor past the last
  commit left the selection pointing out of bounds; once the move was confirmed
  or canceled, the next commit-list render indexed the list out of bounds and
  panicked.


## [1.0.0] - 2026-06-12

### Fixed

- Overlay dialogs now size themselves and scroll by wrapped rows rather than
  logical lines. Previously a line wider than the dialog wrapped onto extra
  rows that were not counted, so the dialog rendered one or more rows too short
  — clipping content against the bottom border and leaving it unreachable by
  scrolling (most visible in narrow terminals).
- Rewording a commit without changing the message now shows a "No changes made"
  status message instead of silently doing nothing. Saving an empty message
  cancels the reword with a status message instead of committing an invalid
  commit message.
- The hunk group matrix no longer highlights the wrong row when the move-commit
  picker (`m`) is open. Previously the fragmap selection highlight appeared two
  rows below the "▶ move here" separator instead of on the separator row itself.

### Added

- git-tailor now checks crates.io for a newer release (at most once a day, on a
  background thread so startup is never delayed) and shows an unobtrusive notice
  in the footer when one is found.
- The split menu (`p`) has a new "Split out file" option for commits that touch
  multiple files. It opens a file picker; choosing a file rewrites the commit
  into two: the first keeps every other file's changes under the original
  message, and the second contains only the chosen file's changes (its summary
  suffixed with the file name).
- In the commit detail view, pressing `Enter` to confirm a search now
  automatically scrolls to the first match at or after the current scroll
  position (wrapping to the first match overall if all matches lie above).
- `Space` / `Ctrl-f` and `b` / `Ctrl-b` page-scroll keybindings (less/vi
  convention) now work in both the commit list and the commit detail view,
  mapping to the same page-down / page-up behavior as `PageDown` / `PageUp`.
- `Ctrl-d` / `Ctrl-u` and `Ctrl-PageDown` / `Ctrl-PageUp` half-page-scroll
  keybindings (vim convention) work in both the commit list and the commit
  detail view; the scroll amount is half the current panel height.
- `g` / `G` and `Home` / `End` jump to the first/last entry in both the commit
  list and the commit detail view.
- `0` / `$`, `Ctrl-a` / `Ctrl-e`, and `Ctrl-Home` / `Ctrl-End` scroll the
  hunk group matrix or commit detail view fully left or right in both the commit
  list and the commit detail view.
- `f` / `F` in the commit detail view jump to the next / previous file's diff
  block, wrapping cyclically.
- The help overlay (`h`) is now context-sensitive: pressing it in the commit
  list shows commit-list keybindings (navigation, operations, fragmap scroll),
  while pressing it in the commit detail view shows only the relevant subset
  (diff scroll, search, navigation back).

### Changed

- The hunk group matrix now defaults to the `highlight` theme, which dims the
  columns the selected commit does not touch and draws related commits in green
  (squashable) or red (conflicting) to focus attention on its relationships. The
  previous flat coloring remains available with `--theme plain` (or
  `GT_THEME=plain`).

### Removed

- `--squashable-scope` CLI flag and `GT_SQUASHABLE_SCOPE` environment variable.
  The per-hunk-group scope was tautologically always squashable and did not
  provide useful information. The tool now always uses per-commit squashability
  (the stricter rule matching the original fragmap tool).


## [0.5.0] - 2026-05-14

### Fixed

- Adjacent insertions in the same file now correctly cluster in the fragmap when
  non-touching commits create a generation gap between them.
- A chain of commits all touching the same cluster now correctly shows each
  adjacent pair as squashable. Previously the bottom commit was compared against
  the earliest ancestor rather than its direct predecessor, causing the chain to
  appear as conflicting even though no intermediate touches existed between
  adjacent pairs.
- The move-commit picker now scrolls to keep the insertion-point separator
  visible when it moves outside the current viewport.
- Entering commit detail mode (`i`) on a narrow terminal now correctly shows the
  commit detail panel.
- Dropping the root commit in `--all` mode now works. The first descendant
  becomes the new orphan root, with the dropped commit's content removed via a
  three-way merge. If a descendant modified a file created by the root, the
  conflict is surfaced for manual resolution.
- Moving the root commit to a later position in `--all` mode now correctly
  strips the root's content from the new orphan root instead of leaking it into
  the tree.
- Squashing or fixing up a commit into the root commit now works. Previously the
  operation was rejected with an error.
- Squashing or fixing up across a rename no longer produces a spurious conflict.
  Previously, if a file was renamed in a commit between the squash source and
  target, the operation would report a conflict on the old filename even though
  `git rebase -i` would complete cleanly.

### Added

- PageUp/Down now works in the move-commit, squash, and split-strategy pickers.
- All dialogs (drop confirmation, rebase conflict, split confirmation, split
  strategy picker, and help overlay) are now scrollable with Up/Down and
  PageUp/PageDown when the content is taller than the terminal.
- Ctrl-z suspends the TUI and returns to the shell on Unix (SIGTSTP). Pressing
  `fg` in the shell resumes the TUI exactly where it was left.
- The footer now shows a right-aligned `Press 'h' for help` hint so new users
  can discover key bindings without prior knowledge. The hint is shown only when
  there is enough space and is suppressed whenever a status or error message
  occupies the footer.
- The TUI now starts immediately and shows a live commit counter while loading.
  Previously the application blocked until all commits were read before showing
  anything. Ctrl-c during loading exits cleanly.
- Hunk group matrix computation is now interruptible throughout all phases
  (file clustering, deduplication, and matrix building). A progress dialog shows
  how many files have been clustered or how many commits have been processed;
  pressing `s` at any point skips the remaining work and opens the TUI without
  a matrix. The rest of the TUI is fully functional without it.

### Internals

- Extensive internal refactoring of the TUI rendering layer: extracted shared
  layout helpers, decomposed large rendering functions into smaller focused
  units, and consolidated duplicated style logic. No intentional behavior
  changes, but these structural changes touch most view modules and may
  introduce subtle regressions.


## [0.4.0] - 2026-04-22

### Added

- Theming support for the hunk group matrix via `--theme`. Three built-in
  themes: `plain` (default), `highlight` (dims unrelated columns to emphasize
  the selected commit's clusters), and `classic` (background-color style
  matching `--static` output).
- Environment variable defaults for CLI flags: `GT_THEME`, `GT_REVERSE`,
  `GT_FULL`, and `GT_SQUASHABLE_SCOPE`. Set these in your shell profile to avoid
  repeating flags on every invocation. CLI flags take precedence.

### Fixed

- "Split per file" no longer crashes (segfault) when the commit being split
  contains a submodule pointer update.
- All three split strategies (per-file, per-hunk, per-hunk-group) now preserve
  the full commit message body in every split commit. Previously only the first
  line (summary) was kept; the body was silently discarded.
- Editor commands with spaces in the path (e.g. `'C:/Program Files/…/emacs.exe'
  --no-splash`) are now parsed correctly as shell words. Previously, naive
  whitespace splitting broke the executable path, silently preventing the editor
  from launching on Windows.
- Merge tool commands are now launched directly without a shell, with
  `$LOCAL`/`$BASE`/`$REMOTE`/`$MERGED` substituted in Rust. This fixes launch
  failures on Windows (no `sh`) and correctly handles tool paths that contain
  spaces.
- After returning from an external editor or merge tool, Enter, Esc, and arrow
  keys no longer stop working. The TUI suspend/restore now correctly re-pushes
  keyboard-enhancement flags and uses the right terminal handle on all
  platforms.
- Moving a commit to the first position in `--all` mode now correctly makes it
  the new root commit. Previously the commit landed second because the original
  root was used as the fixed rebase anchor.
- All three split strategies (per-file, per-hunk, per-hunk-group) now work on
  the root commit in `--all` mode. Previously they failed with "Can only split a
  commit with exactly one parent".


## [0.3.0] - 2026-04-03

### Added

- Press `/` in the commit detail view to search the diff with a regex pattern.
  `n` / `N` jump to the next / previous match, `Esc` dismisses the search.
- `--all` flag: pass `gt --all` to browse and edit the complete repository
  history from HEAD down to the first (root) commit. Mutually exclusive with the
  positional `BASE` argument. Useful for projects with no upstream branch or
  single-branch workflows.

### Fixed

- Error messages (e.g. "Cannot move staged/unstaged changes") no longer
  disappear instantly on Windows. Crossterm emits both a key-press and a
  key-release event per keystroke on Windows; the release event was clearing the
  message before it could be read. Release events are now discarded.
- Squash/fixup with a conflict no longer corrupts the resulting tree. Stale
  index entries from HEAD leaked into the squash commit, causing spurious
  conflicts (with empty merge bases) in later commits during the rebase.


## [0.2.0] - 2026-03-21

### Added

- `<BASE>` argument is now optional. When omitted, `gt` resolves `origin/HEAD`
  to determine the repository's default upstream branch (e.g. `origin/main`).
  Falls back to `main` if `origin/HEAD` is not configured.
- Press `e` in the conflict dialog to open each conflicting file directly in the
  configured editor (`GIT_EDITOR` → `core.editor` → `$VISUAL` → `$EDITOR` →
  `vi`). After the editor exits the conflict state is refreshed, the same way
  the mergetool (`m`) path works.

### Fixed

- Fixup operations that hit a squash-tree conflict no longer open the commit
  message editor after the conflict is resolved — the target commit's message is
  used as-is, matching the behavior of a conflict-free fixup.
- Resolving a conflict that involves a deleted or renamed file (modify/delete
  conflict) is no longer falsely reported as still unresolved: `stage_file` now
  correctly stages the deletion when the file is absent from the working tree
  instead of failing with "file not found".
- Aborting a squash or fixup after a conflict now correctly leaves a clean
  working tree: `checkout_head` (force) already resets both the index and
  workdir to HEAD, including removing any files written during conflict checkout
  that are absent from HEAD's tree.
- Conflicts resolved in an external editor (e.g. VS Code) are now detected when
  pressing Enter to continue: the app auto-stages working-tree files whose
  conflict markers have been removed, so the index reflects the actual
  resolution state. Previously only the built-in mergetool path worked.
- Hunk group matrix now tracks file renames across commits: when a file is
  renamed, overlapping spans in the old and new paths are correctly clustered
  together instead of being treated as unrelated files.
- Added possibility to perform drop, move and squash operations when there are
  unstaged/staged changes in a submodule.


## [0.1.0] - 2026-03-15

### Added

- Interactive TUI commit browser showing all commits between HEAD and the
  merge-base with a configured base branch (e.g. `main`).
- Hunk group matrix panel: a fragmap-style visualization showing which commits
  touch the same lines of code, with white/gray squares and colored connectors
  indicating conflicts and squashability.
- Commit detail view (toggle with `Enter`/`i`) showing the full diff for the
  selected commit with syntax-highlighted output.
- **Squash** (`s`) — merge the selected commit into an earlier one, with an
  editable combined commit message.
- **Fixup** (`f`) — like squash but discards the selected commit's message.
- **Move** (`m`) — reorder the selected commit to a new position in the history.
- **Split** (`p`) — divide the selected commit into smaller commits, per file or
  per hunk.
- **Reword** (`r`) — edit the commit message of any commit in the range.
- **Drop** (`d`) — delete the selected commit entirely.
- Conflict and squashability highlighting in the commit list: selected commit's
  partners are colored yellow (squashable), red (conflicting), or gray (fully
  squashable).
- Adjustable panel separator (`Ctrl ←`/`Ctrl →`) between the commit list and the
  hunk group matrix.
- Scrollable hunk group matrix with left/right navigation (`←`/`→`).
- `--reverse` / `-r` flag to show oldest commits at the top.
- `--full` / `-f` flag to show every raw hunk group column without
  deduplication.
- `--static` / `-s` flag to print the hunk group matrix to stdout and exit
  without launching the TUI; title column width adapts to terminal width.
- `--no-color` flag to disable colors in `--static` output.
- `--squashable-scope <commit|group>` flag controlling whether yellow connectors
  indicate per-hunk-group or per-commit squashability.
- Help dialog (`h`) listing all key bindings.
- Drop, move, squash, and fixup refuse to run when staged or unstaged changes
  are present, preventing accidental data loss.
