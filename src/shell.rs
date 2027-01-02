//! The program a terminal runs: your own shell, as your system's terminal would start it, with none of Artoo's
//! variables or tokens (an app opened from Finder has a short PATH and Artoo's own environment), and the shell's
//! integration that marks each prompt and command (`shell/`), loaded beside your own files, never written into them.

use crate::pty::Start;
use std::collections::HashMap;
#[cfg(unix)]
use std::ffi::CStr;
use std::path::{Path, PathBuf};

/// The integration's files, written once per version under the plugin's folder.
const FILES: [(&str, &str); 5] = [
    ("zsh/.zshenv", include_str!("../shell/zsh/.zshenv")),
    (
        "zsh/integration.zsh",
        include_str!("../shell/zsh/integration.zsh"),
    ),
    (
        "bash/integration.bash",
        include_str!("../shell/bash/integration.bash"),
    ),
    (
        "fish/vendor_conf.d/artoo-terminal.fish",
        include_str!("../shell/fish/vendor_conf.d/artoo-terminal.fish"),
    ),
    (
        "powershell/integration.ps1",
        include_str!("../shell/powershell/integration.ps1"),
    ),
];

/// The shells the integration knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Zsh,
    Bash,
    Fish,
    /// Windows PowerShell 5.1 and PowerShell 7.
    PowerShell,
    /// Any other: it runs as it is, without marks.
    Other,
}

/// Who runs the terminal: their login shell and home, from the system's user database; on Windows, which has no login
/// shell, PowerShell 7 when it is installed, else the PowerShell Windows comes with.
#[derive(Clone, Debug)]
pub struct User {
    #[cfg(unix)]
    pub name: String,
    pub home: PathBuf,
    pub shell: PathBuf,
}

impl User {
    /// Your home folder, as the shell's `~` is: the account's, read once.
    pub fn home() -> &'static std::path::Path {
        static HOME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        HOME.get_or_init(|| User::current().home)
    }

    #[cfg(windows)]
    pub fn current() -> User {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        User {
            home: env("USERPROFILE").map_or_else(|| PathBuf::from("C:\\"), PathBuf::from),
            shell: (powershells().into_iter().next())
                .or_else(|| env("ComSpec").map(PathBuf::from))
                .unwrap_or_else(|| PathBuf::from("cmd.exe")),
        }
    }

    #[cfg(unix)]
    pub fn current() -> User {
        // A snapshot of Artoo's (`ARTOO_SNAPSHOT`) runs zsh as "you" in the picture's own home, as Artoo's HOME says:
        // the same terminal on every machine, and none of the account's files read or written.
        if std::env::var_os("ARTOO_SNAPSHOT").is_some()
            && let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty())
        {
            return User {
                name: "you".into(),
                home: PathBuf::from(home),
                shell: PathBuf::from("/bin/zsh"),
            };
        }
        // SAFETY: getpwuid_r writes into the buffer we own, and the strings are read before it goes.
        unsafe {
            let mut pw: libc::passwd = std::mem::zeroed();
            let mut buf = vec![0 as libc::c_char; 4096];
            let mut out: *mut libc::passwd = std::ptr::null_mut();
            let found = libc::getpwuid_r(
                libc::getuid(),
                &mut pw,
                buf.as_mut_ptr(),
                buf.len(),
                &mut out,
            ) == 0
                && !out.is_null();
            let text = |p: *const libc::c_char| {
                (found && !p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
            };
            let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
            User {
                name: text(pw.pw_name).or_else(|| env("USER")).unwrap_or_default(),
                home: text(pw.pw_dir)
                    .or_else(|| env("HOME"))
                    .map_or_else(|| PathBuf::from("/"), PathBuf::from),
                shell: text(pw.pw_shell)
                    .filter(|s| !s.ends_with("/false") && !s.ends_with("/nologin"))
                    .or_else(|| env("SHELL"))
                    .map_or_else(|| PathBuf::from("/bin/zsh"), PathBuf::from),
            }
        }
    }

    /// The shell's name as a terminal is named after it: `zsh`.
    pub fn shell_name(&self) -> String {
        name_of(&self.shell)
    }
}

/// The PowerShells this system has, the one a terminal runs first: PowerShell 7 (`pwsh`) on the PATH, then Windows' own.
#[cfg(windows)]
pub fn powershells() -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    // The Store's `pwsh.exe` is an alias that opens as no file: it is asked for by its name alone.
    let there = |p: &PathBuf| p.symlink_metadata().is_ok();
    let pwsh = (std::env::split_paths(&path).map(|d| d.join("pwsh.exe"))).find(there);
    let own = std::env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
        .filter(there);
    pwsh.into_iter().chain(own).collect()
}

/// A program's name from its path: `zsh`; `pwsh` for `pwsh.exe`.
pub fn name_of(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().trim_start_matches('-').to_owned())
        .unwrap_or_else(|| "shell".into());
    plain(&name).to_owned()
}

/// A Windows program's name without its `.exe`; any other as it is.
pub fn plain(name: &str) -> &str {
    let at = name.len().saturating_sub(4);
    match (name.get(..at), name.get(at..)) {
        (Some(stem), Some(end)) if !stem.is_empty() && end.eq_ignore_ascii_case(".exe") => stem,
        _ => name,
    }
}

pub fn kind_of(shell: &Path) -> Kind {
    match name_of(shell).as_str() {
        "zsh" => Kind::Zsh,
        "bash" => Kind::Bash,
        "fish" => Kind::Fish,
        "pwsh" | "powershell" => Kind::PowerShell,
        _ => Kind::Other,
    }
}

/// The folder the integration's files are in, written there if they are not yet: under the plugin's data, one per
/// version, so an update never runs an older script.
pub fn integration() -> Option<PathBuf> {
    let root = crate::store::data_dir()?
        .join("shell")
        .join(env!("CARGO_PKG_VERSION"));
    for (name, text) in FILES {
        let path = root.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
            std::fs::create_dir_all(path.parent()?).ok()?;
            std::fs::write(&path, text).ok()?;
        }
    }
    Some(root)
}

/// What starts a terminal on Windows: the shell with the variables of your session, as a program you open has them, and
/// its integration, run after your profile. The script is given as text: a policy against script files (Windows' own
/// default) is left as it is and does not stop it.
#[cfg(windows)]
pub fn command(user: &User, marks: bool, folder: PathBuf) -> Start {
    let mut args = Vec::new();
    if kind_of(&user.shell) == Kind::PowerShell {
        args.push("-NoLogo".to_owned());
        if let Some(dir) = marks.then(integration).flatten() {
            let file = dir
                .join(r"powershell\integration.ps1")
                .display()
                .to_string();
            args.extend(["-NoExit".to_owned(), "-Command".to_owned(), load(&file)]);
        }
    }
    let mut env: HashMap<String, String> = [
        ("COLORTERM", "truecolor"),
        ("TERM_PROGRAM", "Artoo"),
        ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION")),
    ]
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .into();
    // Nothing of Artoo's own: a variable cannot be left out here, only emptied.
    env.extend(
        std::env::vars()
            .filter(|(k, _)| k.to_uppercase().starts_with("ARTOO_"))
            .map(|(k, _)| (k, String::new())),
    );
    Start {
        program: user.shell.display().to_string(),
        args,
        env,
        folder,
    }
}

/// The PowerShell line that runs the script `file` in the session itself.
#[cfg(any(windows, test))]
fn load(file: &str) -> String {
    format!(
        "try {{ . ([ScriptBlock]::Create([IO.File]::ReadAllText('{}'))) }} catch {{}}",
        file.replace('\'', "''")
    )
}

/// macOS's terminals start a login shell, which makes the whole environment; on Linux the session made it as you signed
/// in, and a terminal there starts a plain one.
#[cfg(unix)]
fn login() -> Option<String> {
    cfg!(target_os = "macos").then(|| "-l".to_owned())
}

/// The program and its arguments that start a terminal: `env -i` with the variables a terminal of this system has, then
/// the shell with its integration.
#[cfg(unix)]
pub fn command(user: &User, marks: bool, folder: PathBuf) -> Start {
    let kind = kind_of(&user.shell);
    let integration = marks.then(integration).flatten();
    let mut env = environment(user);
    let shell = user.shell.display().to_string();
    let mut args: Vec<String> = Vec::new();
    match (kind, &integration) {
        (Kind::Zsh, Some(dir)) => {
            if let Ok(own) = std::env::var("ZDOTDIR") {
                env.insert("ARTOO_USER_ZDOTDIR".into(), own);
            }
            env.insert("ZDOTDIR".into(), dir.join("zsh").display().to_string());
            env.insert("ARTOO_TERMINAL_SHELL".into(), dir.display().to_string());
            args.push(shell);
            args.extend(login());
        }
        (Kind::Bash, Some(dir)) => {
            // A login bash reads no --init-file: the file loads the shell's own files itself.
            env.insert("ARTOO_TERMINAL_SHELL".into(), dir.display().to_string());
            let file = dir.join("bash/integration.bash").display().to_string();
            args.extend([shell, "--init-file".into(), file, "-i".into()]);
        }
        (Kind::Fish, Some(dir)) => {
            let dirs = std::env::var("XDG_DATA_DIRS")
                .unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
            env.insert(
                "XDG_DATA_DIRS".into(),
                format!("{}:{dirs}", dir.join("fish").display()),
            );
            env.insert("ARTOO_TERMINAL_SHELL".into(), dir.display().to_string());
            args.push(shell);
            args.extend(login());
        }
        _ => {
            args.push(shell);
            args.extend(login());
        }
    }
    let mut all: Vec<String> = vec!["-i".into()];
    let mut vars: Vec<_> = env.into_iter().collect();
    vars.sort();
    all.extend(vars.into_iter().map(|(k, v)| format!("{k}={v}")));
    all.extend(args);
    Start {
        program: "/usr/bin/env".into(),
        args: all,
        env: HashMap::new(),
        folder,
    }
}

/// The variables of the session Artoo was opened in, as `vars` has them, for a terminal on Linux: what was set as you
/// signed in (`~/.profile`, `/etc/environment`) is nowhere else — a zsh reads neither, and without them its PATH had no
/// `~/.local/bin`. Left out: Artoo's own, its AppImage's, and what is of the one window or terminal it was opened from.
#[cfg(unix)]
fn session(vars: impl Iterator<Item = (String, String)>) -> HashMap<String, String> {
    const NOT: [&str; 17] = [
        "APPDIR",
        "APPIMAGE",
        "ARGV0",
        "OWD",
        "PWD",
        "OLDPWD",
        "SHLVL",
        "_",
        "WINDOWID",
        "VTE_VERSION",
        "TERMINFO",
        "TERM_SESSION_ID",
        "TMUX",
        "TMUX_PANE",
        "COLUMNS",
        "LINES",
        "XDG_ACTIVATION_TOKEN",
    ];
    vars.filter(|(k, _)| !k.starts_with("ARTOO_") && !NOT.contains(&k.as_str()))
        .collect()
}

/// What a terminal starts with, and nothing of Artoo's. On macOS what a login session does: home, user, shell, a short
/// PATH the login files extend, the terminal's type, the language, the temporary folder, the SSH agent (git over SSH
/// needs it). On Linux the session's own too (`session`).
#[cfg(unix)]
fn environment(user: &User) -> HashMap<String, String> {
    let mut env = match cfg!(target_os = "macos") {
        true => HashMap::new(),
        // One that is not text is left out: `vars` would stop at it.
        false => session(
            std::env::vars_os()
                .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))),
        ),
    };
    let path = env.remove("PATH").filter(|p| !p.is_empty());
    let mut put = |k: &str, v: String| {
        env.insert(k.to_owned(), v);
    };
    put("HOME", user.home.display().to_string());
    put("USER", user.name.clone());
    put("LOGNAME", user.name.clone());
    put("SHELL", user.shell.display().to_string());
    put(
        "PATH",
        path.unwrap_or_else(|| "/usr/bin:/bin:/usr/sbin:/sbin".into()),
    );
    put("TERM", "xterm-256color".into());
    put("COLORTERM", "truecolor".into());
    put("TERM_PROGRAM", "Artoo".into());
    put("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION").into());
    let lang = std::env::var("LANG")
        .ok()
        .filter(|l| l.contains("UTF-8") || l.contains("utf8"))
        .unwrap_or_else(|| "en_US.UTF-8".into());
    put("LANG", lang);
    for keep in [
        "TMPDIR",
        "SSH_AUTH_SOCK",
        "__CF_USER_TEXT_ENCODING",
        "XPC_FLAGS",
    ] {
        if let Ok(v) = std::env::var(keep) {
            put(keep, v);
        }
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn user(shell: &str) -> User {
        User {
            name: "you".into(),
            home: "/Users/you".into(),
            shell: shell.into(),
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_terminal_starts_clean_with_the_login_shell() {
        let Start { program, args, .. } = command(&user("/bin/zsh"), false, "/".into());
        assert_eq!(program, "/usr/bin/env");
        assert_eq!(args[0], "-i");
        assert!(args.contains(&"HOME=/Users/you".to_owned()));
        assert!(args.contains(&"TERM=xterm-256color".to_owned()));
        assert!(!args.iter().any(|a| a.starts_with("ARTOO_")));
        let shell: Vec<String> = ["/bin/zsh".to_owned()].into_iter().chain(login()).collect();
        assert!(args.ends_with(&shell));
    }

    #[cfg(unix)]
    #[test]
    fn a_linux_terminal_has_the_path_of_the_session_and_nothing_of_artoos() {
        let vars = [
            ("PATH", "/home/you/.local/bin:/usr/bin"),
            ("XDG_CURRENT_DESKTOP", "GNOME"),
            ("ARTOO_TOKEN", "x"),
            ("APPDIR", "/tmp/.mount_Artoo"),
            ("SHLVL", "2"),
        ];
        let env = session(vars.map(|(k, v)| (k.to_owned(), v.to_owned())).into_iter());
        assert_eq!(env["PATH"], "/home/you/.local/bin:/usr/bin");
        assert_eq!(env["XDG_CURRENT_DESKTOP"], "GNOME");
        assert_eq!(env.len(), 2);
    }

    #[test]
    fn a_shell_is_named_and_known_by_its_file() {
        assert_eq!(name_of(Path::new("/opt/homebrew/bin/fish")), "fish");
        assert_eq!(name_of(Path::new("pwsh.exe")), "pwsh");
        assert_eq!(kind_of(Path::new("powershell.exe")), Kind::PowerShell);
        assert_eq!(kind_of(Path::new("/bin/bash")), Kind::Bash);
        assert_eq!(kind_of(Path::new("/bin/tcsh")), Kind::Other);
        assert_eq!((plain(".exe"), plain("é.ps1")), (".exe", "é.ps1"));
    }

    #[test]
    fn a_scripts_path_is_quoted_for_powershell() {
        assert!(load("C:\\Users\\O'Neil\\a.ps1").contains("('C:\\Users\\O''Neil\\a.ps1')"));
    }
}
