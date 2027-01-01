//! A command's mark (Design round 34, B1–B3): a quiet dot at each prompt, the failed one red, its tooltip saying how
//! it ended; ⌘↑ ⌘↓ step between them; the command pinned over its long output; a mark's menu — Comment for Claude…,
//! Copy output, Run again, Save as command…, Select output. And the strip of what stopped when Artoo quit (round 33,
//! N4), drawn over the two lines kept for it.

use crate::engine::{self, Engine, Mark, RESTORED};
use crate::grid::{Metrics, Screen};
use crate::page::{Page, ago, clock, took};
use crate::store::{Restored, Store};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use artoo_plugin_sdk::gpui::{
    self, AnyElement, App, ClipboardItem, Context, MouseButton, MouseDownEvent, Window, div,
    prelude::*,
};
use artoo_plugin_sdk::kit::hover::Hover;
use artoo_plugin_sdk::kit::{icons, px, theme};
use artoo_plugin_sdk::shell::MenuItem;
use std::sync::Arc;

/// The mark whose prompt is on line `line` (any of its lines).
pub fn of_line(engine: &Engine, line: Line) -> Option<u32> {
    let term = engine.term.lock();
    engine::mark_at(&term, line)
}

/// Where mark `id`'s prompt starts and where its output is: from the line after the prompt to the line before the
/// next prompt (or the cursor's, while it runs).
pub fn output_of(engine: &Engine, id: u32) -> Option<(Line, Line, Line)> {
    let term = engine.term.lock();
    let grid = term.grid();
    let top = Line(-(grid.history_size() as i32));
    let bottom = Line(grid.screen_lines() as i32 - 1);
    let all = engine::marks_in(&term, top, bottom);
    let at = all.iter().position(|(_, m)| *m == id)?;
    let start = all[at].0;
    let mut end_prompt = start;
    while end_prompt < bottom && engine::mark_at(&term, end_prompt + 1) == Some(id) {
        end_prompt += 1;
    }
    let from = end_prompt + 1;
    let to = match all.get(at + 1) {
        Some((next, _)) => *next - 1,
        None => grid.cursor.point.line,
    };
    Some((start, from, to.max(from - 1)))
}

/// The text of mark `id`'s output.
pub fn output_text(engine: &Engine, id: u32) -> Option<String> {
    let (_, from, to) = output_of(engine, id)?;
    if to < from {
        return Some(String::new());
    }
    let cols = engine.term.lock().grid().columns();
    let text = engine.text(
        Point::new(from, Column(0)),
        Point::new(to, Column(cols - 1)),
    );
    Some(text.trim_end().to_owned())
}

/// The mark's command and how it ended, as its tooltip says it (The Design's 185): `./gradlew test`, `exit 1 · 14 s ·
/// 10:47`.
pub fn tip_of(m: &Mark) -> (String, String) {
    let title = m.command.clone().unwrap_or_else(|| "A command".into());
    let how = match (m.exit, m.running()) {
        (_, true) => Some("running".to_owned()),
        (Some(c), _) if c != 0 => Some(format!("exit {c}")),
        _ => None,
    };
    let when = match (m.started, m.ended) {
        (Some(s), Some(e)) => Some(format!(
            "{} · {}",
            took(e.duration_since(s).unwrap_or_default()),
            clock(e)
        )),
        (Some(s), None) => Some(format!("since {}", clock(s))),
        _ => None,
    };
    let line = [how, when]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    (title, line)
}

/// ⌘↑ (`up`) or ⌘↓: the previous or the next command's prompt at the top of the screen.
pub fn step(page: &mut Page, up: bool, cx: &mut Context<Page>) {
    let Some(engine) = page.engine(cx) else {
        return;
    };
    let mut term = engine.term.lock();
    let grid = term.grid();
    let offset = grid.display_offset() as i32;
    let top_line = Line(-offset);
    let all = engine::marks_in(
        &term,
        Line(-(grid.history_size() as i32)),
        Line(grid.screen_lines() as i32 - 1),
    );
    let target = if up {
        all.iter()
            .rev()
            .find(|(l, _)| *l < top_line)
            .map(|(l, _)| *l)
    } else {
        all.iter().find(|(l, _)| *l > top_line).map(|(l, _)| *l)
    };
    match target {
        Some(line) => {
            let want = (-line.0).max(0);
            term.scroll_display(Scroll::Delta(want - offset));
        }
        None if !up => term.scroll_display(Scroll::Bottom),
        None => {}
    }
    drop(term);
    cx.notify();
}

/// Mark `id`'s prompt at the top of the screen.
pub fn go_to(page: &mut Page, id: u32, cx: &mut Context<Page>) {
    let Some(engine) = page.engine(cx) else {
        return;
    };
    let Some((start, _, _)) = output_of(&engine, id) else {
        return;
    };
    let mut term = engine.term.lock();
    let offset = term.grid().display_offset() as i32;
    term.scroll_display(Scroll::Delta((-start.0).max(0) - offset));
    drop(term);
    cx.notify();
}

/// Mark `id`'s output selected (round 34, B3).
pub fn select_output(page: &mut Page, id: u32, cx: &mut Context<Page>) {
    let Some(engine) = page.engine(cx) else {
        return;
    };
    let Some((_, from, to)) = output_of(&engine, id) else {
        return;
    };
    if to < from {
        return;
    }
    let mut term = engine.term.lock();
    let mut sel = Selection::new(
        SelectionType::Lines,
        Point::new(from, Column(0)),
        Side::Left,
    );
    sel.update(Point::new(to, Column(0)), Side::Right);
    term.selection = Some(sel);
    drop(term);
    cx.notify();
}

/// Mark `id`'s command, typed again into the shell (⌘R).
pub fn run_again(page: &mut Page, id: Option<u32>, cx: &mut Context<Page>) {
    let Some(t) = page.terminal(cx) else {
        return;
    };
    let marks = t.marks();
    let mark = match id {
        Some(id) => marks.iter().find(|m| m.id == id),
        None => marks.iter().rev().find(|m| m.command.is_some()),
    };
    let cmd = mark
        .and_then(|m| m.command.clone())
        .or_else(|| t.last.as_ref().map(|l| l.command.clone()));
    let (Some(cmd), Some(tid)) = (cmd, page.shown) else {
        return;
    };
    page.store.update(cx, |s, cx| s.type_line(tid, &cmd, cx));
    page.take_keys(cx);
}

/// A mark's menu: Comment for Claude…, Copy output, Run again, Save as command…, Select output (round 34, B3).
pub fn menu_items(page: &Page, id: u32, cx: &mut Context<Page>) -> Vec<Vec<MenuItem>> {
    let weak = cx.weak_entity();
    let act = |f: fn(&mut Page, u32, &mut Context<Page>)| {
        let weak = weak.clone();
        move |_: &mut Window, cx: &mut App| {
            weak.update(cx, |p, cx| f(p, id, cx)).ok();
        }
    };
    let _ = page;
    let mut comment =
        MenuItem::new("Comment for Claude…", act(crate::comment::open_on_mark)).icon("message");
    comment.key = crate::own("⌥⌘C", "⌥⇧⌘C");
    let copy = MenuItem::new(
        "Copy output",
        act(|p, id, cx| {
            if let Some(engine) = p.engine(cx)
                && let Some(text) = output_text(&engine, id)
            {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
        }),
    )
    .icon("copy");
    let mut again =
        MenuItem::new("Run again", act(|p, id, cx| run_again(p, Some(id), cx))).icon("rotate-ccw");
    again.key = crate::own("⌘R", "⇧⌘R");
    let save = MenuItem::new(
        "Save as command…",
        act(|p, id, cx| crate::save::open_from_mark(p, Some(id), cx)),
    )
    .icon(crate::glyphs::BOOKMARK_PLUS);
    let select =
        MenuItem::new("Select output", act(select_output)).icon(crate::glyphs::TEXT_SELECT);
    // Select output apart, under a rule, as the design draws it.
    vec![vec![comment, copy, again, save], vec![select]]
}

/// What is drawn over the screen: the marks' gutter, the command pinned over its output, the restored strip.
pub fn render_over(
    page: &Page,
    engine: &Arc<Engine>,
    m: Metrics,
    gutter: f32,
    restored: Option<&Restored>,
    cx: &mut Context<Page>,
) -> Vec<AnyElement> {
    let (marks, strip, pinned) = placed(engine);
    let mut out = Vec::new();
    let shared: Vec<Mark> = engine
        .shared
        .lock()
        .map(|s| s.marks.clone())
        .unwrap_or_default();
    let mark = |id: u32| shared.iter().find(|m| m.id == id).cloned();
    if gutter > 0. {
        for (row, id) in &marks {
            let Some(mk) = mark(*id) else {
                continue;
            };
            let failed = mk.exit.is_some_and(|c| c != 0);
            let (title, line) = tip_of(&mk);
            let weak = cx.weak_entity();
            let id = *id;
            let y = *row as f32 * m.cell_h;
            let glyph: AnyElement = if failed {
                icons::icon("circle-x")
                    .size(gpui::px(10.))
                    .text_color(theme::removed())
                    .into_any_element()
            } else {
                div()
                    .size(gpui::px(5.))
                    .rounded_full()
                    .bg(theme::faint())
                    .into_any_element()
            };
            out.push(
                div()
                    .id(("tm-mark", id as usize))
                    .absolute()
                    .left(gpui::px(-3.))
                    .top(gpui::px(y))
                    .w(gpui::px(gutter + 2.))
                    .h(gpui::px(m.cell_h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(glyph)
                    .tip_two(title, line)
                    .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        let at = e.position;
                        weak.update(cx, |p, cx| {
                            let groups = menu_items(p, id, cx);
                            // The command and its output lit under the menu (The Design's 195).
                            p.menu_band = (p.engine(cx).and_then(|e| output_of(&e, id)))
                                .map(|(start, _, to)| (start, to));
                            cx.notify();
                            p.frame.menu(at, groups, cx);
                        })
                        .ok();
                    })
                    .into_any_element(),
            );
        }
    }
    // The command pinned over its long output (round 34, B2).
    if let Some((line, id)) = pinned
        && let Some(mk) = mark(id)
    {
        let now = crate::clock::now();
        let since = mk.started.map(clock).unwrap_or_default();
        // Running: when it started and how long since, `10:39 · 12m` (The Design's 186).
        let state = match (mk.running(), mk.started, mk.ended, mk.exit) {
            (true, Some(s), _, _) => format!("{since} · {}", ago(s, now)),
            (_, Some(s), Some(e), Some(c)) if c != 0 => format!(
                "exit {c} · {}",
                took(e.duration_since(s).unwrap_or_default())
            ),
            (_, Some(s), Some(e), _) => took(e.duration_since(s).unwrap_or_default()),
            _ => String::new(),
        };
        let tip_line = match (mk.running(), mk.started) {
            (true, Some(s)) => format!("{since} · {} ago", ago(s, now)),
            _ => format!("{since} · {state}"),
        };
        let weak = cx.weak_entity();
        out.push(
            div()
                .id("tm-pinned")
                .absolute()
                .top(gpui::px(-10.))
                .left(gpui::px(-14.))
                .right(gpui::px(-14.))
                .h(gpui::px(m.cell_h + 8.))
                .pr(gpui::px(14.))
                .flex()
                .items_center()
                .bg(theme::editor())
                .border_b_1()
                .border_color(theme::island_border())
                .cursor_pointer()
                // ↑: a click goes back up to it (The Design's 186).
                .child(
                    div().flex_none().w(gpui::px(14.)).ml(gpui::px(4.)).child(
                        icons::icon("arrow-up")
                            .size(px(12.))
                            .text_color(theme::faint()),
                    ),
                )
                .child(
                    div()
                        .flex_1()
                        .h(gpui::px(m.cell_h))
                        .relative()
                        .child(Screen::line(engine.clone(), line, m, gutter)),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(px(11.))
                        .text_color(theme::faint())
                        .child(state),
                )
                .tip_two("Back to where it started", tip_line)
                .on_click(move |_, _, cx| {
                    weak.update(cx, |p, cx| go_to(p, id, cx)).ok();
                })
                .into_any_element(),
        );
    }
    // What stopped when Artoo quit, over the two lines kept for it.
    if let (Some(row), Some(r)) = (strip, restored) {
        out.push(render_strip(
            page,
            row as f32 * m.cell_h,
            m.cell_h * 2.,
            r,
            cx,
        ));
    }
    out
}

fn render_strip(page: &Page, y: f32, h: f32, r: &Restored, cx: &mut Context<Page>) -> AnyElement {
    let what = r.command.clone();
    let folder = page
        .terminal(cx)
        .map(|t| crate::page::home_relative(&t.folder))
        .unwrap_or_default();
    let weak = cx.weak_entity();
    let again = (r.again && what.is_some()).then(|| {
        let cmd = what.clone().unwrap_or_default();
        // The kit's outlined button, a row's 24, its states the kit's.
        {
            use artoo_plugin_sdk::kit::components::{Kind, Size, button_with};
            button_with(
                "tm-again",
                Kind::Outlined,
                Size::Row,
                Some("rotate-ccw"),
                "Run again",
            )
        }
        .tip_two(
            format!("Run {cmd} again"),
            format!("in {folder}  {}", crate::own("⌘↵", "⇧⌘↵")),
        )
        .on_click(move |_, _, cx| {
            weak.update(cx, run_restored).ok();
        })
    });
    div()
        .absolute()
        .top(gpui::px(y - 2.))
        .left(gpui::px(-14.))
        .right(gpui::px(-14.))
        .h(gpui::px(h))
        .px(gpui::px(14.))
        .flex()
        .items_center()
        .gap(px(8.))
        .bg(theme::panel())
        .border_t_1()
        .border_b_1()
        .border_color(theme::island_border())
        .child(
            icons::icon("square")
                .size(px(13.))
                .text_color(theme::muted()),
        )
        .children(what.clone().map(|w| {
            div()
                .font_family(theme::code_font())
                .text_size(px(12.))
                .text_color(theme::text())
                .child(w)
        }))
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme::muted())
                .child(if what.is_some() {
                    "stopped when Artoo quit"
                } else {
                    "The shell stopped when Artoo quit"
                }),
        )
        // The time right after the words, as The Design has it (178).
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme::faint())
                .child(clock(r.at)),
        )
        .child(div().flex_1())
        .children(again)
        .into_any_element()
}

/// `Run again` on the restored strip (⌘↵): what stopped, typed into the new shell.
pub fn run_restored(page: &mut Page, cx: &mut Context<Page>) {
    let Some(t) = page.terminal(cx) else {
        return;
    };
    let Some(cmd) = t
        .restored
        .as_ref()
        .filter(|r| r.again)
        .and_then(|r| r.command.clone())
    else {
        return;
    };
    let id = t.id;
    page.store.update(cx, |s, cx| s.type_line(id, &cmd, cx));
    page.take_keys(cx);
}

/// The marks on screen (their row and id), the strip's row, and the command to pin: its prompt's line and its id.
/// What `placed` finds on the screen.
type Placed = (Vec<(usize, u32)>, Option<usize>, Option<(Line, u32)>);

fn placed(engine: &Engine) -> Placed {
    let term = engine.term.lock();
    let grid = term.grid();
    let offset = grid.display_offset() as i32;
    let rows = grid.screen_lines();
    let cols = grid.columns();
    let mut marks: Vec<(usize, u32)> = Vec::new();
    let mut strip = None;
    let mut last: Option<u32> = None;
    for r in 0..rows {
        let line = Line(r as i32 - offset);
        let id = engine::mark_at(&term, line);
        if let Some(id) = id
            && last != Some(id)
        {
            marks.push((r, id));
        }
        last = id;
        if strip.is_none() {
            let row = &grid[line];
            let restored = (0..cols.min(4)).any(|c| {
                row[Column(c)]
                    .hyperlink()
                    .is_some_and(|h| h.uri().starts_with(RESTORED))
            });
            if restored {
                strip = Some(r);
            }
        }
    }
    // The command above the screen whose output goes on into it, unless a prompt starts the screen.
    let starts = marks.first().is_some_and(|(r, _)| *r == 0);
    let pinned = (!starts && offset >= 0)
        .then(|| {
            let oldest = -(grid.history_size() as i32);
            let mut l = -offset - 1;
            let mut seen = 0;
            while l >= oldest && seen < 20_000 {
                if let Some(id) = engine::mark_at(&term, Line(l)) {
                    // Its prompt's first line.
                    let mut first = l;
                    while first > oldest && engine::mark_at(&term, Line(first - 1)) == Some(id) {
                        first -= 1;
                    }
                    return Some((Line(first), id));
                }
                l -= 1;
                seen += 1;
            }
            None
        })
        .flatten();
    (marks, strip, pinned)
}

#[allow(dead_code)]
fn _store(_: &Store) {}
