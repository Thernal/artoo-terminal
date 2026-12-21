//! The terminals of each project, kept on this computer: their names, folders, what they were opened to run, the last
//! command and its end, and at quit their last lines, so they come back after a restart (Design round 33, N4) — the
//! shell anew, never what ran (`Run again`). Nothing goes to the repository.
//!
//! Each terminal's reader wakes the store at most once a frame; a terminal on screen redraws its page, one off screen
//! only marks its row in the menu once (the blue dot), as a program asking for you does (the orange one).

use crate::engine::{Engine, Mark, Palette, Size, Wake};
use crate::procs::{self, Port};
use crate::shell::{self, User};
use artoo_plugin_sdk::core::route::Route;
use artoo_plugin_sdk::gpui::{App, AppContext, Context, Entity, EventEmitter, Global, Task};
use artoo_plugin_sdk::kit::theme;
use artoo_plugin_sdk::serde_json::{self, Value, json};
use artoo_plugin_sdk::shell::Frame;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A terminal's page, by its kind of route.
pub const KIND: &str = "terminal.page";

/// The lines a terminal keeps for the next start.
const KEPT_LINES: usize = 400;

/// A command that ran this long and ended while its terminal was not on screen marks its row (round 34, X3).
pub const LONG: Duration = Duration::from_secs(10);

/// Page `id`'s route: a page of terminals, its tabs (Design round 82, A4), named by the id of the one it opened with.
pub fn route(id: u32) -> Route {
    Route {
        kind: KIND.into(),
        args: json!({ "id": id }).to_string(),
    }
}

/// The page of terminals a route of ours is.
pub fn id_of(route: &Route) -> Option<u32> {
    if route.kind != KIND {
        return None;
    }
    let v: Value = serde_json::from_str(&route.args).ok()?;
    v["id"].as_u64().map(|n| n as u32)
}

/// The plugin's folder, where it keeps what it keeps.
pub fn data_dir() -> Option<PathBuf> {
    Some(
        artoo_plugin_sdk::core::platform::data_dir()?
            .join("plugins")
            .join("artoo-terminal"),
    )
}

/// How a command ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Ended {
    pub command: String,
    pub started: SystemTime,
    pub ended: SystemTime,
    pub exit: Option<i32>,
}

impl Ended {
    pub fn failed(&self) -> bool {
        self.exit.is_some_and(|c| c != 0)
    }
}

/// What stopped when Artoo quit, shown over the new shell; `Run again` while nothing else ran.
#[derive(Clone, Debug)]
pub struct Restored {
    pub command: Option<String>,
    pub at: SystemTime,
    pub again: bool,
}

/// One terminal.
pub struct Terminal {
    pub id: u32,
    /// The page it is a tab of: the id of the page's first terminal (Design round 82, A4).
    pub page: u32,
    /// The project it belongs to: the tab's repository.
    pub root: PathBuf,
    /// What it was opened to run, numbered when two share it (`zsh 2`).
    pub name: String,
    /// The folder it opened in.
    pub folder: PathBuf,
    /// The command it was opened to run; none for the shell alone.
    pub runs: Option<String>,
    pub opened: SystemTime,
    pub engine: Option<Arc<Engine>>,
    /// It came back after a restart: what stopped then.
    pub restored: Option<Restored>,
    /// New output since you looked (the blue dot).
    pub news: bool,
    /// A program asks for you (the orange dot), its words and when.
    pub call: Option<(String, SystemTime)>,
    /// A long command ended while it was not on screen (its row's glyph).
    pub away: Option<Ended>,
    /// The last command that ended.
    pub last: Option<Ended>,
    /// The ports its programs listen on, read while it is on screen.
    pub ports: Vec<Port>,
    /// The branch of the folder it is in, and the folder it was read for.
    pub branch: Option<(PathBuf, Option<String>)>,
    /// A command to type once the shell is at its first prompt.
    pending: Option<String>,
    listening: Option<Task<()>>,
}

impl Terminal {
    /// Its page's route.
    pub fn route(&self) -> Route {
        route(self.page)
    }

    /// The folder its shell is in now: as the shell said, else where it opened.
    pub fn here(&self) -> PathBuf {
        self.engine
            .as_ref()
            .and_then(|e| e.shared.lock().ok()?.folder.clone())
            .unwrap_or_else(|| self.folder.clone())
    }

    /// The command running now, as the marks say, with when it started.
    pub fn running(&self) -> Option<Mark> {
        let e = self.engine.as_ref()?;
        let s = e.shared.lock().ok()?;
        s.marks.last().filter(|m| m.running()).cloned()
    }

    /// Something runs, as the marks or the PTY say: closing asks first (round 33, N2).
    pub fn busy(&self) -> Option<String> {
        if let Some(m) = self.running() {
            return Some(m.command.unwrap_or_else(|| "A program".into()));
        }
        let e = self.engine.as_ref()?;
        let integrated = e.shared.lock().ok().is_some_and(|s| s.integrated);
        // Without marks, the program in front of the shell, by its name.
        (!integrated)
            .then(|| e.foreground().map(|(_, name)| name))
            .flatten()
    }

    /// The marks, oldest first.
    pub fn marks(&self) -> Vec<Mark> {
        (self.engine.as_ref())
            .and_then(|e| e.shared.lock().ok().map(|s| s.marks.clone()))
            .unwrap_or_default()
    }

    /// What its row and the list say runs or ran: the command running, else the last, else what it was opened to
    /// run, else the shell.
    pub fn what(&self) -> String {
        if let Some(m) = self.running() {
            return m.command.unwrap_or_default();
        }
        if let Some(last) = &self.last {
            return last.command.clone();
        }
        if let Some(r) = self.restored.as_ref().and_then(|r| r.command.clone()) {
            return r;
        }
        self.runs.clone().unwrap_or_else(|| self.name.clone())
    }

    fn write(&self, text: &str) {
        if let Some(e) = &self.engine {
            e.write(text.as_bytes());
        }
    }
}

/// What the store tells the pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changed {
    /// New output in terminal `id`: its page redraws when it shows it.
    Output(u32),
    /// The terminals, their names or their states changed.
    List,
}

/// A terminal kept from the last run, not opened again yet.
#[derive(Clone, Debug)]
pub struct Kept {
    pub id: u32,
    pub page: u32,
    pub root: PathBuf,
    pub name: String,
    pub folder: PathBuf,
    pub runs: Option<String>,
    pub opened: SystemTime,
    pub last: Option<Ended>,
    /// What was running at quit.
    pub stopped: Option<String>,
    pub quit: SystemTime,
}

pub struct Store {
    pub terminals: Vec<Terminal>,
    kept: Vec<Kept>,
    next: u32,
    pub user: User,
    /// Each tab's frame, with its repository: what is on screen there, its menu redrawn.
    frames: Vec<(PathBuf, Rc<dyn Frame>)>,
    /// The terminal the last notice told of: what its Show opens.
    pub told: Option<u32>,
    /// Each page's tab on screen, by the page's id.
    front: HashMap<u32, u32>,
    _ports: Option<Task<()>>,
}

impl EventEmitter<Changed> for Store {}

struct Shared(Entity<Store>);

impl Global for Shared {}

/// The app's one store.
pub fn get(cx: &mut App) -> Entity<Store> {
    if let Some(shared) = cx.try_global::<Shared>() {
        return shared.0.clone();
    }
    let store = cx.new(|cx| {
        let (kept, next) = read_kept();
        let mut s = Store {
            terminals: Vec::new(),
            kept,
            next,
            user: User::current(),
            frames: Vec::new(),
            told: None,
            front: HashMap::new(),
            _ports: None,
        };
        s._ports = Some(s.poll_ports(cx));
        s
    });
    cx.set_global(Shared(store.clone()));
    // At quit, the last lines of each terminal are kept for the next start.
    let at_quit = store.clone();
    cx.on_app_quit(move |cx| {
        at_quit.update(cx, |s, _| s.save(true));
        async {}
    })
    .detach();
    store
}

impl Store {
    /// Tab `frame` on repository `root`: once it is known, and again when the tab opens another.
    pub fn add_frame(&mut self, root: PathBuf, frame: Rc<dyn Frame>) {
        let same = |f: &Rc<dyn Frame>| std::ptr::addr_eq(Rc::as_ptr(f), Rc::as_ptr(&frame));
        self.frames.retain(|(_, f)| !same(f));
        self.frames.push((root, frame));
    }

    /// The tab whose repository holds `path`, the deepest when they nest, with that repository.
    pub fn frame_for(&self, path: &Path) -> Option<(PathBuf, Rc<dyn Frame>)> {
        (self.frames.iter())
            .filter(|(r, _)| path.starts_with(r))
            .max_by_key(|(r, _)| r.components().count())
            .cloned()
    }

    /// A tab on repository `root`.
    pub fn frame_of(&self, root: &Path) -> Option<Rc<dyn Frame>> {
        (self.frames.iter())
            .find(|(r, _)| r == root)
            .map(|(_, f)| f.clone())
    }

    pub fn get(&self, id: u32) -> Option<&Terminal> {
        self.terminals.iter().find(|t| t.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Terminal> {
        self.terminals.iter_mut().find(|t| t.id == id)
    }

    /// Project `root`'s terminals, in the order they were opened.
    pub fn of(&self, root: &Path) -> impl Iterator<Item = &Terminal> {
        self.terminals.iter().filter(move |t| t.root == root)
    }

    /// Project `root`'s terminals kept from the last run and not opened again yet.
    pub fn kept_of(&self, root: &Path) -> impl Iterator<Item = &Kept> {
        self.kept.iter().filter(move |k| k.root == root)
    }

    /// A terminal kept from the last run, by its id.
    pub fn kept(&self, id: u32) -> Option<&Kept> {
        self.kept.iter().find(|k| k.id == id)
    }

    /// Its name, running or kept.
    /// Terminal `id` named `name`, kept so (The Design's 201).
    pub fn rename(&mut self, id: u32, name: String, cx: &mut Context<Self>) {
        if let Some(t) = self.get_mut(id) {
            t.name = name;
        }
        self.save(false);
        cx.emit(Changed::List);
        cx.notify();
    }

    pub fn name(&self, id: u32) -> Option<String> {
        (self.get(id).map(|t| t.name.clone())).or_else(|| self.kept(id).map(|k| k.name.clone()))
    }

    /// The name for a new terminal of `base` in `root`: numbered when another has it (round 33, N3).
    fn fresh_name(&self, root: &Path, base: &str) -> String {
        let taken = |name: &str| self.of(root).any(|t| t.name == name);
        if !taken(base) {
            return base.to_owned();
        }
        (2..)
            .map(|n| format!("{base} {n}"))
            .find(|n| !taken(n))
            .unwrap_or_default()
    }

    /// A new terminal in `root`, its shell in `folder`, `runs` typed once it is at its prompt, named `name` or after
    /// what it runs: the last tab of page `page`, or a page of its own. Its id.
    pub fn open(
        &mut self,
        root: PathBuf,
        folder: PathBuf,
        runs: Option<String>,
        name: Option<String>,
        page: Option<u32>,
        cx: &mut Context<Self>,
    ) -> u32 {
        let id = self.next;
        self.next += 1;
        let page = page
            .filter(|p| self.terminals.iter().any(|t| t.page == *p))
            .unwrap_or(id);
        self.front.insert(page, id);
        let base = name.unwrap_or_else(|| match &runs {
            Some(cmd) => command_name(cmd),
            None => self.user.shell_name(),
        });
        let name = self.fresh_name(&root, &base);
        let mut t = Terminal {
            id,
            page,
            root,
            name,
            folder,
            runs: runs.clone(),
            opened: crate::clock::now(),
            engine: None,
            restored: None,
            news: false,
            call: None,
            away: None,
            last: None,
            ports: Vec::new(),
            branch: None,
            pending: runs,
            listening: None,
        };
        self.start(&mut t, None, cx);
        self.terminals.push(t);
        self.save(false);
        cx.emit(Changed::List);
        id
    }

    /// Terminal `id` of `root` as a page asks for it: running, or brought back from the last run with its last lines
    /// and a new shell, or, unknown, a new shell named after it.
    pub fn ensure(&mut self, root: &Path, id: u32, cx: &mut Context<Self>) {
        if self.get(id).is_some() {
            return;
        }
        let kept = self.kept.iter().position(|k| k.id == id && k.root == root);
        let lines = self.take_lines(id);
        let mut t = match kept.map(|i| self.kept.remove(i)) {
            Some(k) => Terminal {
                id,
                page: k.page,
                root: k.root,
                name: k.name,
                folder: k.folder,
                runs: k.runs,
                opened: k.opened,
                engine: None,
                restored: Some(Restored {
                    command: k.stopped,
                    at: k.quit,
                    again: true,
                })
                .filter(|r| r.command.is_some() || lines.is_some()),
                news: false,
                call: None,
                away: None,
                last: k.last,
                ports: Vec::new(),
                branch: None,
                pending: None,
                listening: None,
            },
            None => Terminal {
                id,
                page: id,
                root: root.to_owned(),
                name: self.fresh_name(root, &self.user.shell_name()),
                folder: root.to_owned(),
                runs: None,
                opened: crate::clock::now(),
                engine: None,
                restored: None,
                news: false,
                call: None,
                away: None,
                last: None,
                ports: Vec::new(),
                branch: None,
                pending: None,
                listening: None,
            },
        };
        self.next = self.next.max(id + 1);
        self.start(&mut t, lines, cx);
        self.terminals.push(t);
        self.save(false);
        cx.emit(Changed::List);
    }

    /// Page `page` of `root` as a tab asks for it: its terminals kept from the last run brought back, one new shell
    /// when it has none.
    pub fn ensure_page(&mut self, root: &Path, page: u32, cx: &mut Context<Self>) {
        let kept: Vec<u32> = (self.kept.iter())
            .filter(|k| k.page == page && k.root == root)
            .map(|k| k.id)
            .collect();
        for id in kept {
            self.ensure(root, id, cx);
        }
        if !self.terminals.iter().any(|t| t.page == page) {
            self.ensure(root, page, cx);
        }
    }

    /// Page `page`'s terminals, its tabs, in the order they were opened.
    pub fn tabs(&self, page: u32) -> impl Iterator<Item = &Terminal> {
        self.terminals.iter().filter(move |t| t.page == page)
    }

    /// The page terminal `id` is a tab of, running or kept.
    pub fn page_of(&self, id: u32) -> Option<u32> {
        (self.get(id).map(|t| t.page)).or_else(|| self.kept(id).map(|k| k.page))
    }

    /// Page `page`'s tab on screen: the one last brought to the front, else its first.
    pub fn front_of(&self, page: u32) -> Option<u32> {
        (self.front.get(&page).copied())
            .filter(|id| self.get(*id).is_some_and(|t| t.page == page))
            .or_else(|| self.tabs(page).next().map(|t| t.id))
    }

    /// Terminal `id` brought to the front of its page: the route to open for it.
    pub fn bring(&mut self, id: u32) -> Route {
        let page = self.page_of(id).unwrap_or(id);
        self.front.insert(page, id);
        route(page)
    }

    /// Page `page`'s name, as Open and the crumbs say it (Design round 82, A4): its branch's last part, as the first
    /// of its tabs read it, else its first terminal's name.
    pub fn page_name(&self, page: u32) -> Option<String> {
        let first = self.tabs(page).next();
        // The branch says what the page is for, unless it is the default one (The Design's 192: `tests` on main).
        let branch = (self.tabs(page))
            .find_map(|t| t.branch.as_ref().and_then(|(_, b)| b.clone()))
            .filter(|b| b != "main" && b != "master")
            .map(|b| b.rsplit('/').next().unwrap_or(&b).to_owned());
        // Else the tab in front's name (The Design's 174: `git`, its log in front).
        let front = self.front_of(page).and_then(|id| self.get(id));
        branch
            .or_else(|| front.map(|t| t.name.clone()))
            .or_else(|| first.map(|t| t.name.clone()))
            .or_else(|| self.kept(page).map(|k| k.name.clone()))
    }

    /// Restart: terminal `id`'s shell stopped and a new one started in its place, what it was opened to run typed
    /// again.
    pub fn restart(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(i) = self.terminals.iter().position(|t| t.id == id) else {
            return;
        };
        let mut t = self.terminals.remove(i);
        // Its listening goes first, so the old shell's end does not close the page.
        t.listening = None;
        if let Some(e) = t.engine.take() {
            e.stop();
        }
        t.restored = None;
        t.last = None;
        t.call = None;
        t.news = false;
        t.away = None;
        t.ports.clear();
        t.pending = t.runs.clone();
        self.start(&mut t, None, cx);
        self.terminals.insert(i, t);
        cx.emit(Changed::List);
        cx.emit(Changed::Output(id));
    }

    /// The lines kept for `id` at the last quit, read once.
    fn take_lines(&mut self, id: u32) -> Option<String> {
        let dir = data_dir()?;
        let path = dir.join("lines").join(format!("{id}.txt"));
        let text = std::fs::read_to_string(&path).ok();
        let _ = std::fs::remove_file(&path);
        text.filter(|t| !t.is_empty())
    }

    /// The shell started for `t`: its last lines first when it came back, the strip's two lines under them.
    fn start(&mut self, t: &mut Terminal, lines: Option<String>, cx: &mut Context<Self>) {
        let (program, args) = shell::command(&self.user, true);
        let (tx, rx) = async_channel::bounded(1024);
        let folder = if t.folder.is_dir() {
            t.folder.clone()
        } else {
            t.root.clone()
        };
        let size = (crate::engine::LAST_SIZE.lock().ok().and_then(|s| *s)).unwrap_or(Size {
            cols: 100,
            rows: 30,
            cell_width: 7.,
            cell_height: 20.,
        });
        match Engine::start(program, args, folder, size, palette(), tx) {
            Ok(engine) => {
                if let Some(lines) = lines {
                    engine.restore(&lines);
                }
                if t.restored.is_some() {
                    engine.strip();
                }
                t.engine = Some(Arc::new(engine));
                t.listening = Some(self.listen(t.id, rx, cx));
            }
            Err(e) => {
                log::warn!("terminal: the shell did not start: {e}");
            }
        }
    }

    fn listen(
        &self,
        id: u32,
        rx: async_channel::Receiver<Wake>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn(async move |this, cx| {
            while let Ok(first) = rx.recv().await {
                let mut wakes = vec![first];
                while let Ok(w) = rx.try_recv() {
                    wakes.push(w);
                }
                let more = this
                    .update(cx, |s, cx| s.woke(id, wakes, cx))
                    .unwrap_or(false);
                if !more {
                    break;
                }
                // At most once a frame.
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
            }
        })
    }

    /// Whether terminal `id` is the page on screen in a tab of its project.
    pub fn on_screen(&self, id: u32, cx: &App) -> bool {
        let Some(t) = self.get(id) else {
            return false;
        };
        self.front_of(t.page) == Some(id) && self.page_on_screen(id, cx)
    }

    /// Whether terminal `id`'s page is on screen, whichever tab is in front.
    pub fn page_on_screen(&self, id: u32, cx: &App) -> bool {
        let Some(t) = self.get(id) else {
            return false;
        };
        let route = t.route();
        (self.frames.iter())
            .filter(|(root, _)| *root == t.root)
            .any(|(_, f)| f.route(cx).as_ref() == Some(&route))
    }

    /// The menus of `root`'s tabs drawn again: a row's dot changed.
    fn redraw(&self, root: &Path, cx: &mut App) {
        for (r, f) in &self.frames {
            if r == root {
                f.redraw(cx);
            }
        }
    }

    /// The reader's news; whether to go on listening.
    fn woke(&mut self, id: u32, wakes: Vec<Wake>, cx: &mut Context<Self>) -> bool {
        let shown = self.on_screen(id, cx);
        // A command that ends while its page is on screen, its tab behind, has its tab's dot, not the row's mark
        // (The Design's 186 against its 192).
        let page_shown = self.page_on_screen(id, cx);
        let Some(t) = self.get_mut(id) else {
            return false;
        };
        let root = t.root.clone();
        let mut row = false;
        let mut ended_long: Option<Ended> = None;
        let mut exit = false;
        for w in wakes {
            match w {
                Wake::Output => {
                    if !shown && !t.news {
                        t.news = true;
                        row = true;
                    }
                }
                Wake::Call => {
                    let call = (t.engine.as_ref()).and_then(|e| e.shared.lock().ok()?.call.clone());
                    if !shown && call.is_some() {
                        t.call = call;
                        row = true;
                    }
                }
                Wake::Ended(mark) => {
                    let m = t.marks().into_iter().find(|m| m.id == mark);
                    if let Some(m) = m
                        && let (Some(started), Some(ended)) = (m.started, m.ended)
                    {
                        let end = Ended {
                            command: m.command.clone().unwrap_or_default(),
                            started,
                            ended,
                            exit: m.exit,
                        };
                        let long = ended.duration_since(started).unwrap_or_default() >= LONG;
                        if long && !page_shown {
                            t.away = Some(end.clone());
                            ended_long = Some(end.clone());
                        }
                        t.last = Some(end);
                        // It ran something since Artoo quit: `Run again` goes.
                        if let Some(r) = &mut t.restored {
                            r.again = false;
                        }
                        row = true;
                    }
                }
                Wake::Exit => exit = true,
            }
        }
        // The command a terminal was opened to run, typed at its first prompt.
        if t.pending.is_some() && t.engine.as_ref().is_some_and(|e| at_prompt(e)) {
            let cmd = t.pending.take().unwrap_or_default();
            t.write(&format!("{cmd}\r"));
        }
        if exit {
            // The shell ended (`exit`): its tab goes, its page with it when it was the page's last (Design round 82, A4).
            let (route, page) = (t.route(), t.page);
            self.drop_terminal(id);
            if self.tabs(page).next().is_none() {
                for (r, f) in &self.frames {
                    if *r == root {
                        f.close_item(route.clone(), cx);
                    }
                }
            } else {
                self.redraw(&root, cx);
            }
            cx.emit(Changed::List);
            return false;
        }
        if shown {
            cx.emit(Changed::Output(id));
        }
        if row {
            cx.emit(Changed::List);
            self.redraw(&root, cx);
        }
        if let Some(end) = ended_long {
            self.save(false);
            crate::notify::ended(self, id, &end, cx);
        }
        true
    }

    /// Terminal `id` on screen now: its dots go.
    pub fn seen(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(t) = self.get_mut(id) else {
            return;
        };
        let changed = t.news || t.call.is_some() || t.away.is_some();
        t.news = false;
        t.call = None;
        t.away = None;
        if let Some(e) = &t.engine
            && let Ok(mut s) = e.shared.lock()
        {
            s.call = None;
        }
        if changed {
            let root = t.root.clone();
            cx.emit(Changed::List);
            self.redraw(&root, cx);
        }
    }

    /// Terminal `id` gone: its shell stopped, nothing of it kept.
    pub fn drop_terminal(&mut self, id: u32) {
        if let Some(i) = self.terminals.iter().position(|t| t.id == id) {
            let t = self.terminals.remove(i);
            if let Some(e) = &t.engine {
                e.stop();
            }
        }
        self.kept.retain(|k| k.id != id);
        self.save(false);
    }

    /// `Run again` of a restored terminal, or of a command: typed into its shell.
    pub fn type_line(&mut self, id: u32, line: &str, cx: &mut Context<Self>) {
        if let Some(t) = self.get_mut(id) {
            if let Some(r) = &mut t.restored {
                r.again = false;
            }
            t.write(&format!("{line}\r"));
        }
        cx.emit(Changed::List);
    }

    /// The ports the terminals on screen listen on, every few seconds (round 34, X1: only while on screen).
    fn poll_ports(&self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let Ok(asked) = this.update(cx, |s, cx| {
                    (s.terminals.iter())
                        .filter(|t| s.on_screen(t.id, cx))
                        .filter_map(|t| Some((t.id, t.engine.as_ref()?.pid())))
                        .collect::<Vec<_>>()
                }) else {
                    break;
                };
                if asked.is_empty() {
                    continue;
                }
                let found = cx
                    .background_executor()
                    .spawn(async move {
                        asked
                            .into_iter()
                            .map(|(id, pid)| (id, procs::ports(pid)))
                            .collect::<Vec<_>>()
                    })
                    .await;
                let more = this.update(cx, |s, cx| {
                    for (id, ports) in found {
                        if let Some(t) = s.get_mut(id)
                            && t.ports != ports
                        {
                            t.ports = ports;
                            cx.emit(Changed::Output(id));
                        }
                    }
                });
                if more.is_err() {
                    break;
                }
            }
        })
    }

    /// Kept for the next start: each terminal, and at quit its last lines and what was running.
    pub fn save(&self, quitting: bool) {
        let Some(dir) = data_dir() else {
            return;
        };
        let now = crate::clock::now();
        let mut list: Vec<Value> = Vec::new();
        for t in &self.terminals {
            let stopped = quitting
                .then(|| t.running().and_then(|m| m.command))
                .flatten()
                .or_else(|| t.restored.as_ref().and_then(|r| r.command.clone()));
            if quitting && let Some(e) = &t.engine {
                let lines = e.snapshot(KEPT_LINES);
                let dir = dir.join("lines");
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(dir.join(format!("{}.txt", t.id)), lines);
            }
            list.push(json!({
                "id": t.id,
                "page": t.page,
                "root": t.root,
                "name": t.name,
                "folder": t.here(),
                "runs": t.runs,
                "opened": secs(t.opened),
                "last": t.last.as_ref().map(ended_json),
                "stopped": stopped,
                "quit": secs(if quitting { now } else { t.restored.as_ref().map_or(now, |r| r.at) }),
            }));
        }
        // The ones kept and not opened again yet stay kept.
        for k in &self.kept {
            list.push(json!({
                "id": k.id,
                "page": k.page,
                "root": k.root,
                "name": k.name,
                "folder": k.folder,
                "runs": k.runs,
                "opened": secs(k.opened),
                "last": k.last.as_ref().map(ended_json),
                "stopped": k.stopped,
                "quit": secs(k.quit),
            }));
        }
        let all = json!({
            "next": self.next,
            "terminals": list,
        });
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(
            dir.join("terminals.json"),
            serde_json::to_string_pretty(&all).unwrap_or_default(),
        );
    }
}

/// Whether the shell is at its prompt for the first time: its integration said so, or it says nothing.
/// A prompt is up and its line editor reads: the prompt drawn to its end (B), or the terminal out of canonical mode
/// when a theme's prompt lost its B.
fn at_prompt(e: &Engine) -> bool {
    let (prompt, ended) = e.shared.lock().ok().map_or((false, false), |s| {
        (
            s.marks.last().is_some_and(|m| m.started.is_none()),
            s.at_input,
        )
    });
    prompt && (ended || e.editing())
}

/// A command's terminal is named after its program: `./gradlew :api:run` → `gradlew`.
pub fn command_name(cmd: &str) -> String {
    let first = cmd
        .split_whitespace()
        .find(|w| !w.contains('='))
        .unwrap_or(cmd);
    let name = first.rsplit('/').next().unwrap_or(first);
    if name.is_empty() {
        "shell".into()
    } else {
        name.into()
    }
}

/// The theme's palette as a program may ask for it.
pub fn palette() -> Palette {
    let rgb = |c: artoo_plugin_sdk::gpui::Rgba| alacritty_terminal::vte::ansi::Rgb {
        r: (c.r * 255.).round() as u8,
        g: (c.g * 255.).round() as u8,
        b: (c.b * 255.).round() as u8,
    };
    let mut p = [rgb(theme::text()); 18];
    for (n, slot) in p.iter_mut().take(16).enumerate() {
        *slot = rgb(theme::ansi(n));
    }
    p[16] = rgb(theme::text());
    p[17] = rgb(theme::editor());
    Arc::new(std::sync::Mutex::new(p))
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn time(v: &Value) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(v.as_u64().unwrap_or(0))
}

fn ended_json(e: &Ended) -> Value {
    json!({
        "command": e.command,
        "started": secs(e.started),
        "ended": secs(e.ended),
        "exit": e.exit,
    })
}

fn ended_of(v: &Value) -> Option<Ended> {
    Some(Ended {
        command: v["command"].as_str()?.to_owned(),
        started: time(&v["started"]),
        ended: time(&v["ended"]),
        exit: v["exit"].as_i64().map(|c| c as i32),
    })
}

/// What was kept: the terminals and the next id.
fn read_kept() -> (Vec<Kept>, u32) {
    let text = data_dir()
        .and_then(|d| std::fs::read_to_string(d.join("terminals.json")).ok())
        .unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or_default();
    let kept: Vec<Kept> = (v["terminals"].as_array().cloned().unwrap_or_default())
        .iter()
        .filter_map(|t| {
            let id = t["id"].as_u64()? as u32;
            Some(Kept {
                id,
                page: t["page"].as_u64().map_or(id, |p| p as u32),
                root: PathBuf::from(t["root"].as_str()?),
                name: t["name"].as_str()?.to_owned(),
                folder: PathBuf::from(t["folder"].as_str()?),
                runs: t["runs"].as_str().map(str::to_owned),
                opened: time(&t["opened"]),
                last: ended_of(&t["last"]),
                stopped: t["stopped"].as_str().map(str::to_owned),
                quit: time(&t["quit"]),
            })
        })
        .collect();
    let next = (v["next"].as_u64().unwrap_or(1) as u32)
        .max(kept.iter().map(|k| k.id + 1).max().unwrap_or(1));
    (kept, next)
}

/// The branch checked out where `folder` is: its repository's HEAD, a worktree's own.
pub fn branch_of(folder: &Path) -> Option<String> {
    let mut dir = Some(folder);
    while let Some(d) = dir {
        let git = d.join(".git");
        let head = if git.is_dir() {
            Some(git.join("HEAD"))
        } else if let Ok(text) = std::fs::read_to_string(&git) {
            let gitdir = text.trim().strip_prefix("gitdir:")?.trim().to_owned();
            let gitdir = PathBuf::from(gitdir);
            Some(if gitdir.is_absolute() {
                gitdir.join("HEAD")
            } else {
                d.join(gitdir).join("HEAD")
            })
        } else {
            None
        };
        if let Some(head) = head {
            let text = std::fs::read_to_string(head).ok()?;
            let text = text.trim();
            return Some(match text.strip_prefix("ref: refs/heads/") {
                Some(name) => name.to_owned(),
                None => text.chars().take(7).collect(),
            });
        }
        dir = d.parent();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminal_is_named_after_what_it_runs() {
        assert_eq!(command_name("./gradlew :api:run"), "gradlew");
        assert_eq!(command_name("FOO=1 npm test"), "npm");
        assert_eq!(command_name("claude"), "claude");
    }

    #[test]
    fn a_page_route_reads_back() {
        assert_eq!(id_of(&route(7)), Some(7));
        assert_eq!(
            id_of(&Route {
                kind: "code.file".into(),
                args: "{}".into()
            }),
            None
        );
    }
}
