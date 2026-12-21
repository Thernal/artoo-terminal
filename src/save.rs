//! Save as command (Design round 42, S1–S5; round 43): from a mark's menu, ⌘K (the last command) or ⋯ — a form with
//! Name, Runs and Opens in, then one toast, `Saved <name>`, the command its body, with Edit. Without marks the form
//! opens with Runs empty.

use crate::commands::{self, Command};
use crate::page::{Page, home_relative};
use artoo_plugin_sdk::gpui::{
    self, AnyElement, Context, FontWeight, KeyDownEvent, MouseButton, Window, div, prelude::*,
};
use artoo_plugin_sdk::kit::hover::Hover;
use artoo_plugin_sdk::kit::input::{self, Area, Edit};
use artoo_plugin_sdk::kit::toast::Tone;
use artoo_plugin_sdk::kit::{controls, icons, px, theme};
use artoo_plugin_sdk::shell::{MenuItem, Toast, Typed, input_box};
use std::path::PathBuf;

/// The form's fields: they share one input, the one picked typing.
pub const INPUT: &str = "terminal.save";

pub struct Form {
    pub name: String,
    pub name_area: Area,
    pub runs: String,
    pub runs_area: Area,
    pub opens_in: PathBuf,
    /// The field that types: 0 the name, 1 what it runs.
    pub field: usize,
    /// The screen's row it opened under; none, at the top.
    pub row: Option<usize>,
    /// The command it edits, by its name (Edit command, The Design's 205); none for a new one.
    pub editing: Option<String>,
}

/// Edit command (The Design's 205): command `c` in the form, from its menu in New terminal ▾, beside where that menu
/// was; a trash at its foot deletes it.
pub fn open_edit(page: &mut Page, c: &Command, cx: &mut Context<Page>) {
    let mut name_area = Area::new(c.name.clone());
    name_area.edit.select_all();
    page.save = Some(Form {
        name: c.name.clone(),
        name_area,
        runs: c.runs.clone(),
        runs_area: Area::new(c.runs.clone()),
        opens_in: c.opens_in.clone().unwrap_or_else(|| page.root.clone()),
        field: 0,
        row: None,
        editing: Some(c.name.clone()),
    });
    page.frame.take_keyboard(INPUT, cx);
    page.focused = false;
    cx.notify();
}

/// The form, for mark `id`'s command (none: the last command), on the page on screen.
pub fn open_from_mark(page: &mut Page, id: Option<u32>, cx: &mut Context<Page>) {
    let Some(t) = page.terminal(cx) else {
        return;
    };
    let marks = t.marks();
    let mark = match id {
        Some(id) => marks.iter().find(|m| m.id == id).cloned(),
        None => marks.iter().rev().find(|m| m.command.is_some()).cloned(),
    };
    let runs = mark
        .as_ref()
        .and_then(|m| m.command.clone())
        .or_else(|| t.last.as_ref().map(|l| l.command.clone()))
        .unwrap_or_default();
    let opens_in = mark
        .as_ref()
        .and_then(|m| m.folder.clone())
        .unwrap_or_else(|| t.here());
    let name = if runs.is_empty() {
        String::new()
    } else {
        suggested_name(&runs)
    };
    // Under the mark's line when it is on screen.
    let row = mark.and_then(|m| {
        let engine = t.engine.clone()?;
        let (start, _, _) = crate::marks::output_of(&engine, m.id)?;
        let offset = engine.term.lock().grid().display_offset() as i32;
        let r = start.0 + offset;
        (r >= 0).then_some(r as usize + 1)
    });
    let mut name_area = Area::new(name.clone());
    name_area.edit.select_all();
    page.save = Some(Form {
        name,
        name_area,
        runs: runs.clone(),
        runs_area: Area::new(runs.clone()),
        opens_in,
        field: if runs.is_empty() { 1 } else { 0 },
        row,
        editing: None,
    });
    page.frame.take_keyboard(INPUT, cx);
    page.focused = false;
    cx.notify();
}

/// A name for a command from what it runs: `./gradlew :feature:login:test` → `login test`.
pub fn suggested_name(runs: &str) -> String {
    let words: Vec<&str> = runs.split_whitespace().collect();
    let program = crate::store::command_name(runs);
    // A task's last parts say more than the program does.
    let task = words
        .iter()
        .skip(1)
        .find(|w| !w.starts_with('-'))
        .map(|w| w.trim_start_matches(':'));
    match task {
        Some(t) if !t.is_empty() => {
            let parts: Vec<&str> = t.split([':', '/']).filter(|p| !p.is_empty()).collect();
            let tail = &parts[parts.len().saturating_sub(2)..];
            // A test task runs tests: `login tests` (The Design's 197).
            let name = tail.join(" ");
            if name == "test" || name.ends_with(" test") {
                format!("{name}s")
            } else {
                name
            }
        }
        _ => program,
    }
}

impl Page {
    /// A key in the form.
    pub fn save_key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) -> Typed {
        let Some(form) = &mut self.save else {
            return Typed::Leave;
        };
        let k = &e.keystroke;
        match k.key.as_str() {
            "escape" => {
                self.save = None;
                self.take_keys(cx);
                return Typed::Leave;
            }
            "enter" => {
                self.save_now(cx);
                return Typed::Leave;
            }
            "tab" => {
                form.field = 1 - form.field.min(1);
                cx.notify();
                return Typed::Kept;
            }
            _ => {}
        }
        let changed = match form.field {
            0 => input::edit(&mut form.name, &mut form.name_area.edit, k, cx),
            _ => input::edit(&mut form.runs, &mut form.runs_area.edit, k, cx),
        };
        let _ = matches!(changed, Edit::Changed);
        cx.notify();
        Typed::Kept
    }

    /// Save: the command kept for the project, one toast with Edit (round 42, S4).
    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.save.take() else {
            return;
        };
        let (name, runs) = (form.name.trim().to_owned(), form.runs.trim().to_owned());
        if name.is_empty() || runs.is_empty() {
            self.save = Some(form);
            cx.notify();
            return;
        }
        let opens_in = (form.opens_in != self.root).then_some(form.opens_in);
        let c = Command {
            name: name.clone(),
            runs: runs.clone(),
            opens_in,
        };
        match &form.editing {
            Some(old) => commands::replace(&self.root, old, c),
            None => commands::save(&self.root, c),
        }
        let mut toast = Toast::new(format!("Saved {name}"));
        toast.about = Some(runs);
        toast.tone = Some(Tone::Success);
        toast.button = Some(("Edit", Box::new(crate::EditCommands)));
        self.frame.toast(toast, cx);
        self.take_keys(cx);
        cx.notify();
    }

    fn opens_in_menu(&mut self, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        let picked = self.save.as_ref().map(|f| f.opens_in.clone());
        let items = commands::folders(&self.root)
            .into_iter()
            .map(|(path, branch)| {
                let weak = weak.clone();
                let p = path.clone();
                let mut item = MenuItem::new(home_relative(&path), move |_, cx| {
                    weak.update(cx, |page, cx| {
                        if let Some(f) = &mut page.save {
                            f.opens_in = p.clone();
                        }
                        cx.notify();
                    })
                    .ok();
                })
                .checked(picked.as_ref() == Some(&path));
                if let Some(b) = branch {
                    item = item.quiet(b);
                }
                item
            })
            .collect();
        self.frame.menu(at, vec![items], cx);
    }
}

/// The form, under the mark it was opened from.
pub fn render(page: &Page, _: &mut Window, cx: &mut Context<Page>) -> Option<AnyElement> {
    let form = page.save.as_ref()?;
    let m = page.metrics?;
    let weak = cx.weak_entity();
    let top = 36. + 10. + form.row.map_or(0., |r| r as f32 * m.cell_h) + 4.;
    // Edit command beside where New terminal ▾ was, under the tabs (The Design's 205).
    let (left, top) = match form.editing {
        Some(_) => (618., 158.),
        None => (24., top),
    };
    let editing = form.editing.clone();
    let label = |text: &'static str| {
        div()
            .w(px(72.))
            .flex_none()
            .text_size(px(13.))
            .text_color(theme::muted())
            .child(text)
    };
    let field = |n: usize, text: &str, area: &Area, placeholder: &'static str| {
        let (weak, owner) = (weak.clone(), weak.clone());
        let on = form.field == n;
        // The kit's field, a form's 32: its edge the accent while it has the keyboard.
        artoo_plugin_sdk::kit::components::field_frame(("tm-save-field", n), on, 32.)
            .flex_1()
            // The name in the interface's type, what it runs in the code's (The Design's 197).
            .when(n != 0, |d| d.font_family(theme::code_font()))
            .text_size(px(13.))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                weak.update(cx, |p, cx| {
                    if let Some(f) = &mut p.save {
                        f.field = n;
                    }
                    cx.notify();
                })
                .ok();
            })
            .child(area.field_of(
                text,
                on,
                placeholder,
                false,
                if n == 0 {
                    |p: &mut Page| p.save.as_mut().map(|f| &mut f.name_area)
                } else {
                    |p: &mut Page| p.save.as_mut().map(|f| &mut f.runs_area)
                },
                owner,
            ))
    };
    let (menu_page, cancel, save) = (weak.clone(), weak.clone(), weak.clone());
    let opens = div()
        .id("tm-save-opens")
        .flex_1()
        // Its path cut at its front, its folder's name kept, within the card (the owner, 2026-12-05: it ran over).
        .min_w_0()
        .gap(px(6.))
        .h(px(32.))
        .px(px(8.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .border_1()
        .border_color(theme::island_border())
        .bg(theme::editor())
        .cursor_pointer()
        .font_family(theme::code_font())
        .text_size(px(13.))
        .child(
            artoo_plugin_sdk::kit::hover::path("tm-save-opens-path", home_relative(&form.opens_in))
                .flex_1()
                .min_w_0(),
        )
        .child(
            icons::icon("chevron-down")
                .size(px(13.))
                .text_color(theme::muted()),
        )
        .on_mouse_down(MouseButton::Left, move |e, _, cx| {
            let at = e.position;
            menu_page.update(cx, |p, cx| p.opens_in_menu(at, cx)).ok();
        });
    Some(
        div()
            .absolute()
            .top(gpui::px(top))
            .left(px(left))
            .child(input_box(
                artoo_plugin_sdk::kit::components::floating_card()
                    .id("tm-save")
                    .occlude()
                    .w(px(400.))
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text())
                            .child(if editing.is_some() {
                                "Edit command"
                            } else {
                                "Save as command"
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(label("Name"))
                            .child(field(0, &form.name, &form.name_area, "A name")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(label("Runs"))
                            .child(field(1, &form.runs, &form.runs_area, "What it runs")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(label("Opens in"))
                            .child(opens),
                    )
                    .child(
                        div()
                            .pt(px(4.))
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(8.))
                            // Delete, the trash at the foot's start, red (The Design's 205).
                            .children(editing.map(|old| {
                                let weak = weak.clone();
                                div().flex_1().child(
                                    artoo_plugin_sdk::kit::components::button(
                                        "tm-save-delete",
                                        artoo_plugin_sdk::kit::components::Kind::Quiet,
                                        artoo_plugin_sdk::kit::components::Size::Row,
                                    )
                                    .w(px(28.))
                                    .px(px(0.))
                                    .child(
                                        icons::icon("trash")
                                            .size(px(14.))
                                            .text_color(theme::removed()),
                                    )
                                    .tip("Delete")
                                    .on_click(
                                        move |_, _, cx| {
                                            weak.update(cx, |p, cx| {
                                                commands::remove(&p.root, &old);
                                                p.save = None;
                                                p.take_keys(cx);
                                            })
                                            .ok();
                                        },
                                    ),
                                )
                            }))
                            .child(
                                controls::outline_button("Cancel")
                                    .id("tm-save-cancel")
                                    .on_click(move |_, _, cx| {
                                        cancel
                                            .update(cx, |p, cx| {
                                                p.save = None;
                                                p.take_keys(cx);
                                            })
                                            .ok();
                                    }),
                            )
                            .child(
                                controls::bar_button("tm-save-ok", "Save", "", true).on_click(
                                    move |_, _, cx| {
                                        save.update(cx, |p, cx| p.save_now(cx)).ok();
                                    },
                                ),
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
    fn a_command_is_named_after_its_task() {
        assert_eq!(
            suggested_name("./gradlew :feature:login:test"),
            "login tests"
        );
        assert_eq!(suggested_name("make db-up"), "db-up");
        assert_eq!(suggested_name("claude"), "claude");
    }
}
