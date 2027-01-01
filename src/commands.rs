//! Your commands (Design round 34, S1, S2a, S2b; round 42): a name and what it runs, kept per project on this
//! computer, never in the repository; and the repository's own — its Makefile's targets, package.json's scripts,
//! justfile's recipes — read as they are. New terminal ▾ lists them under where a terminal opens: one opens a terminal
//! named after it, ⌥ types it into the one on screen. Each is in ⌘K's All too, found by its name or what it runs.

use crate::page::{Page, home_relative};
use crate::store::data_dir;
use artoo_plugin_sdk::gpui::{App, Context, Pixels, Point, WeakEntity, Window};
use artoo_plugin_sdk::serde_json::{self, Value, json};
use artoo_plugin_sdk::shell::MenuItem;
use artoo_plugin_sdk::shell::search::{AllOf, Find, Opens, Search};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// A command you keep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub name: String,
    pub runs: String,
    /// Where it opens: a worktree's folder; none, the project's.
    pub opens_in: Option<PathBuf>,
}

fn file() -> Option<PathBuf> {
    Some(data_dir()?.join("commands.json"))
}

fn read_all() -> Value {
    file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| json!({}))
}

/// A project's key in the file: its path as components join it, a trailing `/` or not.
fn key_of(root: &Path) -> String {
    root.components().collect::<PathBuf>().display().to_string()
}

/// Project `root`'s commands, in the order you kept them.
pub fn of(root: &Path) -> Vec<Command> {
    let all = read_all();
    let key = key_of(root);
    (all[key.as_str()].as_array().cloned().unwrap_or_default())
        .iter()
        .filter_map(|c| {
            Some(Command {
                name: c["name"].as_str()?.to_owned(),
                runs: c["runs"].as_str()?.to_owned(),
                opens_in: c["opens_in"].as_str().map(PathBuf::from),
            })
        })
        .collect()
}

/// Project `root`'s commands kept as `list`.
pub fn keep(root: &Path, list: &[Command]) {
    let mut all = read_all();
    let key = key_of(root);
    all[key.as_str()] = Value::Array(
        list.iter()
            .map(|c| json!({ "name": c.name, "runs": c.runs, "opens_in": c.opens_in }))
            .collect(),
    );
    if let Some(f) = file() {
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(f, serde_json::to_string_pretty(&all).unwrap_or_default());
    }
}

/// The projects that keep commands.
pub fn projects() -> Vec<PathBuf> {
    match read_all() {
        Value::Object(map) => map
            .iter()
            .filter(|(_, v)| v.as_array().is_some_and(|a| !a.is_empty()))
            .map(|(k, _)| PathBuf::from(k))
            .collect(),
        _ => Vec::new(),
    }
}

/// `c` kept for `root`: one of the same name replaced.
pub fn save(root: &Path, c: Command) {
    let mut list = of(root);
    match list.iter_mut().find(|k| k.name == c.name) {
        Some(k) => *k = c,
        None => list.push(c),
    }
    keep(root, &list);
}

/// Command `old` of `root` replaced by `c` in its place (Edit command, The Design's 205); `c` added when there is
/// no `old`.
pub fn replace(root: &Path, old: &str, c: Command) {
    let mut list = of(root);
    list.retain(|k| k.name == old || k.name != c.name);
    match list.iter_mut().find(|k| k.name == old) {
        Some(k) => *k = c,
        None => list.push(c),
    }
    keep(root, &list);
}

/// Command `name` of `root` gone (Delete, The Design's 206).
pub fn remove(root: &Path, name: &str) {
    let mut list = of(root);
    list.retain(|k| k.name != name);
    keep(root, &list);
}

/// A copy of command `name` right after it, `<name> copy` (Duplicate, The Design's 206).
pub fn duplicate(root: &Path, name: &str) {
    let mut list = of(root);
    let Some(at) = list.iter().position(|k| k.name == name) else {
        return;
    };
    let taken = |n: &str| list.iter().any(|k| k.name == n);
    let base = format!("{name} copy");
    let fresh = std::iter::once(base.clone())
        .chain((2..).map(|n| format!("{base} {n}")))
        .find(|n| !taken(n))
        .unwrap_or(base);
    let mut copy = list[at].clone();
    copy.name = fresh;
    list.insert(at + 1, copy);
    keep(root, &list);
}

/// The repository's own commands, by where they come from: `Makefile`, `package.json`, `justfile`.
pub fn repository(root: &Path) -> Vec<(&'static str, Vec<Command>)> {
    let mut out = Vec::new();
    let read = |name: &str| std::fs::read_to_string(root.join(name)).ok();
    if let Some(text) = read("Makefile")
        .or_else(|| read("makefile"))
        .or_else(|| read("GNUmakefile"))
    {
        let found = make_targets(&text);
        if !found.is_empty() {
            out.push((
                "From Makefile",
                found
                    .into_iter()
                    .map(|t| Command {
                        runs: format!("make {t}"),
                        name: t,
                        opens_in: None,
                    })
                    .collect(),
            ));
        }
    }
    if let Some(text) = read("package.json") {
        let runner = if root.join("pnpm-lock.yaml").exists() {
            "pnpm"
        } else if root.join("yarn.lock").exists() {
            "yarn"
        } else if root.join("bun.lockb").exists() || root.join("bun.lock").exists() {
            "bun run"
        } else {
            "npm run"
        };
        let found = package_scripts(&text);
        if !found.is_empty() {
            out.push((
                "From package.json",
                found
                    .into_iter()
                    .map(|s| Command {
                        runs: format!("{runner} {s}"),
                        name: s,
                        opens_in: None,
                    })
                    .collect(),
            ));
        }
    }
    if let Some(text) = read("justfile")
        .or_else(|| read("Justfile"))
        .or_else(|| read(".justfile"))
    {
        let found = just_recipes(&text);
        if !found.is_empty() {
            out.push((
                "From justfile",
                found
                    .into_iter()
                    .map(|r| Command {
                        runs: format!("just {r}"),
                        name: r,
                        opens_in: None,
                    })
                    .collect(),
            ));
        }
    }
    out
}

/// A Makefile's targets, as written: not the special ones, not a pattern, not a variable.
pub fn make_targets(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.starts_with(['\t', ' ', '#', '.']) {
            continue;
        }
        let Some((head, rest)) = line.split_once(':') else {
            continue;
        };
        // `:=` and `::=` are assignments.
        if rest.starts_with('=') || head.contains('=') || head.contains('%') || head.contains('$') {
            continue;
        }
        for t in head.split_whitespace() {
            if t.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c))
                && !out.iter().any(|o| o == t)
            {
                out.push(t.to_owned());
            }
        }
    }
    out
}

/// package.json's scripts, in their order.
pub fn package_scripts(text: &str) -> Vec<String> {
    // serde_json keeps an object's keys sorted; their order in the file is read from the text.
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    let Some(scripts) = v["scripts"].as_object() else {
        return Vec::new();
    };
    let mut keys: Vec<(usize, String)> = scripts
        .keys()
        .map(|k| {
            (
                text.find(&format!("\"{k}\"")).unwrap_or(usize::MAX),
                k.clone(),
            )
        })
        .collect();
    keys.sort();
    keys.into_iter().map(|(_, k)| k).collect()
}

/// A justfile's recipes: not the private ones (`_name`), not settings, aliases or assignments.
pub fn just_recipes(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with([' ', '\t', '#', '[', '@']) && !line.starts_with('@') {
            continue;
        }
        let line = line.trim_start_matches('@');
        let Some((head, rest)) = line.split_once(':') else {
            continue;
        };
        // `name := value` is an assignment; `build target='x':` a recipe whose parameter has a default.
        if rest.starts_with('=') {
            continue;
        }
        let name = head.split_whitespace().next().unwrap_or_default();
        if name.is_empty()
            || name.starts_with('_')
            || matches!(name, "set" | "alias" | "export" | "import" | "mod")
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            continue;
        }
        out.push(name.to_owned());
    }
    out
}

/// The project's folder and each worktree of it, with its branch.
pub fn folders(root: &Path) -> Vec<(PathBuf, Option<String>)> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["worktree", "list", "--porcelain"])
        .output();
    let mut list: Vec<(PathBuf, Option<String>)> = Vec::new();
    if let Ok(out) = out {
        let text = String::from_utf8_lossy(&out.stdout);
        let mut path: Option<PathBuf> = None;
        for line in text.lines().chain(std::iter::once("")) {
            if let Some(p) = line.strip_prefix("worktree ") {
                path = Some(PathBuf::from(p));
            } else if let Some(b) = line.strip_prefix("branch ") {
                if let Some(p) = path.take() {
                    list.push((p, Some(b.trim_start_matches("refs/heads/").to_owned())));
                }
            } else if line.is_empty()
                && let Some(p) = path.take()
            {
                list.push((p, None));
            }
        }
    }
    if !list.iter().any(|(p, _)| p == root) {
        list.insert(0, (root.to_owned(), None));
    }
    // The project's own folder first.
    list.sort_by_key(|(p, _)| p != root);
    list
}

impl Page {
    /// New terminal ▾ (round 34, S1): where it opens — the project's folder, ⌘T straight there, each worktree —, then
    /// what it runs — your shell, your commands, the repository's —, and Edit commands…
    pub fn new_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let weak = cx.weak_entity();
        let shell = self.store.read(cx).user.shell_name();
        let opens: Vec<MenuItem> = folders(&root)
            .into_iter()
            .map(|(path, branch)| {
                let main = path == root;
                let weak = weak.clone();
                let folder = path.clone();
                let mut item = MenuItem::new(home_relative(&path), move |_, cx| {
                    weak.update(cx, |p, cx| p.open_new(Some(folder.clone()), None, None, cx))
                        .ok();
                })
                .icon(if main { "folder" } else { "git-compare" })
                .checked(main);
                if main {
                    item = item.key(crate::own("⌘T", "⇧⌘T"));
                }
                if let Some(b) = branch.filter(|_| !main) {
                    item = item.quiet(b);
                }
                item
            })
            .collect();
        // Each command's own menu beside its row (The Design's 206): Run in the terminal on screen or a new one;
        // yours also Edit…, Duplicate and Delete.
        let own_menu = |c: &Command, own: bool| {
            let act = |f: fn(&mut Page, &Command, &mut Context<Page>)| {
                let (weak, c) = (weak.clone(), c.clone());
                move |_: &mut Window, cx: &mut App| {
                    weak.update(cx, |p, cx| f(p, &c, cx)).ok();
                }
            };
            let mut groups = vec![vec![
                MenuItem::new("Run", act(|p, c, cx| p.run_here(c, cx))).icon("play"),
                MenuItem::new(
                    "Run in a new terminal",
                    act(|p, c, cx| p.run_command(c, false, cx)),
                )
                .icon("plus"),
            ]];
            if own {
                groups.push(vec![
                    MenuItem::new("Edit…", act(crate::save::open_edit)).icon("pencil"),
                    MenuItem::new(
                        "Duplicate",
                        act(|p, c, cx| {
                            duplicate(&p.root, &c.name);
                            cx.notify();
                        }),
                    )
                    .icon("copy"),
                ]);
                // The trash makes it the danger's, red (The Design's 206).
                groups.push(vec![
                    MenuItem::new(
                        "Delete",
                        act(|p, c, cx| {
                            remove(&p.root, &c.name);
                            cx.notify();
                        }),
                    )
                    .icon("trash"),
                ]);
            }
            groups
        };
        let run_item = |c: Command, icon: &'static str, own: bool| {
            let weak = weak.clone();
            let quiet = c.runs.clone();
            let subs = own_menu(&c, own);
            MenuItem::new(c.name.clone(), move |window: &mut Window, cx: &mut App| {
                let alt = window.modifiers().alt;
                let c = c.clone();
                weak.update(cx, |p, cx| p.run_command(&c, alt, cx)).ok();
            })
            .icon(icon)
            .quiet(quiet)
            .subs(subs)
        };
        let mut runs: Vec<MenuItem> = vec![{
            let weak = weak.clone();
            MenuItem::new("Your shell", move |_, cx| {
                weak.update(cx, |p, cx| p.open_new(None, None, None, cx))
                    .ok();
            })
            .icon("terminal")
            .quiet(shell)
        }];
        runs.extend(of(&root).into_iter().map(|c| run_item(c, "terminal", true)));
        let mut groups: Vec<(Option<&'static str>, Vec<MenuItem>)> =
            vec![(Some("Opens in"), opens), (Some("Runs"), runs)];
        for (from, list) in repository(&root) {
            groups.push((
                Some(from),
                list.into_iter()
                    .map(|c| run_item(c, crate::glyphs::WRENCH, false))
                    .collect(),
            ));
        }
        let frame = self.frame.clone();
        groups.push((
            None,
            vec![
                MenuItem::new("Edit commands…", move |_, cx| {
                    frame.open_settings(crate::settings::SECTION, cx)
                })
                .icon("pencil"),
            ],
        ));
        self.frame.titled_menu(at, groups, cx);
    }

    /// Run: command `c` run in the terminal on screen when it is at its prompt, else in a new one (The Design's 206).
    pub fn run_here(&mut self, c: &Command, cx: &mut Context<Self>) {
        let Some(id) = self
            .terminal(cx)
            .filter(|t| t.busy().is_none())
            .map(|t| t.id)
        else {
            return self.run_command(c, false, cx);
        };
        let line = c.runs.clone();
        self.store.update(cx, |s, cx| s.type_line(id, &line, cx));
        self.take_keys(cx);
    }

    /// Command `c`: a new terminal named after it, in its folder; with ⌥, typed into the one on screen, not run.
    pub fn run_command(&mut self, c: &Command, here: bool, cx: &mut Context<Self>) {
        if here && let Some(t) = self.terminal(cx) {
            if let Some(e) = &t.engine {
                e.write(c.runs.as_bytes());
            }
            self.take_keys(cx);
            return;
        }
        let folder = c.opens_in.clone().filter(|f| f.is_dir());
        self.open_new(folder, Some(c.runs.clone()), Some(c.name.clone()), cx);
    }
}

/// ⌘K's All finds the project's commands by their words: no tab of their own (S1, "each in ⌘K"); one picked opens a
/// terminal named after it, as New terminal ▾ does.
pub fn search(page: WeakEntity<Page>) -> Search {
    Search {
        id: "terminal.commands",
        label: "",
        placeholder: "",
        go: "",
        order: 85,
        all: AllOf {
            few: 4,
            order: 85,
            prefix: None,
            alone: false,
        },
        find: Rc::new(move |ask, cx: &App| {
            let Some(p) = page.upgrade() else {
                return Vec::new();
            };
            let root = p.read(cx).root.clone();
            if root.as_os_str().is_empty() {
                return Vec::new();
            }
            let words: Vec<String> = ask.text.split_whitespace().map(str::to_lowercase).collect();
            of(&root)
                .into_iter()
                .filter(|c| {
                    let (name, runs) = (c.name.to_lowercase(), c.runs.to_lowercase());
                    words.iter().all(|w| name.contains(w) || runs.contains(w))
                })
                .map(|c| {
                    let page = page.clone();
                    let (label, detail) = (c.name.clone(), c.runs.clone());
                    Find::new(
                        "Your commands",
                        label,
                        detail,
                        Opens::Run(Rc::new(move |cx| {
                            page.update(cx, |p, cx| p.run_command(&c, false, cx)).ok();
                        })),
                    )
                    .glyph("terminal")
                    .verb("run")
                })
                .collect()
        }),
        opened: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_makefiles_targets_are_its_own() {
        let text = ".PHONY: db-up\nCC := gcc\ndb-up:\n\tdocker compose up\nseed: db-up\n%.o: %.c\nclean:\n";
        assert_eq!(make_targets(text), ["db-up", "seed", "clean"]);
    }

    #[test]
    fn scripts_keep_the_files_order() {
        let text = r#"{ "scripts": { "test": "vitest", "build": "vite build", "dev": "vite" } }"#;
        assert_eq!(package_scripts(text), ["test", "build", "dev"]);
    }

    #[test]
    fn a_justfiles_recipes_leave_out_the_private_and_the_settings() {
        let text = "set shell := [\"bash\"]\nalias b := build\nbuild target='x':\n  cargo build\n_hidden:\n  echo\n@test:\n  cargo test\n";
        assert_eq!(just_recipes(text), ["build", "test"]);
    }
}
