//! The list (Design round 42, L1–L4; round 43): the terminal's page has one list, its side panel, shown and hidden
//! by ⌘J, the app's side panel key. Find a terminal… in `▾` shows it and gives it the keys; ↑ ↓ move, ↵ opens, esc gives the
//! keys back to the terminal. From eight terminals a filter; a caption per folder when there are several; the order
//! they were opened in kept.

use crate::page::{Page, ago, home_relative};
use crate::store::Terminal;
use artoo_plugin_sdk::gpui::{
    AnyElement, App, Context, Entity, FontWeight, KeyDownEvent, MouseButton, Pixels, Point, Window,
    div, prelude::*,
};
use artoo_plugin_sdk::kit::hover::Hover;
use artoo_plugin_sdk::kit::input::{self, Area, Edit};
use artoo_plugin_sdk::kit::{icons, px, theme};
use artoo_plugin_sdk::shell::{MenuItem, Typed, input_box};
use std::path::PathBuf;
use std::time::SystemTime;

/// The list's keys, and its filter.
pub const INPUT: &str = "terminal.list";

/// From how many terminals the list has a filter.
const FILTER_FROM: usize = 8;

#[derive(Default)]
pub struct List {
    /// The row the keys are on.
    pub pick: Option<u32>,
    pub filter: String,
    pub area: Area,
    /// The list has the keys.
    pub keys: bool,
}

/// What a row says at its end: a glyph and its colour, and since when.
fn state_of(
    t: &Terminal,
    now: SystemTime,
) -> (Option<(&'static str, artoo_plugin_sdk::gpui::Rgba)>, String) {
    if t.call.is_some() {
        let since = t
            .call
            .as_ref()
            .map(|(_, at)| ago(*at, now))
            .unwrap_or_default();
        return (Some((crate::glyphs::CIRCLE_HELP, theme::warning())), since);
    }
    if let Some(m) = t.running() {
        return (
            Some(("loader", theme::warning())),
            m.started.map(|s| ago(s, now)).unwrap_or_default(),
        );
    }
    match &t.last {
        Some(e) if e.failed() => (Some(("circle-x", theme::removed())), ago(e.ended, now)),
        Some(e) => (None, ago(e.ended, now)),
        None => (None, ago(t.opened, now)),
    }
}

impl Page {
    /// The project's terminals as the list shows them: the filter's, in the order they were opened.
    pub fn listed(&self, cx: &App) -> Vec<u32> {
        let q = self.list.filter.trim().to_lowercase();
        self.store
            .read(cx)
            .of(&self.root)
            .filter(|t| {
                q.is_empty()
                    || t.name.to_lowercase().contains(&q)
                    || t.what().to_lowercase().contains(&q)
            })
            .map(|t| t.id)
            .collect()
    }

    /// `▾` at the tabs' end, or `+N` past the tabs that fit (Design round 82, C1 and C2): the project's terminals as a
    /// menu, each with what it runs under its name, how long since it last did something, and what it asks of you;
    /// the one on screen ticked; Find a terminal… the list.
    pub fn all_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        /// A menu's title lives as long as the app: each project's name kept once.
        fn interned(name: String) -> &'static str {
            use std::collections::HashSet;
            use std::sync::Mutex;
            static NAMES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
            let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
            let set = names.get_or_insert_with(HashSet::new);
            match set.get(name.as_str()) {
                Some(n) => n,
                None => {
                    let n: &'static str = Box::leak(name.into_boxed_str());
                    set.insert(n);
                    n
                }
            }
        }
        let s = self.store.read(cx);
        let now = crate::clock::now();
        let weak = cx.weak_entity();
        // Under the folder each is in: the project's, or a worktree's beside it (The Design's 184).
        let root = self.root.clone();
        let folder_of = |t: &crate::store::Terminal| -> String {
            let here = t.here();
            let name = |p: &std::path::Path| {
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            };
            if here.starts_with(&root) {
                return name(&root);
            }
            match root.parent() {
                Some(up) if here.starts_with(up) => (here.strip_prefix(up).ok())
                    .and_then(|r| r.components().next())
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .unwrap_or_else(|| name(&root)),
                _ => name(&root),
            }
        };
        let mut groups: Vec<(String, Vec<MenuItem>)> = Vec::new();
        for (folder, item) in (s.of(&self.root))
            .map(|t| (folder_of(t), t))
            .map(|(folder, t)| {
                let (id, weak) = (t.id, weak.clone());
                let when = (t.running().and_then(|m| m.started))
                    .or_else(|| t.last.as_ref().map(|e| e.ended))
                    .unwrap_or(t.opened);
                let item = MenuItem::new(t.name.clone(), move |_, cx| {
                    weak.update(cx, |p, cx| p.open_terminal(id, cx)).ok();
                })
                .icon("terminal")
                .under(t.what())
                .quiet(ago(when, now));
                let item = match (&t.call, &t.last) {
                    (Some(_), _) => item.note("bell", "Asks for you"),
                    (None, Some(e)) if e.failed() => {
                        item.note("circle-x", format!("exit {}", e.exit.unwrap_or(1)))
                    }
                    _ => item,
                };
                (folder, item)
            })
        {
            match groups.iter_mut().find(|(f, _)| *f == folder) {
                Some((_, items)) => items.push(item),
                None => groups.push((folder, vec![item])),
            }
        }
        let list = weak.clone();
        let find = vec![
            MenuItem::new("Find a terminal…", move |_, cx| {
                list.update(cx, |p, cx| p.show_list(cx)).ok();
            })
            .icon("search"),
        ];
        // Find first, then each folder's terminals under its name (The Design's 183, 184).
        let mut titled = vec![(None, find)];
        titled.extend((groups.into_iter()).map(|(folder, items)| (Some(interned(folder)), items)));
        self.frame.titled_menu(at, titled, cx);
    }

    /// Find a terminal… (⌘J's list): the side panel shown, its keys on the terminal on screen.
    pub fn show_list(&mut self, cx: &mut Context<Self>) {
        if !self.frame.side_shown(cx) {
            self.frame.show_side(cx);
        }
        self.list.pick = self.shown;
        self.list.keys = true;
        self.focused = false;
        self.frame.take_keyboard(INPUT, cx);
        cx.notify();
    }

    /// A key while the list has the keys.
    pub fn list_key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) -> Typed {
        let k = &e.keystroke;
        let ids = self.listed(cx);
        match k.key.as_str() {
            "up" | "down" => {
                let at = self
                    .list
                    .pick
                    .and_then(|p| ids.iter().position(|i| *i == p));
                let next = match (at, k.key.as_str()) {
                    (Some(i), "up") => i.saturating_sub(1),
                    (Some(i), _) => (i + 1).min(ids.len().saturating_sub(1)),
                    (None, _) => 0,
                };
                self.list.pick = ids.get(next).copied();
                cx.notify();
                return Typed::Kept;
            }
            "enter" => {
                if let Some(id) = self.list.pick {
                    self.list.keys = false;
                    self.open_terminal(id, cx);
                    self.take_keys(cx);
                }
                return Typed::Leave;
            }
            "escape" => {
                self.list.keys = false;
                self.take_keys(cx);
                return Typed::Leave;
            }
            _ => {}
        }
        if self.store.read(cx).of(&self.root).count() >= FILTER_FROM
            && matches!(
                input::edit(&mut self.list.filter, &mut self.list.area.edit, k, cx),
                Edit::Changed
            )
        {
            let ids = self.listed(cx);
            if !self.list.pick.is_some_and(|p| ids.contains(&p)) {
                self.list.pick = ids.first().copied();
            }
            cx.notify();
        }
        Typed::Kept
    }
}

/// The side panel, an island at the width the shell gives it as Code's tree is (the owner, 2026-12-03: it stood narrow
/// beside the terminal): `TERMINALS 3`, the filter from eight, a row each, captions per folder when there are several.
pub fn side(page: &Entity<Page>, width: f32, cx: &mut App) -> Option<AnyElement> {
    let p = page.read(cx);
    let s = p.store.read(cx);
    let all: Vec<&Terminal> = s.of(&p.root).collect();
    let shown = p.listed(cx);
    let count = all.len();
    let folders: Vec<PathBuf> = {
        let mut f: Vec<PathBuf> = Vec::new();
        for t in &all {
            if !f.contains(&t.folder) {
                f.push(t.folder.clone());
            }
        }
        f
    };
    let captions = folders.len() > 1;
    let now = crate::clock::now();
    let weak = page.downgrade();
    let mut rows: Vec<AnyElement> = Vec::new();
    let mut last_folder: Option<PathBuf> = None;
    let mut ordered: Vec<&Terminal> = shown.iter().filter_map(|id| s.get(*id)).collect();
    if captions {
        ordered.sort_by_key(|t| folders.iter().position(|f| *f == t.folder));
    }
    for t in ordered {
        if captions && last_folder.as_ref() != Some(&t.folder) {
            last_folder = Some(t.folder.clone());
            rows.push(
                div()
                    .px(px(10.))
                    .pt(px(10.))
                    .pb(px(4.))
                    .font_family(theme::code_font())
                    .text_size(px(11.))
                    .text_color(theme::faint())
                    .child(home_relative(&t.folder))
                    .into_any_element(),
            );
        }
        let on = p.shown == Some(t.id);
        let picked = p.list.keys && p.list.pick == Some(t.id);
        let (glyph, since) = state_of(t, now);
        let dot = if t.call.is_some() {
            Some(theme::needs_you())
        } else if t.news {
            Some(theme::info())
        } else {
            None
        };
        let id = t.id;
        let open = weak.clone();
        let tip = match t.running() {
            Some(m) => format!(
                "{} · since {}",
                t.what(),
                m.started.map(crate::page::clock).unwrap_or_default()
            ),
            None => t.what(),
        };
        rows.push(
            div()
                .id(("tm-list-row", id as usize))
                .mx(px(6.))
                .px(px(8.))
                .py(px(6.))
                .flex()
                .gap(px(8.))
                .rounded(px(6.))
                .cursor_pointer()
                // The keys on it: the kit's focused row, the hover's fill and the focus ring inside its edge (Design's
                // system, Focus); the one on screen keeps its own fill under the ring.
                .when(picked, artoo_plugin_sdk::kit::components::focused_row)
                .when(on, |s| s.bg(theme::selected()))
                .when(!on && !picked, |s| s.hover(|s| s.bg(theme::hover())))
                .child(
                    div().pt(px(2.)).child(
                        icons::icon("terminal")
                            .size(px(13.))
                            .text_color(theme::muted()),
                    ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme::text())
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .child(t.name.clone()),
                                )
                                .children(
                                    dot.map(|c| {
                                        div().flex_none().size(px(6.)).rounded_full().bg(c)
                                    }),
                                )
                                .child(div().flex_1())
                                .children(
                                    glyph.map(|(g, c)| icons::icon(g).size(px(13.)).text_color(c)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_family(theme::code_font())
                                        .text_size(px(12.))
                                        .text_color(theme::muted())
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .child(t.what()),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .text_size(px(11.))
                                        .text_color(theme::faint())
                                        .child(since),
                                ),
                        ),
                )
                .tip(tip)
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    open.update(cx, |p, cx| {
                        p.list.keys = false;
                        p.list.pick = Some(id);
                        p.open_terminal(id, cx);
                    })
                    .ok();
                })
                .into_any_element(),
        );
    }
    let filter = (count >= FILTER_FROM).then(|| {
        let field = p.list.area.field_of(
            &p.list.filter,
            p.list.keys,
            "Filter terminals",
            false,
            |p: &mut Page| Some(&mut p.list.area),
            weak.clone(),
        );
        // The kit's field, 28 as a bar's: its edge the accent while it has the keyboard.
        artoo_plugin_sdk::kit::components::field_frame("tm-list-filter", p.list.keys, 28.)
            .mx(px(8.))
            .mb(px(6.))
            .child(
                icons::icon("search")
                    .size(px(12.))
                    .text_color(theme::faint()),
            )
            .child(div().flex_1().text_size(px(12.)).child(field))
    });
    let frame = p.frame.clone();
    let keys_to = weak.clone();
    Some(
        input_box(
            artoo_plugin_sdk::kit::island()
                .id("tm-list")
                .w(px(width))
                .flex_none()
                .min_w_0()
                .h_full()
                .min_h_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(36.))
                        .px(px(14.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::muted())
                        .child("TERMINALS")
                        .child(
                            div()
                                .font_weight(FontWeight::NORMAL)
                                .text_color(theme::faint())
                                .child(count.to_string()),
                        ),
                )
                .children(filter)
                .child(
                    div()
                        .id("tm-list-rows")
                        .flex_1()
                        .overflow_y_scroll()
                        .pb(px(8.))
                        .children(rows),
                )
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    keys_to
                        .update(cx, |p, cx| {
                            p.list.keys = true;
                            p.focused = false;
                            if p.list.pick.is_none() {
                                p.list.pick = p.shown;
                            }
                            cx.notify();
                        })
                        .ok();
                }),
            INPUT,
            &frame,
        )
        .into_any_element(),
    )
}
