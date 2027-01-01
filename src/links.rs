//! Links in a terminal's output (Design round 33, L1a): ⌘ over a `path:line` underlines it and says where it goes;
//! ⌘-click opens it in Code at the line, ⌘[ back. A URL shows its address first, then opens in the browser. A link a
//! program wrote (OSC 8) is one too. A bare file name is found among the project's files, as a stack trace names it.

use crate::engine::{Engine, MARK, RESTORED};
use crate::grid::Metrics;
use crate::page::Page;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;
use artoo_plugin_sdk::code::{Code, FilePage, FileRoute, Host};
use artoo_plugin_sdk::core::route::Place;
use artoo_plugin_sdk::gpui::{self, AnyElement, App, Context, FontWeight, div, prelude::*};
use artoo_plugin_sdk::kit::{px, theme};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Url(String),
    /// A file: its path, as the project names it when it is the project's, and the line.
    File {
        path: PathBuf,
        rel: Option<String>,
        line: Option<u32>,
    },
}

/// A link on the screen: its line, its first and last columns, where it goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub line: Line,
    pub start: usize,
    pub end: usize,
    pub target: Target,
}

/// What ends a word that may be a link.
fn stops(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '|' | ',' | '\0'
        )
}

/// The link at `pt`, if there is one.
pub fn find(page: &Page, engine: &Engine, pt: Point, cx: &mut App) -> Option<Found> {
    let (chars, link) = {
        let term = engine.term.lock();
        let grid = term.grid();
        if pt.line < Line(-(grid.history_size() as i32)) || pt.line.0 >= grid.screen_lines() as i32
        {
            return None;
        }
        let row = &grid[pt.line];
        let cols = grid.columns();
        // A link a program wrote over these cells.
        let here = row[pt.column].hyperlink();
        let link = here
            .filter(|h| !h.uri().starts_with(MARK) && !h.uri().starts_with(RESTORED))
            .map(|h| {
                let same = |c: usize| row[Column(c)].hyperlink().as_ref() == Some(&h);
                let mut a = pt.column.0;
                while a > 0 && same(a - 1) {
                    a -= 1;
                }
                let mut b = pt.column.0;
                while b + 1 < cols && same(b + 1) {
                    b += 1;
                }
                (a, b, h.uri().to_owned())
            });
        let chars: Vec<char> = (0..cols)
            .map(|c| {
                let cell = &row[Column(c)];
                if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                    '\0'
                } else {
                    cell.c
                }
            })
            .collect();
        (chars, link)
    };
    if let Some((a, b, uri)) = link {
        let target = match uri.strip_prefix("file://") {
            Some(rest) => file_target(page, Path::new(&of_address(rest)), None, cx)?,
            None => Target::Url(uri),
        };
        return Some(Found {
            line: pt.line,
            start: a,
            end: b,
            target,
        });
    }
    let col = pt.column.0;
    if col >= chars.len() || stops(chars[col]) {
        return None;
    }
    let mut a = col;
    while a > 0 && !stops(chars[a - 1]) {
        a -= 1;
    }
    let mut b = col;
    while b + 1 < chars.len() && !stops(chars[b + 1]) {
        b += 1;
    }
    // Punctuation that closes a sentence is not the link's.
    while b > a && matches!(chars[b], '.' | ':' | ';' | '!' | '?') {
        b -= 1;
    }
    let word: String = chars[a..=b].iter().filter(|c| **c != '\0').collect();
    if let Some(i) = word.find("://") {
        let scheme = &word[..i];
        if matches!(scheme, "http" | "https")
            || scheme.ends_with("http")
            || scheme.ends_with("https")
        {
            let from = word.find("http").unwrap_or(0);
            let skip = word[..from].chars().count();
            return Some(Found {
                line: pt.line,
                start: a + skip,
                end: b,
                target: Target::Url(word[from..].to_owned()),
            });
        }
        if let Some(rest) = word.strip_prefix("file://") {
            let path = of_address(rest);
            let (path, line) = split_line(&path);
            return Some(Found {
                line: pt.line,
                start: a,
                end: b,
                target: file_target(page, Path::new(path), line, cx)?,
            });
        }
        return None;
    }
    let (path, line) = split_line(&word);
    // A path names a folder or a file's kind; a lone word is not one.
    if !(path.contains('/')
        || cfg!(windows) && path.contains('\\')
        || path.rsplit_once('.').is_some_and(|(n, ext)| {
            !n.is_empty() && !ext.is_empty() && ext.chars().all(|c| c.is_ascii_alphanumeric())
        }))
    {
        return None;
    }
    let target = file_target(page, Path::new(path), line, cx)?;
    Some(Found {
        line: pt.line,
        start: a,
        end: b,
        target,
    })
}

/// The path of `file://<rest>`, as this system writes it.
fn of_address(rest: &str) -> String {
    let path = rest.find('/').map_or(rest, |i| &rest[i..]);
    match cfg!(windows) {
        true => crate::scan::drive(path),
        false => path.to_owned(),
    }
}

/// `src/a.rs:10:5` → (`src/a.rs`, 10); `a.rs` → (`a.rs`, none); `C:\a.rs:10` → (`C:\a.rs`, 10).
pub fn split_line(word: &str) -> (&str, Option<u32>) {
    let bytes = word.as_bytes();
    let drive = bytes.len() > 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'/' | b'\\');
    let from = if drive { 2 } else { 0 };
    let mut parts = word[from..].splitn(3, ':');
    let path = &word[..from + parts.next().unwrap_or_default().len()];
    let line = parts.next().and_then(|l| l.parse().ok());
    (path, line)
}

/// The file `path` names, here: as it is, from the shell's folder, from the project, or among the project's files.
fn file_target(page: &Page, path: &Path, line: Option<u32>, cx: &mut App) -> Option<Target> {
    let root = page.root.clone();
    let here = page
        .terminal(cx)
        .map(|t| t.here())
        .unwrap_or_else(|| root.clone());
    let mut found: Option<PathBuf> = None;
    if path.is_absolute() {
        found = path.exists().then(|| path.to_owned());
    } else {
        for base in [&here, &root] {
            let p = base.join(path);
            if p.exists() {
                found = Some(p);
                break;
            }
        }
    }
    let rel_of = |p: &Path| {
        p.canonicalize().ok().and_then(|c| {
            c.strip_prefix(root.canonicalize().ok()?)
                .ok()
                .map(crate::page::slashed)
        })
    };
    if let Some(p) = found {
        if p.is_dir() {
            return None;
        }
        let rel = rel_of(&p);
        return Some(Target::File { path: p, rel, line });
    }
    // A bare name: the project's file whose path ends with it.
    let code = page.frame.services().get::<Rc<dyn Code>>()?;
    let files = code.files(cx);
    if files.is_empty() {
        code.read_files(false, cx);
        return None;
    }
    let want = crate::page::slashed(path);
    let tail = format!("/{want}");
    let hit = files
        .iter()
        .filter(|f| f.ends_with(&tail) || **f == want)
        .min_by_key(|f| f.len())?;
    Some(Target::File {
        path: root.join(hit),
        rel: Some(hit.clone()),
        line,
    })
}

/// The link opened: a file of the project in Code at its line, another file in its app, a URL in the browser.
pub fn open(page: &mut Page, found: &Found, cx: &mut Context<Page>) {
    match &found.target {
        Target::Url(url) => cx.open_url(url),
        Target::File {
            rel: Some(rel),
            line,
            ..
        } => {
            page.frame.open(FileRoute { path: rel.clone() }.route(), cx);
            if let Some(line) = *line
                && let Some(host) = page.frame.services().get::<Rc<dyn Host>>()
            {
                // The line once Code has read the file.
                let rel = rel.clone();
                cx.spawn(async move |_, cx| {
                    for _ in 0..40 {
                        cx.background_executor()
                            .timer(Duration::from_millis(100))
                            .await;
                        if cx.update(|cx| matches!(host.file(&rel, cx), FilePage::Read(..))) {
                            cx.update(|cx| host.reveal_line(line, cx));
                            break;
                        }
                    }
                })
                .detach();
            }
        }
        Target::File { path, .. } => cx.open_with_system(path),
    }
    page.link = None;
    cx.notify();
}

/// What a link under ⌘ says, by it: where it goes and how (round 33, L1a).
pub fn render_tip(found: &Found, m: Metrics, gutter: f32, offset: usize) -> AnyElement {
    let (title, line) = match &found.target {
        // Where it goes, no keys said (The Design's 179).
        Target::Url(url) => (format!("Open {url} in your browser"), String::new()),
        Target::File { path, rel, line } => {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let at = line.map(|l| format!(" at line {l}")).unwrap_or_default();
            match rel {
                Some(rel) => (format!("Open {name}{at} in Code"), short(rel)),
                None => (
                    format!("Open {name} in its app"),
                    crate::page::home_relative(path),
                ),
            }
        }
    };
    // Under the link, from its first column: the pane bar, the padding and the rows above it.
    let row = found.line.0 + offset as i32;
    let x = 14. + gutter + found.start as f32 * m.cell_w;
    let y = 36. + 10. + (row + 1) as f32 * m.cell_h + 2.;
    // The kit's tooltip box: the floating surface, its hairline and depth.
    artoo_plugin_sdk::kit::components::tooltip_box()
        .absolute()
        .left(gpui::px(x))
        .top(gpui::px(y))
        .max_w(gpui::px(560.))
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text())
                .child(title),
        )
        .when(!line.is_empty(), |s| {
            s.child(
                div()
                    .text_size(px(11.))
                    .text_color(theme::muted())
                    .child(line),
            )
        })
        .into_any_element()
}

/// A long path with its middle folded: `feature/login/src/test/kotlin/…`.
fn short(rel: &str) -> String {
    let parent = rel.rsplit_once('/').map_or("", |(p, _)| p);
    if parent.chars().count() <= 48 {
        return format!("{parent}/");
    }
    let parts: Vec<&str> = parent.split('/').collect();
    let mut out = String::new();
    for p in parts {
        if out.chars().count() + p.len() > 40 {
            out.push('…');
            return out;
        }
        out.push_str(p);
        out.push('/');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_and_its_line_are_read_from_a_word() {
        assert_eq!(
            split_line("LoginViewModelTest.kt:58"),
            ("LoginViewModelTest.kt", Some(58))
        );
        assert_eq!(split_line("src/main.rs:10:5"), ("src/main.rs", Some(10)));
        assert_eq!(split_line("README.md"), ("README.md", None));
        assert_eq!(split_line(r"C:\a\b.rs:7:1"), (r"C:\a\b.rs", Some(7)));
        assert_eq!(split_line(r"C:\a"), (r"C:\a", None));
    }

    #[test]
    fn a_long_folder_is_folded_in_its_middle() {
        assert_eq!(short("a/b.kt"), "a/");
        assert!(
            short("feature/login/src/test/kotlin/com/example/payments/login/LoginViewModelTest.kt")
                .ends_with('…')
        );
    }
}
