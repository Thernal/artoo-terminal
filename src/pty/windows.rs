//! A terminal on a Windows pseudoconsole (ConPTY). Its pipes are read and written by alacritty's own threads, which
//! wake a poller; the engine's reader waits on that poller and takes what came.

use super::Start;
use alacritty_terminal::event::{OnResize, WindowSize};
use alacritty_terminal::tty::{self, ChildEvent, EventedPty, EventedReadWrite, Options, Shell};
use polling::{Event, Events, PollMode, Poller};
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a program's last words are waited for once the shell ended: the console says nothing when it is done.
const LAST_WORDS: Duration = Duration::from_millis(250);

/// How long a write waits for a program that does not read, before the rest is dropped: the page writes on its own
/// thread.
const PATIENCE: Duration = Duration::from_secs(1);

/// The pseudoconsole, shared by the page, the reader and the writer; none once it is closed.
struct Inner {
    pty: Mutex<Option<tty::Pty>>,
    poller: Arc<Poller>,
}

pub struct Pty {
    inner: Arc<Inner>,
    pid: u32,
}

/// The program's output, read until it ends.
pub struct Source {
    inner: Arc<Inner>,
    events: Events,
    /// When the shell ended, and its code.
    ended: Option<(Instant, Option<i32>)>,
}

struct Sink(Arc<Inner>);

/// Starts it on a new pseudoconsole of `size`: the console, its output, and where what is typed is written.
pub fn open(start: Start, size: WindowSize) -> io::Result<(Pty, Source, Box<dyn Write + Send>)> {
    let options = Options {
        // The engine writes the program on the command line as it is: one in `Program Files` needs its quotes.
        shell: Some(Shell::new(format!("\"{}\"", start.program), start.args)),
        working_directory: Some(start.folder),
        drain_on_exit: true,
        env: start.env,
        escape_args: true,
    };
    let mut pty = tty::new(&options, size, 0)?;
    let pid = pty.child_watcher().pid().map_or(0, |p| p.get());
    let poller = Arc::new(Poller::new()?);
    // SAFETY: on Windows nothing is borrowed: the pipes' threads hold the poller themselves.
    unsafe { pty.register(&poller, Event::readable(0), PollMode::Level)? };
    let inner = Arc::new(Inner {
        pty: Mutex::new(Some(pty)),
        poller,
    });
    let source = Source {
        inner: inner.clone(),
        events: Events::new(),
        ended: None,
    };
    let sink = Box::new(Sink(inner.clone()));
    Ok((Pty { inner, pid }, source, sink))
}

impl Pty {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn resize(&self, size: WindowSize) {
        if let Ok(mut pty) = self.inner.pty.lock()
            && let Some(pty) = pty.as_mut()
        {
            pty.on_resize(size);
        }
    }

    /// The program the shell runs, when one does: a console has no foreground group, so it is the shell's own child.
    pub fn foreground(&self) -> Option<(i32, String)> {
        let pid = crate::procs::child(self.pid)?;
        Some((pid as i32, crate::procs::name(pid)))
    }

    /// Whether a line editor reads: a console does not say, the shell's marks do.
    pub fn editing(&self) -> bool {
        false
    }

    /// The console closed, which ends the shell and what it runs: on a thread of its own, as closing waits for them.
    pub fn close(&self) {
        if let Some(pty) = self.inner.pty.lock().ok().and_then(|mut p| p.take()) {
            let _ = self.inner.poller.notify();
            std::thread::spawn(move || drop(pty));
        }
    }
}

impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            {
                let Ok(mut pty) = self.inner.pty.lock() else {
                    return Ok(0);
                };
                let Some(pty) = pty.as_mut() else {
                    return Ok(0);
                };
                let n = pty.reader().read(buf)?;
                if n > 0 {
                    return Ok(n);
                }
                if self.ended.is_none()
                    && let Some(ChildEvent::Exited(status)) = pty.next_child_event()
                {
                    self.ended = Some((Instant::now(), status.and_then(|s| s.code())));
                }
            }
            let wait = match self.ended {
                Some((at, _)) => match LAST_WORDS.checked_sub(at.elapsed()) {
                    Some(left) => Some(left),
                    None => return Ok(0),
                },
                None => None,
            };
            self.events.clear();
            self.inner.poller.wait(&mut self.events, wait)?;
        }
    }
}

impl Source {
    /// The shell's exit code, once its output ended.
    pub fn code(&self) -> Option<i32> {
        self.ended.and_then(|(_, code)| code)
    }
}

impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let since = Instant::now();
        loop {
            {
                let mut pty = (self.0.pty.lock()).map_err(|_| io::ErrorKind::BrokenPipe)?;
                let pty = pty.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
                let n = pty.writer().write(buf)?;
                if n > 0 || buf.is_empty() {
                    return Ok(n);
                }
            }
            if since.elapsed() > PATIENCE {
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
