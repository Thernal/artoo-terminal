//! What agents do with the terminals through Artoo's tools (the owner, 2026-12-03: an agent does what you can — Otto
//! opens its terminals in Artoo): list them, open one in a project's tab and show it, a command typed in once it is at
//! its prompt; type a command into one waiting at its prompt; read its last lines. What runs is never typed into: a
//! busy terminal refuses. The shell still starts with none of Artoo's variables or tokens.

use crate::store::{self, Terminal};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use artoo_plugin_sdk::gpui::{App, Task};
use artoo_plugin_sdk::serde_json::{self, Value};
use artoo_plugin_sdk::tools::{self, Tool};
use std::path::PathBuf;
use std::rc::Rc;

/// The most lines `terminal.read` answers with.
const MOST_LINES: usize = 400;

fn args(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_default()
}

fn id_arg(v: &Value) -> Result<u32, String> {
    (v["id"].as_u64())
        .map(|n| n as u32)
        .ok_or_else(|| "id is missing: terminal_list gives each terminal's".into())
}

/// What a terminal is doing, in a few words.
fn state(t: &Terminal) -> String {
    if let Some(what) = t.busy() {
        return format!("runs {what}");
    }
    if t.engine.is_none() {
        return "not started".into();
    }
    match &t.last {
        Some(last) if last.failed() => format!(
            "at its prompt, `{}` ended with exit {}",
            last.command,
            last.exit.unwrap_or_default()
        ),
        Some(last) => format!("at its prompt, `{}` ended well", last.command),
        None => "at its prompt".into(),
    }
}

/// The last `n` lines up to the cursor, as plain text.
fn last_lines(t: &Terminal, n: usize) -> Option<String> {
    let engine = t.engine.as_ref()?;
    let term = engine.term.lock();
    let grid = term.grid();
    let cursor = grid.cursor.point.line;
    let top = Line(-(grid.history_size() as i32)).max(cursor - (n.max(1) as i32 - 1));
    let right = Column(grid.columns().saturating_sub(1));
    let text = term.bounds_to_string(Point::new(top, Column(0)), Point::new(cursor, right));
    Some(
        text.lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n")
            .trim_end()
            .to_owned(),
    )
}

pub fn add_tools(cx: &mut App) {
    let list = Tool {
        name: "terminal.list",
        description: "The terminals open in Artoo: each one's id, name, project, folder and what it is doing",
        input: r#"{"type":"object","properties":{"project":{"type":"string","description":"A repository's path: only its terminals; every project's when left out"}}}"#,
        call: Rc::new(|a: String, cx: &mut App| -> Task<Result<String, String>> {
            let project = args(&a)["project"].as_str().map(PathBuf::from);
            let store = store::get(cx);
            let s = store.read(cx);
            let lines: Vec<String> = (s.terminals.iter())
                .filter(|t| project.as_ref().is_none_or(|p| p.starts_with(&t.root)))
                .map(|t| {
                    format!(
                        "{} · {} · {} · in {} · {}",
                        t.id,
                        t.name,
                        t.root.display(),
                        t.here().display(),
                        state(t)
                    )
                })
                .collect();
            Task::ready(Ok(match lines.is_empty() {
                true => "No terminal is open".into(),
                false => lines.join("\n"),
            }))
        }),
    };
    let open = Tool {
        name: "terminal.open",
        description: "A new terminal in a project's Artoo tab, shown there: the developer's shell in the project's folder (or `folder`), `command` typed once it is at its prompt. Its id and name",
        input: r#"{"type":"object","properties":{"project":{"type":"string","description":"The repository's path; Artoo has a tab on it"},"command":{"type":"string","description":"One line typed once the shell is at its prompt: ./gradlew test"},"name":{"type":"string","description":"Its name in the menu; what it runs when left out"},"folder":{"type":"string","description":"Where the shell starts, in the project or relative to it; the project's folder when left out"}},"required":["project"]}"#,
        call: Rc::new(|a: String, cx: &mut App| -> Task<Result<String, String>> {
            let v = args(&a);
            let Some(project) = v["project"].as_str().map(PathBuf::from) else {
                return Task::ready(Err("project is missing".into()));
            };
            let command = v["command"].as_str().map(str::to_owned);
            if command.as_deref().is_some_and(|c| c.contains('\n')) {
                return Task::ready(Err("command is one line".into()));
            }
            let name = v["name"].as_str().map(str::to_owned);
            let store = store::get(cx);
            let Some((root, frame)) = store.read(cx).frame_for(&project) else {
                return Task::ready(Err(format!(
                    "Artoo has no tab on {}: open it there first",
                    project.display()
                )));
            };
            let folder = match v["folder"].as_str().map(PathBuf::from) {
                Some(f) if f.is_absolute() => f,
                Some(f) => root.join(f),
                None => project.clone(),
            };
            if !folder.is_dir() {
                return Task::ready(Err(format!("{} is no folder", folder.display())));
            }
            let id = store.update(cx, |s, cx| s.open(root, folder, command, name, None, cx));
            let route = store::route(id);
            cx.defer(move |cx| frame.open(route, cx));
            let name = store.read(cx).name(id).unwrap_or_default();
            Task::ready(Ok(format!("Opened terminal {id}, {name}")))
        }),
    };
    let run = Tool {
        name: "terminal.run",
        description: "A command typed into a terminal waiting at its prompt, as the developer would; refused while something runs in it",
        input: r#"{"type":"object","properties":{"id":{"type":"integer","description":"The terminal's id, from terminal_list"},"command":{"type":"string","description":"One line: git status"}},"required":["id","command"]}"#,
        call: Rc::new(|a: String, cx: &mut App| -> Task<Result<String, String>> {
            let v = args(&a);
            let id = match id_arg(&v) {
                Ok(id) => id,
                Err(why) => return Task::ready(Err(why)),
            };
            let Some(command) = v["command"].as_str().map(str::to_owned) else {
                return Task::ready(Err("command is missing".into()));
            };
            if command.contains('\n') {
                return Task::ready(Err("command is one line".into()));
            }
            let store = store::get(cx);
            let refused = match store.read(cx).get(id) {
                None => Some(format!("No terminal {id} is open")),
                Some(t) if t.engine.is_none() => Some(format!("Terminal {id} has not started")),
                Some(t) => t.busy().map(|what| {
                    format!("Terminal {id} runs {what}: a command goes in only at its prompt")
                }),
            };
            if let Some(why) = refused {
                return Task::ready(Err(why));
            }
            store.update(cx, |s, cx| s.type_line(id, &command, cx));
            Task::ready(Ok(format!("Typed into terminal {id}: {command}")))
        }),
    };
    let read = Tool {
        name: "terminal.read",
        description: "The last lines of a terminal, as its screen and scrollback show them, as plain text",
        input: r#"{"type":"object","properties":{"id":{"type":"integer","description":"The terminal's id, from terminal_list"},"lines":{"type":"integer","description":"How many, up to 400; 80 when left out"}},"required":["id"]}"#,
        call: Rc::new(|a: String, cx: &mut App| -> Task<Result<String, String>> {
            let v = args(&a);
            let id = match id_arg(&v) {
                Ok(id) => id,
                Err(why) => return Task::ready(Err(why)),
            };
            let n = (v["lines"].as_u64().unwrap_or(80) as usize).min(MOST_LINES);
            let store = store::get(cx);
            let s = store.read(cx);
            let Some(t) = s.get(id) else {
                return Task::ready(Err(format!("No terminal {id} is open")));
            };
            Task::ready(last_lines(t, n).ok_or_else(|| format!("Terminal {id} has not started")))
        }),
    };
    for tool in [list, open, run, read] {
        if let Err(why) = tools::add(cx, tool) {
            log::warn!("terminal: {why}");
        }
    }
}
