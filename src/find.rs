//! ⌘F over a terminal (Design round 33, F1): Code's find bar over the last 10 000 lines — match case, whole word,
//! a regular expression; every hit marked, the one picked solid; ↵ and ⇧↵ (↓ ↑) step through them, esc closes.

use crate::engine::{Engine, SCROLLBACK};
use crate::page::Page;
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Boundary, Column, Direction, Line, Point, Side};
use alacritty_terminal::term::search::RegexSearch;
use artoo_plugin_sdk::gpui::{AnyElement, Context, KeyDownEvent, Window, div, prelude::*};
use artoo_plugin_sdk::kit::hover::Hover;
use artoo_plugin_sdk::kit::input::{self, Area, Edit};
use artoo_plugin_sdk::kit::{ROW_RADIUS, icons, keys, px, theme};
use artoo_plugin_sdk::shell::{Typed, input_box};
use std::rc::Rc;

/// The find bar's field.
pub const INPUT: &str = "terminal.find";

/// The most hits marked.
const MOST: usize = 2000;

#[derive(Default)]
pub struct Find {
    pub query: String,
    pub area: Area,
    pub case: bool,
    pub word: bool,
    pub regex: bool,
    pub hits: Rc<Vec<(Point, Point)>>,
    pub current: Option<usize>,
    /// The expression does not read.
    pub bad: bool,
}

impl Page {
    /// ⌘F: the find bar, its field with the keys; the selection, on one line, what it finds.
    pub fn open_find(&mut self, cx: &mut Context<Self>) {
        if self.shown.is_none() {
            return;
        }
        let picked = self
            .selected(cx)
            .filter(|s| !s.contains('\n') && s.len() < 200);
        let find = self.find.get_or_insert_with(Find::default);
        if let Some(text) = picked {
            find.query = text.clone();
            find.area = Area::new(text);
        }
        self.frame.take_keyboard(INPUT, cx);
        self.focused = false;
        self.refind(cx);
        cx.notify();
    }

    pub fn close_find(&mut self, cx: &mut Context<Self>) {
        if self.find.take().is_some() {
            self.frame.leave_keyboard(INPUT, cx);
            self.take_keys(cx);
            cx.notify();
        }
    }

    /// A key in the find bar's field.
    pub fn find_key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) -> Typed {
        let Some(find) = &mut self.find else {
            return Typed::Leave;
        };
        let k = &e.keystroke;
        match k.key.as_str() {
            "escape" => {
                self.close_find(cx);
                return Typed::Leave;
            }
            "enter" => {
                self.step_find(!k.modifiers.shift, cx);
                return Typed::Kept;
            }
            "down" => {
                self.step_find(true, cx);
                return Typed::Kept;
            }
            "up" => {
                self.step_find(false, cx);
                return Typed::Kept;
            }
            _ => {}
        }
        // Code's switches, ⌥C ⌥W ⌥R (⌥⌘ too): never typed into the field as ç ∑ ®.
        if k.modifiers.alt && !k.modifiers.control && matches!(k.key.as_str(), "c" | "w" | "r") {
            match k.key.as_str() {
                "c" => find.case = !find.case,
                "w" => find.word = !find.word,
                _ => find.regex = !find.regex,
            }
            self.refind(cx);
            return Typed::Kept;
        }
        if let Edit::Changed = input::edit(&mut find.query, &mut find.area.edit, k, cx) {
            self.refind(cx);
        }
        cx.notify();
        Typed::Kept
    }

    /// The hits found again: the query, its switches or the screen changed.
    pub fn refind(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine(cx) else {
            return;
        };
        let Some(find) = &mut self.find else {
            return;
        };
        let before = find.current.and_then(|i| find.hits.get(i).copied());
        // Smart case: a capital in the words matches case, as Match case would (The Design's 181: FAILED, 1 of 3).
        let case = find.case || find.query.chars().any(char::is_uppercase);
        let (hits, bad) = search(&engine, &find.query, case, find.word, find.regex);
        find.bad = bad;
        // The hit picked stays picked; else the first on screen, or the nearest above it.
        let top = Line(-(engine.term.lock().grid().display_offset() as i32));
        find.current = before
            .and_then(|b| hits.iter().position(|h| *h == b))
            .or_else(|| hits.iter().position(|(a, _)| a.line >= top))
            .or_else(|| (!hits.is_empty()).then(|| hits.len() - 1));
        let moved = before != find.current.and_then(|i| hits.get(i).copied());
        find.hits = Rc::new(hits);
        if moved {
            self.reveal_hit(&engine);
        }
        cx.notify();
    }

    /// ↵ (`forward`) or ⇧↵: the next or the previous hit.
    pub fn step_find(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(engine) = self.engine(cx) else {
            return;
        };
        let Some(find) = &mut self.find else {
            return;
        };
        let n = find.hits.len();
        if n == 0 {
            return;
        }
        find.current = Some(match (find.current, forward) {
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
            (None, true) => 0,
            (None, false) => n - 1,
        });
        self.reveal_hit(&engine);
        cx.notify();
    }

    fn reveal_hit(&self, engine: &Engine) {
        let Some(find) = &self.find else {
            return;
        };
        let Some((start, _)) = find.current.and_then(|i| find.hits.get(i).copied()) else {
            return;
        };
        let mut term = engine.term.lock();
        let rows = term.grid().screen_lines() as i32;
        let offset = term.grid().display_offset() as i32;
        let row = start.line.0 + offset;
        if (0..rows).contains(&row) {
            return;
        }
        // The hit a third down the screen.
        let want = (-(start.line.0) + rows / 3).max(0);
        term.scroll_display(Scroll::Delta(want - offset));
    }
}

/// Every hit of `query` in the grid and its history, oldest first, and whether the expression failed to read.
pub fn search(
    engine: &Engine,
    query: &str,
    case: bool,
    word: bool,
    regex: bool,
) -> (Vec<(Point, Point)>, bool) {
    if query.is_empty() {
        return (Vec::new(), false);
    }
    let body = if regex {
        query.to_owned()
    } else {
        escape(query)
    };
    let body = if word {
        format!(r"\b(?:{body})\b")
    } else {
        body
    };
    let pattern = if case {
        format!("(?-i){body}")
    } else {
        format!("(?i){body}")
    };
    let Ok(mut re) = RegexSearch::new(&pattern) else {
        return (Vec::new(), true);
    };
    let term = engine.term.lock();
    let grid = term.grid();
    let start = Point::new(Line(-(grid.history_size() as i32)), Column(0));
    let mut hits: Vec<(Point, Point)> = Vec::new();
    let mut origin = start;
    let mut side = Side::Left;
    while hits.len() < MOST {
        let Some(m) = term.search_next(
            &mut re,
            origin,
            Direction::Right,
            side,
            Some(SCROLLBACK + 200),
        ) else {
            break;
        };
        let (a, b) = (*m.start(), *m.end());
        // Round the grid and back to the first: done.
        if hits.last().is_some_and(|(la, _)| a <= *la) {
            break;
        }
        hits.push((a, b));
        // The next one starts after this one's last cell: from its end, the search finds it again.
        origin = b.add(&*term, Boundary::None, 1);
        side = Side::Left;
    }
    (hits, false)
}

/// `query` as a literal expression.
fn escape(query: &str) -> String {
    let mut out = String::with_capacity(query.len() * 2);
    for c in query.chars() {
        if "\\.+*?()|[]{}^$#&-~".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The find bar, at the screen's top right.
pub fn render_bar(page: &Page, cx: &mut Context<Page>) -> Option<AnyElement> {
    let find = page.find.as_ref()?;
    let weak = cx.weak_entity();
    // Code's find bar (F1): one row under the pane bar, laid over the screen's first line so the shell is not resized.
    let option = |id: &'static str,
                  label: &'static str,
                  on: bool,
                  tip: &'static str,
                  key: &'static str,
                  f: fn(&mut Find)| {
        let weak = weak.clone();
        div()
            .id(id)
            .flex_none()
            .min_w(px(22.))
            .h(px(18.))
            .px(px(4.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(ROW_RADIUS))
            .font_family(theme::code_font())
            .text_size(px(11.))
            .cursor_pointer()
            .when(on, |s| s.bg(theme::selected()).text_color(theme::text()))
            .when(!on, |s| {
                s.text_color(theme::faint())
                    .hover(|s| s.bg(theme::hover()).text_color(theme::text()))
            })
            .child(label)
            .tip_two(tip, key)
            .on_click(move |_, _, cx| {
                weak.update(cx, |p, cx| {
                    if let Some(find) = &mut p.find {
                        f(find);
                    }
                    p.refind(cx);
                })
                .ok();
            })
    };
    let square = |id: &'static str,
                  glyph: &'static str,
                  tip: String,
                  run: fn(&mut Page, &mut Context<Page>)| {
        let weak = weak.clone();
        artoo_plugin_sdk::kit::components::icon_button(
            id,
            glyph,
            artoo_plugin_sdk::kit::components::Size::Inner,
        )
        .tip(tip)
        .on_click(move |_, _, cx| {
            weak.update(cx, run).ok();
        })
    };
    let (count, tip) = match (find.bad, find.hits.len(), find.current) {
        (true, ..) => ("Not a regular expression".to_owned(), String::new()),
        (_, 0, _) if find.query.is_empty() => (String::new(), String::new()),
        (_, 0, _) => ("No matches".to_owned(), String::new()),
        (_, n, Some(i)) => (
            format!("{} of {n}", i + 1),
            keys::text(&format!("{} of {n} · ↵ next, ⇧↵ previous", i + 1)).into_owned(),
        ),
        (_, n, None) => (n.to_string(), String::new()),
    };
    let missed = find.bad || count == "No matches";
    let field = find.area.field_of(
        &find.query,
        true,
        "Find in this terminal",
        false,
        |p: &mut Page| p.find.as_mut().map(|f| &mut f.area),
        weak.clone(),
    );
    // A row of its own between the head and the output, the output under it (The Design's 181), not over its first lines.
    Some(
        div()
            .flex_none()
            .child(input_box(
                div()
                    .id("tm-find")
                    .occlude()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(10.))
                    .py(px(6.))
                    .bg(theme::editor())
                    .border_b_1()
                    .border_color(theme::island_border())
                    // A bar under the head, its field flush with it; the count, the arrows, the options and the
                    // close after it, quiet (Design round 82, B3).
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_2()
                            .h(px(24.))
                            .cursor_text()
                            .child(
                                icons::icon("search")
                                    .size(px(14.))
                                    .text_color(theme::faint()),
                            )
                            .child(div().flex_1().min_w_0().child(field)),
                    )
                    .child(
                        div()
                            .id("tm-find-count")
                            .flex_none()
                            .text_size(px(12.))
                            .text_color(if missed {
                                theme::removed()
                            } else {
                                theme::faint()
                            })
                            .child(count)
                            .when(!tip.is_empty(), |d| d.tip(tip)),
                    )
                    .child(square(
                        "tm-find-up",
                        "arrow-up",
                        keys::text("Previous  ⇧↵").into_owned(),
                        |p, cx| p.step_find(false, cx),
                    ))
                    .child(square(
                        "tm-find-down",
                        "arrow-down",
                        keys::text("Next  ↵").into_owned(),
                        |p, cx| p.step_find(true, cx),
                    ))
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .child(option(
                                "tm-find-case",
                                "Aa",
                                find.case,
                                "Match case",
                                "⌥C",
                                |f| f.case = !f.case,
                            ))
                            .child(option(
                                "tm-find-word",
                                "W",
                                find.word,
                                "Whole word",
                                "⌥W",
                                |f| f.word = !f.word,
                            ))
                            .child(option(
                                "tm-find-re",
                                ".*",
                                find.regex,
                                "Regular expression",
                                "⌥R",
                                |f| f.regex = !f.regex,
                            )),
                    )
                    .child(square(
                        "tm-find-x",
                        "x",
                        keys::text("Close  esc").into_owned(),
                        |p, cx| p.close_find(cx),
                    )),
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
    fn a_literal_query_is_escaped() {
        assert_eq!(escape("a.b(c)"), r"a\.b\(c\)");
    }
}
