//! A terminal on a Unix PTY.

use super::Start;
use alacritty_terminal::event::{OnResize, WindowSize};
use alacritty_terminal::tty::{self, Options, Shell};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::sync::Mutex;

pub struct Pty {
    pty: Mutex<Option<tty::Pty>>,
    master: RawFd,
    pid: u32,
}

/// The program's output, read until it ends.
pub struct Source {
    file: File,
    pid: u32,
}

/// Starts it on a new PTY of `size`: the PTY, its output, and where what is typed is written.
pub fn open(start: Start, size: WindowSize) -> io::Result<(Pty, Source, Box<dyn Write + Send>)> {
    let options = Options {
        shell: Some(Shell::new(start.program, start.args)),
        working_directory: Some(start.folder),
        drain_on_exit: true,
        env: start.env,
    };
    let pty = tty::new(&options, size, 0)?;
    let master = pty.file().as_raw_fd();
    let pid = pty.child().id();
    // The reader blocks on its own copy of the PTY; the page writes on another.
    let source = Source {
        file: dup_blocking(master)?,
        pid,
    };
    let sink = Box::new(dup_blocking(master)?);
    let pty = Pty {
        pty: Mutex::new(Some(pty)),
        master,
        pid,
    };
    Ok((pty, source, sink))
}

impl Pty {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn resize(&self, size: WindowSize) {
        if let Ok(mut pty) = self.pty.lock()
            && let Some(pty) = pty.as_mut()
        {
            pty.on_resize(size);
        }
    }

    /// The program in front of the shell, when one runs: its process group and its name.
    pub fn foreground(&self) -> Option<(i32, String)> {
        // SAFETY: a query on a descriptor this PTY owns.
        let group = unsafe { libc::tcgetpgrp(self.master) };
        (group > 0 && group as u32 != self.pid).then(|| (group, crate::procs::name(group as u32)))
    }

    /// Whether the terminal is out of canonical mode: a line editor reads it.
    pub fn editing(&self) -> bool {
        // SAFETY: a query on a descriptor this PTY owns, into a struct it fills.
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            libc::tcgetattr(self.master, &mut t) == 0 && t.c_lflag & libc::ICANON == 0
        }
    }

    /// The shell and what it runs stopped, the PTY closed: on a thread of its own, as a program that ignores the
    /// hangup would hold it.
    pub fn close(&self) {
        if let Some(pty) = self.pty.lock().ok().and_then(|mut p| p.take()) {
            std::thread::spawn(move || drop(pty));
        }
    }
}

impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file.read(buf)
    }
}

impl Source {
    /// The shell's exit code, once its output ended: the PTY closes a moment before the process can be waited for.
    pub fn code(&self) -> Option<i32> {
        for _ in 0..50 {
            let mut status = 0;
            // SAFETY: the shell is this process's child; its status is read once it ended.
            let waited = unsafe { libc::waitpid(self.pid as i32, &mut status, libc::WNOHANG) };
            if waited != 0 {
                return (waited > 0 && libc::WIFEXITED(status)).then(|| libc::WEXITSTATUS(status));
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        None
    }
}

/// A blocking copy of a descriptor: the PTY's own is left non-blocking, as alacritty set it.
fn dup_blocking(fd: RawFd) -> io::Result<File> {
    // SAFETY: a new descriptor this function owns from here on.
    unsafe {
        let copy = libc::dup(fd);
        if copy < 0 {
            return Err(io::Error::last_os_error());
        }
        let flags = libc::fcntl(copy, libc::F_GETFL);
        libc::fcntl(copy, libc::F_SETFL, flags & !libc::O_NONBLOCK);
        libc::fcntl(copy, libc::F_SETFD, libc::FD_CLOEXEC);
        Ok(File::from_raw_fd(copy))
    }
}
