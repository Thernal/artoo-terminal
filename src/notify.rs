//! A long command that ended while you were elsewhere (Design round 34, X3): its row's glyph — failed red — with what
//! ran and how it ended in its tooltip, and the system's notification while no window of Artoo's is in front. Its
//! switch is Settings → Notifications' (the app's one place for notices), off until you turn it on, as a plugin's is.

use crate::page::{clock, took};
use crate::store::{Ended, Store};
use artoo_plugin_sdk::gpui::{App, Context};
use artoo_plugin_sdk::shell::Toast;
use artoo_plugin_sdk::shell::notices::{self, Kind, Source};

/// The notice of a long command that ended out of view.
pub const ENDED: &str = "artoo-terminal.ended";

/// The kinds of notice the terminal raises, offered as it installs.
pub fn offer(cx: &mut App) {
    notices::add_source(
        cx,
        Source::new(
            env!("CARGO_PKG_NAME"),
            "Terminal",
            vec![Kind::homed(ENDED, "A long command ended").system()],
        )
        .icon("terminal"),
    );
}

/// How a command ended, as its row's tooltip and the notification say it: `./gradlew test failed`, `exit 1 after
/// 2 min 14 s · 10:47`.
pub fn words(end: &Ended) -> (String, String) {
    let after = took(end.ended.duration_since(end.started).unwrap_or_default());
    let at = clock(end.ended);
    if end.failed() {
        (
            format!("{} failed", end.command),
            format!("exit {} after {after} · {at}", end.exit.unwrap_or(1)),
        )
    } else {
        (
            format!("{} finished", end.command),
            format!("after {after} · {at}"),
        )
    }
}

/// Terminal `id`'s long command ended out of view: the notice raised in one tab of its project; Show opens it.
pub fn ended(store: &mut Store, id: u32, end: &Ended, cx: &mut Context<Store>) {
    let Some(t) = store.get(id) else {
        return;
    };
    let (title, line) = words(end);
    let about = format!("{} · {line}", t.name);
    let root = t.root.clone();
    store.told = Some(id);
    if let Some(frame) = store.frame_of(&root) {
        let mut toast = Toast::new(title);
        toast.kind = Some(ENDED);
        toast.about = Some(about);
        toast.system = Some(format!("{ENDED}.{id}"));
        toast.button = Some(("Show", Box::new(crate::ShowEnded)));
        frame.toast(toast, cx);
    }
}
