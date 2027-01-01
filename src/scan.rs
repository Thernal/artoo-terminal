//! What a shell says between the lines it prints: the operating system commands (OSC) the terminal acts on itself,
//! found in the PTY's bytes as they pass on to the grid's parser. The parser keeps what it knows (titles, colours,
//! links); these it does not know: the shell's marks (OSC 133, with the command it ran as OSC 633;E), the folder it is
//! in (OSC 7), and a program asking for you (OSC 9, 99 and 777).

use std::path::PathBuf;

/// What a shell or a program said, acted on once the bytes before it reached the grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// A prompt begins (`133;A`): a new command's mark.
    Prompt,
    /// The prompt ends and the command line begins (`133;B`).
    Input,
    /// The command line, as the shell ran it (`633;E;<line>`).
    Command(String),
    /// The command's output begins (`133;C`): it runs.
    Output,
    /// The command ended, with its exit code when the shell gave one (`133;D;<code>`).
    Ended(Option<i32>),
    /// The folder the shell is in (`7;file://<host><path>`).
    Folder(PathBuf),
    /// A program asks for you, in its words (`9;…`, `99;…`, `777;notify;…`).
    Call(String),
    /// A snapshot's shell sets the time of day (`1337;ArtooClock=HH:MM:SS`), in seconds; ignored outside one.
    Clock(u32),
    /// A snapshot's shell sets its own terminal's time of day (`1337;ArtooAt=HH:MM:SS`): what it runs starts and ends
    /// then, the clock the others read untouched (The Design's 184: db 2 h ago, lint 20 min).
    Own(u32),
}

/// The longest command a scan keeps: one longer is cut, and the rest of it ignored.
const MOST: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum State {
    #[default]
    Ground,
    Escape,
    Osc,
    OscEscape,
}

/// A scan of the PTY's bytes, across reads: a command may be split between two.
#[derive(Default)]
pub struct Scan {
    state: State,
    body: Vec<u8>,
}

impl Scan {
    /// The commands `bytes` ends, each with the index just after its last byte: the bytes up to there go to the
    /// parser before the command is acted on.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<(usize, Said)> {
        let mut found = Vec::new();
        for (i, &b) in bytes.iter().enumerate() {
            self.state = match (self.state, b) {
                (State::Ground, 0x1b) => State::Escape,
                (State::Ground, _) => State::Ground,
                (State::Escape, b']') => {
                    self.body.clear();
                    State::Osc
                }
                (State::Escape, 0x1b) => State::Escape,
                (State::Escape, _) => State::Ground,
                (State::Osc, 0x07) => {
                    found.extend(self.end().map(|s| (i + 1, s)));
                    State::Ground
                }
                (State::Osc, 0x1b) => State::OscEscape,
                // A control byte ends an OSC without meaning it (CAN, SUB): what was gathered is dropped.
                (State::Osc, 0x18 | 0x1a) => State::Ground,
                (State::Osc, b) => {
                    if self.body.len() < MOST {
                        self.body.push(b);
                    }
                    State::Osc
                }
                (State::OscEscape, b'\\') => {
                    found.extend(self.end().map(|s| (i + 1, s)));
                    State::Ground
                }
                // ESC then not `\`: the OSC is over, and this ESC begins what follows.
                (State::OscEscape, b']') => {
                    self.body.clear();
                    State::Osc
                }
                (State::OscEscape, _) => State::Ground,
            };
        }
        found
    }

    fn end(&mut self) -> Option<Said> {
        let body = String::from_utf8_lossy(&self.body).into_owned();
        self.body.clear();
        said(&body)
    }
}

/// What an OSC's body says, when it is one the terminal acts on.
pub fn said(body: &str) -> Option<Said> {
    let (code, rest) = body.split_once(';').unwrap_or((body, ""));
    match code {
        "133" => {
            let (kind, args) = rest.split_once(';').unwrap_or((rest, ""));
            match kind {
                "A" => Some(Said::Prompt),
                "B" => Some(Said::Input),
                "C" => Some(Said::Output),
                "D" => Some(Said::Ended(
                    args.split(';').next().and_then(|c| c.trim().parse().ok()),
                )),
                _ => None,
            }
        }
        "633" => rest
            .strip_prefix("E;")
            .map(|line| Said::Command(unescape(line.split(';').next().unwrap_or(line)))),
        "7" => folder(rest).map(Said::Folder),
        // OSC 9;4 is a progress bar (ConEmu, Windows Terminal), 9;9 a folder: numbers first, no words for you.
        "9" if !rest.is_empty() && !starts_with_number_field(rest) => Some(Said::Call(rest.into())),
        "99" => kitty(rest).map(Said::Call),
        "1337" => (rest
            .strip_prefix("ArtooClock=")
            .and_then(day_time)
            .map(Said::Clock))
        .or_else(|| {
            rest.strip_prefix("ArtooAt=")
                .and_then(day_time)
                .map(Said::Own)
        }),
        "777" => {
            let mut parts = rest.splitn(3, ';');
            (parts.next() == Some("notify")).then(|| {
                let title = parts.next().unwrap_or_default();
                match parts.next().filter(|b| !b.is_empty()) {
                    Some(body) if !title.is_empty() => format!("{title}: {body}"),
                    Some(body) => body.into(),
                    None => title.into(),
                }
            })
        }
        .filter(|w| !w.is_empty())
        .map(Said::Call),
        _ => None,
    }
}

/// `4;1;30` and `9;/path`: ConEmu's numbered sub-commands, not words.
/// `HH:MM:SS` (or `HH:MM`) as seconds into the day.
fn day_time(t: &str) -> Option<u32> {
    let mut parts = t.trim().split(':').map(|p| p.parse::<u32>().ok());
    let (h, m) = (parts.next()??, parts.next()??);
    let s = parts.next().flatten().unwrap_or(0);
    (h < 24 && m < 60 && s < 60).then_some(h * 3600 + m * 60 + s)
}

fn starts_with_number_field(rest: &str) -> bool {
    let first = rest.split(';').next().unwrap_or(rest);
    !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) && rest.contains(';')
}

/// Kitty's notification (`99;<metadata>;<payload>`): its words when it is the title or the body, sent at once
/// (`d=0` says more follows: the parts are joined by the program's last one, which is all a call needs to say).
fn kitty(rest: &str) -> Option<String> {
    let (meta, payload) = rest.split_once(';')?;
    let encoded = meta.split(':').any(|kv| kv == "e=1");
    let words = if encoded {
        String::from_utf8(base64_decode(payload)?).ok()?
    } else {
        payload.to_owned()
    };
    (!words.trim().is_empty()).then(|| words.trim().to_owned())
}

/// `file://host/path` with its `%xx` read back: the folder alone, whatever the host.
fn folder(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let path = &rest[rest.find('/')?..];
    let mut bytes = Vec::with_capacity(path.len());
    let mut it = path.bytes();
    while let Some(b) = it.next() {
        if b == b'%' {
            let hex = [it.next()?, it.next()?];
            bytes.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            bytes.push(b);
        }
    }
    let path = String::from_utf8(bytes).ok()?;
    Some(PathBuf::from(if cfg!(windows) {
        drive(&path)
    } else {
        path
    }))
}

/// A file address's path as Windows writes it: `/C:/Users` is `C:\Users`, `///server/share` is `\\server\share`.
pub fn drive(path: &str) -> String {
    let bytes = path.as_bytes();
    let lettered = bytes.len() > 2 && bytes[1].is_ascii_alphabetic() && bytes[2] == b':';
    let path = match path.strip_prefix('/') {
        Some(rest) if lettered || rest.starts_with("//") => rest,
        _ => path,
    };
    path.replace('/', "\\")
}

/// A command line as the integration wrote it: `\\` a backslash, `\xHH` a byte (`;` and controls).
pub fn unescape(line: &str) -> String {
    let mut out = Vec::with_capacity(line.len());
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'\\' && bytes.get(i + 1) == Some(&b'x'))
            .then(|| line.get(i + 2..i + 4))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        if let Some(b) = hex {
            out.push(b);
            i += 4;
        } else if bytes[i] == b'\\' && bytes.get(i + 1) == Some(&b'\\') {
            out.push(b'\\');
            i += 2;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for c in text
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
    {
        acc = acc << 6 | ABC.iter().position(|&a| a == c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marks_and_the_command_are_found_where_they_end() {
        let mut scan = Scan::default();
        let bytes = b"\x1b]133;A\x07~/pay \xe2\x9d\xaf \x1b]133;B\x07\x1b]633;E;make test\\x3b ls\x07\x1b]133;C\x07ok\n\x1b]133;D;2\x1b\\";
        let found = scan.feed(bytes);
        let said: Vec<_> = found.iter().map(|(_, s)| s.clone()).collect();
        assert_eq!(
            said,
            [
                Said::Prompt,
                Said::Input,
                Said::Command("make test; ls".into()),
                Said::Output,
                Said::Ended(Some(2)),
            ]
        );
        // Each is acted on after its own last byte.
        assert_eq!(found[0].0, 8);
        assert_eq!(found.last().unwrap().0, bytes.len());
    }

    #[test]
    fn a_command_split_between_two_reads_is_found_in_the_second() {
        let mut scan = Scan::default();
        assert!(scan.feed(b"out\x1b]133;").is_empty());
        assert_eq!(scan.feed(b"D;0\x07more"), [(4, Said::Ended(Some(0)))]);
        assert!(scan.feed(b"\x1b").is_empty());
        assert_eq!(scan.feed(b"]133;A\x1b\\"), [(8, Said::Prompt)]);
    }

    #[test]
    fn other_sequences_pass_untouched() {
        let mut scan = Scan::default();
        assert!(
            scan.feed(b"\x1b[31mred\x1b[0m \x1b]0;title\x07 \x1b]8;;https://x\x1b\\")
                .is_empty()
        );
    }

    #[test]
    fn a_program_asking_for_you_is_heard_in_each_way_it_asks() {
        assert_eq!(
            said("9;Claude needs your permission to use Bash"),
            Some(Said::Call(
                "Claude needs your permission to use Bash".into()
            ))
        );
        assert_eq!(said("9;4;1;30"), None);
        assert_eq!(
            said("777;notify;Codex;Approve the change?"),
            Some(Said::Call("Codex: Approve the change?".into()))
        );
        assert_eq!(
            said("99;i=1:d=0;Build done"),
            Some(Said::Call("Build done".into()))
        );
        assert_eq!(
            said("99;i=1:e=1;SGVsbG8="),
            Some(Said::Call("Hello".into()))
        );
    }

    #[test]
    fn the_folder_is_read_from_its_url() {
        assert_eq!(
            said("7;file://mac.local/Users/you/My%20Project"),
            Some(Said::Folder("/Users/you/My Project".into()))
        );
        assert_eq!(said("7;https://x/y"), None);
    }

    #[test]
    fn an_escaped_line_reads_back() {
        assert_eq!(unescape(r"echo a\x3bb \\n\x0a"), "echo a;b \\n\n");
    }

    #[test]
    fn a_snapshot_clock_is_the_time_of_day() {
        assert_eq!(said("1337;ArtooClock=10:47:50"), Some(Said::Clock(38_870)));
        assert_eq!(said("1337;ArtooClock=10:39"), Some(Said::Clock(38_340)));
        assert_eq!(said("1337;ArtooClock=25:00"), None);
        assert_eq!(said("1337;ArtooAt=08:51"), Some(Said::Own(31_860)));
        assert_eq!(said("1337;File=x"), None);
    }

    #[test]
    fn a_windows_folder_is_read_out_of_its_address() {
        assert_eq!(drive("/C:/Users/you"), r"C:\Users\you");
        assert_eq!(drive("/C:/"), r"C:\");
        assert_eq!(drive("///server/share"), r"\\server\share");
    }
}
