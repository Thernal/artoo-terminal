//! Terminals for Artoo (Design rounds 33, 34, 42, 43; `docs/specs/terminal.md`): the Terminal space, each terminal a
//! page of its own under it, your login shell in the project's folder. Over the screen what the shell's marks give —
//! a mark at each command, the command pinned over its long output, how it ended —; links to Code and the browser;
//! your commands, saved from what you ran; a comment for Claude on lines of output; the port a program listens on; a
//! long command that ended while you were elsewhere marked on its row; what ran when Artoo quit, brought back.
//!
//! What it keeps — the terminals, their last lines at quit, your commands — is in `<data>/plugins/artoo-terminal`;
//! nothing goes to the repository.

mod agents;
mod bar;
mod clock;
mod commands;
mod comment;
mod engine;
mod find;
mod grid;
mod keys;
mod links;
mod list;
mod marks;
mod notify;
mod page;
mod procs;
mod save;
mod scan;
mod settings;
mod shell;
mod store;

use artoo_plugin_sdk::core::route::Route;
use artoo_plugin_sdk::gpui::{
    self, App, AppContext, Context, Entity, KeyDownEvent, Window, prelude::*,
};
use artoo_plugin_sdk::kit::{icons, px, theme};
use artoo_plugin_sdk::shell::settings::{Named, Rows};
use artoo_plugin_sdk::shell::spaces::{self, Space, SpaceInfo};
use artoo_plugin_sdk::shell::{
    Action, Input, ItemRow, Menu, OpenIn, Pages, Parts, RowMark, Run, Screen, Snap, Typed,
    add_action, add_open_in, add_parts, add_setting, add_settings_section, when,
};
use artoo_plugin_sdk::{self as sdk, Meta};
use page::Page;
use std::path::PathBuf;
use std::rc::Rc;

gpui::actions!(
    artoo_terminal,
    [
        GoToTerminal,
        NewTerminal,
        NewTerminalHere,
        FindInTerminal,
        RunAgain,
        PreviousCommand,
        NextCommand,
        CommentForClaude,
        SaveLastCommand,
        RunRestored,
        ShowEnded,
        ShowAgents,
        EditCommands,
    ]
);

/// The space's id.
pub const SPACE: &str = "terminal";

/// The terminal's keys: in the Terminal space, typing or not, before the app's own.
const SPACE_KEYS: &str = "Workspace && space == terminal";

sdk::plugin!(
    Meta {
        id: env!("CARGO_PKG_NAME"),
        name: "Terminal",
        version: env!("CARGO_PKG_VERSION"),
        repository: env!("CARGO_PKG_REPOSITORY"),
        provides: &[],
        requires: &[],
    },
    install
);

/// The app's action `id` (`shell.close`) run in `window`, as its key would.
pub fn dispatch(id: &str, window: &mut Window, cx: &mut App) {
    let act = (artoo_plugin_sdk::shell::actions(cx).iter())
        .find(|a| a.id == id)
        .map(|a| a.act.boxed_clone());
    if let Some(act) = act {
        window.dispatch_action(act, cx);
    }
}

/// The folder Open in's `New terminal here` was picked on, for the tab's part to take.
#[derive(Default)]
struct Here(Option<PathBuf>);

impl gpui::Global for Here {}

/// The space's commands, in ⌘K's order.
fn commands() -> Vec<Action> {
    let a = |id: &'static str, act: Box<dyn gpui::Action>, words: &'static str| {
        Action {
            act,
            ..Action::new(id, GoToTerminal)
        }
        .words(words)
    };
    vec![
        a("terminal.new", Box::new(NewTerminal), "New terminal")
            .icon("terminal")
            .key("cmd-t", SPACE_KEYS)
            .order(60),
        a(
            "terminal.find",
            Box::new(FindInTerminal),
            "Find in the terminal",
        )
        .icon("search")
        .key("cmd-f", SPACE_KEYS)
        .here("Find…")
        .order(61),
        a(
            "terminal.run-again",
            Box::new(RunAgain),
            "Run the last command again",
        )
        .icon("rotate-ccw")
        .key("cmd-r", SPACE_KEYS)
        .here("Run again")
        .order(62),
        a(
            "terminal.previous",
            Box::new(PreviousCommand),
            "Previous command",
        )
        .key("cmd-up", SPACE_KEYS)
        .order(63),
        a("terminal.next", Box::new(NextCommand), "Next command")
            .key("cmd-down", SPACE_KEYS)
            .order(64),
        a(
            "terminal.comment",
            Box::new(CommentForClaude),
            "Comment for Claude…",
        )
        .icon("message")
        .key("alt-cmd-c", SPACE_KEYS)
        .here("Comment for Claude…")
        .order(65),
        a(
            "terminal.save",
            Box::new(SaveLastCommand),
            // The Design's palette (196): Save as command…, the last command saved.
            "Save as command…",
        )
        .icon("bookmark")
        .here("Save as command…")
        .order(66),
        a(
            "terminal.run-restored",
            Box::new(RunRestored),
            "Run again what stopped when Artoo quit",
        )
        .key("cmd-enter", SPACE_KEYS)
        .order(67),
        a(
            "terminal.edit-commands",
            Box::new(EditCommands),
            "Edit terminal commands…",
        )
        .icon("pencil")
        .order(68),
    ]
}

/// Whether `view`'s input is open, noted each time `view` changes: the shell asks while `view` may be drawing.
fn kept_open<T: 'static>(
    view: &Entity<T>,
    open: fn(&T) -> bool,
    cx: &mut App,
) -> Rc<dyn Fn(&App) -> bool> {
    let kept = Rc::new(std::cell::Cell::new(open(view.read(cx))));
    let noted = kept.clone();
    cx.observe(view, move |v, cx| noted.set(open(v.read(cx))))
        .detach();
    Rc::new(move |_| kept.get())
}

fn install(cx: &mut App) {
    agents::add_tools(cx);
    spaces::add(
        cx,
        SpaceInfo {
            space: Space(SPACE),
            label: "Terminal",
            icon: "terminal",
            order: 60,
            go: "terminal.space",
        },
    );
    add_action(
        cx,
        Action::new("terminal.space", GoToTerminal)
            .words("Terminal")
            .icon("terminal")
            .order(59)
            .key("ctrl-cmd-6", when::TAB)
            .menu(Menu::Go, "Terminal"),
    );
    // Code's Open in ▾ (round 34, X2): a terminal in the folder on screen, under Terminal.
    add_action(
        cx,
        Action::new("terminal.here", NewTerminalHere)
            .words("New terminal here")
            .icon("terminal")
            .order(69)
            .key("alt-cmd-t", when::TAB),
    );
    for action in commands() {
        add_action(cx, action);
    }
    add_open_in(
        cx,
        OpenIn {
            words: "New terminal here",
            icon: "terminal",
            action: "terminal.here",
            run: Rc::new(|folder, window, cx| {
                cx.set_global(Here(Some(folder.to_owned())));
                window.dispatch_action(Box::new(NewTerminalHere), cx);
            }),
        },
    );
    add_settings_section(cx, settings::section());
    add_setting(
        cx,
        Named::new(settings::SECTION, "Commands")
            .found_as("Terminal commands")
            .words("terminal saved commands run Makefile package.json justfile"),
    );
    notify::offer(cx);
    comment::add_place(cx);
    add_parts(cx, |frame, _window, cx| {
        let store = store::get(cx);
        let view = cx.new(|cx| Page::new(store.clone(), frame.clone(), cx));
        let settings_view = cx.new(|_| settings::Settings::new(frame.clone()));
        let on = |act: fn(&mut Page, &mut Context<Page>)| -> Run {
            let page = view.clone();
            Rc::new(move |_, cx| page.update(cx, act))
        };
        let (goes, here_page, told_page) = (frame.clone(), view.clone(), view.clone());
        let (agents_frame, settings_frame) = (frame.clone(), frame.clone());
        let actions: Vec<(Box<dyn gpui::Action>, Run)> = vec![
            (
                Box::new(GoToTerminal),
                Rc::new(move |_, cx| goes.go_space(SPACE, cx)),
            ),
            (
                Box::new(NewTerminal),
                on(|p, cx| p.open_new(None, None, None, cx)),
            ),
            (
                Box::new(NewTerminalHere),
                Rc::new(move |_, cx| {
                    let folder = cx.try_global::<Here>().and_then(|h| h.0.clone());
                    cx.set_global(Here(None));
                    here_page.update(cx, |p, cx| p.open_new(folder, None, None, cx));
                }),
            ),
            (Box::new(FindInTerminal), on(Page::open_find)),
            (
                Box::new(RunAgain),
                on(|p, cx| marks::run_again(p, None, cx)),
            ),
            (
                Box::new(PreviousCommand),
                on(|p, cx| marks::step(p, true, cx)),
            ),
            (Box::new(NextCommand), on(|p, cx| marks::step(p, false, cx))),
            (Box::new(CommentForClaude), on(comment::open)),
            (
                Box::new(SaveLastCommand),
                on(|p, cx| save::open_from_mark(p, None, cx)),
            ),
            (Box::new(RunRestored), on(marks::run_restored)),
            (
                Box::new(ShowEnded),
                Rc::new(move |_, cx| {
                    told_page.update(cx, |p, cx| {
                        if let Some(id) = p.store.read(cx).told {
                            p.open_terminal(id, cx);
                        }
                    })
                }),
            ),
            (
                Box::new(ShowAgents),
                Rc::new(move |_, cx| agents_frame.show_tool(Some(sdk::agents::view::WINDOW), cx)),
            ),
            (
                Box::new(EditCommands),
                Rc::new(move |_, cx| settings_frame.open_settings(settings::SECTION, cx)),
            ),
        ];
        let input =
            |id: &'static str,
             open: fn(&Page) -> bool,
             key: fn(&mut Page, &KeyDownEvent, &mut Window, &mut Context<Page>) -> Typed,
             left: fn(&mut Page, &mut Context<Page>),
             cx: &mut App| {
                let (k, l) = (view.clone(), view.clone());
                Input {
                    id,
                    open: kept_open(&view, open, cx),
                    key: Rc::new(move |e, window, cx| k.update(cx, |p, cx| key(p, e, window, cx))),
                    left: Rc::new(move |cx| l.update(cx, left)),
                    selected: Rc::new(|_| None),
                    caret: Rc::new(|_| true),
                }
            };
        let mut screen = input(
            page::INPUT,
            |p| p.shown.is_some(),
            Page::key,
            Page::left,
            cx,
        );
        let picked = view.clone();
        screen.selected = Rc::new(move |cx| picked.read(cx).selected(cx));
        let settings_input = {
            let (k, l) = (settings_view.clone(), settings_view.clone());
            Input {
                id: settings::INPUT,
                open: kept_open(&settings_view, |s| s.editing.is_some(), cx),
                key: Rc::new(move |e, _, cx| k.update(cx, |s, cx| s.key(e, cx))),
                left: Rc::new(move |cx| l.update(cx, |_, cx| cx.notify())),
                selected: Rc::new(|_| None),
                caret: Rc::new(|_| true),
            }
        };
        let notify = |_: &mut Page, cx: &mut Context<Page>| cx.notify();
        let inputs = vec![
            screen,
            input(
                find::INPUT,
                |p| p.find.is_some(),
                Page::find_key,
                notify,
                cx,
            ),
            input(
                save::INPUT,
                |p| p.save.is_some(),
                Page::save_key,
                notify,
                cx,
            ),
            input(
                comment::INPUT,
                |p| p.comment.is_some(),
                Page::comment_key,
                notify,
                cx,
            ),
            input(
                bar::NAME_INPUT,
                |p| p.naming.is_some(),
                Page::name_key,
                notify,
                cx,
            ),
            input(
                list::INPUT,
                |p| p.list.keys,
                Page::list_key,
                |p, cx| {
                    p.list.keys = false;
                    cx.notify()
                },
                cx,
            ),
            settings_input,
        ];
        let closing_page = view.clone();
        let mark_store = store.clone();
        let (path_view, row_store, side_view, shows, bar_view, here_view) = (
            view.clone(),
            store.clone(),
            view.clone(),
            view.clone(),
            view.clone(),
            view.clone(),
        );
        let snapshot = snapshot(frame.clone(), view.clone());
        Parts {
            actions,
            inputs,
            every_key: vec![page::INPUT],
            closing: Some(Rc::new(
                move |route: &Route, cx: &mut App| match store::id_of(route) {
                    Some(id) => closing_page.update(cx, |p, cx| p.may_close(id, cx)),
                    None => true,
                },
            )),
            row_mark: Some(Rc::new(move |route: &Route, cx: &App| {
                row_mark(&mark_store, route, cx)
            })),
            settings: vec![Rows::new(settings::SECTION, 0, settings_view.clone())],
            snapshots: vec![("terminal:", snapshot)],
            searches: vec![commands::search(view.downgrade())],
            pages: Some(Pages {
                space: SPACE,
                kinds: &[store::KIND],
                parent: |_| None,
                item: |route| Some(route.clone()),
                path: Rc::new(move |route, _, cx| bar::path(&path_view, route, cx)),
                screen: |_| Screen::Own,
                row: Rc::new(move |item: &Route, _: &Route, cx: &App| {
                    // A page's row: its name, what its one terminal runs or the names of its tabs (Design round 82,
                    // A4).
                    let page = store::id_of(item)?;
                    let s = row_store.read(cx);
                    let tabs: Vec<&store::Terminal> = s.tabs(page).collect();
                    let name = s.page_name(page)?;
                    let (tip, news) = match tabs.as_slice() {
                        [] => (String::new(), false),
                        [t] => {
                            let tip = match t.running() {
                                Some(m) => format!(
                                    "{} · since {}",
                                    t.what(),
                                    m.started.map(page::clock).unwrap_or_default()
                                ),
                                None => t.what(),
                            };
                            (tip, t.news)
                        }
                        more => (
                            more.iter()
                                .map(|t| t.name.as_str())
                                .collect::<Vec<_>>()
                                .join(" · "),
                            more.iter().any(|t| t.news),
                        ),
                    };
                    Some(ItemRow {
                        icon: icons::icon("terminal")
                            .size(px(14.))
                            .text_color(theme::muted())
                            .into_any_element(),
                        label: name,
                        mono: false,
                        tip,
                        news,
                    })
                }),
                called: |route| {
                    if route.is_some() {
                        "this terminal"
                    } else {
                        "Terminal"
                    }
                },
                link: Rc::new(|_, _, _, _| Err("A terminal has no link".into())),
                view: view.clone().into(),
                side: Some(Rc::new(
                    move |route: Option<&Route>, width: f32, cx: &mut App| {
                        route?;
                        list::side(&side_view, width, cx)
                    },
                )),
                show: Rc::new(move |route: Option<&Route>, fresh: bool, cx: &mut App| {
                    shows.update(cx, |p, cx| p.show(route, fresh, cx))
                }),
                keys: None,
                here: Some(Rc::new(move |route: Option<&Route>, cx: &App| {
                    let _ = here_view.read(cx);
                    match route {
                        Some(_) => vec![
                            "terminal.find",
                            "terminal.run-again",
                            "terminal.comment",
                            "terminal.save",
                            "terminal.new",
                        ],
                        None => vec!["terminal.new"],
                    }
                })),
                bar: Some(Rc::new(move |route: Option<&Route>, cx: &mut App| {
                    bar::bar(&bar_view, route, cx)
                })),
            }),
            ..Default::default()
        }
    });
}

/// A terminal's row in the menu beyond its name (round 34, G1, X3): the orange dot of a program asking for you, the
/// glyph of a long command that ended while it was not on screen.
fn row_mark(store: &Entity<store::Store>, route: &Route, cx: &App) -> Option<RowMark> {
    let page = store::id_of(route)?;
    let s = store.read(cx);
    // A page's row tells of its tabs': the first that asks for you, the first that ended while away.
    let call = s.tabs(page).find_map(|t| t.call.as_ref().map(|c| (t, c)));
    let call = call.map(|(t, (words, at))| bar::asks(t, words, *at));
    let end = s.tabs(page).find_map(|t| t.away.as_ref()).map(|e| {
        let (title, line) = notify::words(e);
        if e.failed() {
            ("circle-x", theme::removed(), title, line)
        } else {
            ("circle-check", theme::added(), title, line)
        }
    });
    // A page of several terminals says how many at its row's end (Design round 82, A4b).
    let count = Some(s.tabs(page).count()).filter(|n| *n > 1);
    (call.is_some() || end.is_some() || count.is_some()).then_some(RowMark { call, end, count })
}

/// `terminal:` the space; `terminal:new=<command>` a terminal running it; then, `&` after it, `find=<text>`, `list`,
/// `save`, `comment`, `close` (the page), `closetab` (the terminal on screen), `tab=<command>` — each a moment of the design, once the shell has drawn its prompt.
/// A command may name its terminal, `tests~<command>`, and hold several lines, `;` between them. More: `show=<n>` the
/// page's nth tab in front, `edit=<name>` a command in Edit command, `naming=<typed>` the tab on screen in its name's
/// field,
/// `saved=<name>` the last command saved as `name`, `sent=<words>` a comment sent, under the last line before the
/// prompt.
/// A snapshot's command, `+` its spaces and `;` between its lines, and the name before a `~` when it has one.
fn named(cmd: &str) -> (Option<String>, Option<String>) {
    let (name, cmd) = match cmd.split_once('~') {
        Some((name, cmd)) => (Some(name.replace('+', " ")), cmd),
        None => (None, cmd),
    };
    let cmd = (!cmd.is_empty()).then(|| cmd.replace('+', " ").replace(';', "\r"));
    (name, cmd)
}

fn snapshot(frame: Rc<dyn artoo_plugin_sdk::shell::Frame>, view: Entity<Page>) -> Snap {
    Rc::new(move |arg: &str, cx: &mut App| {
        frame.go_space(SPACE, cx);
        let mut parts = arg.split('&').map(str::to_owned).collect::<Vec<_>>();
        if let Some(first) = parts.first().cloned()
            && let Some(cmd) = first.strip_prefix("new=")
        {
            let (name, cmd) = named(cmd);
            view.update(cx, |p, cx| p.open_new(None, cmd, name, cx));
            parts.remove(0);
        }
        if parts.is_empty() {
            return;
        }
        let view = view.clone();
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(2500))
                .await;
            view.update(cx, |p, cx| {
                for part in &parts {
                    // Another tab in the page, running what it says (Design round 82, A1).
                    if let Some(cmd) = part.strip_prefix("tab=") {
                        let (name, cmd) = named(cmd);
                        p.open_new(None, cmd, name, cx);
                    }
                }
            });
            // What needs the tabs open and their commands done: a while later.
            cx.background_executor()
                .timer(std::time::Duration::from_millis(2500))
                .await;
            view.update(cx, |p, cx| {
                for part in &parts {
                    match part.split_once('=').unwrap_or((part.as_str(), "")) {
                        ("find", q) => {
                            p.open_find(cx);
                            if let Some(f) = &mut p.find {
                                f.query = q.replace('+', " ");
                                f.area = artoo_plugin_sdk::kit::input::Area::new(f.query.clone());
                            }
                            p.refind(cx);
                        }
                        ("list", _) => p.show_list(cx),
                        ("save", _) => save::open_from_mark(p, None, cx),
                        ("comment", _) => comment::open(p, cx),
                        // The terminal on screen alone (177).
                        ("closetab", _) => {
                            if let Some(id) = p.shown {
                                p.may_close_tab(id, cx);
                            }
                        }
                        ("close", _) => {
                            if let Some(page) = p.shown.and_then(|id| p.store.read(cx).page_of(id))
                            {
                                p.may_close(page, cx);
                            }
                        }
                        ("show", n) => {
                            let n: usize = n.parse().unwrap_or(1);
                            let page = p.shown.and_then(|id| p.store.read(cx).page_of(id));
                            let id = page.and_then(|page| {
                                p.store
                                    .read(cx)
                                    .tabs(page)
                                    .nth(n.saturating_sub(1))
                                    .map(|t| t.id)
                            });
                            if let Some(id) = id {
                                p.show_tab(id, cx);
                            }
                        }
                        ("edit", name) => {
                            let name = name.replace('+', " ");
                            let c = commands::of(&p.root).into_iter().find(|c| c.name == name);
                            if let Some(c) = c {
                                save::open_edit(p, &c, cx);
                            }
                        }
                        ("naming", typed) => {
                            if let Some(id) = p.shown {
                                p.start_naming(id, cx);
                            }
                            if let Some(n) = &mut p.naming
                                && !typed.is_empty()
                            {
                                n.text = typed.replace('+', " ");
                                n.area = artoo_plugin_sdk::kit::input::Area::new(n.text.clone());
                            }
                        }
                        ("saved", name) => {
                            save::open_from_mark(p, None, cx);
                            if let Some(f) = &mut p.save {
                                f.name = name.replace('+', " ");
                            }
                            p.save_now(cx);
                        }
                        ("sent", words) => {
                            let line = p.engine(cx).map(|e| e.term.lock().grid().cursor.point.line);
                            if let Some(line) = line {
                                p.show_sent(
                                    alacritty_terminal::index::Line(line.0 - 3),
                                    &words.replace('+', " "),
                                    cx,
                                );
                            }
                        }
                        _ => {}
                    }
                }
            });
        })
        .detach();
    })
}
