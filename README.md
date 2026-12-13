# Terminal — terminals inside Artoo

An [Artoo](https://github.com/Thernal/artoo) plugin: terminals in each project, as many as you want, in pages under
Terminal in the menu, beside Inbox, Code, Branches and Merge requests. It opens your own login shell, in
your theme's colours, and adds what a terminal beside your code can know: where each command starts and how it ended,
which line of output is a file of the project, which program waits for you.

![A terminal in Artoo: a failed test run, its command's red mark, the pane bar's exit 1](docs/terminal.png)

- **A page holds its terminals as tabs.** A page is named by its branch in Open and the crumbs; its terminals are
  the bar's tabs, a dot on one that asks for you (orange), failed (red) or has new output (blue). `⌘T`, or `+` at the
  tabs' end with where it opens and what it runs, adds a terminal as the page's last tab, so the page stays whole;
  something that stands apart opens a page of its own (Code's Open in, an agent's terminal). A new terminal is named
  after your shell or what it runs (`zsh`, `zsh 2`, `gradlew`). `⌃⌘6` goes back to the terminal you were in; `▾`
  shows all terminals. The bar: `Terminal › login-state`, the tabs, Find, `⋯` (New terminal, Rename…, Clear,
  Restart, Save last command…, Close `⌘W`, which asks before it closes a page of more than one terminal, or one that
  runs something). The pane bar: the folder a part at a time, the branch, a port a program listens on (a click opens
  it in the browser), how the last command went and when, the shell.
- **Your shell, every key of it.** esc, `⇥` and `⌃` letters go to the shell; only Artoo's `⌘` keys stay Artoo's.
  `⌘C` copies and never sends `⌃C`; `⌘V` pastes; `⌘[` leaves. Selection by character, word or line, the right-click
  menu, the mouse for programs that ask for it, 10 000 lines of history.
- **A mark at each command.** A dot at each prompt, red when the command failed, its tooltip what ran and how it
  ended. `⌘↑` `⌘↓` step through them; a long output keeps its command pinned over it. A mark's menu: Comment for
  Claude…, Copy output, Run again `⌘R`, Save as command…, Select output.
- **Output that leads somewhere.** `⌘`-click a path with its line (`LoginViewModelTest.kt:58`), a file of the project
  or a link: a file opens in Code at its line, a link in the browser.
- **Find** (`⌘F`): Code's find bar over the screen and its history — case, whole word, regular expression (`⌥C`
  `⌥W` `⌥R`), `↵` and `⇧↵` from hit to hit.
- **All of a project's terminals** (`⌘J`): the side panel, in the order they were opened, each with what runs and
  since when; a caption per worktree, a filter from eight. `↑` `↓` move, `↵` opens, esc goes back to the terminal.
- **Your commands.** New terminal ▾ lists your shell, the commands you keep and the repository's own (Makefile,
  package.json, justfile); one opens a terminal named after it, `⌥` types it into the one on screen. Save as
  command… keeps one, from a mark, `⌘K` or `⋯`; Settings → Terminal edits them; `⌘K` finds each by its name. Kept on
  this Mac, never in the repository.
- **Comment for Claude** (`⌥⌘C`): the lines selected, or the last command's output, sent with your words to your
  agent's chat — the agent gets the lines, the command and the folder (`tests · 3 lines`).
- **When a program asks for you.** A terminal out of view gets the orange dot when its program rings the bell or
  sends a notification; a long command that ended out of view marks its row, failed red, and can tell the system
  (Settings → Notifications → Terminal).
- **Nothing lost to a restart.** Closing a terminal that still runs something asks first. Quitting Artoo keeps each
  terminal — its name, folder and last lines — with the command it stopped and Run again (`⌘↵`).
- **New terminal here** (`⌥⌘T`) in Open in's menu: a terminal in the folder on screen, or the file's folder.

## Install

In Artoo, Settings → Plugins → Discover → Terminal → Install. Terminal appears in the menu after Merge requests (and
Tasks). It needs Artoo 2.1.0 or later, the first with the terminal's hooks, on macOS; Windows and Linux follow when
Artoo's plugins run there.

## Setting it up

Nothing to set up. A terminal opens your own shell, as Terminal.app does.

## When a program asks for you

A terminal out of view gets the orange dot when its program rings the bell or sends a notification, and the
notification's words in its tooltip. Agents send it themselves once turned on:

- Claude Code: `"preferredNotifChannel": "iterm2"` in `~/.claude/settings.json`
- Codex: `notifications = true` under `[tui]` in `~/.codex/config.toml`

## What agents can and cannot do

An agent does with the terminals what you can, through Artoo's tools: `terminal_list` lists them (id, name, project,
folder, what each is doing), `terminal_open` opens one in a project's tab and shows it, a command typed in once it is
at its prompt, `terminal_run` types a command into one waiting at its prompt, `terminal_read` reads its last lines.
Nothing is typed into a program that runs: a busy terminal refuses. The shell starts with none of Artoo's variables or
tokens.

## Building from source

The plugin is Rust, built against the SDK of the Artoo release it is for (the first line of `artoo-versions.txt`;
`ARTOO_SDK=<folder>` names another): `sh scripts/build.sh`, then Settings → Plugins → Local → Add… this folder. Against
a clone of Artoo:

```sh
ARTOO_PLUGIN_DEV="$PWD/target/aarch64-apple-darwin/debug/libartoo_terminal.dylib" path/to/artoo/target/debug/artoo
```

`sh scripts/check.sh` runs rustfmt, clippy with warnings as errors and the tests against the same SDK. CI runs it on
every push (`.github/workflows/check.yml`), and a `v*` tag builds the release for each Artoo release listed
(`.github/workflows/release.yml`).

For contributors: `ARTOO_SNAPSHOT_VIEW='terminal:new=<command>'` opens a terminal running `<command>` for a picture
(`+` for a space; then `&find=<text>`, `&list`, `&save`, `&comment` or `&close`). The terminal's engine is
[alacritty_terminal](https://github.com/alacritty/alacritty) (Apache-2.0); the shell integration (the command marks)
is in `shell/`.

## License

MIT.
