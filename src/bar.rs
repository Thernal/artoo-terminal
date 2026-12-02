//! The page bar (Design round 42, L1–L2; round 43): `‹ All terminals ⌘J` in the back button's slot, `Terminal ›
//! <name>`, then Find, New terminal and `⋯` — Rename…, Clear, Restart, Save last command…, Close ⌘W. The same bar
//! whether the list is shown or not.

use crate::page::Page;
use crate::store;
use artoo_plugin_sdk::core::route::Route;
use artoo_plugin_sdk::core::storage;
use artoo_plugin_sdk::gpui::{App, Entity, prelude::*};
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

/// `Terminal › tests`.
pub fn path(page: &Entity<Page>, route: &Route, cx: &App) -> Option<PagePath> {
    let id = store::id_of(route)?;
    let p = page.read(cx);
    let s = p.store.read(cx);
    let own = s.name(id)?;
    Some(PagePath {
        up: vec![PathUp::new("Terminal", None)],
        name: name_of(&p.root, route, &own),
        mono: false,
        hover: None,
        count: None,
        title: None,
    })
}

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

pub fn bar(page: &Entity<Page>, route: Option<&Route>, _: &mut App) -> Option<BarParts> {
    let on = |f: fn(&mut Page, &mut artoo_plugin_sdk::gpui::Context<Page>)| {
        let page = page.clone();
        move |_: &mut artoo_plugin_sdk::gpui::Window, cx: &mut App| page.update(cx, f)
    };
    let back = BarBack {
        tip: "All terminals",
        keys: "⌘J",
        run: Rc::new(on(Page::show_list)),
    };
    let new_page = page.clone();
    let new = BarAction::new(
        "tm-new",
        icon_button("tm-new", "plus")
            .tip_two("New terminal", "⌘T  · ▾ where it opens, what it runs")
            .on_click(move |e, _, cx| {
                let at = e.position();
                new_page.update(cx, |p, cx| p.new_menu(at, cx));
            }),
    )
    .folds(
        MenuItem::new("New terminal", on(|p, cx| p.open_new(None, None, None, cx)))
            .icon("plus")
            .key("⌘T"),
    )
    .fold_order(2);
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
        MenuItem::new("Rename…", move |_, cx| {
            let p = rename_page.read(cx);
            let (shown, frame) = (p.shown, p.frame.clone());
            if let Some(id) = shown {
                frame.rename_item(store::route(id), cx);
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
        actions: vec![find, new],
        more,
        back: Some(back),
        ..Default::default()
    })
}
