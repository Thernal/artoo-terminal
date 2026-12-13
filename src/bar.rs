//! The page bar (Design round 42, L1–L2; round 43; round 82, A1 and A4): `‹ All terminals ⌘J` in the back button's
//! slot, `Terminal › <page>`, the page's terminals as its tabs, a dot each, `▾` all terminals and `+` New terminal at
//! their end, then Find and `⋯` — New terminal ⌘T, Rename…, Clear, Restart, Save last command…, Close ⌘W. The same bar
//! whether the list is shown or not.

use crate::page::Page;
use crate::store;
use artoo_plugin_sdk::core::route::Route;
use artoo_plugin_sdk::core::storage;
use artoo_plugin_sdk::gpui::{AnyElement, App, Entity, SharedString, div, prelude::*};
use artoo_plugin_sdk::kit::hover::Hover;
use artoo_plugin_sdk::kit::{controls, icons, keys, px, theme};
use artoo_plugin_sdk::shell::bar::{BarAction, BarBack};
use artoo_plugin_sdk::shell::{BarParts, MenuItem, PagePath, PathUp};
use std::path::Path;
use std::rc::Rc;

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

/// How many tabs the bar holds before the rest fold into `+N`.
const FITS: usize = 6;

fn icon_button(
    id: &'static str,
    glyph: &'static str,
) -> artoo_plugin_sdk::gpui::Stateful<artoo_plugin_sdk::gpui::Div> {
    controls::bar_button(id, "", "", false)
        .w(px(28.))
        .px_0()
        .justify_center()
        .child(icons::icon(glyph).size(px(14.)).text_color(theme::muted()))
}

/// The page's terminals as its tabs (Design round 82, A1): the one on screen lit, a dot on each that asks for you
/// (orange), failed (red) or has new output (blue); `▾` all terminals and `+` New terminal after them (A4b).
fn tabs(page: &Entity<Page>, route: &Route, cx: &App) -> Option<AnyElement> {
    let id = store::id_of(route)?;
    let p = page.read(cx);
    let s = p.store.read(cx);
    let front = s.front_of(id);
    let mut row = div().flex().items_center().gap(px(2.)).min_w_0();
    // The tabs that fit, the one on screen always among them; the rest a `+N` that opens all terminals (Design round
    // 82, C2).
    let all: Vec<&store::Terminal> = s.tabs(id).collect();
    let mut shown: Vec<&store::Terminal> = all.iter().take(FITS).copied().collect();
    if let Some(f) = all.iter().find(|t| Some(t.id) == front)
        && !shown.iter().any(|t| t.id == f.id)
    {
        shown.pop();
        shown.push(f);
    }
    let more = all.len().saturating_sub(shown.len());
    for t in shown {
        let on = front == Some(t.id);
        let dot = if t.call.is_some() {
            Some(theme::warning())
        } else if t.last.as_ref().is_some_and(|e| e.failed()) {
            Some(theme::removed())
        } else if t.news {
            Some(theme::accent())
        } else {
            None
        };
        let (open, tab) = (page.clone(), t.id);
        row = row.child(
            div()
                .id(SharedString::from(format!("tm-tab-{}", t.id)))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.))
                .h(px(24.))
                .px(px(8.))
                .rounded(px(6.))
                .text_size(px(12.))
                .cursor_pointer()
                .when(on, |d| {
                    d.bg(theme::hover())
                        .border_1()
                        .border_color(theme::border())
                        .text_color(theme::text())
                })
                .when(!on, |d| {
                    d.text_color(theme::muted())
                        .hover(|s| s.bg(theme::hover()).text_color(theme::text()))
                })
                .children(dot.map(|c| div().size(px(6.)).rounded_full().bg(c)))
                .child(t.name.clone())
                .tip_two(t.name.clone(), t.what())
                .on_click(move |_, _, cx| open.update(cx, |p, cx| p.show_tab(tab, cx))),
        );
    }
    let (list, rest) = (page.clone(), page.clone());
    let new_page = page.clone();
    if more > 0 {
        row = row.child(
            controls::bar_button("tm-more", "", "", false)
                .px(px(8.))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(format!("+{more}")),
                )
                .tip_two(format!("{more} more terminals"), "All terminals ⌘J")
                .on_click(move |e, _, cx| {
                    let at = e.position();
                    rest.update(cx, |p, cx| p.all_menu(at, cx));
                }),
        );
    }
    Some(
        row.child(
            icon_button("tm-all", "chevron-down")
                .tip_two("All terminals", "⌘J")
                .on_click(move |e, _, cx| {
                    let at = e.position();
                    list.update(cx, |p, cx| p.all_menu(at, cx));
                }),
        )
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
    let back = BarBack {
        tip: "All terminals",
        keys: "⌘J",
        run: Rc::new(on(Page::show_list)),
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
    let rename_page = page.clone();
    let more = vec![
        MenuItem::new("New terminal", on(|p, cx| p.open_new(None, None, None, cx)))
            .icon("plus")
            .key("⌘T"),
        MenuItem::new("Rename…", move |_, cx| {
            let p = rename_page.read(cx);
            let page = p.shown.and_then(|id| p.store.read(cx).page_of(id));
            let frame = p.frame.clone();
            if let Some(page) = page {
                frame.rename_item(store::route(page), cx);
            }
        })
        .icon("pencil"),
        MenuItem::new("Clear", on(Page::clear)),
        MenuItem::new("Restart", on(Page::restart)).icon("rotate-ccw"),
        MenuItem::new(
            "Save last command…",
            on(|p, cx| crate::save::open_from_mark(p, None, cx)),
        )
        .icon("terminal"),
        // ⌘W's: asked first, as every close is (`Parts::closing`).
        MenuItem::new("Close", |window, cx| {
            crate::dispatch("shell.close", window, cx)
        })
        .icon("x")
        .key("⌘W"),
    ];
    Some(BarParts {
        view: route.and_then(|r| tabs(page, r, cx)),
        actions: vec![find],
        more,
        back: Some(back),
        ..Default::default()
    })
}
