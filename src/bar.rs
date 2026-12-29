//! The page bar (Design round 42, L1–L2; round 43; round 82, A1 and A4): `Terminal › <page>`, the page's terminals as
//! its tabs, a dot each, `▾` all terminals and `+` New terminal at their end, then Find and `⋯` — New terminal ⌘T,
//! Rename…, Clear, Restart, Save last command…, Close. The same bar whether the list (⌘J) is shown or not.

use crate::page::Page;
use crate::store;
use artoo_plugin_sdk::core::route::Route;
use artoo_plugin_sdk::core::storage;
use artoo_plugin_sdk::gpui::{
    AnyElement, App, ClickEvent, Context, Entity, KeyDownEvent, SharedString, Window, div,
    prelude::*,
};
use artoo_plugin_sdk::kit::components::{self, Size};
use artoo_plugin_sdk::kit::hover::Hover;
use artoo_plugin_sdk::kit::input::{self, Area};
use artoo_plugin_sdk::kit::{controls, keys, px, theme};
use artoo_plugin_sdk::shell::bar::BarAction;
use artoo_plugin_sdk::shell::{BarParts, MenuItem, PagePath, PathUp, Typed};
use std::path::Path;

/// The input a tab's name types into.
pub const NAME_INPUT: &str = "terminal.name";

/// Tab `id`'s name in its field (The Design's 201): a double click on the tab, ↵ keeps it, esc leaves it.
pub struct Naming {
    pub id: u32,
    pub text: String,
    pub area: Area,
}

impl Page {
    /// Tab `id`'s name in its field, its caret at the end.
    pub fn start_naming(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(name) = self.store.read(cx).name(id) else {
            return;
        };
        self.naming = Some(Naming {
            id,
            area: Area::new(name.clone()),
            text: name,
        });
        self.frame.take_keyboard(NAME_INPUT, cx);
        self.focused = false;
        cx.notify();
    }

    /// A key in the tab's name.
    pub fn name_key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) -> Typed {
        let Some(n) = &mut self.naming else {
            return Typed::Leave;
        };
        match e.keystroke.key.as_str() {
            "escape" => {
                self.naming = None;
                self.take_keys(cx);
                Typed::Leave
            }
            "enter" => {
                if let Some(n) = self.naming.take() {
                    let name = n.text.trim().to_owned();
                    if !name.is_empty() {
                        self.store.update(cx, |s, cx| s.rename(n.id, name, cx));
                    }
                }
                self.take_keys(cx);
                Typed::Leave
            }
            _ => {
                input::edit(&mut n.text, &mut n.area.edit, &e.keystroke, cx);
                cx.notify();
                Typed::Kept
            }
        }
    }
}

/// What terminal `t`'s program asking for you says, in its tab's tooltip and its row's: `claude asks for you`, then
/// its words and when (The Design's 189).
pub fn asks(t: &store::Terminal, words: &str, at: std::time::SystemTime) -> (String, String) {
    let who = t
        .busy()
        .map(|b| store::command_name(&b))
        .unwrap_or_else(|| t.name.clone());
    let line = if words.is_empty() {
        crate::page::clock(at)
    } else {
        format!("{words} · {}", crate::page::clock(at))
    };
    (format!("{who} asks for you"), line)
}

/// A terminal's name in the menu and the bar: the one you gave it (Rename…), else its own.
pub fn name_of(root: &Path, route: &Route, own: &str) -> String {
    storage::load_names()
        .get(&storage::name_key(root, &route.text()))
        .cloned()
        .unwrap_or_else(|| own.to_owned())
}

/// `Terminal › login-state`: the page, by its branch.
pub fn path(page: &Entity<Page>, route: &Route, cx: &App) -> Option<PagePath> {
    let id = store::id_of(route)?;
    let p = page.read(cx);
    let s = p.store.read(cx);
    let own = s.page_name(id)?;
    Some(PagePath {
        lead: None,
        up: vec![PathUp::new("Terminal", None)],
        name: name_of(&p.root, route, &own),
        mono: false,
        hover: None,
        count: None,
        title: None,
    })
}

/// How many tabs the bar holds before the rest fold into `+N`, until the room is known.
const FITS: usize = 7;

/// The page bar's own on its right, from the page's edge: Find and ⋯ (28 each, 8 apart) and the bar's 12 inset.
const ACTIONS: f32 = 28. + 8. + 28. + 12.;

/// A tab's width as the kit draws it (`components::tab`: 8 in on each side, its edge, the small type), its dot and its
/// gap when it has one; the small type's letters taken at their average width.
fn tab_width(name: &str, dot: bool) -> f32 {
    18. + name.chars().count() as f32 * 6.7 + if dot { 11. } else { 0. }
}

thread_local! {
    /// The page's right edge, as last drawn (`Page::render`).
    pub static PAGE_RIGHT: std::cell::Cell<Option<artoo_plugin_sdk::gpui::Pixels>> =
        const { std::cell::Cell::new(None) };
    /// Where the tabs were drawn last: All terminals opens under their start (The Design's 183).
    static STRIP: std::cell::Cell<Option<artoo_plugin_sdk::gpui::Bounds<artoo_plugin_sdk::gpui::Pixels>>> =
        const { std::cell::Cell::new(None) };
}

/// All terminals' corner when the click was on the strip: under the button, its right edge near the button's, never
/// left of the tabs' start — under their start when they are few (The Design's 183), under `+N ▾` or `▾` when they
/// run long (184). Else where the click was.
fn under_tabs(
    at: artoo_plugin_sdk::gpui::Point<artoo_plugin_sdk::gpui::Pixels>,
) -> artoo_plugin_sdk::gpui::Point<artoo_plugin_sdk::gpui::Pixels> {
    // The menu's width, about: its rows' names and commands.
    const MENU: f32 = 300.;
    match STRIP.get() {
        Some(b) if at.y >= b.top() && at.y <= b.bottom() => {
            let x = (at.x + px(14.) - px(MENU)).max(b.left());
            artoo_plugin_sdk::gpui::point(x, b.bottom() + px(6.))
        }
        _ => at,
    }
}

/// The kit's icon button, a bar's: its glyph quiet, its states the kit's.
fn icon_button(
    id: &'static str,
    glyph: &'static str,
) -> artoo_plugin_sdk::gpui::Stateful<artoo_plugin_sdk::gpui::Div> {
    components::icon_button(id, glyph, Size::Bar)
}

/// The page's terminals as its tabs (Design round 82, A1): the one on screen lit, a dot on each that asks for you
/// (orange), failed (red) or has new output (blue); `▾` all terminals and `+` New terminal after them (A4b).
fn tabs(page: &Entity<Page>, route: &Route, cx: &App) -> Option<AnyElement> {
    let id = store::id_of(route)?;
    let p = page.read(cx);
    let s = p.store.read(cx);
    let front = s.front_of(id);
    let mut row = components::tabs()
        .flex_shrink(1.)
        .min_w_0()
        .relative()
        .child(
            artoo_plugin_sdk::gpui::canvas(|bounds, _, _| STRIP.set(Some(bounds)), |_, _, _, _| {})
                .absolute()
                .size_full(),
        );
    // The tabs that fit, the one on screen always among them; the rest a `+N` that opens all terminals (Design round
    // 82, C2). They run up to the page's own actions, `+N ▾` and `+` after them (the owner, 2026-12-21; The Design's
    // 184); until the bar's room is known, the first seven.
    let all: Vec<&store::Terminal> = s.tabs(id).collect();
    let dotted = |t: &store::Terminal| {
        t.call.is_some() || t.last.as_ref().is_some_and(|e| e.failed()) || t.news
    };
    let fits = match (STRIP.get(), PAGE_RIGHT.get()) {
        (Some(strip), Some(right)) => {
            let room = f32::from(right - strip.left()) - ACTIONS;
            let widths: Vec<f32> = (all.iter())
                .map(|t| tab_width(&t.name, dotted(t)) + 2.)
                .collect();
            // `▾ +` when all fit; `+N ▾ +` when some fold.
            let (whole, folded) = (2. + 28. + 2. + 28., 2. + 50. + 2. + 28.);
            if widths.iter().sum::<f32>() + whole <= room {
                all.len()
            } else {
                let mut used = folded;
                widths
                    .iter()
                    .take_while(|w| {
                        used += **w;
                        used <= room
                    })
                    .count()
                    .max(1)
            }
        }
        _ => FITS,
    };
    let mut shown: Vec<&store::Terminal> = all.iter().take(fits).copied().collect();
    if let Some(f) = all.iter().find(|t| Some(t.id) == front)
        && !shown.iter().any(|t| t.id == f.id)
    {
        shown.pop();
        shown.push(f);
    }
    let more = all.len().saturating_sub(shown.len());
    for t in shown {
        let on = front == Some(t.id);
        // The Design's dots: orange when a program asks for you, red when it failed, blue for news.
        let dot = if t.call.is_some() {
            Some(theme::needs_you())
        } else if t.last.as_ref().is_some_and(|e| e.failed()) {
            Some(theme::removed())
        } else if t.news {
            Some(theme::info())
        } else {
            None
        };
        let (open, tab) = (page.clone(), t.id);
        // Its name in a field while it is renamed (The Design's 201), the tab still its frame.
        let naming = p.naming.as_ref().filter(|n| n.id == t.id);
        let label: AnyElement = match naming {
            Some(n) => n
                .area
                .field_of(
                    &n.text,
                    true,
                    "A name",
                    false,
                    |p: &mut Page| p.naming.as_mut().map(|n| &mut n.area),
                    page.downgrade(),
                )
                .min_w(px(40.))
                .into_any_element(),
            None => t.name.clone().into_any_element(),
        };
        // The kit's tab, as the app's pages draw theirs.
        row = row.child(
            components::tab(SharedString::from(format!("tm-tab-{}", t.id)), on)
                .children(dot.map(|c| div().size(px(6.)).rounded_full().bg(c)))
                .child(label)
                .when(naming.is_some(), |d| {
                    d.border_1().border_color(theme::focus())
                })
                .when(naming.is_none(), |d| {
                    let (title, line) = match &t.call {
                        Some((words, at)) => asks(t, words, *at),
                        None => (t.name.clone(), t.what()),
                    };
                    d.tip_two(title, line)
                })
                // A double click names it (The Design's 201).
                .on_click(move |e: &ClickEvent, _, cx| {
                    let twice = e.click_count() == 2;
                    open.update(cx, |p, cx| {
                        p.show_tab(tab, cx);
                        if twice {
                            p.start_naming(tab, cx);
                        }
                    })
                }),
        );
    }
    let (list, rest) = (page.clone(), page.clone());
    let new_page = page.clone();
    // `+N ▾` when the rest fold, one button (The Design's 184); else `▾` alone.
    let all_button = if more > 0 {
        controls::bar_button("tm-more", "", "", false)
            .px(px(8.))
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme::muted())
                    .child(format!("+{more}")),
            )
            .child(
                artoo_plugin_sdk::kit::icons::icon("chevron-down")
                    .size(px(12.))
                    .text_color(theme::muted()),
            )
            .tip_two(format!("{more} more terminals"), "All terminals")
            .on_click(move |e, _, cx| {
                let at = under_tabs(e.position());
                rest.update(cx, |p, cx| p.all_menu(at, cx));
            })
    } else {
        icon_button("tm-all", "chevron-down")
            .tip("All terminals")
            .on_click(move |e, _, cx| {
                let at = under_tabs(e.position());
                list.update(cx, |p, cx| p.all_menu(at, cx));
            })
    };
    Some(
        row.child(all_button)
            .child(
                icon_button("tm-new", "plus")
                    .tip_two("New terminal", "⌘T  · where it opens, what it runs")
                    .on_click(move |e, _, cx| {
                        let at = e.position();
                        new_page.update(cx, |p, cx| p.new_menu(at, cx));
                    }),
            )
            .into_any_element(),
    )
}

pub fn bar(page: &Entity<Page>, route: Option<&Route>, cx: &mut App) -> Option<BarParts> {
    let on = |f: fn(&mut Page, &mut artoo_plugin_sdk::gpui::Context<Page>)| {
        let page = page.clone();
        move |_: &mut artoo_plugin_sdk::gpui::Window, cx: &mut App| page.update(cx, f)
    };
    if route.is_none() {
        // None yet: the space's own page, New terminal its one action (round 33, T1).
        let first = page.clone();
        let new = BarAction::new(
            "tm-first",
            controls::glyph_button("tm-first", "plus", "New terminal", true)
                .child(keys::caps("⌘T", keys::On::Filled))
                .tip("New terminal  ⌘T")
                .on_click(move |_, _, cx| {
                    first.update(cx, |p, cx| p.open_new(None, None, None, cx))
                }),
        );
        return Some(BarParts {
            path: Some(PagePath {
                lead: None,
                up: Vec::new(),
                name: "Terminal".into(),
                mono: false,
                hover: None,
                count: None,
                title: None,
            }),
            actions: vec![new],
            ..Default::default()
        });
    }
    let find = BarAction::new(
        "tm-find",
        icon_button("tm-find", "search")
            .tip_two("Find", "⌘F")
            .on_click({
                let page = page.clone();
                move |_, _, cx| page.update(cx, |p, cx| p.open_find(cx))
            }),
    )
    .folds(
        MenuItem::new("Find…", on(Page::open_find))
            .icon("search")
            .key("⌘F"),
    )
    .fold_order(1);
    // Beside Find, so it is seen (the owner, 2026-12-29).
    let comment = BarAction::new(
        "tm-comment-bar",
        icon_button("tm-comment-bar", "message")
            .tip_two("Comment for Claude", "⌥⌘C")
            .on_click({
                let page = page.clone();
                move |_, _, cx| page.update(cx, crate::comment::open)
            }),
    )
    .folds(
        MenuItem::new("Comment for Claude…", on(crate::comment::open))
            .icon("message")
            .key("⌥⌘C"),
    )
    .fold_order(2);
    let rename_page = page.clone();
    // The Design's 199: Rename…, Clear, Restart, Save last command…, Close — New terminal is the bar's +.
    let more = vec![
        MenuItem::new("Rename…", move |_, cx| {
            let p = rename_page.read(cx);
            let page = p.shown.and_then(|id| p.store.read(cx).page_of(id));
            let frame = p.frame.clone();
            if let Some(page) = page {
                frame.rename_item(store::route(page), cx);
            }
        })
        .icon("pencil"),
        MenuItem::new("Clear", on(Page::clear)).icon(crate::glyphs::ERASER),
        MenuItem::new("Restart", on(Page::restart)).icon("rotate-ccw"),
        MenuItem::new(
            "Save last command…",
            on(|p, cx| crate::save::open_from_mark(p, None, cx)),
        )
        .icon("bookmark"),
        // The terminal on screen, its page kept while it has others; asked first when it runs something (177).
        MenuItem::new(
            "Close",
            on(|p, cx| {
                if let Some(id) = p.shown {
                    p.may_close_tab(id, cx);
                }
            }),
        )
        .icon("x"),
    ];
    Some(BarParts {
        view: route.and_then(|r| tabs(page, r, cx)),
        actions: vec![comment, find],
        more,
        ..Default::default()
    })
}
