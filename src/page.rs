//! A terminal's page (Design round 33, T1; round 42, L1): the pane bar — the folder and the branch at its start, the
//! port, the last command's state and its time at its end —, the screen under it, your login shell, and over the
//! screen what the shell's marks give: a mark at each prompt, the command pinned over its long output, the strip of
//! what stopped when Artoo quit. None yet: `No terminals in <project>`.

use crate::engine::Engine;
use crate::grid::{self, Hooks, Look, Metrics, Screen};
use crate::store::{self, Changed, Store, Terminal};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::TermMode;
use artoo_plugin_sdk::core::route::Route;
use artoo_plugin_sdk::gpui::{
    self, AnyElement, App, ClipboardItem, Context, Entity, FontWeight, KeyDownEvent, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollWheelEvent, Subscription,
    Window, div, prelude::*,
};
use artoo_plugin_sdk::kit::hover::Hover;
use artoo_plugin_sdk::kit::{controls, icons, island, keys, px, theme};
use artoo_plugin_sdk::shell::{Frame, MenuItem, Typed, input_box};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

/// The screen's input: it takes every key but Artoo's ⌘ keys (round 33, K1).
pub const INPUT: &str = "terminal.screen";

/// The screen's padding, and the marks' gutter beside the text.
const PAD_X: f32 = 14.;
const PAD_TOP: f32 = 10.;
const GUTTER: f32 = 10.;

pub struct Page {
    pub store: Entity<Store>,
    pub frame: Rc<dyn Frame>,
    /// The tab's repository: the project whose terminals these are.
    pub root: PathBuf,
    /// The terminal on screen.
    pub shown: Option<u32>,
    /// The last one shown: where ⌃⌘6 and a click on Terminal go back to (round 34, P1a).
    last: Option<u32>,
    /// The screen has the keyboard.
    pub focused: bool,
    /// A command's lines lit while its mark's menu is open (The Design's 195): till the pointer moves on the screen.
    pub menu_band: Option<(
        alacritty_terminal::index::Line,
        alacritty_terminal::index::Line,
    )>,
    pub metrics: Option<Metrics>,
    /// A press on the screen selects: by what, while the button is down.
    dragging: bool,
    /// The wheel's part of a line, kept for the next.
    wheel_rest: f32,
    /// ⌘ is held: links show under the pointer.
    pub cmd: bool,
    /// Where the pointer is on the screen.
    pub pointer: Option<Point>,
    /// The link under the pointer while ⌘ is held (round 33, L1a).
    pub link: Option<crate::links::Found>,
    pub find: Option<crate::find::Find>,
    /// Closing asks first: the terminal still runs something (round 33, N2).
    pub closing: Option<u32>,
    /// The terminal asked about before it closes alone, its page kept (The Design's 177: Close server?).
    pub closing_tab: Option<u32>,
    pub comment: Option<crate::comment::Card>,
    pub save: Option<crate::save::Form>,
    /// A tab's name in its field, typed into (The Design's 201).
    pub naming: Option<crate::bar::Naming>,
    /// The side panel's list of terminals (⌘J).
    pub list: crate::list::List,
    /// The space's own page went back to a terminal once (`go_back`).
    went_back: bool,
    _subs: Vec<Subscription>,
}

impl Page {
    pub fn new(store: Entity<Store>, frame: Rc<dyn Frame>, cx: &mut Context<Self>) -> Self {
        // The tab is being made: what it has open is read once that is over, and as the page draws.
        let page = cx.weak_entity();
        cx.defer(move |cx| {
            page.update(cx, |p, cx| p.read_root(cx)).ok();
        });
        let subs = vec![
            cx.subscribe(&store, |p: &mut Page, _, e: &Changed, cx| match e {
                Changed::Output(id) if p.shown == Some(*id) => {
                    if p.find.is_some() {
                        p.refind(cx);
                    }
                    cx.notify()
                }
                Changed::Output(_) => {}
                Changed::List => cx.notify(),
            }),
        ];
        Page {
            store,
            frame,
            root: PathBuf::new(),
            shown: None,
            last: None,
            focused: false,
            menu_band: None,
            metrics: None,
            dragging: false,
            wheel_rest: 0.,
            cmd: false,
            pointer: None,
            link: None,
            find: None,
            closing: None,
            closing_tab: None,
            comment: None,
            save: None,
            naming: None,
            list: crate::list::List::default(),
            went_back: true,
            _subs: subs,
        }
    }

    /// The tab's project, read from the tab — its main working tree, whatever worktree is open —, only outside the
    /// tab's own update: once the tab is made, and as the page draws.
    pub fn read_root(&mut self, cx: &mut Context<Self>) {
        let places = self.frame.places(cx);
        // None yet while the tab opens its repository; a tab with none keeps its terminals in your home folder.
        let Some(root) = places.project.or(places.root) else {
            return;
        };
        if root != self.root {
            self.root = root.clone();
            let frame = self.frame.clone();
            self.store.update(cx, |s, _| s.add_frame(root, frame));
            cx.notify();
        }
    }

    /// The project's name: its folder's.
    pub fn project(&self) -> String {
        self.root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The terminal on screen.
    pub fn terminal<'a>(&self, cx: &'a App) -> Option<&'a Terminal> {
        self.store.read(cx).get(self.shown?)
    }

    pub fn engine(&self, cx: &App) -> Option<Arc<Engine>> {
        self.terminal(cx)?.engine.clone()
    }

    /// What is on screen now, as the tab says (`Pages::show`): a terminal's page, or the space's own — which goes back
    /// to the terminal you were in, the menu the list (round 34, P1a).
    pub fn show(&mut self, route: Option<&Route>, fresh: bool, cx: &mut Context<Self>) {
        let page = route.and_then(store::id_of);
        let root = self.root.clone();
        let front = page.and_then(|page| {
            self.store.update(cx, |s, cx| {
                s.ensure_page(&root, page, cx);
                s.front_of(page)
            })
        });
        match front {
            Some(id) => {
                self.store.update(cx, |s, cx| s.seen(id, cx));
                if self.shown != Some(id) {
                    self.link = None;
                    self.find = None;
                    self.comment = None;
                }
                self.shown = Some(id);
                self.last = Some(id);
                if fresh || !self.focused {
                    self.take_keys(cx);
                }
            }
            None => {
                self.shown = None;
                self.went_back = false;
                // After the tab's update, the project read: a draw does it too, if the tab is still opening it.
                let page = cx.weak_entity();
                cx.defer(move |cx| {
                    page.update(cx, |p, cx| {
                        p.read_root(cx);
                        p.go_back(cx)
                    })
                    .ok();
                });
            }
        }
        cx.notify();
    }

    /// The space's own page asked for: the terminal you were in, the project's last, or after a restart the last one
    /// kept. Once the tab's project is known: before that, as the page draws.
    fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.went_back || self.root.as_os_str().is_empty() {
            return;
        }
        self.went_back = true;
        let s = self.store.read(cx);
        let back = (self
            .last
            .filter(|id| s.get(*id).is_some_and(|t| t.root == self.root)))
        .or_else(|| s.of(&self.root).last().map(|t| t.id))
        .or_else(|| s.kept_of(&self.root).last().map(|k| k.id));
        if let Some(id) = back {
            let route = self.store.update(cx, |s, _| s.bring(id));
            self.frame.open(route, cx);
        }
    }

    /// The screen takes the keys.
    pub fn take_keys(&mut self, cx: &mut Context<Self>) {
        if self.shown.is_none() {
            return;
        }
        self.frame.take_keyboard(INPUT, cx);
        self.focused = true;
        cx.notify();
    }

    /// The screen let the keys go: a click elsewhere, another page, ⌘K.
    pub fn left(&mut self, cx: &mut Context<Self>) {
        self.focused = false;
        self.menu_band = None;
        self.cmd = false;
        self.link = None;
        cx.notify();
    }

    /// A new terminal in `folder` (the project's when none), running `runs`; on screen with the keys.
    pub fn open_new(
        &mut self,
        folder: Option<PathBuf>,
        runs: Option<String>,
        name: Option<String>,
        cx: &mut Context<Self>,
    ) {
        // Asked inside the tab's update (a key, a menu, Open in): opened once that is over, the tab's project read.
        let page = cx.weak_entity();
        cx.defer(move |cx| {
            page.update(cx, |p, cx| {
                p.read_root(cx);
                p.open_new_now(folder, runs, name, cx)
            })
            .ok();
        });
    }

    fn open_new_now(
        &mut self,
        folder: Option<PathBuf>,
        runs: Option<String>,
        name: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.root.as_os_str().is_empty() {
            self.root = PathBuf::from(std::env::var("HOME").unwrap_or_default());
            let (root, frame) = (self.root.clone(), self.frame.clone());
            self.store.update(cx, |s, _| s.add_frame(root, frame));
        }
        let root = self.root.clone();
        let folder = folder.unwrap_or_else(|| root.clone());
        // A tab of the page on screen, its last (Design round 82, A4b); from anywhere else a page of its own.
        let page = self.frame.route(cx).as_ref().and_then(store::id_of);
        let id = self
            .store
            .update(cx, |s, cx| s.open(root, folder, runs, name, page, cx));
        let route = store::route(self.store.read(cx).page_of(id).unwrap_or(id));
        self.frame.open(route, cx);
        self.show_tab(id, cx);
    }

    /// Tab `id` of the page on screen brought to the front (Design round 82, A1).
    pub fn show_tab(&mut self, id: u32, cx: &mut Context<Self>) {
        self.store.update(cx, |s, cx| {
            s.bring(id);
            s.seen(id, cx);
        });
        if self.shown != Some(id) {
            self.link = None;
            self.find = None;
            self.comment = None;
        }
        self.shown = Some(id);
        self.last = Some(id);
        self.take_keys(cx);
        cx.notify();
    }

    /// Terminal `id` opened from elsewhere (the list, a notice, an agent): its page, with it in front.
    pub fn open_terminal(&mut self, id: u32, cx: &mut Context<Self>) {
        let route = self.store.update(cx, |s, _| s.bring(id));
        let here = self.frame.route(cx).as_ref() == Some(&route);
        self.frame.open(route, cx);
        if here {
            self.show_tab(id, cx);
        }
    }

    /// A key while the screen has the keyboard: to the program, but ⌘C, ⌘V and ⌘A, which copy, paste and select.
    pub fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> Typed {
        let Some(engine) = self.engine(cx) else {
            return Typed::Kept;
        };
        let k = &e.keystroke;
        if k.key == "escape" && k.modifiers.number_of_modifiers() == 0 && self.escape(cx) {
            return Typed::Kept;
        }
        self.cmd = k.modifiers.platform;
        if k.modifiers.platform && !k.modifiers.control && !k.modifiers.alt {
            match k.key.as_str() {
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        let mode = *engine.term.lock().mode();
                        engine.write(&crate::keys::paste(&text, mode));
                        self.to_bottom(&engine);
                    }
                    return Typed::Kept;
                }
                "a" => {
                    self.select_all(&engine, cx);
                    return Typed::Kept;
                }
                "c" => {
                    self.copy(cx);
                    return Typed::Kept;
                }
                _ => {}
            }
        }
        let mode = *engine.term.lock().mode();
        if let Some(bytes) = crate::keys::bytes(k, mode) {
            engine.write(&bytes);
            self.to_bottom(&engine);
            let mut term = engine.term.lock();
            if term.selection.is_some() {
                term.selection = None;
                drop(term);
                cx.notify();
            }
        }
        let _ = window;
        Typed::Kept
    }

    /// ⌘ pressed or let go: links show under the pointer while it is held.
    pub fn modifiers(&mut self, m: &Modifiers, cx: &mut Context<Self>) {
        let held = grid::link_key(m);
        if held != self.cmd {
            self.cmd = held;
            self.hover_link(cx);
            cx.notify();
        }
    }

    fn to_bottom(&self, engine: &Engine) {
        let mut term = engine.term.lock();
        if term.grid().display_offset() != 0 {
            term.scroll_display(Scroll::Bottom);
        }
    }

    /// The pointer is selecting: its button is still down.
    pub fn selecting(&self) -> bool {
        self.dragging
    }

    /// The text selected on the screen, for Copy.
    pub fn selected(&self, cx: &App) -> Option<String> {
        let engine = self.engine(cx)?;
        let text = engine.term.lock().selection_to_string();
        text.filter(|t| !t.is_empty())
    }

    /// ⌘C: the selection to the clipboard; never ⌃C to the program (round 33, C1).
    pub fn copy(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected(cx) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub fn select_all(&mut self, engine: &Engine, cx: &mut Context<Self>) {
        let mut term = engine.term.lock();
        let top = Point::new(Line(-(term.grid().history_size() as i32)), Column(0));
        let bottom = Point::new(
            Line(term.grid().screen_lines() as i32 - 1),
            Column(term.grid().columns() - 1),
        );
        let mut sel = Selection::new(SelectionType::Simple, top, Side::Left);
        sel.update(bottom, Side::Right);
        term.selection = Some(sel);
        drop(term);
        cx.notify();
    }

    /// Restart (⋯): the shell stopped and a new one started on the page.
    pub fn restart(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.shown else {
            return;
        };
        self.find = None;
        self.comment = None;
        self.store.update(cx, |s, cx| s.restart(id, cx));
        self.take_keys(cx);
    }

    /// The screen and its history emptied, the shell asked to draw its prompt again.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine(cx) else {
            return;
        };
        {
            let mut term = engine.term.lock();
            term.selection = None;
            term.grid_mut().clear_history();
        }
        // ⌃L: the shell clears the screen and draws its prompt.
        engine.write(&[0x0c]);
        cx.notify();
    }

    // ---- the mouse ------------------------------------------------------------------------------------------------

    fn hooks(&self, cx: &mut Context<Self>) -> Hooks {
        let (d, m, u, w) = (
            cx.weak_entity(),
            cx.weak_entity(),
            cx.weak_entity(),
            cx.weak_entity(),
        );
        Hooks {
            down: Rc::new(move |pt, side, e, window, cx| {
                d.update(cx, |p, cx| p.mouse_down(pt, side, e, window, cx))
                    .ok();
            }),
            moved: Rc::new(move |pt, side, e, _, cx| {
                m.update(cx, |p, cx| p.mouse_move(pt, side, e, cx)).ok();
            }),
            up: Rc::new(move |pt, side, e, _, cx| {
                u.update(cx, |p, cx| p.mouse_up(pt, side, e, cx)).ok();
            }),
            wheel: Rc::new(move |lines, pt, e, _, cx| {
                w.update(cx, |p, cx| p.wheel(lines, pt, e, cx)).ok();
            }),
        }
    }

    fn mouse_down(
        &mut self,
        pt: Point,
        side: Side,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(engine) = self.engine(cx) else {
            return;
        };
        if !self.focused {
            self.take_keys(cx);
        }
        let mode = *engine.term.lock().mode();
        if e.button == MouseButton::Right {
            self.context_menu(pt, e.position, window, cx);
            return;
        }
        // ⌘-click: the link opens.
        if grid::link_key(&e.modifiers)
            && e.button == MouseButton::Left
            && let Some(found) = crate::links::find(self, &engine, pt, cx)
        {
            crate::links::open(self, &found, cx);
            return;
        }
        // A program that asked for the mouse hears it, ⇧ selecting still.
        if !e.modifiers.shift
            && let Some(bytes) = grid::mouse_report(
                mode,
                Some(e.button),
                None,
                true,
                false,
                view_point(&engine, pt),
                &e.modifiers,
            )
        {
            engine.write(&bytes);
            return;
        }
        if e.button != MouseButton::Left {
            return;
        }
        let mut term = engine.term.lock();
        let ty = match e.click_count {
            0 | 1 => SelectionType::Simple,
            2 => SelectionType::Semantic,
            _ => SelectionType::Lines,
        };
        match (&mut term.selection, e.modifiers.shift) {
            (Some(sel), true) => sel.update(pt, side),
            _ => term.selection = Some(Selection::new(ty, pt, side)),
        }
        self.dragging = true;
        drop(term);
        self.comment = None;
        cx.notify();
    }

    fn mouse_move(&mut self, pt: Point, side: Side, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(engine) = self.engine(cx) else {
            return;
        };
        self.pointer = Some(pt);
        if self.menu_band.take().is_some() {
            cx.notify();
        }
        if self.dragging {
            if let Some(sel) = engine.term.lock().selection.as_mut() {
                sel.update(pt, side);
            }
            cx.notify();
            return;
        }
        let mode = *engine.term.lock().mode();
        if !e.modifiers.shift
            && let Some(bytes) = grid::mouse_report(
                mode,
                e.pressed_button,
                None,
                true,
                true,
                view_point(&engine, pt),
                &e.modifiers,
            )
        {
            engine.write(&bytes);
        }
        let held = grid::link_key(&e.modifiers);
        if held || self.link.is_some() || held != self.cmd {
            self.cmd = held;
            self.hover_link(cx);
        }
    }

    fn mouse_up(&mut self, pt: Point, _: Side, e: &MouseUpEvent, cx: &mut Context<Self>) {
        let Some(engine) = self.engine(cx) else {
            return;
        };
        if self.dragging {
            self.dragging = false;
            let mut term = engine.term.lock();
            if term.selection.as_ref().is_some_and(|s| s.is_empty()) {
                term.selection = None;
            }
            drop(term);
            cx.notify();
            return;
        }
        let mode = *engine.term.lock().mode();
        if !e.modifiers.shift
            && let Some(bytes) = grid::mouse_report(
                mode,
                Some(e.button),
                None,
                false,
                false,
                view_point(&engine, pt),
                &e.modifiers,
            )
        {
            engine.write(&bytes);
        }
    }

    fn wheel(&mut self, lines: f32, pt: Point, e: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let Some(engine) = self.engine(cx) else {
            return;
        };
        let lines = lines + self.wheel_rest;
        let whole = lines.trunc() as i32;
        self.wheel_rest = lines - whole as f32;
        if whole == 0 {
            return;
        }
        let mode = *engine.term.lock().mode();
        if !e.modifiers.shift && mode.intersects(TermMode::MOUSE_MODE) {
            let at = view_point(&engine, pt);
            for _ in 0..whole.unsigned_abs().min(10) {
                if let Some(bytes) =
                    grid::mouse_report(mode, None, Some(whole > 0), true, false, at, &e.modifiers)
                {
                    engine.write(&bytes);
                }
            }
            return;
        }
        // A full-screen program without the mouse: the wheel is its arrows.
        if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            let arrow: &[u8] = match (whole > 0, mode.contains(TermMode::APP_CURSOR)) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1b[A",
                (false, true) => b"\x1bOB",
                (false, false) => b"\x1b[B",
            };
            for _ in 0..whole.unsigned_abs().min(10) {
                engine.write(arrow);
            }
            return;
        }
        engine.term.lock().scroll_display(Scroll::Delta(whole));
        cx.notify();
    }

    /// The link under the pointer while ⌘ is held.
    fn hover_link(&mut self, cx: &mut Context<Self>) {
        let found = match (self.cmd, self.pointer, self.engine(cx)) {
            (true, Some(pt), Some(engine)) => crate::links::find(self, &engine, pt, cx),
            _ => None,
        };
        if found != self.link {
            self.link = found;
            cx.notify();
        }
    }

    /// The right click's menu: Comment for Claude, a mark's when it is on a command's line, then Copy, Paste, Select all, Find…, Clear
    /// (round 33, C1).
    fn context_menu(
        &mut self,
        pt: Point,
        at: gpui::Point<gpui::Pixels>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(engine) = self.engine(cx) else {
            return;
        };
        let mut groups: Vec<Vec<MenuItem>> = Vec::new();
        let mark = crate::marks::of_line(&engine, pt.line);
        let picked = self.selected(cx).is_some();
        // The lines selected come first, in place of the mark's own comment.
        if picked || mark.is_none() {
            groups.push(vec![crate::comment::menu_item(self, &engine, cx)]);
        }
        if let Some(id) = mark {
            let mut of_mark = crate::marks::menu_items(self, id, cx);
            if picked {
                of_mark[0].remove(0);
            }
            groups.extend(of_mark);
        }
        let page = cx.weak_entity();
        let on = |f: fn(&mut Page, &mut Context<Page>)| {
            let page = page.clone();
            move |_: &mut Window, cx: &mut App| {
                page.update(cx, f).ok();
            }
        };
        let mut copy = MenuItem::new("Copy", on(Page::copy)).icon("copy");
        copy.key = "⌘C";
        if !picked {
            copy = MenuItem::off("Copy");
            copy.key = "⌘C";
        }
        let mut paste = MenuItem::new(
            "Paste",
            on(|p, cx| {
                if let (Some(text), Some(engine)) = (
                    cx.read_from_clipboard().and_then(|c| c.text()),
                    p.engine(cx),
                ) {
                    let mode = *engine.term.lock().mode();
                    engine.write(&crate::keys::paste(&text, mode));
                }
            }),
        );
        paste.key = "⌘V";
        let paste = paste.icon(crate::glyphs::CLIPBOARD);
        let mut all = MenuItem::new(
            "Select all",
            on(|p, cx| {
                if let Some(e) = p.engine(cx) {
                    p.select_all(&e, cx)
                }
            }),
        );
        all.key = "⌘A";
        let all = all.icon(crate::glyphs::TEXT_SELECT);
        let mut find = MenuItem::new("Find…", on(Page::open_find)).icon("search");
        find.key = "⌘F";
        // What the selection is, then what the screen is (Design round 82, B2; The Design's 180).
        groups.push(vec![copy, paste, all]);
        groups.push(vec![
            find,
            MenuItem::new("Clear", on(Page::clear)).icon(crate::glyphs::ERASER),
        ]);
        self.frame.menu(at, groups, cx);
    }

    // ---- drawing --------------------------------------------------------------------------------------------------

    fn render_empty(&self) -> AnyElement {
        island()
            .flex_1()
            .flex()
            .child(controls::empty_state(
                "terminal",
                format!("No terminals in {}", self.project()),
                // Why, as Linear's empty states say it; New terminal is the bar's (Design round 82, A2).
                "A terminal opens in the repository, on its branch.".into(),
                None,
            ))
            .into_any_element()
    }

    /// The pane bar (round 33, T1): the folder and the branch at its start; the port, the last command's state and its
    /// time at its end.
    fn render_pane_bar(&self, t: &Terminal, shell: String) -> AnyElement {
        let here = t.here();
        let branch = match &t.branch {
            Some((f, b)) if *f == here => b.clone(),
            _ => None,
        };
        let mono = theme::code_font();
        let quiet = |text: String| {
            div()
                .flex_none()
                .text_size(px(12.))
                .text_color(theme::muted())
                .child(text)
        };
        let folder = div()
            .id("tm-folder")
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .child(
                icons::icon("folder")
                    .size(px(13.))
                    .text_color(theme::muted()),
            )
            .child(path_parts(&home_relative(&here), mono.clone()))
            .tip_two(home_relative(&here), "The folder the shell is in");
        // The branch a chip (Design round 75, B1).
        let branch = branch.map(|b| {
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .min_w_0()
                .h(px(20.))
                .px(px(6.))
                .rounded(px(5.))
                .bg(theme::hover())
                .child(
                    icons::icon("branch")
                        .size(px(13.))
                        .text_color(theme::muted()),
                )
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .whitespace_nowrap()
                        .child(b),
                )
        });
        let port = t.ports.first().cloned().map(|p| {
            let url = format!("http://localhost:{}", p.port);
            let started = t
                .running()
                .and_then(|m| m.command)
                .map(|c| format!(", started by {c}"))
                .unwrap_or_default();
            div()
                .id("tm-port")
                .flex()
                .items_center()
                .gap(px(5.))
                .px(px(6.))
                .h(px(22.))
                .rounded(px(5.))
                .cursor_pointer()
                .hover(|s| s.bg(theme::hover()))
                .child(
                    icons::icon("globe")
                        .size(px(13.))
                        .text_color(theme::muted()),
                )
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(px(12.))
                        .text_color(theme::muted())
                        .child(format!(":{}", p.port)),
                )
                .tip_two(
                    format!("Open {url} in your browser"),
                    format!("{} listens on it{started}", p.program),
                )
                .on_click(move |_, _, cx| cx.open_url(&url))
        });
        let state = self.render_state(t);
        div()
            .flex_none()
            .h(px(36.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(14.))
            // A shade over the page, a bar of its own (The Design's 173: overlay-02).
            .bg(theme::overlay(2))
            .border_b_1()
            .border_color(theme::island_border())
            .child(folder)
            .children(branch)
            .child(div().flex_1())
            .children(port)
            .child(state)
            // The shell at the bar's right end (Design round 75, B1).
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        icons::icon("terminal")
                            .size(px(12.))
                            .text_color(theme::faint()),
                    )
                    .child(quiet(shell)),
            )
            .into_any_element()
    }

    /// The pane bar's end: what runs and for how long, how the last command ended and when, or when Artoo quit.
    fn render_state(&self, t: &Terminal) -> AnyElement {
        let now = crate::clock::now();
        let row = |glyph: Option<(&'static str, gpui::Rgba)>,
                   words: Option<(String, gpui::Rgba)>,
                   time: String| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .children(glyph.map(|(g, c)| icons::icon(g).size(px(13.)).text_color(c)))
                .children(words.map(|(w, c)| {
                    div()
                        .font_family(theme::code_font())
                        .text_size(px(12.))
                        .text_color(c)
                        .child(w)
                }))
                .when(!time.is_empty(), |d| {
                    d.child(
                        div()
                            .ml(px(8.))
                            .text_size(px(11.))
                            .text_color(theme::faint())
                            .child(time),
                    )
                })
                .into_any_element()
        };
        if let Some((words, _)) = &t.call {
            let _ = words;
        }
        // Running: ▷ and how long, green (The Design's 186 and 190).
        if let Some(m) = t.running() {
            let since = m.started.map(|s| ago(s, now)).unwrap_or_default();
            return row(
                Some(("play", theme::added())),
                Some((since, theme::added())),
                String::new(),
            );
        }
        if let Some(r) = &t.restored
            && r.again
        {
            // Stopped when Artoo quit: `stopped · 18:02` (The Design's 178).
            return row(
                None,
                Some((format!("stopped · {}", clock(r.at)), theme::muted())),
                String::new(),
            );
        }
        match &t.last {
            // Failed: ✕ exit 1 · 1m, red (The Design's 188).
            Some(e) if e.failed() => row(
                Some(("x", theme::removed())),
                Some((
                    format!("exit {} · {}", e.exit.unwrap_or(1), ago(e.ended, now)),
                    theme::removed(),
                )),
                String::new(),
            ),
            Some(e) => row(None, None, ago(e.ended, now)),
            None => div().into_any_element(),
        }
    }

    /// The keys' line, while the screen has the keys and ⌘ is held (Design round 82, B4).
    fn render_keys(&self) -> AnyElement {
        let cap = |spec: &'static str, words: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .child(keys::caps_shown(spec, keys::On::Plain))
                .child(words)
        };
        div()
            .flex_none()
            .h(px(32.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(16.))
            .border_t_1()
            .border_color(theme::island_border())
            .text_size(px(11.))
            .text_color(theme::muted())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        icons::icon("command")
                            .size(px(13.))
                            .text_color(theme::faint()),
                    )
                    .child("esc, ⇥ and ⌃ go to the shell"),
            )
            .child(div().flex_1())
            .child(cap("⌘[", "back"))
            // Back and search, as The Design's 182 has it: the spaces' keys are the app's own badges.
            .child(cap("⌘K", "search"))
            .into_any_element()
    }

    /// The card that asks before a running program is stopped (round 33, N2).
    fn render_close(
        &self,
        page: u32,
        only: Option<u32>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let s = self.store.read(cx);
        let tabs: Vec<&store::Terminal> = (s.tabs(page))
            .filter(|t| only.is_none_or(|o| t.id == o))
            .collect();
        let first = tabs.first()?;
        let busy: Vec<(String, String)> = (tabs.iter())
            .filter_map(|t| t.busy().map(|b| (t.name.clone(), b)))
            .collect();
        let code = |text: String| {
            div()
                .font_family(theme::code_font())
                .text_size(px(12.))
                .text_color(theme::text())
                .child(text)
        };
        // Plain words, each its own piece of the row so the sentence wraps around a command's code as text does.
        let plain = |text: String| sentence(&text);
        // One terminal: what runs in it; a page of more: how many close, and which still runs something (Design
        // round 82, A4c).
        let (title, words, button): (String, Vec<gpui::Div>, String) = if tabs.len() == 1 {
            let what = busy
                .first()
                .map(|(_, b)| b.clone())
                .unwrap_or_else(|| first.name.clone());
            (
                format!("Close {}?", first.name),
                std::iter::once(code(what))
                    .chain(plain(
                        " is still running. Closing the terminal stops it.".into(),
                    ))
                    .collect(),
                "Stop and close".into(),
            )
        } else {
            let name = s.page_name(page).unwrap_or_else(|| first.name.clone());
            let n = tabs.len();
            // None running: how many close; one: which and what it runs, in the sentence (The Design's 203); more: a
            // line each.
            let mut words = plain(match busy.as_slice() {
                [] => format!("Its {n} terminals close with it."),
                [(who, _)] => format!("Its {n} terminals close with it: {who} is still running "),
                _ => format!("Its {n} terminals close with it, and closing stops what still runs:"),
            });
            if let [(_, what)] = busy.as_slice() {
                words.push(code(what.clone()));
                words.extend(plain(", and closing stops it.".into()));
            }
            // A line each: the terminal, what runs in it.
            for (who, what) in busy.iter().filter(|_| busy.len() > 1) {
                words.push(
                    div()
                        .w_full()
                        .pt(px(4.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().text_color(theme::text()).child(who.clone()))
                        .child(code(what.clone())),
                );
            }
            (
                format!("Close {name}?"),
                words,
                format!("Close {n} terminals"),
            )
        };
        let (cancel, stop) = (cx.weak_entity(), cx.weak_entity());
        // Linear's alert: in the middle of the window, the whole app dimmed behind it, as The Design's 203 (the owner,
        // 2026-12-22: not the terminal alone). Drawn over everything from the window's corner, its size.
        let size = window.viewport_size();
        let shade = div()
            .id("tm-close-shade")
            .occlude()
            .w(size.width)
            .h(size.height)
            .flex()
            .items_center()
            .justify_center()
            .bg(theme::scrim())
            .child(
                artoo_plugin_sdk::kit::components::floating_card()
                    .id("tm-close")
                    .occlude()
                    .w(px(420.))
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text())
                            .child(title),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .text_size(px(13.))
                            .text_color(theme::muted())
                            .children(words),
                    )
                    .child(
                        div()
                            .pt(px(6.))
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .child(
                                controls::outline_button("Cancel")
                                    .id("tm-close-cancel")
                                    .on_click(move |_, _, cx| {
                                        cancel
                                            .update(cx, |p, cx| {
                                                p.closing = None;
                                                p.closing_tab = None;
                                                cx.notify()
                                            })
                                            .ok();
                                    }),
                            )
                            .child(
                                controls::danger_button(&button)
                                    .id("tm-close-stop")
                                    .on_click(move |_, _, cx| {
                                        stop.update(cx, |p, cx| p.stop_and_close(cx)).ok();
                                    }),
                            ),
                    ),
            );
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_0()
                .child(
                    gpui::deferred(
                        gpui::anchored()
                            .position_mode(gpui::AnchoredPositionMode::Window)
                            .position(gpui::point(px(0.), px(0.)))
                            .child(shade),
                    )
                    .with_priority(3),
                )
                .into_any_element(),
        )
    }

    /// Asked before page `page` closes (`Parts::closing`): one terminal at its prompt closes now; a page of more, or
    /// one that runs something, asks first, on its page (Design round 82, A3 and A4c).
    pub fn may_close(&mut self, page: u32, cx: &mut Context<Self>) -> bool {
        let s = self.store.read(cx);
        let ids: Vec<u32> = s.tabs(page).map(|t| t.id).collect();
        let busy = s.tabs(page).any(|t| t.busy().is_some());
        if !busy && ids.len() <= 1 {
            self.drop_page(&ids, cx);
            return true;
        }
        self.closing = Some(page);
        // ⌘W asks from inside the tab's update: the page it asks about comes on screen once that is over, as the
        // Workspace is never read inside it (issue #3: reading the frame here stopped Artoo).
        let (frame, route) = (self.frame.clone(), store::route(page));
        cx.defer(move |cx| {
            if frame.route(cx).as_ref() != Some(&route) {
                frame.open(route, cx);
            }
        });
        cx.notify();
        false
    }

    /// The terminals `ids` of a page closed: their shells stopped, nothing of them kept.
    fn drop_page(&mut self, ids: &[u32], cx: &mut Context<Self>) {
        self.store.update(cx, |s, cx| {
            for id in ids {
                s.drop_terminal(*id);
            }
            cx.emit(Changed::List);
        });
        if self.shown.is_some_and(|id| ids.contains(&id)) {
            self.shown = None;
        }
        if self.last.is_some_and(|id| ids.contains(&id)) {
            self.last = None;
        }
    }

    /// The terminal on screen closed alone (⋯'s Close): its page stays while it has others; one that runs something
    /// asks first (The Design's 177).
    pub fn may_close_tab(&mut self, id: u32, cx: &mut Context<Self>) {
        let s = self.store.read(cx);
        let Some(page) = s.page_of(id) else {
            return;
        };
        let others = s.tabs(page).filter(|t| t.id != id).count();
        let busy = s.get(id).is_some_and(|t| t.busy().is_some());
        if others == 0 {
            if self.may_close(page, cx) {
                self.frame.close_item(store::route(page), cx);
            }
            return;
        }
        if busy {
            self.closing_tab = Some(id);
        } else {
            self.drop_page(&[id], cx);
        }
        cx.notify();
    }

    /// Stop and close: the programs and their shells stopped, the page closed — or the one terminal asked about.
    pub fn stop_and_close(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.closing_tab.take() {
            self.drop_page(&[id], cx);
            cx.notify();
            return;
        }
        let Some(page) = self.closing.take() else {
            return;
        };
        let ids: Vec<u32> = self.store.read(cx).tabs(page).map(|t| t.id).collect();
        self.drop_page(&ids, cx);
        self.frame.close_item(store::route(page), cx);
        cx.notify();
    }

    /// Esc on the close card, or anywhere a card of the page is up: the card goes. Whether one did.
    pub fn escape(&mut self, cx: &mut Context<Self>) -> bool {
        let had = self.closing.take().is_some()
            || self.closing_tab.take().is_some()
            || self.comment.take().is_some()
            || self.save.take().is_some();
        if had {
            cx.notify();
        }
        had
    }
}

/// A point of the grid as a program counts its screen: the line on screen.
fn view_point(engine: &Engine, pt: Point) -> Point {
    let offset = engine.term.lock().grid().display_offset() as i32;
    Point::new(Line(pt.line.0 + offset), pt.column)
}

/// A folder's path as the terminal's bar draws it (Design round 75, B1): `~ / Desktop / Projects / … / payments-service`,
/// its parts a slash apart, the middle ones cut to … past four, the last bold.
fn path_parts(path: &str, mono: gpui::SharedString) -> gpui::Div {
    let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if path.starts_with('/') {
        parts.insert(0, "/");
    }
    if parts.len() > 5 {
        let last = parts.len() - 1;
        parts = [&parts[..3], &["…"], &parts[last..]].concat();
    }
    let last = parts.len().saturating_sub(1);
    let mut row = div()
        .flex()
        .items_center()
        .gap(px(4.))
        .min_w_0()
        .font_family(mono)
        .text_size(px(12.))
        .whitespace_nowrap()
        .overflow_hidden();
    let mut after_root = false;
    for (i, part) in parts.into_iter().enumerate() {
        if i > 0 && !after_root {
            row = row.child(div().text_color(theme::faint()).child("/"));
        }
        row = row.child(if i == last {
            div()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::text())
                .child(part.to_owned())
        } else {
            div().text_color(theme::muted()).child(part.to_owned())
        });
        after_root = part == "/";
    }
    row
}

/// `~/payments-service`.
pub fn home_relative(path: &Path) -> String {
    let home = crate::shell::User::home();
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) if home.parent().is_some() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

/// `text`'s words as pieces, a space after each that had one, so a row of them wraps between words.
fn sentence(text: &str) -> Vec<gpui::Div> {
    let mut out = Vec::new();
    let mut word = String::new();
    for ch in text.chars() {
        word.push(if ch == ' ' { '\u{a0}' } else { ch });
        if ch == ' ' {
            out.push(div().child(std::mem::take(&mut word)));
        }
    }
    if !word.is_empty() {
        out.push(div().child(word));
    }
    out
}

/// How long ago: `14s`, `12m`, `3h`, `2d`.
pub fn ago(t: SystemTime, now: SystemTime) -> String {
    let s = now.duration_since(t).unwrap_or_default().as_secs();
    match s {
        0..=59 => format!("{s}s"),
        60..=3599 => format!("{}m", s / 60),
        3600..=86_399 => format!("{}h", s / 3600),
        _ => format!("{}d", s / 86_400),
    }
}

/// A span of time as a command took it: `14 s`, `2 min 14 s`, `1 h 3 min`.
pub fn took(d: Duration) -> String {
    let s = d.as_secs();
    match s {
        0..=59 => format!("{s} s"),
        // Whole minutes alone: `2 min` (The Design's 192).
        60..=3599 if s.is_multiple_of(60) => format!("{} min", s / 60),
        60..=3599 => format!("{} min {} s", s / 60, s % 60),
        _ => format!("{} h {} min", s / 3600, (s % 3600) / 60),
    }
}

/// The clock's time of `t`, here: `18:42`.
pub fn clock(t: SystemTime) -> String {
    let secs = t
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as libc::time_t;
    // SAFETY: localtime_r writes into the struct we own.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&secs, &mut tm);
        tm
    };
    format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.read_root(cx);
        if self.shown.is_none() {
            self.go_back(cx);
        }
        let metrics = Metrics::of(window);
        self.metrics = Some(metrics);
        // Never wider than the room it is given: the grid of the width before (the list just shown beside it) is
        // clipped until the shell is told the new one, not drawn over the stripe.
        let root = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            // Its right edge, which the bar's tabs run up to (The Design's 184): drawn again once it moves.
            .child(
                artoo_plugin_sdk::gpui::canvas(
                    |bounds, window, _| {
                        if crate::bar::PAGE_RIGHT.replace(Some(bounds.right()))
                            != Some(bounds.right())
                        {
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            );
        let Some(id) = self.shown else {
            return root.child(self.render_empty());
        };
        let store = self.store.clone();
        let s = store.read(cx);
        let Some(t) = s.get(id) else {
            return root.child(self.render_empty());
        };
        let Some(engine) = t.engine.clone() else {
            return root.child(self.render_empty());
        };
        // The branch read again when the folder changed.
        let here = t.here();
        let stale = !matches!(&t.branch, Some((f, _)) if *f == here);
        // How to leave while ⌘ is held, never at rest (Design rounds 76 and 82, B4).
        // While ⌘ is held over no link: the keys that stay the app's (The Design's 182; over a link, 179, its tooltip
        // alone).
        let keys_line = self.focused && self.cmd && self.link.is_none();
        let restored = t.restored.clone();
        let bar = self.render_pane_bar(t, s.user.shell_name());
        if stale {
            let branch = store::branch_of(&here);
            self.store.update(cx, |s, _| {
                if let Some(t) = s.get_mut(id) {
                    t.branch = Some((here.clone(), branch));
                }
            });
        }
        let integrated = engine.shared.lock().ok().is_some_and(|s| s.integrated);
        let look = Look {
            focused: self.focused,
            hits: self
                .find
                .as_ref()
                .map(|f| f.hits.clone())
                .unwrap_or_default(),
            current: self.find.as_ref().and_then(|f| f.current),
            link: self.link.as_ref().map(|l| (l.line, l.start, l.end)),
            band: (self.comment.as_ref().map(|c| (c.from, c.to))).or(self.menu_band),
            gutter: if integrated {
                GUTTER * artoo_plugin_sdk::kit::ui_zoom()
            } else {
                0.
            },
        };
        let gutter = look.gutter;
        let hooks = self.hooks(cx);
        let screen = Screen::new(engine.clone(), look, metrics, hooks);
        let mut over =
            crate::marks::render_over(self, &engine, metrics, gutter, restored.as_ref(), cx);
        over.extend(crate::comment::render_button(
            self, &engine, metrics, gutter, cx,
        ));
        let body = input_box(
            div()
                .id("tm-screen")
                .relative()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .pl(gpui::px(PAD_X * artoo_plugin_sdk::kit::ui_zoom()))
                .pr(px(PAD_X))
                .pt(px(PAD_TOP))
                .cursor(if self.link.is_some() {
                    gpui::CursorStyle::PointingHand
                } else {
                    gpui::CursorStyle::IBeam
                })
                .on_modifiers_changed(cx.listener(|p, e: &gpui::ModifiersChangedEvent, _, cx| {
                    p.modifiers(&e.modifiers, cx)
                }))
                .child(div().size_full().relative().child(screen).children(over)),
            INPUT,
            &self.frame,
        );
        let mut pane = island()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .bg(theme::editor())
            .relative()
            // A hairline ring with the keys line (Design round 82, `t=keys`): the shell has the keys, ⌘ held. The
            // block cursor says it otherwise (The Design's 186–206).
            .when(keys_line, |s| s.border_1().border_color(theme::focus()))
            .child(bar)
            .children(crate::find::render_bar(self, cx))
            .child(body)
            .children(keys_line.then(|| self.render_keys()));
        if let Some(found) = &self.link {
            let offset = engine.term.lock().grid().display_offset();
            pane = pane.child(crate::links::render_tip(found, metrics, gutter, offset));
        }
        if let Some(card) = crate::comment::render(self, window, cx) {
            pane = pane.child(card);
        }
        if let Some(form) = crate::save::render(self, window, cx) {
            pane = pane.child(form);
        }
        if let Some(id) = self.closing
            && let Some(card) = self.render_close(id, None, window, cx)
        {
            pane = pane.child(card);
        } else if let Some(tab) = self.closing_tab
            && let Some(page) = self.store.read(cx).page_of(tab)
            && let Some(card) = self.render_close(page, Some(tab), window, cx)
        {
            pane = pane.child(card);
        }
        root.child(pane)
    }
}
