//! A key typed into a terminal, as the bytes a program reads: xterm's way, as Terminal.app and iTerm2 send them. Esc,
//! ⇥ and ⌃ letters go to the shell (Design round 33, K1); ⌘ keys are Artoo's, but those it does not take are a Mac's
//! line edits: ⌘← and ⌘→ to the line's ends, ⌘⌫ the line before the cursor, ⌥← and ⌥→ by words.

use alacritty_terminal::term::TermMode;
use artoo_plugin_sdk::gpui::Keystroke;

/// The bytes `key` sends in `mode`; none for a key that sends nothing.
pub fn bytes(key: &Keystroke, mode: TermMode) -> Option<Vec<u8>> {
    let m = &key.modifiers;
    let app_cursor = mode.contains(TermMode::APP_CURSOR);
    // xterm's modifier parameter: 1 + ⇧ + ⌥·2 + ⌃·4.
    let param = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.control as u8;
    let esc = |s: &str| Some(format!("\x1b{s}").into_bytes());
    let csi_mod = |end: char| {
        if param > 1 {
            esc(&format!("[1;{param}{end}"))
        } else if app_cursor {
            esc(&format!("O{end}"))
        } else {
            esc(&format!("[{end}"))
        }
    };
    let tilde = |n: u8| {
        if param > 1 {
            esc(&format!("[{n};{param}~"))
        } else {
            esc(&format!("[{n}~"))
        }
    };
    if m.platform {
        return match key.key.as_str() {
            "left" => Some(vec![0x01]),
            "right" => Some(vec![0x05]),
            "backspace" => Some(vec![0x15]),
            _ => None,
        };
    }
    match key.key.as_str() {
        "enter" if m.alt => return esc("\r"),
        "enter" => return Some(vec![b'\r']),
        "tab" if m.shift => return esc("[Z"),
        "tab" => return Some(vec![b'\t']),
        "escape" => return Some(vec![0x1b]),
        "backspace" if m.control => return Some(vec![0x08]),
        "backspace" if m.alt => return Some(vec![0x1b, 0x7f]),
        "backspace" => return Some(vec![0x7f]),
        "space" if m.control => return Some(vec![0]),
        // ⌥← ⌥→ by words, as a Mac's terminals send them.
        "left" if m.alt && !m.shift && !m.control => return esc("b"),
        "right" if m.alt && !m.shift && !m.control => return esc("f"),
        "up" => return csi_mod('A'),
        "down" => return csi_mod('B'),
        "right" => return csi_mod('C'),
        "left" => return csi_mod('D'),
        "home" => return csi_mod('H'),
        "end" => return csi_mod('F'),
        "pageup" => return tilde(5),
        "pagedown" => return tilde(6),
        "insert" => return tilde(2),
        "delete" => return tilde(3),
        "f1" => return csi_ss3('P', param),
        "f2" => return csi_ss3('Q', param),
        "f3" => return csi_ss3('R', param),
        "f4" => return csi_ss3('S', param),
        "f5" => return tilde(15),
        "f6" => return tilde(17),
        "f7" => return tilde(18),
        "f8" => return tilde(19),
        "f9" => return tilde(20),
        "f10" => return tilde(21),
        "f11" => return tilde(23),
        "f12" => return tilde(24),
        _ => {}
    }
    if m.control
        && let Some(b) = control(&key.key)
    {
        return Some(if m.alt { vec![0x1b, b] } else { vec![b] });
    }
    // A char as typed, ⌥'s own included (a Mac's ⌥ writes characters).
    let typed = key.key_char.clone().filter(|c| !c.is_empty()).or_else(|| {
        (key.key.chars().count() == 1).then(|| {
            if m.shift {
                key.key.to_uppercase()
            } else {
                key.key.clone()
            }
        })
    })?;
    Some(typed.into_bytes())
}

fn csi_ss3(end: char, param: u8) -> Option<Vec<u8>> {
    Some(if param > 1 {
        format!("\x1b[1;{param}{end}").into_bytes()
    } else {
        format!("\x1bO{end}").into_bytes()
    })
}

/// ⌃ with a key: its control byte.
fn control(key: &str) -> Option<u8> {
    let mut chars = key.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    match c {
        'a'..='z' => Some(c as u8 - b'a' + 1),
        '@' | '2' => Some(0),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '-' | '7' => Some(0x1f),
        '?' | '8' => Some(0x7f),
        _ => None,
    }
}

/// Text pasted into the program: as one bracketed paste when it asked for it, else as typed, its line breaks returns.
pub fn paste(text: &str, mode: TermMode) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if mode.contains(TermMode::BRACKETED_PASTE) {
        // A paste cannot end the bracket itself.
        let text = text.replace("\x1b[201~", "");
        format!("\x1b[200~{text}\x1b[201~").into_bytes()
    } else {
        text.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(spec: &str) -> Keystroke {
        Keystroke::parse(spec).unwrap()
    }

    #[test]
    fn control_letters_esc_and_tab_go_to_the_shell() {
        let none = TermMode::empty();
        assert_eq!(bytes(&key("ctrl-c"), none), Some(vec![3]));
        assert_eq!(bytes(&key("escape"), none), Some(vec![0x1b]));
        assert_eq!(bytes(&key("tab"), none), Some(vec![b'\t']));
        assert_eq!(bytes(&key("shift-tab"), none), Some(b"\x1b[Z".to_vec()));
    }

    #[test]
    fn arrows_follow_the_cursor_mode_and_the_modifiers() {
        assert_eq!(
            bytes(&key("up"), TermMode::empty()),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            bytes(&key("up"), TermMode::APP_CURSOR),
            Some(b"\x1bOA".to_vec())
        );
        assert_eq!(
            bytes(&key("shift-up"), TermMode::empty()),
            Some(b"\x1b[1;2A".to_vec())
        );
        assert_eq!(
            bytes(&key("alt-left"), TermMode::empty()),
            Some(b"\x1bb".to_vec())
        );
        assert_eq!(bytes(&key("cmd-left"), TermMode::empty()), Some(vec![1]));
    }

    #[test]
    fn a_paste_is_bracketed_when_the_program_asked() {
        assert_eq!(paste("a\nb", TermMode::empty()), b"a\rb".to_vec());
        assert_eq!(
            paste("ls", TermMode::BRACKETED_PASTE),
            b"\x1b[200~ls\x1b[201~".to_vec()
        );
    }
}
