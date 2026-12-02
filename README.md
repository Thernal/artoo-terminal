# Terminal — terminals inside Artoo

An [Artoo](https://github.com/Thernal/artoo) plugin: terminals in each project, as many as you want, each a page of
its own under Terminal in the menu, beside Inbox, Code, Branches and Merge requests. It opens your own login shell, in
your theme's colours, and adds what a terminal beside your code can know: where each command starts and how it ended,
which line of output is a file of the project, which program waits for you.

```text
payments-service feature/login-state ❯ ./gradlew :feature:login:test
LoginViewModelTest > retrySendsTheSameForm() FAILED
```

- **A terminal is a page.** `⌃⌘6` goes to Terminal, back to the terminal you were in; `⌘T` opens a new one in the
  project, named after your shell or what it was opened to run (`zsh`, `zsh 2`, `api server`). Its bar says `Terminal › tests`, with Find, New terminal and `⋯` (Rename…,
  Clear, Restart, Save last command…, Close `⌘W`); the pane bar over the screen says the folder and the branch, the
  port a program listens on (a click opens it in the browser) and how the last command went, and when.
- **Your shell, every key of it.** A focused terminal takes every key but Artoo's `⌘` keys: esc, `⇥` and `⌃` letters
  go to the shell, `⌘C` copies and never sends `⌃C`, `⌘V` pastes, `⌘[` or a click elsewhere leaves it. Selection by
  character, word (double click) or line (triple click), the right-click menu, the mouse for programs that ask for it,
  10 000 lines of history.
- **A mark at each command.** A quiet dot at each prompt, red when the command failed, its tooltip what ran and how
  it ended; `⌘↑` `⌘↓` step from command to command, and a long output keeps its command pinned over it. A mark's menu:
  Comment for Claude…, Copy output, Run again `⌘R`, Save as command…, Select output. zsh, bash and fish are marked as
  they start, with nothing written to your own files.
- **Output that leads somewhere.** A path with its line (`LoginViewModel.kt:58`), a file of the project by its name, a
  link or a program's own hyperlink opens with `⌘` click: a file in Code at its line, a link in the browser.
- **Find** (`⌘F`): Code's find bar over the screen and its history — match case, whole word, regular expression
  (`⌥C` `⌥W` `⌥R`), `↵` and `⇧↵` from hit to hit.
- **All of a project's terminals** (`⌘J`): the side panel lists them in the order they were opened, each with what
  runs, its state and since when; a caption per folder when some run in a worktree, a filter from eight. `↑` `↓` move,
  `↵` opens, esc gives the keys back to the terminal.
- **Your commands.** New terminal ▾ lists your shell, then the commands you keep — a name and what it runs — and
  those of the repository's Makefile, package.json and justfile; one opens a terminal named after it, `⌥` types it into
  the one on screen. Save as command… (from a mark, `⌘K` or `⋯`) keeps one with where it opens, a worktree included;
  Settings → Terminal edits them; `⌘K` finds each by its name. They are kept on this Mac, never in the repository.
- **Comment for Claude** (`⌥⌘C`): a card on the lines selected, or on the last command's output, sends them with your
  words to your agent's chat as an Artoo comment — the place reads `tests · 3 lines`, and the agent gets the lines,
  the command and the folder.
- **When a program asks for you.** A terminal out of view gets the orange dot when its program rings the bell or sends
  a notification, with the notification's words in its tooltip; a long command that ended while you were elsewhere
  marks its row — failed red — and, with Settings → Notifications → Terminal on, tells the system too.
- **Nothing lost to a restart.** A terminal closed while a command runs asks first; quitting Artoo keeps each terminal
  — its name, its folder, its last lines — and the command it stopped stands under them with Run again (`⌘↵`).
- **New terminal here** (`⌥⌘T`), in Open in's menu: a terminal in the folder on screen, or the folder of the file.

## Setting it up

Nothing to set up. A terminal opens your own shell, as Terminal.app does. It needs an Artoo after 2.0.0, on macOS
or Linux.

## When a program asks for you

A terminal out of view gets the orange dot when its program rings the bell or sends a notification, and the
notification's words in its tooltip. Agents send it themselves once turned on:

- Claude Code: `"preferredNotifChannel": "iterm2"` in `~/.claude/settings.json`
- Codex: `notifications = true` under `[tui]` in `~/.codex/config.toml`

## Build and run

The plugin is Rust, built against the SDK of the Artoo release it is for (the first line of `artoo-versions.txt`;
`ARTOO_SDK=<folder>` names another): `sh scripts/build.sh`, then Settings → Plugins → Local → Add… this folder. Against
a clone of Artoo:

```sh
ARTOO_PLUGIN_DEV="$PWD/target/aarch64-apple-darwin/debug/libartoo_terminal.dylib" path/to/artoo/target/debug/artoo
```

`ARTOO_SNAPSHOT_VIEW='terminal:new=<command>'` opens a terminal running `<command>` for a picture (`+` for a space; then
`&find=<text>`, `&list`, `&save`, `&comment` or `&close`). The terminal's engine is
[alacritty_terminal](https://github.com/alacritty/alacritty) (Apache-2.0); the shells' marks are `shell/`.

## Tests

`sh scripts/check.sh` runs rustfmt, clippy with warnings as errors and the tests against the same SDK. CI runs it on
every push (`.github/workflows/check.yml`), and a `v*` tag builds the release for each Artoo release listed
(`.github/workflows/release.yml`).

## License

MIT.
