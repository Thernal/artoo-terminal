//! The terminal's own icons, beside the kit's: added as the plugin installs (`icons::add`) and drawn by their whole
//! names, `artoo-terminal/<name>`. An icon only the terminal draws is its own, with no change to the SDK.

use artoo_plugin_sdk::kit::{icons, lucide};

/// An icon of the terminal's by its whole name.
macro_rules! named {
    ($name:literal) => {
        concat!(env!("CARGO_PKG_NAME"), "/", $name)
    };
}

/// Paste (The Design's 180).
pub const CLIPBOARD: &str = named!("clipboard");
/// Select all, Select output: lines picked (The Design's 180).
pub const TEXT_SELECT: &str = named!("text-select");
/// Clear (Design round 78, A6).
pub const ERASER: &str = named!("eraser");
/// A program that waits for you (#260).
pub const CIRCLE_HELP: &str = named!("circle-help");
/// A command's output kept.
pub const BOOKMARK_PLUS: &str = named!("bookmark-plus");
/// A Makefile's targets.
pub const WRENCH: &str = named!("wrench");

/// Adds them, as the plugin installs.
pub fn add() {
    icons::add(
        env!("CARGO_PKG_NAME"),
        &[
            (
                "clipboard",
                lucide!(
                    r#"<rect width="8" height="4" x="8" y="2" rx="1" ry="1"/>"#
                    r#"<path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/>"#
                ),
            ),
            (
                "text-select",
                lucide!(
                    r#"<path d="M5 3a2 2 0 0 0-2 2"/><path d="M19 3a2 2 0 0 1 2 2"/><path d="M21 19a2 2 0 0 1-2 2"/>"#
                    r#"<path d="M5 21a2 2 0 0 1-2-2"/><path d="M9 3h1"/><path d="M9 21h1"/><path d="M14 3h1"/>"#
                    r#"<path d="M14 21h1"/><path d="M3 9v1"/><path d="M21 9v1"/><path d="M3 14v1"/><path d="M21 14v1"/>"#
                    r#"<path d="M7 8h8"/><path d="M7 12h10"/><path d="M7 16h6"/>"#
                ),
            ),
            (
                "eraser",
                lucide!(
                    r#"<path d="m7 21-4.3-4.3c-1-1-1-2.5 0-3.4l9.6-9.6c1-1 2.5-1 3.4 0l5.6 5.6c1 1 1 2.5 0 3.4L13 21"/>"#
                    r#"<path d="M22 21H7"/>"#
                    r#"<path d="m5 11 9 9"/>"#
                ),
            ),
            (
                "circle-help",
                lucide!(
                    r#"<circle cx="12" cy="12" r="10"/>"#
                    r#"<path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"/><path d="M12 17h.01"/>"#
                ),
            ),
            (
                "bookmark-plus",
                lucide!(
                    r#"<path d="m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2Z"/>"#
                    r#"<path d="M12 7v6"/><path d="M9 10h6"/>"#
                ),
            ),
            (
                "wrench",
                lucide!(
                    r#"<path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"/>"#
                ),
            ),
        ],
    );
}
