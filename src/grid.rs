//! The terminal's screen: the grid drawn as Artoo draws code — the code's face and size, a text run per style run per
//! row, each run held to the grid's columns —, its ground, the theme's sixteen colours (`--ansi-*`), the cursor, the
//! selection, find's hits and the link under ⌘. What the mouse does on it goes to the page (`Hooks`).

use crate::engine::{Color, Engine, Listener, NamedColor, Size};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::CursorShape;
use artoo_plugin_sdk::gpui::{
    self, App, Bounds, ContentMask, DispatchPhase, Element, ElementId, Font, FontStyle, FontWeight,
    GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId,
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Rgba,
    ScrollWheelEvent, ShapedLine, SharedString, Style, TextAlign, TextRun, UnderlineStyle, Window,
    fill, outline, point, px, relative, size,
};
use artoo_plugin_sdk::kit::theme;
use std::panic::Location;
use std::rc::Rc;
use std::sync::Arc;

/// The code's size and a diff row's height (Design `--font-size-code`, `--line-height-code`).
pub const FONT_SIZE: f32 = 12.;
pub const LINE_HEIGHT: f32 = 20.;

/// A cell's size, as the code's face draws it at the app's zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub cell_w: f32,
    pub cell_h: f32,
    pub font_size: f32,
}

impl Metrics {
    pub fn of(window: &Window) -> Metrics {
        let zoom = artoo_plugin_sdk::kit::ui_zoom();
        let font_size = (FONT_SIZE * zoom).round();
        let id = window.text_system().resolve_font(&face(false, false));
        let cell_w = window
            .text_system()
            .em_advance(id, px(font_size))
            .map_or(font_size * 0.6, f32::from);
        Metrics {
            cell_w,
            cell_h: (LINE_HEIGHT * zoom).round(),
            font_size,
        }
    }
}

/// The code's face, bold or italic.
pub fn face(bold: bool, italic: bool) -> Font {
    let mut f = gpui::font(theme::code_font());
    f.weight = if bold {
        FontWeight::BOLD
    } else {
        FontWeight::NORMAL
    };
    f.style = if italic {
        FontStyle::Italic
    } else {
        FontStyle::Normal
    };
    f
}

/// What the page asks the screen to draw over the grid.
#[derive(Clone, Default)]
pub struct Look {
    /// It has the keyboard: the cursor filled, else outlined.
    pub focused: bool,
    /// Find's hits, from and to (inclusive) on the grid, and the one picked.
    pub hits: Rc<Vec<(Point, Point)>>,
    pub current: Option<usize>,
    /// The link under ⌘: its line and columns (the last included).
    pub link: Option<(Line, usize, usize)>,
    /// Columns left of the text for the marks (round 34, B1).
    pub gutter: f32,
    /// The lines a comment is written on, first and last: shaded as a selection, the card under them.
    pub band: Option<(Line, Line)>,
}

/// A press, a move, a release and the wheel on the screen, at a cell (the grid's line and column, the side of the
/// cell), handed to the page.
#[derive(Clone)]
pub struct Hooks {
    pub down: OnMouse<MouseDownEvent>,
    pub moved: OnMouse<MouseMoveEvent>,
    pub up: OnMouse<MouseUpEvent>,
    pub wheel: OnWheel,
}

/// A press, a move or a release on the screen, at a cell and its side.
pub type OnMouse<E> = Rc<dyn Fn(Point, Side, &E, &mut Window, &mut App)>;

/// The wheel: how many lines, at a cell.
pub type OnWheel = Rc<dyn Fn(f32, Point, &ScrollWheelEvent, &mut Window, &mut App)>;

/// The cursor: its cell's bounds, its shape, and the character under a block cursor, drawn in the ground's colour.
type Cursor = Option<(Bounds<Pixels>, CursorShape, Option<(Pixels, ShapedLine)>)>;

pub struct Screen {
    engine: Arc<Engine>,
    look: Look,
    metrics: Metrics,
    hooks: Option<Hooks>,
    /// One line of the grid alone, as it is drawn, no cursor: the command pinned over its output (round 34, B2).
    only: Option<Line>,
}

impl Screen {
    pub fn new(engine: Arc<Engine>, look: Look, metrics: Metrics, hooks: Hooks) -> Self {
        Screen {
            engine,
            look,
            metrics,
            hooks: Some(hooks),
            only: None,
        }
    }

    /// Line `line` of the grid alone.
    pub fn line(engine: Arc<Engine>, line: Line, metrics: Metrics, gutter: f32) -> Self {
        Screen {
            engine,
            look: Look {
                gutter,
                ..Look::default()
            },
            metrics,
            hooks: None,
            only: Some(line),
        }
    }
}

impl IntoElement for Screen {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

struct Row {
    y: Pixels,
    /// Grounds: from x, width, colour.
    grounds: Vec<(Pixels, Pixels, Hsla)>,
    /// Text pieces: at x, shaped.
    pieces: Vec<(Pixels, ShapedLine)>,
    /// Lines under or through cells: from x, width, at y, colour.
    lines: Vec<(Pixels, Pixels, Pixels, Hsla)>,
}

pub struct Painted {
    rows: Vec<Row>,
    cursor: Cursor,
    hitbox: Hitbox,
    origin: gpui::Point<Pixels>,
    display_offset: usize,
    cols: usize,
    rows_n: usize,
}

impl Element for Screen {
    type RequestLayoutState = ();
    type PrepaintState = Painted;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        style.flex_grow = 1.;
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Painted {
        let m = self.metrics;
        let gutter = self.look.gutter;
        let width = f32::from(bounds.size.width) - gutter;
        let cols = ((width / m.cell_w).floor() as u16).max(2);
        let rows_n = ((f32::from(bounds.size.height) / m.cell_h).floor() as u16).max(1);
        if self.only.is_none() {
            self.engine.resize(Size {
                cols,
                rows: rows_n,
                cell_width: m.cell_w,
                cell_height: m.cell_h,
            });
        }
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let origin = point(bounds.origin.x + px(gutter), bounds.origin.y);
        let term = self.engine.term.lock();
        let painted = draw(&term, &self.look, m, origin, self.only, window);
        drop(term);
        Painted {
            rows: painted.0,
            cursor: painted.1,
            hitbox,
            origin,
            display_offset: painted.2,
            cols: cols as usize,
            rows_n: rows_n as usize,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        p: &mut Painted,
        window: &mut Window,
        cx: &mut App,
    ) {
        let m = self.metrics;
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            for row in &p.rows {
                for &(x, w, colour) in &row.grounds {
                    window.paint_quad(fill(
                        Bounds::new(point(x, row.y), size(w, px(m.cell_h))),
                        colour,
                    ));
                }
            }
            if let Some((b, shape, _)) = &p.cursor
                && *shape == CursorShape::Block
                && self.look.focused
            {
                window.paint_quad(fill(*b, theme::text()));
            }
            let _ = (&p.display_offset, p.cols, p.rows_n);
            for row in &p.rows {
                for (x, line) in &row.pieces {
                    let _ = line.paint(
                        point(*x, row.y),
                        px(m.cell_h),
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                }
                for &(x, w, y, colour) in &row.lines {
                    window.paint_quad(fill(Bounds::new(point(x, y), size(w, px(1.))), colour));
                }
            }
            if let Some((b, shape, glyph)) = &p.cursor {
                match shape {
                    CursorShape::Block if self.look.focused => {
                        if let Some((x, line)) = glyph {
                            let _ = line.paint(
                                point(*x, b.origin.y),
                                px(m.cell_h),
                                TextAlign::Left,
                                None,
                                window,
                                cx,
                            );
                        }
                    }
                    CursorShape::Beam => {
                        window.paint_quad(fill(
                            Bounds::new(b.origin, size(px(2.), b.size.height)),
                            theme::text(),
                        ));
                    }
                    CursorShape::Underline => {
                        window.paint_quad(fill(
                            Bounds::new(
                                point(b.origin.x, b.origin.y + b.size.height - px(2.)),
                                size(b.size.width, px(2.)),
                            ),
                            theme::text(),
                        ));
                    }
                    CursorShape::Hidden => {}
                    // Unfocused: an outline in the quieter ink.
                    _ => window.paint_quad(outline(*b, theme::muted(), gpui::BorderStyle::Solid)),
                }
            }
        });
        if self.only.is_none() {
            self.listen(p, window);
        }
    }
}

impl Screen {
    fn listen(&self, p: &Painted, window: &mut Window) {
        let Some(hooks) = &self.hooks else {
            return;
        };
        let m = self.metrics;
        let (origin, offset, cols, rows) = (p.origin, p.display_offset, p.cols, p.rows_n);
        let at = move |pos: gpui::Point<Pixels>| -> (Point, Side) {
            let x = f32::from(pos.x - origin.x).max(0.);
            let y = f32::from(pos.y - origin.y).max(0.);
            let col = ((x / m.cell_w) as usize).min(cols.saturating_sub(1));
            let row = ((y / m.cell_h) as usize).min(rows.saturating_sub(1));
            let side = if x - col as f32 * m.cell_w < m.cell_w / 2. {
                Side::Left
            } else {
                Side::Right
            };
            (
                Point::new(Line(row as i32 - offset as i32), Column(col)),
                side,
            )
        };
        let hitbox = p.hitbox.clone();
        let down = hooks.down.clone();
        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && hitbox.is_hovered(window) {
                let (pt, side) = at(e.position);
                down(pt, side, e, window, cx);
            }
        });
        let moved = hooks.moved.clone();
        let hitbox = p.hitbox.clone();
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            // A drag goes on outside the screen; a hover only over it.
            if phase == DispatchPhase::Bubble
                && (e.pressed_button.is_some() || hitbox.is_hovered(window))
            {
                let (pt, side) = at(e.position);
                moved(pt, side, e, window, cx);
            }
        });
        let up = hooks.up.clone();
        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble {
                let (pt, side) = at(e.position);
                up(pt, side, e, window, cx);
            }
        });
        let wheel = hooks.wheel.clone();
        let hitbox = p.hitbox.clone();
        window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && hitbox.is_hovered(window) {
                let lines = match e.delta {
                    gpui::ScrollDelta::Lines(d) => d.y,
                    gpui::ScrollDelta::Pixels(d) => f32::from(d.y) / m.cell_h,
                };
                let (pt, _) = at(e.position);
                wheel(lines, pt, e, window, cx);
            }
        });
    }
}

/// The rows on screen as runs, and the cursor; or line `only` alone, without it.
fn draw(
    term: &Term<Listener>,
    look: &Look,
    m: Metrics,
    origin: gpui::Point<Pixels>,
    only: Option<Line>,
    window: &mut Window,
) -> (Vec<Row>, Cursor, usize) {
    let content = term.renderable_content();
    let offset = content.display_offset;
    let colors = content.colors;
    let selection = content.selection;
    let grid = term.grid();
    let (rows_n, cols) = (grid.screen_lines(), grid.columns());
    let ground = theme::editor();
    // The Design's `--tint-accent-30` behind lines picked (180), `--tint-accent-14` behind the lines a comment is on
    // (174).
    let accent: Hsla = theme::accent().into();
    let (selected, banded) = (accent.opacity(0.3), accent.opacity(0.14));
    // The design's `--code-05`: the hit picked filled, the others at 30 %.
    let hit: Hsla = theme::code(5);
    let mut rows = Vec::with_capacity(rows_n);
    let x_of = |col: usize| origin.x + px(col as f32 * m.cell_w);
    let lines: Vec<Line> = match only {
        Some(l) => vec![l],
        None => (0..rows_n)
            .map(|r| Line(r as i32 - offset as i32))
            .collect(),
    };
    let oldest = Line(-(grid.history_size() as i32));
    for (r, line) in lines.into_iter().enumerate() {
        if line < oldest || line.0 >= rows_n as i32 {
            continue;
        }
        let y = origin.y + px(r as f32 * m.cell_h);
        let row = &grid[line];
        let mut out = Row {
            y,
            grounds: Vec::new(),
            pieces: Vec::new(),
            lines: Vec::new(),
        };
        // The text, in pieces of one width: a wide char is a piece of its own.
        let mut text = String::new();
        let mut runs: Vec<TextRun> = Vec::new();
        let mut start = 0usize;
        let flush = |text: &mut String,
                     runs: &mut Vec<TextRun>,
                     start: usize,
                     out: &mut Row,
                     window: &mut Window| {
            if text.trim_end().is_empty()
                && runs
                    .iter()
                    .all(|r| r.underline.is_none() && r.strikethrough.is_none())
            {
                text.clear();
                runs.clear();
                return;
            }
            let shaped = window.text_system().shape_line(
                SharedString::from(std::mem::take(text)),
                px(m.font_size),
                runs,
                // Per glyph: each one pinned to its cell.
                Some(px(m.cell_w)),
            );
            runs.clear();
            out.pieces.push((x_of(start), shaped));
        };
        let mut c = 0;
        while c < cols {
            let cell = &row[Column(c)];
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                c += 1;
                continue;
            }
            let pt = Point::new(line, Column(c));
            let wide = cell.flags.contains(Flags::WIDE_CHAR);
            let span = if wide { 2 } else { 1 };
            let in_selection = selection.is_some_and(|s| s.contains(pt));
            let (mut fg, mut bg) = (
                colour(cell.fg, colors, cell.flags),
                ground_of(cell.bg, colors),
            );
            if cell.flags.contains(Flags::INVERSE) {
                let ink = bg.unwrap_or(ground.into());
                bg = Some(fg);
                fg = ink;
            }
            if cell.flags.contains(Flags::HIDDEN) {
                fg = gpui::transparent_black();
            }
            let hit_ground =
                look.hits.iter().enumerate().find_map(|(i, (a, b))| {
                    (*a <= pt && pt <= *b).then_some(Some(i) == look.current)
                });
            let ground_now = match hit_ground {
                Some(true) => Some(hit),
                Some(false) => Some(hit.opacity(0.3)),
                None if in_selection => Some(selected),
                None if look.band.is_some_and(|(a, b)| a <= pt.line && pt.line <= b) => {
                    Some(banded)
                }
                None => bg,
            };
            if let Some(g) = ground_now {
                let x = x_of(c);
                let w = px(m.cell_w * span as f32);
                match out.grounds.last_mut() {
                    Some((lx, lw, lc)) if *lc == g && *lx + *lw == x => *lw += w,
                    _ => out.grounds.push((x, w, g)),
                }
            }
            if Some(true) == hit_ground {
                fg = ground.into();
            }
            let underline = cell
                .flags
                .intersects(Flags::ALL_UNDERLINES)
                .then(|| UnderlineStyle {
                    thickness: px(1.),
                    color: Some(fg),
                    wavy: cell.flags.contains(Flags::UNDERCURL),
                });
            let strike = cell
                .flags
                .contains(Flags::STRIKEOUT)
                .then(|| gpui::StrikethroughStyle {
                    thickness: px(1.),
                    color: Some(fg),
                });
            let font = face(
                cell.flags.contains(Flags::BOLD),
                cell.flags.contains(Flags::ITALIC),
            );
            let mut glyph = String::new();
            glyph.push(if cell.c == '\0' || cell.c == '\t' {
                ' '
            } else {
                cell.c
            });
            if let Some(zw) = cell.zerowidth() {
                glyph.extend(zw);
            }
            if wide {
                flush(&mut text, &mut runs, start, &mut out, window);
                let mut one = vec![TextRun {
                    len: glyph.len(),
                    font,
                    color: fg,
                    background_color: None,
                    underline,
                    strikethrough: strike,
                }];
                let shaped = window.text_system().shape_line(
                    SharedString::from(glyph),
                    px(m.font_size),
                    &one,
                    Some(px(m.cell_w * 2.)),
                );
                one.clear();
                out.pieces.push((x_of(c), shaped));
                c += 2;
                start = c;
                continue;
            }
            let same = runs.last().is_some_and(|r: &TextRun| {
                r.font == font
                    && r.color == fg
                    && r.underline == underline
                    && r.strikethrough == strike
            });
            if same {
                if let Some(r) = runs.last_mut() {
                    r.len += glyph.len();
                }
            } else {
                runs.push(TextRun {
                    len: glyph.len(),
                    font,
                    color: fg,
                    background_color: None,
                    underline,
                    strikethrough: strike,
                });
            }
            text.push_str(&glyph);
            c += 1;
        }
        flush(&mut text, &mut runs, start, &mut out, window);
        // The link under ⌘, underlined.
        if let Some((l, a, b)) = look.link
            && l == line
        {
            out.lines.push((
                x_of(a),
                px(m.cell_w * (b + 1 - a) as f32),
                y + px(m.cell_h - 3.),
                theme::accent().into(),
            ));
        }
        rows.push(out);
    }
    // The cursor, where the grid has it, when it is on screen.
    let cur = content.cursor;
    let vr = cur.point.line.0 + offset as i32;
    let cursor =
        (only.is_none() && cur.shape != CursorShape::Hidden && vr >= 0 && (vr as usize) < rows_n)
            .then(|| {
                let cell = &grid[cur.point.line][cur.point.column];
                let span = if cell.flags.contains(Flags::WIDE_CHAR) {
                    2.
                } else {
                    1.
                };
                let b = Bounds::new(
                    point(
                        x_of(cur.point.column.0),
                        origin.y + px(vr as f32 * m.cell_h),
                    ),
                    size(px(m.cell_w * span), px(m.cell_h)),
                );
                // The char under a filled cursor, in the ground's colour.
                let glyph = (cell.c != ' ' && cell.c != '\0').then(|| {
                    let mut g = String::new();
                    g.push(cell.c);
                    let run = [TextRun {
                        len: g.len(),
                        font: face(
                            cell.flags.contains(Flags::BOLD),
                            cell.flags.contains(Flags::ITALIC),
                        ),
                        color: ground.into(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    }];
                    let shaped = window.text_system().shape_line(
                        SharedString::from(g),
                        px(m.font_size),
                        &run,
                        Some(px(m.cell_w * span)),
                    );
                    (b.origin.x, shaped)
                });
                (b, cur.shape, glyph)
            });
    let _ = term.mode().contains(TermMode::SHOW_CURSOR);
    (rows, cursor, offset)
}

/// The colour a cell's ink is drawn in.
pub fn colour(c: Color, colors: &Colors, flags: Flags) -> Hsla {
    let rgba = match c {
        Color::Spec(rgb) => rgb_of(rgb),
        Color::Named(n) => named(n, colors),
        Color::Indexed(i) => indexed(i, colors),
    };
    let h: Hsla = rgba.into();
    // Faint as The Design's restored lines (178): half the ink.
    if flags.contains(Flags::DIM) {
        h.opacity(0.5)
    } else {
        h
    }
}

/// A cell's ground, when it is not the screen's.
fn ground_of(c: Color, colors: &Colors) -> Option<Hsla> {
    match c {
        Color::Named(NamedColor::Background) => None,
        Color::Spec(rgb) => Some(rgb_of(rgb).into()),
        Color::Named(n) => Some(named(n, colors).into()),
        Color::Indexed(i) => Some(indexed(i, colors).into()),
    }
}

fn rgb_of(c: alacritty_terminal::vte::ansi::Rgb) -> Rgba {
    Rgba {
        r: c.r as f32 / 255.,
        g: c.g as f32 / 255.,
        b: c.b as f32 / 255.,
        a: 1.,
    }
}

fn named(n: NamedColor, colors: &Colors) -> Rgba {
    if let Some(set) = colors[n] {
        return rgb_of(set);
    }
    let i = n as usize;
    match n {
        NamedColor::Foreground | NamedColor::BrightForeground | NamedColor::Cursor => theme::text(),
        NamedColor::DimForeground => theme::muted(),
        NamedColor::Background => theme::editor(),
        _ if i < 16 => theme::ansi(i),
        // The dim ones (DimBlack…DimWhite) follow the sixteen and the named.
        _ => {
            let base = NamedColor::DimBlack as usize;
            let mut c = theme::ansi(i.saturating_sub(base).min(7));
            c.a = 0.7;
            c
        }
    }
}

fn indexed(i: u8, colors: &Colors) -> Rgba {
    if let Some(set) = colors[i as usize] {
        return rgb_of(set);
    }
    match i {
        0..=15 => theme::ansi(i as usize),
        16..=231 => {
            let i = i - 16;
            let step = |v: u8| {
                if v == 0 {
                    0.
                } else {
                    (55. + v as f32 * 40.) / 255.
                }
            };
            Rgba {
                r: step(i / 36),
                g: step((i / 6) % 6),
                b: step(i % 6),
                a: 1.,
            }
        }
        _ => {
            let v = (8. + (i - 232) as f32 * 10.) / 255.;
            Rgba {
                r: v,
                g: v,
                b: v,
                a: 1.,
            }
        }
    }
}

/// Whether ⌘ (Ctrl on the other systems) is the link key.
pub fn link_key(m: &Modifiers) -> bool {
    m.secondary()
}

/// A press as a program asked to hear it (SGR, 1006), or as xterm's six bytes; none when it does not ask.
pub fn mouse_report(
    mode: TermMode,
    button: Option<MouseButton>,
    wheel: Option<bool>,
    pressed: bool,
    moving: bool,
    at: Point,
    m: &Modifiers,
) -> Option<Vec<u8>> {
    if !mode.intersects(TermMode::MOUSE_MODE) {
        return None;
    }
    if moving
        && !mode.contains(TermMode::MOUSE_MOTION)
        && !(mode.contains(TermMode::MOUSE_DRAG) && button.is_some())
    {
        return None;
    }
    let mut code: u8 = match (wheel, button) {
        (Some(true), _) => 64,
        (Some(false), _) => 65,
        (None, Some(MouseButton::Left)) => 0,
        (None, Some(MouseButton::Middle)) => 1,
        (None, Some(MouseButton::Right)) => 2,
        (None, _) => 3,
    };
    if moving {
        code += 32;
    }
    if m.shift {
        code += 4;
    }
    if m.alt {
        code += 8;
    }
    if m.control {
        code += 16;
    }
    let (col, row) = (at.column.0 + 1, at.line.0.max(0) as usize + 1);
    if mode.contains(TermMode::SGR_MOUSE) {
        let end = if pressed || wheel.is_some() { 'M' } else { 'm' };
        return Some(format!("\x1b[<{code};{col};{row}{end}").into_bytes());
    }
    let code = if pressed || wheel.is_some() {
        code
    } else {
        3 + (code & !3)
    };
    if col > 223 || row > 223 {
        return None;
    }
    Some(vec![
        0x1b,
        b'[',
        b'M',
        32 + code,
        32 + col as u8,
        32 + row as u8,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_256_colours_past_the_sixteen_are_xterms() {
        let colors = Colors::default();
        let c = indexed(196, &colors);
        assert_eq!((c.r, c.g, c.b), (1., 0., 0.));
        let g = indexed(232, &colors);
        assert!((g.r - 8. / 255.).abs() < 1e-6);
    }

    #[test]
    fn a_press_is_reported_as_the_program_asked() {
        let m = Modifiers::default();
        let at = Point::new(Line(4), Column(9));
        let mode = TermMode::MOUSE_REPORT_CLICK | TermMode::SGR_MOUSE;
        assert_eq!(
            mouse_report(mode, Some(MouseButton::Left), None, true, false, at, &m),
            Some(b"\x1b[<0;10;5M".to_vec())
        );
        assert_eq!(
            mouse_report(
                TermMode::empty(),
                Some(MouseButton::Left),
                None,
                true,
                false,
                at,
                &m
            ),
            None
        );
    }
}
