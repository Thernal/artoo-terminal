# Terminal — rules for agents

What the plugin is and what it does: `README.md`. It is one Rust package (`artoo-terminal`, a library Artoo loads) and
the shells' integration scripts (`shell/`). Its screens and decisions come from Artoo's Design repository
(`docs/specs/terminal.md`, the review board's rounds 33, 34, 42 and 43); a new feature starts there. One workflow:
change the plugin, build it against Artoo's SDK, test it, try it in Artoo.

Configuration: `.agents/workspace.md` (shared) and `.misc/workspace.md` (local; on a conflicting value the local table
wins).

- **Everything written here is English** — code, comments, docs, commits.
- **The SDK is no Cargo dependency.** rustc is given it by flags, as std is: build with `sh scripts/build.sh
  [debug|release] [<artoo-version>] [<target>]` (the version defaults to the first line of `artoo-versions.txt`; the
  SDK is fetched into `.artoo-sdk/`, or `ARTOO_SDK=<folder>` names one). A plain `cargo build`, `cargo test` or
  `cargo clippy` fails without those flags.
- **Before a commit:** `sh scripts/check.sh` passes — rustfmt, clippy with warnings as errors and the tests, built
  with the same flags. CI runs it on every push to `main` (`.github/workflows/check.yml`).
- **A release** is `sh scripts/package.sh <artoo-version> <target>`: `dist/<id>-sdk<N>-<target>.zip` for the plugin
  SDK `N` that Artoo release ships (one build for every Artoo with that SDK), the name Artoo's Settings → Plugins
  looks for; an older SDK that says no version gets `<id>-<artoo-version>-<target>.zip`.
- **What the app gives a terminal** is the host's (`Parts::every_key`, `closing`, `row_mark`,
  `add_open_in`, `Frame::rename_item`, a scope without a tab, the themes' `--ansi-*`; Artoo's `AGENTS.md` → What a
  terminal plugin needs). A piece the design needs and the host lacks is added there, additively, never worked
  around here.
- **The Workspace is never read inside the tab's update.** `Frame::places` panics while the tab is being updated (a
  part made, an action, `show`, `closing`, a snapshot): read it in the page's own render or after `cx.defer`.
- **The engine is `alacritty_terminal`, pinned** (`=0.26.0`): its grid, parser and PTY (`src/pty/`: Unix's, and
  Windows' pseudoconsole). The page draws the grid itself (`grid.rs`), each glyph pinned to its cell; an upgrade of the
  engine is a change of its own.
- **A shell is never changed on disk.** The integration is loaded by the environment a terminal starts with (zsh's
  `ZDOTDIR`, bash's `--init-file`, fish's `XDG_DATA_DIRS`; PowerShell reads it as text from its command
  line, so no execution policy is touched), from the copies the plugin writes to its data folder; the user's own files
  are read by them, never written.
- **Keys off a Mac are Ctrl+Shift** (`own` in `lib.rs`, `keys::edit`): Ctrl alone is the shell's, and Artoo leaves it to a
  terminal.
- **Pictures are taken with a fresh `HOME`**: `ARTOO_SNAPSHOT_VIEW='terminal:new=<command>…'` (README → For
  contributors) in a scratch home, so no picture shows your history, your commands or your terminals. In a snapshot
  (`ARTOO_SNAPSHOT`) the terminal runs zsh as "you" in Artoo's `HOME`, not the account's (`shell::User::current`),
  and the time is `ARTOO_SNAPSHOT_NOW`'s (`clock.rs`): read the time through `clock::now`, never `SystemTime::now`.
  Artoo's gallery draws the plugin this way (`crates/gallery`, `--plugins`).

## Scratch workspace

`.misc/` is git-ignored (`.gitignore`) and used by default, without being asked, for anything that is not a finished
deliverable. When something is mentioned without a path ("the log", "the review report"), look here first.

| Material | Directory | Naming |
|---|---|---|
| Task brief, plan, progress, questions | `tasks/` | per the `task-workspace` skill |
| Review, audit or architecture report | `reports/` | `YYYY-MM-DD-topic-review.md` |
| Logs and diagnostic dumps | `logs/` | dated, topic-named |
| Builds, pictures, patches made for a task | `artifacts/` | task-named subdirectory |

Durable documentation goes to `README.md` or here, never to `.misc/`; nothing in `.misc/` is cited as the source of a
rule.

## Task workspace

A task large enough for a plan gets a directory under `.misc/tasks/`: `task.md` first, then `plan.md`, then
`progress.md` as soon as work starts — the `task-workspace` skill is the protocol. Its settings are the local table's
(naming, register, `merge_request.md`, `assets/`). Work spanning Artoo's repositories (the app, Design and this
plugin) is planned where the local table says.

## Commits and delivery

Commit splitting, subject format, branches, integration, pushing and attribution are the `git-delivery` skill; read it
before committing, branching, rebasing or pushing. Its settings are `.agents/workspace.md` → Git delivery.

Preserve the developer's unrelated changes: do not stage, commit, revert or reformat their work unless asked; leave
changes in the working tree unless a commit was asked for. Answer in the developer's language; code and docs stay
English. Report what changed, the key files, what was verified and what was not. Never imply a check that was not
run: "checked" means run or read, not reasoned about.

## Protected files

Generated or machine-owned, never committed or edited by hand: `target/`, `.artoo-sdk/`, `dist/`, `Cargo.lock`. Never
commit a local SDK path, a token, a shell history or a real person's output.

## Code comments

- A doc line says what an item is in the domain's words, as the code around it does; a comment says why, not what.
  Self-explanatory code carries none, and a name that needs a comment usually needs a better name.
- No comment teaches Rust, GPUI or a terminal's escape codes; one justifies a choice of this plugin or a constraint
  from outside it. Never repeat a reason the declaration already gives at its call sites.
- A comment that no longer matches the code is corrected or deleted with the change.
- A comment that points outside the code carries a tag on one line: `TODO(ref)` (work not done; an issue),
  `FIXME(ref)` (wrong behaviour shipped knowingly; an issue), `WORKAROUND(ref)` (a library's or a shell's bug; its
  upstream issue or version). A tag without its reference is a finding.

## Do not

- Do not add the SDK as a Cargo dependency or build without `scripts/build.sh`'s flags.
- Do not write to a user's shell files (`.zshrc`, `.bashrc`, `config.fish`) or install anything into their shell.
- Do not boot an emulator or a simulator to try anything.
- Do not commit `.misc/`, `CLAUDE.local.md` or `.claude/settings.local.json`.
