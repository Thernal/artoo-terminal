//! The system's side of a terminal: a program on a pseudoterminal, its output read on the engine's thread, what is
//! typed written to it. A Unix PTY on macOS and Linux, a pseudoconsole (ConPTY) on Windows; `alacritty_terminal` makes
//! both.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{Pty, Source, open};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Pty, Source, open};

use std::collections::HashMap;
use std::path::PathBuf;

/// What a terminal runs: a program, its arguments, and the variables it gets over the app's own (Windows; on Unix the
/// program is `env -i`, which says them all).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Start {
    pub program: String,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub folder: PathBuf,
}
