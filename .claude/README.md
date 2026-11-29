# Developing git-tailor with Claude Code

## Prerequisites

Install these before starting a Claude Code session in this repository. The
hooks in `settings.json` need the first three.

| Tool                       | Why                              | Install                                         |
|----------------------------|----------------------------------|-------------------------------------------------|
| Rust stable                | Builds everything, hooks too     | [rustup](https://rustup.rs)                     |
| `rustfmt` and `clippy`     | Format and lint, in every hook   | `rustup component add rustfmt clippy`           |
| [cargo-nextest][nextest]   | The test runner                  | `cargo install cargo-nextest --locked`          |
| tmux                       | The `run-git-tailor` skill       | `apt install tmux` / `brew install tmux`        |
| [cargo-deny][deny]         | License and advisory checks      | `cargo install cargo-deny --locked`             |
| Rust 1.89 (the MSRV)       | `cargo +1.89 check`              | `rustup toolchain install 1.89`                 |
| [gh][gh]                   | Pull requests, CI, releases      | `apt install gh` / `brew install gh`            |
| docker                     | Rendering the demo GIFs          | See `demo/README.md`                            |

Git itself is assumed; Claude Code requires it.

[nextest]: https://nexte.st
[deny]: https://embarkstudios.github.io/cargo-deny/
[gh]: https://cli.github.com

## The hooks

`settings.json` runs `cargo xtask hook <stop|commit>`, implemented in the
`xtask` crate at the repository root. It is started directly, not through a
shell, so it behaves the same under bash, PowerShell and cmd.

| Hook                    | Runs                     | Blocks when                           |
|-------------------------|--------------------------|---------------------------------------|
| Stop, with Rust changes | fmt, clippy, tests       | clippy warns, or tests newly fail     |
| Before `git commit`     | fmt check, clippy, tests | any fails, or a `test:` commit passes |

A test outcome is recorded per working-tree state, so the commit hook reuses
what the last Stop found instead of running the suite again. Review or disable
the hooks with `/hooks` in Claude Code.
