//! A terminal's engine: the shell on a PTY, and the reader that parses what it writes into the grid
//! (`alacritty_terminal`, pinned) on a thread of its own, keeping what the shell's integration says between the lines
//! (`scan`): a mark at each prompt, the command and how it ended, the folder, a program asking for you.
//!
//! A mark is a link no program writes (`artoo-mark:<id>`) laid over the prompt's cells as they are printed, so it moves
//! with them as the grid scrolls, reflows or drops its oldest lines, as the cells do.

use crate::scan::{Said, Scan};
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Osc52, Term};
use alacritty_terminal::tty::{self, Options, Pty, Shell};
use alacritty_terminal::vte::ansi::{self, Processor, Rgb};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// The lines a terminal keeps above its screen (the design's 10 000, said in find's tooltip).
pub const SCROLLBACK: usize = 10_000;

/// A mark's link scheme: no program writes it.
pub const MARK: &str = "artoo-mark:";

/// The grid's size in cells and in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
    pub cell_width: f32,
    pub cell_height: f32,
}

impl Size {
    fn window(self) -> WindowSize {
        WindowSize {
            num_lines: self.rows.max(1),
            num_cols: self.cols.max(2),
            cell_width: self.cell_width.max(1.) as u16,
            cell_height: self.cell_height.max(1.) as u16,
        }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }
    fn screen_lines(&self) -> usize {
        self.rows.max(1) as usize
    }
    fn columns(&self) -> usize {
        self.cols.max(2) as usize
    }
}

/// One command the shell marked: its prompt, what it ran, when, and how it ended.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark {
    pub id: u32,
    pub command: Option<String>,
    pub folder: Option<PathBuf>,
    pub started: Option<SystemTime>,
    pub ended: Option<SystemTime>,
    pub exit: Option<i32>,
}

impl Mark {
    pub fn running(&self) -> bool {
        self.started.is_some() && self.ended.is_none()
    }
}

/// What the reader learnt that the page shows: kept beside the grid, read under its own lock.
#[derive(Default)]
pub struct Shared {
    /// The commands marked, oldest first.
    pub marks: Vec<Mark>,
    /// The shell's integration spoke: marks exist.
    pub integrated: bool,
    /// The prompt is drawn to its end (B) and nothing runs yet: the shell's line editor has the terminal, so what is
    /// typed now is not echoed by the terminal before the prompt.
    pub at_input: bool,
    /// The folder the shell said it is in.
    pub folder: Option<PathBuf>,
    /// What the program on screen calls itself (OSC 0 and 2).
    pub title: Option<String>,
    /// A program asked for you, and when; the words it gave, if any.
    pub call: Option<(String, SystemTime)>,
    /// The shell ended, with its code.
    pub exited: Option<i32>,
    /// A snapshot's own time for this terminal (`1337;ArtooAt`): its commands start and end then.
    own: Option<SystemTime>,
    /// A mark's link is open over the prompt being printed.
    link_open: bool,
}

/// What the reader tells the page: there is something new to look at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    /// New output.
    Output,
    /// A program asked for you.
    Call,
    /// A command ended: its mark's id.
    Ended(u32),
    /// The shell ended.
    Exit,
}

/// The palette a program may ask for (OSC 4, 10, 11), the theme's: sixteen colours, then the text and the ground.
pub type Palette = Arc<Mutex<[Rgb; 18]>>;

/// The grid's events, gathered while it parses and acted on once it is free.
#[derive(Clone, Default)]
pub struct Listener(Arc<Mutex<Vec<Event>>>);

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        if let Ok(mut events) = self.0.lock() {
            events.push(event);
        }
    }
}

/// A terminal's running shell and its grid.
/// The size a screen was last drawn at: a new shell starts at it, so its first prompt is not drawn again at once.
pub static LAST_SIZE: Mutex<Option<Size>> = Mutex::new(None);

pub struct Engine {
    pub term: Arc<FairMutex<Term<Listener>>>,
    pub shared: Arc<Mutex<Shared>>,
    writer: Arc<Mutex<File>>,
    pty: Mutex<Option<Pty>>,
    master: RawFd,
    pid: u32,
    size: Mutex<Size>,
}

impl Engine {
    /// Starts `program args` in `folder` on a new PTY of `size`; the reader tells `wake` what is new.
    pub fn start(
        program: String,
        args: Vec<String>,
        folder: PathBuf,
        size: Size,
        palette: Palette,
        wake: async_channel::Sender<Wake>,
    ) -> std::io::Result<Engine> {
        let options = Options {
            shell: Some(Shell::new(program, args)),
            working_directory: Some(folder.clone()),
            drain_on_exit: true,
            env: Default::default(),
        };
        let pty = tty::new(&options, size.window(), 0)?;
        let master = pty.file().as_raw_fd();
        let pid = pty.child().id();
        // The reader blocks on its own copy of the PTY; the page writes on another.
        let reader = dup_blocking(master)?;
        let writer = Arc::new(Mutex::new(dup_blocking(master)?));
        let config = Config {
            scrolling_history: SCROLLBACK,
            // A program's output never writes the clipboard (Design round 33, C1).
            osc52: Osc52::Disabled,
            ..Config::default()
        };
        let listener = Listener::default();
        let term = Arc::new(FairMutex::new(Term::new(config, &size, listener.clone())));
        let shared = Arc::new(Mutex::new(Shared {
            folder: Some(folder),
            ..Shared::default()
        }));
        let reading = Reader {
            file: reader,
            term: term.clone(),
            shared: shared.clone(),
            writer: writer.clone(),
            listener,
            palette,
            wake,
            pid,
            size: Arc::new(Mutex::new(size)),
        };
        std::thread::Builder::new()
            .name("artoo-terminal-reader".into())
            .spawn(move || reading.run())?;
        Ok(Engine {
            term,
            shared,
            writer,
            pty: Mutex::new(Some(pty)),
            master,
            pid,
            size: Mutex::new(size),
        })
    }

    /// Bytes typed or pasted, to the program.
    pub fn write(&self, bytes: &[u8]) {
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(bytes);
        }
    }

    /// The grid and the PTY at `size`; nothing when it is the same.
    pub fn resize(&self, size: Size) {
        let Ok(mut now) = self.size.lock() else {
            return;
        };
        if *now == size {
            return;
        }
        *now = size;
        if let Ok(mut last) = LAST_SIZE.lock() {
            *last = Some(size);
        }
        if let Ok(mut pty) = self.pty.lock()
            && let Some(pty) = pty.as_mut()
        {
            use alacritty_terminal::event::OnResize;
            pty.on_resize(size.window());
        }
        self.term.lock().resize(size);
    }

    pub fn size(&self) -> Size {
        self.size.lock().map(|s| *s).unwrap_or(Size {
            cols: 80,
            rows: 24,
            cell_width: 7.,
            cell_height: 20.,
        })
    }

    /// The shell's process id.
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// The program in front of the shell, when one runs: its process group and its name.
    pub fn foreground(&self) -> Option<(i32, String)> {
        // SAFETY: a query on a descriptor this engine owns.
        let group = unsafe { libc::tcgetpgrp(self.master) };
        (group > 0 && group as u32 != self.pid).then(|| (group, crate::procs::name(group)))
    }

    /// A line editor reads the terminal (zsh's ZLE, readline, fish): it is out of canonical mode, so what is typed is
    /// not echoed before the prompt is drawn.
    pub fn editing(&self) -> bool {
        // SAFETY: a query on a descriptor this engine owns, into a struct it fills.
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            libc::tcgetattr(self.master, &mut t) == 0 && t.c_lflag & libc::ICANON == 0
        }
    }

    /// The shell and what it runs stopped, the PTY closed: on a thread of its own, as a program that ignores the
    /// hangup would hold it.
    pub fn stop(&self) {
        let pty = self.pty.lock().ok().and_then(|mut p| p.take());
        if let Some(pty) = pty {
            std::thread::spawn(move || drop(pty));
        }
    }

    /// The text of the cells between `start` and `end`, as the grid joins them.
    pub fn text(&self, start: Point, end: Point) -> String {
        self.term.lock().bounds_to_string(start, end)
    }
}

impl Engine {
    /// The last lines of a run before, as `snapshot` kept them, drawn dimmed before the new shell writes.
    pub fn restore(&self, lines: &str) {
        let mut parser: Processor = Processor::new();
        let mut term = self.term.lock();
        parser.advance(&mut *term, lines.as_bytes());
        // Dimmed, as what ran before (Design round 82, A5): every cell written so far is the last run's.
        let grid = term.grid_mut();
        let (top, end) = (grid.topmost_line(), grid.cursor.point.line);
        for line in top.0..=end.0 {
            for cell in &mut grid[Line(line)][..] {
                cell.flags.insert(Flags::DIM);
            }
        }
        parser.advance(&mut *term, b"\x1b[0m\r\n");
    }

    /// The restored strip's two lines (`<command> stopped when Artoo quit`): cells under a link no program writes,
    /// which the view draws the strip over.
    pub fn strip(&self) {
        let cols = self.size().cols as usize;
        let mut parser: Processor = Processor::new();
        let mut term = self.term.lock();
        for _ in 0..2 {
            let line = format!(
                "\x1b]8;id=artoo-r;{RESTORED}\x1b\\{}\x1b]8;;\x1b\\\r\n",
                " ".repeat(cols.max(2) - 1)
            );
            parser.advance(&mut *term, line.as_bytes());
        }
    }

    /// The last `n` lines up to the cursor, their colours and styles as escape sequences, wrapped lines joined: what
    /// comes back after a restart.
    pub fn snapshot(&self, n: usize) -> String {
        let term = self.term.lock();
        let grid = term.grid();
        let cursor = grid.cursor.point.line;
        let top = Line(-(grid.history_size() as i32)).max(cursor - n as i32);
        let mut out = String::new();
        let mut line = top;
        while line <= cursor {
            let row = &grid[line];
            let cols = grid.columns();
            // Up to the last cell with something drawn.
            let end = (0..cols)
                .rev()
                .find(|&c| {
                    let cell = &row[Column(c)];
                    cell.c != ' ' || cell.bg != Color::Named(NamedColor::Background)
                })
                .map_or(0, |c| c + 1);
            let mut style: Option<(Color, Color, Flags)> = None;
            for c in 0..end {
                let cell = &row[Column(c)];
                if cell.flags.contains(Flags::WIDE_CHAR_SPACER)
                    || cell
                        .hyperlink()
                        .is_some_and(|h| h.uri().starts_with(RESTORED))
                {
                    continue;
                }
                let now = (cell.fg, cell.bg, cell.flags & STYLE);
                if style != Some(now) {
                    out.push_str(&sgr(now.0, now.1, now.2));
                    style = Some(now);
                }
                out.push(cell.c);
                if let Some(zw) = cell.zerowidth() {
                    out.extend(zw);
                }
            }
            if style.is_some() {
                out.push_str("\x1b[0m");
            }
            let wraps = cols > 0 && row[Column(cols - 1)].flags.contains(Flags::WRAPLINE);
            if line < cursor && !wraps {
                out.push_str("\r\n");
            }
            line += 1;
        }
        // No empty lines at the end.
        while out.ends_with("\r\n\r\n") {
            out.truncate(out.len() - 2);
        }
        out
    }
}

/// The restored strip's link scheme.
pub const RESTORED: &str = "artoo-restored:";

/// The styles `snapshot` keeps.
const STYLE: Flags = Flags::BOLD
    .union(Flags::DIM)
    .union(Flags::ITALIC)
    .union(Flags::UNDERLINE)
    .union(Flags::INVERSE)
    .union(Flags::HIDDEN)
    .union(Flags::STRIKEOUT);

/// The escape sequence that draws in `fg` on `bg` with `flags`.
fn sgr(fg: Color, bg: Color, flags: Flags) -> String {
    let mut codes: Vec<String> = vec!["0".into()];
    for (flag, code) in [
        (Flags::BOLD, "1"),
        (Flags::DIM, "2"),
        (Flags::ITALIC, "3"),
        (Flags::UNDERLINE, "4"),
        (Flags::INVERSE, "7"),
        (Flags::HIDDEN, "8"),
        (Flags::STRIKEOUT, "9"),
    ] {
        if flags.contains(flag) {
            codes.push(code.into());
        }
    }
    codes.extend(colour_code(fg, false));
    codes.extend(colour_code(bg, true));
    format!("\x1b[{}m", codes.join(";"))
}

fn colour_code(c: Color, bg: bool) -> Option<String> {
    let base = if bg { 40 } else { 30 };
    match c {
        Color::Named(NamedColor::Foreground) | Color::Named(NamedColor::Background) => None,
        Color::Named(n) => {
            let n = n as usize;
            match n {
                0..=7 => Some((base + n).to_string()),
                8..=15 => Some((base + 60 + n - 8).to_string()),
                _ => None,
            }
        }
        Color::Indexed(i) => Some(format!("{};5;{i}", base + 8)),
        Color::Spec(rgb) => Some(format!("{};2;{};{};{}", base + 8, rgb.r, rgb.g, rgb.b)),
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A blocking copy of a descriptor: the PTY's own is left non-blocking, as alacritty set it.
fn dup_blocking(fd: RawFd) -> std::io::Result<File> {
    // SAFETY: a new descriptor this function owns from here on.
    unsafe {
        let copy = libc::dup(fd);
        if copy < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let flags = libc::fcntl(copy, libc::F_GETFL);
        libc::fcntl(copy, libc::F_SETFL, flags & !libc::O_NONBLOCK);
        libc::fcntl(copy, libc::F_SETFD, libc::FD_CLOEXEC);
        Ok(File::from_raw_fd(copy))
    }
}

struct Reader {
    file: File,
    term: Arc<FairMutex<Term<Listener>>>,
    shared: Arc<Mutex<Shared>>,
    writer: Arc<Mutex<File>>,
    listener: Listener,
    palette: Palette,
    wake: async_channel::Sender<Wake>,
    pid: u32,
    size: Arc<Mutex<Size>>,
}

impl Reader {
    fn run(mut self) {
        let mut parser: Processor = Processor::new();
        let mut scan = Scan::default();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = match self.file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            let bytes = &buf[..n];
            let found = scan.feed(bytes);
            let mut wakes = vec![Wake::Output];
            {
                let mut term = self.term.lock();
                let mut start = 0;
                for (end, said) in found {
                    parser.advance(&mut *term, &bytes[start..end]);
                    start = end;
                    if let Some(w) = self.act(said, &mut parser, &mut term) {
                        wakes.push(w);
                    }
                }
                parser.advance(&mut *term, &bytes[start..]);
            }
            for w in self.events() {
                wakes.push(w);
            }
            for w in wakes {
                let _ = self.wake.try_send(w);
            }
        }
        // SAFETY: the shell is this process's child; its status is read once it ended.
        let code = unsafe {
            let mut status = 0;
            let waited = libc::waitpid(self.pid as i32, &mut status, libc::WNOHANG);
            (waited > 0 && libc::WIFEXITED(status)).then(|| libc::WEXITSTATUS(status))
        };
        if let Ok(mut s) = self.shared.lock() {
            s.exited = Some(code.unwrap_or(0));
        }
        let _ = self.wake.try_send(Wake::Exit);
    }

    /// What the shell said, acted on where it was said.
    fn act(&self, said: Said, parser: &mut Processor, term: &mut Term<Listener>) -> Option<Wake> {
        let Ok(mut s) = self.shared.lock() else {
            return None;
        };
        let now = s.own.unwrap_or_else(crate::clock::now);
        match said {
            Said::Prompt => {
                s.integrated = true;
                s.at_input = false;
                close_link(&mut s, parser, term);
                // A prompt drawn again before any command ran (a theme's redraw) keeps its mark.
                let id = match s.marks.last() {
                    Some(m) if m.started.is_none() && m.command.is_none() => m.id,
                    last => {
                        let id = last.map_or(1, |m| m.id + 1);
                        let folder = s.folder.clone();
                        s.marks.push(Mark {
                            id,
                            folder,
                            ..Mark::default()
                        });
                        id
                    }
                };
                parser.advance(
                    term,
                    format!("\x1b]8;id=artoo-m{id};{MARK}{id}\x1b\\").as_bytes(),
                );
                s.link_open = true;
                None
            }
            Said::Input => {
                close_link(&mut s, parser, term);
                s.at_input = true;
                None
            }
            Said::Command(line) => {
                if let Some(m) = s.marks.last_mut() {
                    m.command = Some(line.trim().to_owned()).filter(|l| !l.is_empty());
                }
                None
            }
            Said::Output => {
                close_link(&mut s, parser, term);
                s.at_input = false;
                if let Some(m) = s.marks.last_mut() {
                    m.started = Some(now);
                }
                None
            }
            Said::Ended(code) => {
                close_link(&mut s, parser, term);
                let m = s.marks.last_mut()?;
                if !m.running() {
                    return None;
                }
                m.ended = Some(now);
                m.exit = code;
                Some(Wake::Ended(m.id))
            }
            Said::Folder(path) => {
                s.folder = Some(path);
                None
            }
            Said::Call(words) => {
                s.call = Some((words, now));
                Some(Wake::Call)
            }
            Said::Clock(secs) => {
                crate::clock::set_day_time(secs);
                None
            }
            Said::Own(secs) => {
                s.own = crate::clock::at_day_time(secs);
                None
            }
        }
    }

    /// The grid's events: answers the program asked for, the title, the bell.
    fn events(&self) -> Vec<Wake> {
        let events: Vec<Event> = self
            .listener
            .0
            .lock()
            .map(|mut e| std::mem::take(&mut *e))
            .unwrap_or_default();
        let mut wakes = Vec::new();
        for event in events {
            match event {
                Event::PtyWrite(text) => self.answer(text),
                Event::ColorRequest(index, format) => {
                    let palette = self.palette.lock().map(|p| *p).ok();
                    let colour = palette.and_then(|p| match index {
                        0..=15 => Some(p[index]),
                        // The text and the ground (NamedColor's Foreground and Background).
                        256 => Some(p[16]),
                        257 => Some(p[17]),
                        _ => None,
                    });
                    if let Some(c) = colour {
                        self.answer(format(c));
                    }
                }
                Event::TextAreaSizeRequest(format) => {
                    if let Ok(size) = self.size.lock() {
                        self.answer(format(size.window()));
                    }
                }
                Event::Title(title) => {
                    if let Ok(mut s) = self.shared.lock() {
                        s.title = Some(title);
                    }
                }
                Event::ResetTitle => {
                    if let Ok(mut s) = self.shared.lock() {
                        s.title = None;
                    }
                }
                Event::Bell => {
                    if let Ok(mut s) = self.shared.lock() {
                        let words = s.title.clone().unwrap_or_default();
                        s.call = Some((words, crate::clock::now()));
                    }
                    wakes.push(Wake::Call);
                }
                // A program's output never reads or writes the clipboard (Design round 33, C1).
                _ => {}
            }
        }
        wakes
    }

    fn answer(&self, text: String) {
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(text.as_bytes());
        }
    }
}

fn close_link(s: &mut Shared, parser: &mut Processor, term: &mut Term<Listener>) {
    if s.link_open {
        parser.advance(term, b"\x1b]8;;\x1b\\");
        s.link_open = false;
    }
}

/// The mark whose prompt starts on the grid's line `line`: its id, from the link over its cells.
pub fn mark_at(term: &Term<Listener>, line: Line) -> Option<u32> {
    let grid = term.grid();
    if line < Line(-(grid.history_size() as i32)) || line >= Line(grid.screen_lines() as i32) {
        return None;
    }
    let row = &grid[line];
    (0..grid.columns()).find_map(|c| {
        row[Column(c)]
            .hyperlink()
            .and_then(|h| h.uri().strip_prefix(MARK).and_then(|id| id.parse().ok()))
    })
}

/// The lines of the grid that hold a mark's prompt, from the oldest kept to the screen's last: (line, id). A prompt
/// that wraps is found on its first line alone.
pub fn marks_in(term: &Term<Listener>, from: Line, to: Line) -> Vec<(Line, u32)> {
    let mut out: Vec<(Line, u32)> = Vec::new();
    let mut line = from;
    while line <= to {
        if let Some(id) = mark_at(term, line)
            && out.last().is_none_or(|(_, last)| *last != id)
        {
            out.push((line, id));
        }
        line += 1;
    }
    out
}

pub use ansi::{Color, NamedColor};
