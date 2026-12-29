# Terminal

Terminals inside [Artoo](https://github.com/Thernal/artoo), in each project, as many as you want, in pages under
Terminal in the menu. Your own login shell in your theme's colours, plus what a terminal beside your code can know:
where each command starts and how it ended, which line of output is a file of the project, which program waits for you.

![A terminal in Artoo: a failed test run, its command's red mark, the pane bar's exit 1](https://raw.githubusercontent.com/Thernal/artoo-terminal/main/docs/terminal.png)

## What it does

### Pages and tabs

- A page is named by its branch in Open and the crumbs; its terminals are the bar's tabs.
- `⌘T`, or `+` at the tabs' end, adds a terminal as the page's last tab. Something that stands apart (Code's Open in,
  an agent's terminal) opens a page of its own.
- A new terminal is named after your shell or what it runs: `zsh`, `zsh 2`, `gradlew`.
- A dot on a tab says it **asks for you** (orange), **failed** (red) or has **new output** (blue).
- `⌃⌘6` goes back to the terminal you were in; `▾` shows them all.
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

### All of a project's terminals

`⌘J` opens the side panel: every terminal in the order opened, with what runs and since when, a caption per worktree,
a filter once there are eight. `↑` `↓` move, `↵` opens, esc goes back.

### Your commands

New terminal ▾ lists your shell, the commands you keep and the repository's own (Makefile, package.json, justfile).
One opens a terminal named after it; with `⌥` it is typed into the terminal on screen instead.

Save as command… (from a mark, `⌘K` or `⋯`) keeps one; Settings → Terminal edits them; `⌘K` finds each by name.
They are kept on this Mac, never in the repository.

### Comment for Claude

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

## Install

In Artoo: Settings → Plugins → Discover → Terminal → Install. Terminal appears in the menu after Merge requests (and
Tasks). It needs Artoo 2.2.0 or later (plugin SDK 4), on macOS; Windows and Linux follow when Artoo's plugins run
there.

Nothing to set up: a terminal opens your own shell, as Terminal.app does.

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
