//! The page bar (Design round 42, L1–L2; round 43): `Terminal › <name>`, then `+` New terminal, Find and `⋯` —
//! Rename…, Clear, Restart, Save last command…, Close. A terminal is a page of its own, in Open as every page is (the
//! owner, 2026-12-31): the bar has no tabs.

use crate::own;
use crate::page::Page;
use crate::store;
use artoo_plugin_sdk::core::platform::MAC;
use artoo_plugin_sdk::core::route::Route;
use artoo_plugin_sdk::core::storage;
use artoo_plugin_sdk::gpui::{App, Entity, prelude::*};
use artoo_plugin_sdk::kit::components::{self, Size};
use artoo_plugin_sdk::kit::hover::Hover;
use artoo_plugin_sdk::kit::{controls, keys};
use artoo_plugin_sdk::shell::bar::BarAction;
use artoo_plugin_sdk::shell::{BarParts, MenuItem, PagePath, PathUp};
use std::path::Path;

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

/// `Terminal › zsh 2`: the page, by its terminal's name.
pub fn path(page: &Entity<Page>, route: &Route, cx: &App) -> Option<PagePath> {
    let id = store::id_of(route)?;
    let p = page.read(cx);
    let s = p.store.read(cx);
    let own = s.name(id)?;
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

/// The kit's icon button, a bar's: its glyph quiet, its states the kit's.
fn icon_button(
    id: &'static str,
    glyph: &'static str,
) -> artoo_plugin_sdk::gpui::Stateful<artoo_plugin_sdk::gpui::Div> {
    components::icon_button(id, glyph, Size::Bar)
}

pub fn bar(page: &Entity<Page>, route: Option<&Route>) -> Option<BarParts> {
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
                .child(keys::caps(own("⌘T", "⇧⌘T"), keys::On::Filled))
                .tip(own("New terminal  ⌘T", "New terminal  ⇧⌘T"))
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
    let (menu_page, fold_page) = (page.clone(), page.clone());
    let new = BarAction::new(
        "tm-new",
        icon_button("tm-new", "plus")
            .tip_two(
                "New terminal",
                own(
                    "⌘T  · where it opens, what it runs",
                    "⇧⌘T  · where it opens, what it runs",
                ),
            )
            .on_click(move |e, _, cx| {
                let at = e.position();
                menu_page.update(cx, |p, cx| p.new_menu(at, cx));
            }),
    )
    .folds(
        MenuItem::new("New terminal", move |_, cx| {
            fold_page.update(cx, |p, cx| p.open_new(None, None, None, cx))
        })
        .icon("plus")
        .key(own("⌘T", "⇧⌘T")),
    )
    .fold_order(2);
    let find = BarAction::new(
        "tm-find",
        icon_button("tm-find", "search")
            .tip_two("Find", own("⌘F", "⇧⌘F"))
            .on_click({
                let page = page.clone();
                move |_, _, cx| page.update(cx, |p, cx| p.open_find(cx))
            }),
    )
    .folds(
        MenuItem::new("Find…", on(Page::open_find))
            .icon("search")
            .key(own("⌘F", "⇧⌘F")),
    )
    .fold_order(1);
    // Beside Find, so it is seen (the owner, 2026-12-29).
    let comment = BarAction::new(
        "tm-comment-bar",
        icon_button("tm-comment-bar", "message")
            .tip_two("Comment for Claude", own("⌥⌘C", "⌥⇧⌘C"))
            .on_click({
                let page = page.clone();
                move |_, _, cx| page.update(cx, crate::comment::open)
            }),
    )
    .folds(
        MenuItem::new("Comment for Claude…", on(crate::comment::open))
            .icon("message")
            .key(own("⌥⌘C", "⌥⇧⌘C")),
    )
    .fold_order(2);
    let rename_page = page.clone();
    // The Design's 199: Rename…, Clear, Restart, Save last command…, Close — New terminal is the bar's +.
    let more = vec![
        MenuItem::new("Rename…", move |_, cx| {
            let p = rename_page.read(cx);
            let (shown, frame) = (p.shown, p.frame.clone());
            if let Some(id) = shown {
                frame.rename_item(store::route(id), cx);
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
        // Asked first when it runs something (177).
        // Ctrl+W is the shell's: it takes the word before the cursor.
        match (MenuItem::new("Close", on(Page::close_shown)).icon("x"), MAC) {
            (close, true) => close.key("⌘W"),
            (close, false) => close,
        },
    ];
    Some(BarParts {
        actions: vec![new, comment, find],
        more,
        ..Default::default()
    })
}
