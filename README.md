# Terminal

**Your own shell inside [Artoo](https://github.com/Thernal/artoo)**, in each project, as many as you want. It knows what
a terminal beside your code can know: where each command starts and how it ended, which line of output is a file of the
project, which program waits for you.

[![Latest release](https://img.shields.io/github/v/release/Thernal/artoo-terminal?label=latest&color=4c8bf5)](https://github.com/Thernal/artoo-terminal/releases/latest)
[![Check](https://github.com/Thernal/artoo-terminal/actions/workflows/check.yml/badge.svg)](https://github.com/Thernal/artoo-terminal/actions/workflows/check.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-2da44e)](LICENSE)

<picture>
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/Thernal/artoo-terminal/main/docs/terminal-light.png">
  <img src="https://raw.githubusercontent.com/Thernal/artoo-terminal/main/docs/terminal-dark.png" alt="Terminals in Artoo, each a page in Open: a failed test run, its command's red mark, exit 1 in the bar">
</picture>

- **A mark at each command**, red when it failed; step through them, copy one's output, run it again
- **Output that leads somewhere**: `⌘`-click `LoginViewModelTest.kt:58` and it opens in Code at that line
- **A failed test to your agent**: select its lines, write what to do, and they go to the chat with the command
- **Nothing lost**: a terminal comes back after a restart, with the command it stopped and Run again

## What it does

### Every terminal is a page

- A terminal is a page of its own in Open, with its name in the row and the crumbs. Group them there as any pages.
- `⌘T`, or `+` in the bar, opens one more; `⌘W` closes the one on screen and leaves the others. One that still runs
  something asks first.
- A new terminal is named after your shell or what it runs: `zsh`, `zsh 2`, `gradlew`. Rename… is in `⋯`.
- Its row in Open says it **asks for you** (orange), **failed** (red) or has **new output** (blue).
- `⌃⌘6` goes back to the terminal you were in.
- The pane bar shows the folder, the branch, a port a program listens on (a click opens it in the browser), how the
  last command went and when, and the shell.

### Your shell, every key of it

esc, `⇥` and `⌃` letters go to the shell; only Artoo's `⌘` keys stay Artoo's. `⌘C` copies and never sends `⌃C`.
Selection by character, word or line, a right-click menu, the mouse for programs that ask for it, 10 000 lines of
history.

### A mark at each command

A dot at each prompt, red when the command failed; its tooltip says what ran and how it ended. `⌘↑` `⌘↓` step through
them, and a long output keeps its command pinned above it. A mark's menu: Comment for Claude…, Copy output, Run again,
Save as command…, Select output.

### Output that leads somewhere

`⌘`-click a path with its line (`LoginViewModelTest.kt:58`) to open it in Code at that line, or a link to open it in
the browser.

### Find

`⌘F` opens Code's find bar over the screen and its history: case, whole word, regular expression (`⌥C` `⌥W` `⌥R`),
`↵` and `⇧↵` from hit to hit.

### Your commands

<picture>
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/Thernal/artoo-terminal/main/docs/commands-light.png">
  <img src="https://raw.githubusercontent.com/Thernal/artoo-terminal/main/docs/commands-dark.png" alt="New terminal: your shell, the commands you keep and the Makefile's">
</picture>

New terminal ▾ lists your shell, the commands you keep and the repository's own (Makefile, package.json, justfile).
One opens a terminal named after it; with `⌥` it is typed into the terminal on screen instead.

Save as command… (from a mark, `⌘K` or `⋯`) keeps one; Settings → Terminal edits them; `⌘K` finds each by name.
They are kept on this computer, never in the repository.

### Comment for Claude

<picture>
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/Thernal/artoo-terminal/main/docs/comment-light.png">
  <img src="https://raw.githubusercontent.com/Thernal/artoo-terminal/main/docs/comment-dark.png" alt="A failed test's lines selected, Comment beside them">
</picture>

Select lines and press **Comment** beside them, or take it from the bar, the right click or `⌥⌘C`: with nothing selected
it is on the last command's output. Your words go to your agent's chat with the lines, the command and the folder
(`tests · 3 lines`).

### Nothing lost

- Closing a terminal that still runs something asks first, as does `⌘W` on a page of more than one terminal.
- Quitting Artoo keeps each terminal (its name, folder and last lines) with the command it stopped and Run again
  (`⌘↵`).

## Keyboard

| Keys | What |
|---|---|
| `⌘T` | New terminal in this page |
| `⌥⌘T` | New terminal here: the folder on screen, or the file's folder (also in Open in's menu) |
| `⌃⌘6` | Back to the terminal you were in |
| `⌘J` | All of the project's terminals |
| `⌘W` | Close (asks when something runs) |
| `⌘C` · `⌘V` | Copy · paste |
| `⌘[` | Leave the terminal |
| `⌘↑` · `⌘↓` | Previous · next command |
| `⌘R` | Run a mark's command again |
| `⌘F` | Find (`⌥C` case, `⌥W` word, `⌥R` regex) |
| `⌥⌘C` | Comment for Claude |
| `⌘↵` | Run again after a restart |

On Windows and Linux `Ctrl` is the shell's, so the terminal's own keys take `Ctrl+Shift`: `Ctrl+Shift+T` a new terminal,
`Ctrl+Shift+F` find, `Ctrl+Shift+R` run again, `Ctrl+Shift+↑` `↓` the commands, `Ctrl+Alt+Shift+C` a comment,
`Ctrl+Shift+C` and `V` copy and paste; `Ctrl`-click opens a link. On Windows `Ctrl+V` pastes as well, and `Ctrl+C` copies
while something is selected.

## Install

In Artoo: Settings → Plugins → Discover → Terminal → Install. Terminal appears in the menu after Merge requests (and
Tasks). It needs Artoo 2.4.0 or later, on macOS, Windows or Linux. It is used on macOS every
day; the builds for Windows and Linux pass their tests there, and nobody has worked with them yet.

Nothing to set up: a terminal opens your own shell, as Terminal.app does; on Windows PowerShell 7 when it is installed,
else Windows PowerShell.

## When a program asks for you

A terminal out of view gets the orange dot when its program rings the bell or sends a notification, with the
notification's words in its tooltip. A long command that ended out of view marks its row (red when it failed) and can
tell the system (Settings → Notifications → Terminal).

Agents send it themselves once turned on:

| Agent | Setting |
|---|---|
| Claude Code | `"preferredNotifChannel": "iterm2"` in `~/.claude/settings.json` |
| Codex | `notifications = true` under `[tui]` in `~/.codex/config.toml` |

## What agents can do

An agent does with the terminals what you can, through Artoo's tools. Nothing is typed into a program that runs (a
busy terminal refuses), and the shell starts with none of Artoo's variables or tokens.

| Tool | What it does |
|---|---|
| `terminal_list` | Lists them: id, name, project, folder, what each is doing. |
| `terminal_open` | Opens one in a project's tab and shows it; a command is typed in once it is at its prompt. |
| `terminal_run` | Types a command into one waiting at its prompt. |
| `terminal_read` | Reads its last lines. |

## Development

The plugin is Rust, built against the SDK of the Artoo release it is for (the first line of `artoo-versions.txt`;
`ARTOO_SDK=<folder>` names another): `sh scripts/build.sh`, then Settings → Plugins → Local → Add… this folder.
Against a clone of Artoo:

```sh
ARTOO_PLUGIN_DEV="$PWD/target/aarch64-apple-darwin/debug/libartoo_terminal.dylib" path/to/artoo/target/debug/artoo
```

- **Checks:** `sh scripts/check.sh` runs rustfmt, clippy (warnings as errors) and the tests against the same SDK. CI
  runs it on every push (`.github/workflows/check.yml`); a `v*` tag builds the release for each Artoo release listed
  (`.github/workflows/release.yml`).
- **Pictures:** `ARTOO_SNAPSHOT_VIEW='terminal:new=<command>'` opens a terminal running `<command>` (`+` for a space;
  then `&find=<text>`, `&list`, `&save`, `&comment` or `&close`).
- **Inside:** the terminal's engine is [alacritty_terminal](https://github.com/alacritty/alacritty) (Apache-2.0); the
  shell integration behind the command marks is in `shell/`.

## License

MIT.
