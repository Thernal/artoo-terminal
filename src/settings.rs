//! Settings → Terminal (Design round 42, S5; `terminal-settings.html`): a project's commands — its name picked at the
//! top, `New command` beside it, a row each with its pencil and its bin, the row edited in place with Name, Runs and
//! Opens in. Kept on this computer, never in the repository.

use crate::commands::{self, Command};
use crate::page::home_relative;
use artoo_plugin_sdk::gpui::{
    self, AnyElement, App, Context, KeyDownEvent, MouseButton, Render, Window, div, prelude::*,
};
use artoo_plugin_sdk::kit::hover::Hover;
use artoo_plugin_sdk::kit::input::{self, Area};
use artoo_plugin_sdk::kit::{components, controls, icons, px, theme};
use artoo_plugin_sdk::shell::settings::Section;
use artoo_plugin_sdk::shell::{Frame, MenuItem, Typed, input_box};
use std::path::PathBuf;
use std::rc::Rc;

/// The section's id: what `Edit commands…` and the saved toast's Edit open.
pub const SECTION: &str = "terminal";

/// The form's fields.
pub const INPUT: &str = "terminal.settings";

pub fn section() -> Section {
    Section {
        id: SECTION,
        title: "Terminal",
        icon: "terminal",
        order: 70,
    }
}

/// A command being edited: which (none, a new one), its fields, the field that types.
pub struct Editing {
    pub at: Option<usize>,
    pub name: String,
    pub name_area: Area,
    pub runs: String,
    pub runs_area: Area,
    pub opens_in: PathBuf,
    pub field: usize,
}

pub struct Settings {
    pub frame: Rc<dyn Frame>,
    /// The tab's project.
    pub root: PathBuf,
    /// The project whose commands are shown.
    pub project: PathBuf,
    pub editing: Option<Editing>,
}

impl Settings {
    /// Settings in a tab whose project is read as they draw (the tab is being made now).
    pub fn new(frame: Rc<dyn Frame>) -> Self {
        Settings {
            frame,
            project: PathBuf::new(),
            root: PathBuf::new(),
            editing: None,
        }
    }

    fn read_root(&mut self, cx: &App) {
        let places = self.frame.places(cx);
        let Some(root) = places.project.or(places.root) else {
            return;
        };
        if root != self.root {
            if self.project.as_os_str().is_empty() || self.project == self.root {
                self.project = root.clone();
            }
            self.root = root;
        }
    }

    fn edit(&mut self, at: Option<usize>, cx: &mut Context<Self>) {
        let list = commands::of(&self.project);
        let c = at.and_then(|i| list.get(i)).cloned().unwrap_or(Command {
            name: String::new(),
            runs: String::new(),
            opens_in: None,
        });
        let mut name_area = Area::new(c.name.clone());
        name_area.edit.select_all();
        self.editing = Some(Editing {
            at,
            name: c.name.clone(),
            name_area,
            runs: c.runs.clone(),
            runs_area: Area::new(c.runs),
            opens_in: c.opens_in.unwrap_or_else(|| self.project.clone()),
            field: 0,
        });
        self.frame.take_keyboard(INPUT, cx);
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.editing.take() else {
            return;
        };
        let (name, runs) = (e.name.trim().to_owned(), e.runs.trim().to_owned());
        if name.is_empty() || runs.is_empty() {
            self.editing = Some(e);
            return;
        }
        let mut list = commands::of(&self.project);
        let c = Command {
            name,
            runs,
            opens_in: (e.opens_in != self.project).then_some(e.opens_in),
        };
        match e.at.filter(|i| *i < list.len()) {
            Some(i) => list[i] = c,
            None => list.push(c),
        }
        commands::keep(&self.project, &list);
        self.frame.leave_keyboard(INPUT, cx);
        cx.notify();
    }

    fn delete(&mut self, at: usize, cx: &mut Context<Self>) {
        let mut list = commands::of(&self.project);
        if at < list.len() {
            list.remove(at);
            commands::keep(&self.project, &list);
        }
        self.editing = None;
        cx.notify();
    }

    pub fn key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> Typed {
        let Some(ed) = &mut self.editing else {
            return Typed::Leave;
        };
        let k = &e.keystroke;
        match k.key.as_str() {
            "escape" => {
                self.editing = None;
                cx.notify();
                return Typed::Leave;
            }
            "enter" => {
                self.save(cx);
                return Typed::Leave;
            }
            "tab" => {
                ed.field = 1 - ed.field.min(1);
                cx.notify();
                return Typed::Kept;
            }
            _ => {}
        }
        match ed.field {
            0 => input::edit(&mut ed.name, &mut ed.name_area.edit, k, cx),
            _ => input::edit(&mut ed.runs, &mut ed.runs_area.edit, k, cx),
        };
        cx.notify();
        Typed::Kept
    }

    fn project_menu(&mut self, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        let mut projects = commands::projects();
        if !projects.contains(&self.root) {
            projects.insert(0, self.root.clone());
        }
        let items = projects
            .into_iter()
            .map(|p| {
                let weak = weak.clone();
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let on = p == self.project;
                let quiet = home_relative(&p);
                MenuItem::new(name, move |_, cx| {
                    let p = p.clone();
                    weak.update(cx, |s, cx| {
                        s.project = p;
                        s.editing = None;
                        cx.notify();
                    })
                    .ok();
                })
                .checked(on)
                .quiet(quiet)
            })
            .collect();
        self.frame.menu(at, vec![items], cx);
    }

    fn opens_menu(&mut self, at: gpui::Point<gpui::Pixels>, cx: &mut Context<Self>) {
        let weak = cx.weak_entity();
        let picked = self.editing.as_ref().map(|e| e.opens_in.clone());
        let items = commands::folders(&self.project)
            .into_iter()
            .map(|(path, branch)| {
                let weak = weak.clone();
                let p = path.clone();
                let mut item = MenuItem::new(home_relative(&path), move |_, cx| {
                    let p = p.clone();
                    weak.update(cx, |s, cx| {
                        if let Some(e) = &mut s.editing {
                            e.opens_in = p;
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

    fn render_form(&self, e: &Editing, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.weak_entity();
        let label = |text: &'static str| {
            div()
                .w(px(74.))
                .flex_none()
                .text_size(px(13.))
                .text_color(theme::muted())
                .child(text)
        };
        let field = |n: usize, text: &str, area: &Area| {
            let (weak, owner) = (weak.clone(), weak.clone());
            let on = e.field == n;
            // The kit's field, a form's 32: its edge the accent while it has the keyboard.
            artoo_plugin_sdk::kit::components::field_frame(("tm-set-field", n), on, 32.)
                .flex_1()
                .when(n == 1, |s| s.font_family(theme::code_font()))
                .text_size(px(13.))
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    weak.update(cx, |s, cx| {
                        if let Some(e) = &mut s.editing {
                            e.field = n;
                        }
                        cx.notify();
                    })
                    .ok();
                })
                .child(area.field_of(
                    text,
                    on,
                    if n == 0 { "A name" } else { "What it runs" },
                    false,
                    if n == 0 {
                        |s: &mut Settings| s.editing.as_mut().map(|e| &mut e.name_area)
                    } else {
                        |s: &mut Settings| s.editing.as_mut().map(|e| &mut e.runs_area)
                    },
                    owner,
                ))
        };
        let (menu, cancel, save) = (weak.clone(), weak.clone(), weak.clone());
        let opens = div()
            .id("tm-set-opens")
            .flex_1()
            // Its path cut at its front, its folder's name kept, within the card (the owner, 2026-12-05: it ran over).
            .min_w_0()
            .gap(px(6.))
            .h(px(32.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(6.))
            // A field as the others are, on the form's fill (The Design's 200).
            .bg(theme::overlay(3))
            .border_1()
            .border_color(theme::island_border())
            .cursor_pointer()
            .font_family(theme::code_font())
            .text_size(px(13.))
            .child(
                artoo_plugin_sdk::kit::hover::path("tm-set-opens-path", home_relative(&e.opens_in))
                    .flex_1()
                    .min_w_0(),
            )
            .child(
                icons::icon("chevron-down")
                    .size(px(13.))
                    .text_color(theme::muted()),
            )
            .on_mouse_down(MouseButton::Left, move |ev, _, cx| {
                let at = ev.position;
                menu.update(cx, |s, cx| s.opens_menu(at, cx)).ok();
            });
        input_box(
            div()
                .id("tm-set-form")
                // Under its row in the card, as Design's `.tz-sedit`: 42 in at the left, on a faint fill.
                .pl(px(42.))
                .pr(px(18.))
                .py(px(14.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .bg(theme::overlay(2))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(label("Name"))
                        .child(field(0, &e.name, &e.name_area)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(label("Runs"))
                        .child(field(1, &e.runs, &e.runs_area)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .child(label("Opens in"))
                        .child(opens),
                )
                // A saved command's trash at the foot's start, Cancel and Save at its end (The Design's 200).
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .children(e.at.map(|at| {
                            let bin = weak.clone();
                            components::button(
                                "tm-set-form-bin",
                                components::Kind::Quiet,
                                components::Size::Inner,
                            )
                            .w(px(22.))
                            .px(px(0.))
                            .child(
                                icons::icon("trash")
                                    .size(px(14.))
                                    .text_color(theme::removed()),
                            )
                            .tip("Delete")
                            .on_click(move |_, _, cx| {
                                bin.update(cx, |s, cx| {
                                    s.frame.leave_keyboard(INPUT, cx);
                                    s.delete(at, cx)
                                })
                                .ok();
                            })
                        }))
                        .child(div().flex_1())
                        .child(
                            controls::outline_button("Cancel")
                                .id("tm-set-cancel")
                                .on_click(move |_, _, cx| {
                                    cancel
                                        .update(cx, |s, cx| {
                                            s.editing = None;
                                            s.frame.leave_keyboard(INPUT, cx);
                                            cx.notify();
                                        })
                                        .ok();
                                }),
                        )
                        .child(
                            controls::bar_button("tm-set-save", "Save", "", true).on_click(
                                move |_, _, cx| {
                                    save.update(cx, |s, cx| s.save(cx)).ok();
                                },
                            ),
                        ),
                ),
            INPUT,
            &self.frame,
        )
        .into_any_element()
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.read_root(cx);
        let weak = cx.weak_entity();
        let list = commands::of(&self.project);
        let name = self
            .project
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (pick, new) = (weak.clone(), weak.clone());
        // Settings' group, as Design's `screen=tset` (round 84): Commands, whose, New command quiet at the end, then
        // the rows in the kit's framed card.
        let head = controls::settings_head("Commands")
            .gap(px(10.))
            .child(
                div()
                    .id("tm-set-project")
                    .h(px(24.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded(px(6.))
                    .bg(theme::panel())
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::hover()))
                    .text_size(px(13.))
                    .child(name)
                    .child(
                        icons::icon("chevron-down")
                            .size(px(12.))
                            .text_color(theme::muted()),
                    )
                    .tip("Whose commands")
                    .on_mouse_down(MouseButton::Left, move |e, _, cx| {
                        let at = e.position;
                        pick.update(cx, |s, cx| s.project_menu(at, cx)).ok();
                    }),
            )
            .child(div().flex_1())
            .child(
                components::button_with(
                    "tm-set-new",
                    components::Kind::Quiet,
                    components::Size::Row,
                    Some("plus"),
                    "New command",
                )
                .on_click(move |_, _, cx| {
                    new.update(cx, |s, cx| s.edit(None, cx)).ok();
                }),
            );
        let editing_at = self.editing.as_ref().map(|e| e.at);
        let mut rows: Vec<AnyElement> = Vec::new();
        for (i, c) in list.iter().enumerate() {
            let open = editing_at == Some(Some(i));
            let (edit, bin) = (weak.clone(), weak.clone());
            rows.push(
                div()
                    .id(("tm-set-row", i))
                    .h(px(40.))
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    // The row edited lit with its form under it, one block (The Design's 200).
                    .when(open, |d| d.bg(theme::overlay(2)))
                    .child(
                        icons::icon("terminal")
                            .flex_none()
                            .size(px(14.))
                            .text_color(theme::muted()),
                    )
                    .child(
                        div()
                            .w(px(110.))
                            .flex_none()
                            .text_size(px(13.))
                            .text_color(theme::text())
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(c.name.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(theme::code_font())
                            .text_size(px(11.5))
                            .text_color(theme::faint())
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(c.runs.clone()),
                    )
                    .children(c.opens_in.as_ref().map(|f| {
                        div()
                            .flex_none()
                            .font_family(theme::code_font())
                            .text_size(px(11.))
                            .text_color(theme::faint())
                            .child(home_relative(f))
                    }))
                    .child(
                        components::icon_button(
                            ("tm-set-edit", i),
                            "pencil",
                            components::Size::Inner,
                        )
                        .tip("Edit")
                        .on_click(move |_, _, cx| {
                            edit.update(cx, |s, cx| s.edit(Some(i), cx)).ok();
                        }),
                    )
                    .child(
                        // A trash is the danger's colour, its glyph alone (Design's rows).
                        components::button(
                            ("tm-set-bin", i),
                            components::Kind::Quiet,
                            components::Size::Inner,
                        )
                        .w(px(22.))
                        .px(px(0.))
                        .child(
                            icons::icon("trash")
                                .size(px(14.))
                                .text_color(theme::removed()),
                        )
                        .tip("Delete")
                        .on_click(move |_, _, cx| {
                            bin.update(cx, |s, cx| s.delete(i, cx)).ok();
                        }),
                    )
                    .into_any_element(),
            );
            // The row edited stays, its form under it (Design round 84).
            if open && let Some(e) = self.editing.take() {
                rows.push(self.render_form(&e, cx));
                self.editing = Some(e);
            }
        }
        if editing_at == Some(None)
            && let Some(e) = self.editing.take()
        {
            rows.push(self.render_form(&e, cx));
            self.editing = Some(e);
        }
        let empty = list.is_empty() && self.editing.is_none();
        if empty {
            rows.push(
                div()
                    .py(px(14.))
                    .px(px(16.))
                    .text_size(px(13.))
                    .text_color(theme::muted())
                    .child("No commands yet. Save one from a command's mark, or add one here.")
                    .into_any_element(),
            );
        }
        div()
            .flex()
            .flex_col()
            .child(head)
            // The Design's settings card on its `--card`, a step over the page (200); the kit's is the page's own.
            .child(
                controls::settings_rows(rows)
                    .rounded(px(8.))
                    .border_1()
                    .border_color(theme::island_border())
                    .bg(theme::card()),
            )
    }
}
