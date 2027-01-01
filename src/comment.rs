//! A comment for Claude on a terminal's lines (Design round 34, W1, W2): lines selected, or a command's output, with
//! Comment beside them, ⌥⌘C, the bar's button or the menus; a card under them with the place (`tests · 3 lines`), the session ▾, the composer
//! (`Message Claude…`), Send. Sent at once with the lines' text, the command and its folder; nothing is left on the
//! terminal, a toast says `Sent to Claude`, Show. In the chat it reads by its place, as a comment on code does.

use crate::engine::Engine;
use crate::grid::Metrics;
use crate::page::{Page, home_relative};
use crate::store;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use artoo_plugin_sdk::agents::places;
use artoo_plugin_sdk::agents::tab::Agents;
use artoo_plugin_sdk::core::markdown::Helper;
use artoo_plugin_sdk::gpui::{
    self, AnyElement, App, Context, FontWeight, KeyDownEvent, MouseButton, Window, div, prelude::*,
};
use artoo_plugin_sdk::kit::components::{self, Kind, Size};
use artoo_plugin_sdk::kit::hover::Hover;
use artoo_plugin_sdk::kit::input::{self, Area, Edit};
use artoo_plugin_sdk::kit::{icons, px, theme};
use artoo_plugin_sdk::serde_json::{self, Value, json};
use artoo_plugin_sdk::shell::Toast;
use artoo_plugin_sdk::shell::{MenuItem, Typed, input_box};
use std::path::Path;
use std::rc::Rc;

/// The place a comment on a terminal's lines is on.
pub const KIND: &str = "terminal.lines";

/// The card's composer.
pub const INPUT: &str = "terminal.comment";

/// The most lines a comment carries.
const MOST_LINES: usize = 400;

pub struct Card {
    /// The lines it is on, first and last.
    pub from: Line,
    pub to: Line,
    /// Their text, as they read on the screen.
    pub text: String,
    /// The command whose output they are, and where it ran.
    pub command: Option<String>,
    pub folder: String,
    /// The chat it goes to: picked on the card, else the one the project's comments go to.
    pub session: Option<String>,
    pub body: String,
    pub area: Area,
}

/// The kind of place, declared as the plugin installs: how it reads (`tests · 3 lines`), what the agent gets (the
/// lines, the command, the folder), the page a click on it opens (the terminal).
pub fn add_place(cx: &mut App) {
    let kind = places::Kind {
        kind: KIND,
        reads: Rc::new(|data: &str, _: &App| {
            let v: Value = serde_json::from_str(data).unwrap_or_default();
            format!(
                "{} · {}",
                v["terminal"].as_str().unwrap_or("Terminal"),
                lines_words(v["lines"].as_u64().unwrap_or(1) as usize)
            )
        }),
        digest: Rc::new(|data: &str, _: &App| {
            let v: Value = serde_json::from_str(data).unwrap_or_default();
            let name = v["terminal"].as_str().unwrap_or("Terminal");
            let folder = v["folder"].as_str().unwrap_or_default();
            let head = match v["command"].as_str() {
                Some(cmd) => {
                    format!("The output of `{cmd}` in the terminal `{name}`, in {folder}:")
                }
                None => format!("Lines of the terminal `{name}`, in {folder}:"),
            };
            format!(
                "{head}\n\n```\n{}\n```",
                v["text"].as_str().unwrap_or_default()
            )
        }),
        tool: None,
        route: Rc::new(|data: &str| {
            let v: Value = serde_json::from_str(data).ok()?;
            // Its page: a comment written before pages held tabs names its terminal alone, which was its page.
            let id = v["id"].as_u64().or_else(|| v["page"].as_u64())?;
            Some(store::route(id as u32))
        }),
    };
    if let Err(why) = places::add(cx, kind) {
        log::warn!("artoo-terminal: {why}");
    }
}

/// `3 lines`, `1 line`.
pub fn lines_words(n: usize) -> String {
    if n == 1 {
        "1 line".into()
    } else {
        format!("{n} lines")
    }
}

/// ⌥⌘C or `Comment for Claude…`: the card on the lines selected, else on the last command's output.
pub fn open(page: &mut Page, cx: &mut Context<Page>) {
    let Some(engine) = page.engine(cx) else {
        return;
    };
    if let Some((from, to)) = picked(&engine) {
        return open_on(page, from.line, to.line, cx);
    }
    match last_output(page, &engine, cx) {
        Some(id) => open_on_mark(page, id, cx),
        None => {
            let mut toast = Toast::new("Nothing to comment on yet");
            toast.about = Some("Select lines, or run a command".into());
            page.frame.toast(toast, cx);
        }
    }
}

/// The selection's first and last cell.
fn picked(engine: &Engine) -> Option<(Point, Point)> {
    let term = engine.term.lock();
    let range = term.selection.as_ref()?.to_range(&term)?;
    Some((range.start, range.end))
}

/// The last command that ended and wrote something.
fn last_output(page: &Page, engine: &Engine, cx: &App) -> Option<u32> {
    (page.terminal(cx)?.marks().into_iter().rev())
        .filter(|m| m.ended.is_some())
        .find(|m| crate::marks::output_of(engine, m.id).is_some_and(|(_, from, to)| to >= from))
        .map(|m| m.id)
}

/// The menus' row, for the lines selected or the last command's output; off with neither.
pub fn menu_item(page: &Page, engine: &Engine, cx: &mut Context<Page>) -> MenuItem {
    let words = "Comment for Claude…";
    if picked(engine).is_none() && last_output(page, engine, cx).is_none() {
        return MenuItem::off(words).key(crate::own("⌥⌘C", "⌥⇧⌘C"));
    }
    let weak = cx.weak_entity();
    MenuItem::new(words, move |_, cx| {
        weak.update(cx, open).ok();
    })
    .icon("message")
    .key(crate::own("⌥⌘C", "⌥⇧⌘C"))
}

/// Comment beside the lines selected, once the pointer let them go (the owner, 2026-12-29: ⌥⌘C and a mark's menu alone
/// were not found): under the selection's end, over it where the screen has no line left.
pub fn render_button(
    page: &Page,
    engine: &Engine,
    m: Metrics,
    gutter: f32,
    cx: &mut Context<Page>,
) -> Option<AnyElement> {
    if page.comment.is_some() || page.selecting() {
        return None;
    }
    let (start, end) = picked(engine)?;
    let (offset, rows, cols) = {
        let term = engine.term.lock();
        let grid = term.grid();
        (
            grid.display_offset() as i32,
            grid.screen_lines() as i32,
            grid.columns(),
        )
    };
    let (row, column) = button_at(
        (start.line.0 + offset, end.line.0 + offset),
        end.column.0,
        (rows, cols),
        (BUTTON / m.cell_w).ceil() as usize,
    )?;
    let weak = cx.weak_entity();
    Some(
        div()
            .absolute()
            .left(gpui::px(gutter + column as f32 * m.cell_w))
            .top(gpui::px(row as f32 * m.cell_h + 2.))
            .occlude()
            .cursor_default()
            // The screen under it would let the selection go.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                components::button_with(
                    "tm-comment-here",
                    Kind::Agent,
                    Size::Row,
                    Some("message"),
                    "Comment",
                )
                .tip_two("Comment for Claude", crate::own("⌥⌘C", "⌥⇧⌘C"))
                .on_click(move |_, _, cx| {
                    weak.update(cx, open).ok();
                }),
            )
            .into_any_element(),
    )
}

/// How wide Comment is, near enough to keep it on the screen.
const BUTTON: f32 = 100.;

/// Where Comment stands for a selection on the screen's rows `from` to `to` that ends at `column`: the row under it, else
/// the row over it, else the last; `wide` columns kept to its right. `None` with the selection scrolled away.
fn button_at(
    (from, to): (i32, i32),
    column: usize,
    (rows, cols): (i32, usize),
    wide: usize,
) -> Option<(i32, usize)> {
    if to < 0 || from >= rows {
        return None;
    }
    let row = match (to + 1 < rows, from > 0) {
        (true, _) => to + 1,
        (false, true) => from - 1,
        (false, false) => rows - 1,
    };
    Some((row, (column + 1).min(cols.saturating_sub(wide))))
}

/// The card on mark `id`'s output.
pub fn open_on_mark(page: &mut Page, id: u32, cx: &mut Context<Page>) {
    let Some(engine) = page.engine(cx) else {
        return;
    };
    let Some((_, from, to)) = crate::marks::output_of(&engine, id) else {
        return;
    };
    if to < from {
        return;
    }
    crate::marks::select_output(page, id, cx);
    open_on(page, from, to, cx);
}

/// The card on lines `from` to `to`.
fn open_on(page: &mut Page, from: Line, to: Line, cx: &mut Context<Page>) {
    let Some(engine) = page.engine(cx) else {
        return;
    };
    let from = from.max(to - (MOST_LINES as i32 - 1));
    let cols = engine.term.lock().grid().columns();
    let text = engine.text(
        Point::new(from, Column(0)),
        Point::new(to, Column(cols - 1)),
    );
    let text = text.trim_end().to_owned();
    // The command whose output they are: the last mark at or above the first line.
    let command = {
        let term = engine.term.lock();
        let top = Line(-(term.grid().history_size() as i32));
        let marks = crate::engine::marks_in(&term, top, from);
        drop(term);
        let id = marks.last().map(|(_, id)| *id);
        let all = page.terminal(cx).map(|t| t.marks()).unwrap_or_default();
        id.and_then(|id| all.into_iter().find(|m| m.id == id)?.command)
    };
    let folder = page
        .terminal(cx)
        .map(|t| home_relative(&t.here()))
        .unwrap_or_default();
    page.comment = Some(Card {
        from,
        to,
        text,
        command,
        folder,
        session: None,
        body: String::new(),
        area: Area::new(String::new()),
    });
    page.frame.take_keyboard(INPUT, cx);
    page.focused = false;
    cx.notify();
}

impl Page {
    /// A key in the card's composer: ↵ sends, ⇧↵ a new line, esc closes.
    pub fn comment_key(
        &mut self,
        e: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Typed {
        let Some(card) = &mut self.comment else {
            return Typed::Leave;
        };
        let k = &e.keystroke;
        match k.key.as_str() {
            "escape" => {
                self.comment = None;
                self.take_keys(cx);
                return Typed::Leave;
            }
            "enter" if !k.modifiers.shift => {
                self.send_comment(cx);
                return Typed::Leave;
            }
            _ => {}
        }
        // The request composer's helper keys: ⌘B, ⌘⇧E, ⌘⇧K.
        let helper = match (k.key.as_str(), k.modifiers.secondary(), k.modifiers.shift) {
            ("b", true, false) => Some(Helper::Bold),
            ("e", true, true) => Some(Helper::Code),
            ("k", true, true) => Some(Helper::Link),
            _ => None,
        };
        if let Some(h) = helper {
            self.apply_helper(h, cx);
            return Typed::Kept;
        }
        match input::edit_text(&mut card.area.edit, k, cx) {
            Edit::Enter { .. } => card.area.edit.insert("\n"),
            Edit::Ignored => return Typed::Kept,
            _ => {}
        }
        card.body = card.area.edit.text().to_owned();
        cx.notify();
        Typed::Kept
    }

    /// A writing helper of the card's tools on its selection or at its caret, as the request's composer applies it.
    pub fn apply_helper(&mut self, h: Helper, cx: &mut Context<Self>) {
        let Some(card) = &mut self.comment else {
            return;
        };
        artoo_plugin_sdk::core::markdown::apply(&mut card.area.edit, h);
        card.body = card.area.edit.text().to_owned();
        cx.notify();
    }

    /// Send: the comment added and sent at once to its chat, the card gone, a toast `Sent to Claude` with Show.
    pub fn send_comment(&mut self, cx: &mut Context<Self>) {
        let Some(card) = self.comment.take() else {
            return;
        };
        let body = card.body.trim().to_owned();
        if body.is_empty() {
            self.comment = Some(card);
            return;
        }
        let Some(t) = self.terminal(cx) else {
            return;
        };
        let lines = (card.to.0 - card.from.0 + 1).max(1) as usize;
        let data = json!({
            "id": t.id,
            "terminal": t.name,
            "lines": lines,
            "command": card.command,
            "folder": card.folder,
            "text": card.text,
        })
        .to_string();
        let agents = self.frame.services().get::<Rc<dyn Agents>>();
        let (Some(on), Some(agents)) = (places::on(cx, KIND, &data), agents) else {
            self.frame
                .error("Comments for Claude are not here".into(), cx);
            return;
        };
        let id = agents.add_comment(places::note(on, body.clone()), cx);
        let root = self.root.clone();
        let left = match &card.session {
            Some(session) => agents
                .send_to(vec![id], session, "", &root, &root, cx)
                .map(|_| vec![id])
                .unwrap_or_default(),
            None => agents.send(vec![id], &root, cx),
        };
        if left.is_empty() {
            // A toast, nothing on the terminal (the owner, 2026-12-22: The Design's 188 card dropped).
            self.show_sent(&body, cx);
        } else {
            // No chat took it: the Agents window asks which.
            self.frame
                .show_tool(Some(artoo_plugin_sdk::agents::view::WINDOW), cx);
        }
        if let Some(e) = self.engine(cx) {
            e.term.lock().selection = None;
        }
        self.take_keys(cx);
        cx.notify();
    }

    /// The toast `Sent to Claude`, the comment's first line under it, Show opening the Agents window.
    pub fn show_sent(&mut self, body: &str, cx: &mut Context<Self>) {
        let mut toast = Toast::new("Sent to Claude");
        toast.about = body.lines().next().map(str::to_owned);
        toast.tone = Some(artoo_plugin_sdk::kit::toast::Tone::Success);
        toast.button = Some(("Show", Box::new(crate::ShowAgents)));
        self.frame.toast(toast, cx);
    }

    fn session_menu(&mut self, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        let Some(agents) = self.frame.services().get::<Rc<dyn Agents>>() else {
            return;
        };
        let weak = cx.weak_entity();
        let picked = self.chat_of(cx).map(|(s, _)| s);
        let items: Vec<MenuItem> = agents
            .chats(cx)
            .iter()
            .filter(|c| c.project == self.root || c.repo == self.root)
            .map(|c| {
                let session = c.session.clone();
                let weak = weak.clone();
                let title = if c.title.is_empty() {
                    c.agent.clone()
                } else {
                    c.title.clone()
                };
                MenuItem::new(title, move |_, cx| {
                    let session = session.clone();
                    weak.update(cx, |p, cx| {
                        if let Some(card) = &mut p.comment {
                            card.session = Some(session);
                        }
                        cx.notify();
                    })
                    .ok();
                })
                .icon("bot")
                .quiet(c.branch.clone())
                .checked(picked.as_deref() == Some(c.session.as_str()))
            })
            .collect();
        if items.is_empty() {
            self.frame.menu(
                at,
                vec![vec![MenuItem::off("No Claude session in this project")]],
                cx,
            );
            return;
        }
        self.frame.menu(at, vec![items], cx);
    }

    /// The chat the comment goes to, and its title: picked, else the project's.
    fn chat_of(&self, cx: &App) -> Option<(String, String)> {
        let agents = self.frame.services().get::<Rc<dyn Agents>>()?;
        let card = self.comment.as_ref()?;
        let chats = agents.chats(cx);
        let title = |c: &artoo_plugin_sdk::agents::bus::Chat| {
            if c.title.is_empty() {
                c.agent.clone()
            } else {
                c.title.clone()
            }
        };
        if let Some(s) = &card.session {
            let c = chats.iter().find(|c| &c.session == s)?;
            return Some((c.session.clone(), title(c)));
        }
        let branch = self.terminal(cx).and_then(|t| store::branch_of(&t.here()));
        let c = agents.route_of(branch.as_deref(), Path::new(&self.root), cx)?;
        Some((c.session.clone(), title(&c)))
    }
}

/// The card, under the lines it is on.
/// `c` at opacity `a`: a chip's wash in a colour of the theme.
fn tint(c: gpui::Rgba, a: f32) -> gpui::Hsla {
    gpui::Hsla::from(c).opacity(a)
}

pub fn render(page: &Page, _: &mut Window, cx: &mut Context<Page>) -> Option<AnyElement> {
    let card = page.comment.as_ref()?;
    let m = page.metrics?;
    let engine = page.engine(cx)?;
    let offset = engine.term.lock().grid().display_offset() as i32;
    let rows = engine.term.lock().grid().screen_lines() as i32;
    let below = (card.to.0 + offset + 1).clamp(1, rows.max(1));
    let top = 36. + 10. + below as f32 * m.cell_h + 4.;
    let name = page
        .terminal(cx)
        .map(|t| t.name.clone())
        .unwrap_or_default();
    let lines = (card.to.0 - card.from.0 + 1).max(1) as usize;
    let chat = page.chat_of(cx);
    let weak = cx.weak_entity();
    let (menu, send, cancel) = (weak.clone(), weak.clone(), weak.clone());
    // The request composer's writing tools (The Design's 174): bold, code, link, a list.
    let tools = [Helper::Bold, Helper::Code, Helper::Link, Helper::Bullet].map(|h| {
        let (glyph, tip) = artoo_plugin_sdk::kit::markdown::helper_look(h);
        let weak = weak.clone();
        artoo_plugin_sdk::kit::components::icon_button(
            gpui::SharedString::from(format!("tm-comment-{glyph}")),
            glyph,
            artoo_plugin_sdk::kit::components::Size::Row,
        )
        .tip(tip)
        .on_click(move |_, _, cx| {
            weak.update(cx, |p, cx| p.apply_helper(h, cx)).ok();
        })
    });
    // The chat it goes to a chip in the agent's colour, as the request's composer has it (Design round 75, B2).
    let session = div()
        .id("tm-comment-chat")
        .flex()
        .items_center()
        .gap(px(5.))
        .px(px(6.))
        .h(px(22.))
        .rounded(px(5.))
        .border_1()
        .border_color(tint(theme::agent(), 0.35))
        .bg(tint(theme::agent(), 0.12))
        .cursor_pointer()
        .hover(|s| s.bg(tint(theme::agent(), 0.2)))
        .child(icons::icon("bot").size(px(12.)).text_color(theme::agent()))
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme::muted())
                .max_w(px(220.))
                .overflow_hidden()
                .whitespace_nowrap()
                .child(
                    chat.as_ref()
                        .map(|(_, t)| t.clone())
                        .unwrap_or_else(|| "No Claude session".into()),
                ),
        )
        .child(
            icons::icon("chevron-down")
                .size(px(12.))
                .text_color(theme::muted()),
        )
        .tip("The chat it goes to")
        .on_mouse_down(MouseButton::Left, move |e, _, cx| {
            cx.stop_propagation();
            let at = e.position;
            menu.update(cx, |p, cx| p.session_menu(at, cx)).ok();
        });
    let field = card.area.field_of(
        &card.body,
        true,
        "Message Claude…",
        true,
        |p: &mut Page| p.comment.as_mut().map(|c| &mut c.area),
        weak.clone(),
    );
    Some(
        div()
            .absolute()
            .top(gpui::px(top))
            .left(px(14.))
            .child(input_box(
                artoo_plugin_sdk::kit::components::floating_card()
                    .id("tm-comment")
                    .occlude()
                    // Edged in the agent's colour, as a comment for the agent is (The Design's 174).
                    .border_1()
                    .border_color(tint(theme::agent(), 0.5))
                    .w(px(520.))
                    .flex()
                    .flex_col()
                    // Chips for what it quotes and the chat it goes to (Design round 75, B2).
                    .child(
                        div()
                            .px(px(10.))
                            .pt(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .px(px(6.))
                                    .h(px(22.))
                                    .rounded(px(5.))
                                    .border_1()
                                    .border_color(theme::border())
                                    .text_size(px(12.))
                                    .child(
                                        icons::icon("terminal")
                                            .size(px(12.))
                                            .text_color(theme::muted()),
                                    )
                                    .child(div().text_color(theme::text()).child(name))
                                    .child(
                                        div()
                                            .text_color(theme::muted())
                                            .child(format!("· {}", lines_words(lines))),
                                    ),
                            )
                            .child(session),
                    )
                    .child(
                        div()
                            .px(px(12.))
                            .py(px(8.))
                            .text_size(px(13.))
                            .min_h(px(40.))
                            .child(field),
                    )
                    // The tools, then × and Send at its foot, Send in the agent's colour.
                    .child(
                        div()
                            .px(px(10.))
                            .pb(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(div().flex().items_center().gap(px(1.)).children(tools))
                            .child(div().flex_1())
                            .child(
                                artoo_plugin_sdk::kit::components::icon_button(
                                    "tm-comment-cancel",
                                    "x",
                                    artoo_plugin_sdk::kit::components::Size::Row,
                                )
                                .tip_two("Cancel", "esc")
                                .on_click(move |_, _, cx| {
                                    cancel
                                        .update(cx, |p, cx| {
                                            p.comment = None;
                                            cx.notify()
                                        })
                                        .ok();
                                }),
                            )
                            .child(
                                div()
                                    .id("tm-comment-send")
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .h(px(24.))
                                    .px(px(10.))
                                    .rounded(px(5.))
                                    .bg(theme::agent())
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::on_accent())
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.9))
                                    .child(
                                        icons::icon("send")
                                            .size(px(12.))
                                            .text_color(theme::on_accent()),
                                    )
                                    .child("Send")
                                    .tip_two("Send to Claude", "⌘↵")
                                    .on_click(move |_, _, cx| {
                                        send.update(cx, |p, cx| p.send_comment(cx)).ok();
                                    }),
                            ),
                    ),
                INPUT,
                &page.frame,
            ))
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_stands_by_the_selection_and_never_off_the_screen() {
        let at = |rows, column| button_at(rows, column, (24, 80), 12);
        assert_eq!(at((3, 5), 10), Some((6, 11)));
        assert_eq!(at((3, 5), 79), Some((6, 68)));
        // Ends on the last row: over it; the whole screen: on its last.
        assert_eq!(at((20, 23), 4), Some((19, 5)));
        assert_eq!(at((-40, 23), 4), Some((23, 5)));
        // Scrolled away.
        assert_eq!(at((-9, -2), 4), None);
        assert_eq!(at((24, 30), 4), None);
    }

    #[test]
    fn lines_are_counted_in_words() {
        assert_eq!(lines_words(1), "1 line");
        assert_eq!(lines_words(3), "3 lines");
    }
}
