// What the typed line names, and how to open it.
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, PartialEq)]
pub enum Target {
    Folder(PathBuf),
    File(PathBuf),
    /// An executable file given by its path.
    Program(PathBuf),
    Link(String),
    Command(String),
}

/// Enter, Ctrl+Enter, Shift+Enter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Plain,
    Terminal,
    Admin,
}

fn unquote(t: &str) -> &str {
    for q in ['"', '\'', '`'] {
        if t.len() >= 2 && t.starts_with(q) && t.ends_with(q) {
            return &t[1..t.len() - 1];
        }
    }
    t
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// "file:///a%20b" → "/a b"
pub fn from_file_url(t: &str) -> Option<String> {
    let rest = t.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    rest.starts_with('/').then(|| decode(rest))
}

pub fn is_link(t: &str) -> bool {
    let Some((scheme, rest)) = t.split_once(':') else { return false };
    let well_formed = scheme.len() >= 2
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c));
    let known = ["mailto", "magnet", "tel", "admin", "about"].contains(&scheme.to_ascii_lowercase().as_str());
    well_formed && !t.contains(char::is_whitespace) && (rest.starts_with("//") || known)
}

fn expand(t: &str, home: &Path) -> Option<PathBuf> {
    if t == "~" {
        return Some(home.to_path_buf());
    }
    if let Some(rest) = t.strip_prefix("~/").or_else(|| t.strip_prefix("$HOME/")) {
        return Some(home.join(rest));
    }
    t.starts_with('/').then(|| PathBuf::from(t))
}

// a binary or a script: run it rather than hand it to an editor
fn is_program(p: &Path, meta: &fs::Metadata) -> bool {
    if meta.permissions().mode() & 0o111 == 0 {
        return false;
    }
    let mut head = [0u8; 4];
    let n = fs::File::open(p).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    head[..n].starts_with(b"\x7fELF") || head[..n].starts_with(b"#!")
}

fn on_disk(p: PathBuf) -> Option<Target> {
    let meta = fs::metadata(&p).ok()?;
    Some(if meta.is_dir() {
        Target::Folder(p)
    } else if is_program(&p, &meta) {
        Target::Program(p)
    } else {
        Target::File(p)
    })
}

fn executable(p: &Path) -> bool {
    fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

pub fn find_program(name: &str, home: &Path, path: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return expand(name, home).filter(|p| executable(p));
    }
    path.split(':').filter(|d| !d.is_empty()).map(|d| Path::new(d).join(name)).find(|p| executable(p))
}

pub fn understand(input: &str, home: &Path, path: &str) -> Option<Target> {
    let t = unquote(input.trim()).trim();
    if t.is_empty() {
        return None;
    }
    if let Some(p) = from_file_url(t) {
        return on_disk(PathBuf::from(p));
    }
    if is_link(t) {
        return Some(Target::Link(t.to_string()));
    }
    if t.starts_with("www.") && !t.contains(char::is_whitespace) {
        return Some(Target::Link(format!("https://{t}")));
    }
    if let Some(found) = expand(t, home).and_then(on_disk) {
        return Some(found);
    }
    let first = t.split_whitespace().next()?;
    if find_program(first, home, path).is_some() {
        return Some(Target::Command(t.to_string()));
    }
    // a name typed from the home folder, like « Téléchargements »
    if !t.starts_with(['/', '~']) {
        return on_disk(home.join(t));
    }
    None
}

/// A line Claude gives to type after « ! » in Claude Code, without the « ! ».
pub fn from_claude(input: &str) -> Option<&str> {
    let rest = unquote(input.trim()).trim().strip_prefix('!')?.trim();
    (!rest.is_empty()).then_some(rest)
}

const SPACES: [char; 3] = ['\u{a0}', '\u{202f}', '\u{2009}'];

fn blank(c: char) -> bool {
    c.is_whitespace() || SPACES.contains(&c)
}

/// The line without what the sentence around it leaves: « (~/a/notes.md). » and
/// « • ~/a/notes.md. » give « ~/a/notes.md ». A bracket goes when it wraps the whole line
/// or nothing pairs with it; dots that are the whole last word stay, as in « cd .. ».
pub fn cut_ends(t: &str) -> &str {
    let mut s = t.trim_matches(blank);
    loop {
        let before = s.len();
        s = cut_once(s);
        if let Some(inner) = s.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
            s = inner.trim_matches(blank);
        }
        if s.len() == before {
            return s;
        }
    }
}

fn cut_once(mut s: &str) -> &str {
    loop {
        let Some(c) = s.chars().next() else { break };
        let orphan = c == '(' && s.matches('(').count() > s.matches(')').count();
        if !(orphan || "«»•·*>-–—,;:".contains(c)) {
            break;
        }
        s = s[c.len_utf8()..].trim_start_matches(blank);
    }
    loop {
        let Some(c) = s.chars().last() else { break };
        let orphan = c == ')' && s.matches(')').count() > s.matches('(').count();
        if !(orphan || ".,;:!?…«»".contains(c)) {
            break;
        }
        if c == '.' && s.split_whitespace().last().is_some_and(|w| w.chars().all(|c| c == '.')) {
            break;
        }
        s = s[..s.len() - c.len_utf8()].trim_end_matches(blank);
    }
    s
}

// the line names something that exists with its ends as they are: a name that ends in a point
fn holds(t: &str, home: &Path, path: &str) -> bool {
    match understand(from_claude(t).unwrap_or(t), home, path) {
        Some(Target::Command(c)) => c
            .split_whitespace()
            .last()
            .map(|w| expand(unquote(w), home).unwrap_or_else(|| home.join(w)))
            .is_some_and(|p| p.exists()),
        Some(Target::Link(_)) | None => false,
        Some(_) => true,
    }
}

/// Paths and commands copied from Claude's chat come with the sentence's punctuation and
/// spaces. They go when what is left is a path, a link or a known command.
pub fn tidy<'a>(input: &'a str, home: &Path, path: &str) -> &'a str {
    let t = input.trim_matches(blank);
    let letter_runs = t.split_whitespace().next().is_some_and(|w| w.chars().count() == 1 && find_program(w, home, path).is_some());
    match after_stray(t, letter_runs, home, path) {
        Some(rest) if letter_runs || understand(t, home, path).is_none() => tidy_ends(rest, home, path),
        _ => tidy_ends(t, home, path),
    }
}

// « d /home/… » or « ● ls » : a letter or a bullet left alone before the line by a copy
// from Claude Code. When the letter is a program, like w, only a path that exists drops it.
fn after_stray<'a>(t: &'a str, letter_runs: bool, home: &Path, path: &str) -> Option<&'a str> {
    let c = t.chars().next().filter(|&c| c != '!')?;
    let rest = t[c.len_utf8()..].strip_prefix(blank)?.trim_start_matches(blank);
    let line = tidy_ends(rest, home, path);
    let found = understand(from_claude(line).unwrap_or(line), home, path)?;
    (!letter_runs || !matches!(found, Target::Command(_) | Target::Link(_))).then_some(rest)
}

fn tidy_ends<'a>(t: &'a str, home: &Path, path: &str) -> &'a str {
    let cut = cut_ends(t);
    if cut.len() == t.len() || holds(t, home, path) {
        return t;
    }
    if from_claude(cut).is_some() || understand(cut, home, path).is_some() { cut } else { t }
}

/// What Enter does with the line. Claude's « ! » lines run in Konsole, where their output
/// stays readable; Shift still adds sudo.
pub fn decide(input: &str, way: Way, home: &Path, path: &str) -> Option<(Target, Way)> {
    let input = tidy(input, home, path);
    if let Some(line) = from_claude(input) {
        let way = if way == Way::Admin { Way::Admin } else { Way::Terminal };
        return Some((Target::Command(line.to_string()), way));
    }
    understand(input, home, path).map(|t| (t, way))
}

/// The app chosen for `mime` in the [Default Applications] of a mimeapps.list.
fn default_in(list: &str, mime: &str) -> Option<String> {
    let mut inside = false;
    for line in list.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Default Applications]";
        } else if let Some(apps) = line.strip_prefix(mime).and_then(|r| r.trim_start().strip_prefix('=')).filter(|_| inside) {
            return apps.split(';').map(str::trim).find(|a| !a.is_empty()).map(String::from);
        }
    }
    None
}

fn exec_in(desktop: &str) -> Option<String> {
    let mut inside = false;
    for line in desktop.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
        } else if let Some(exec) = line.strip_prefix("Exec=").filter(|_| inside) {
            return Some(exec.to_string());
        }
    }
    None
}

/// An Exec line as words, with the link in place of %u or %U.
fn exec_words(exec: &str, url: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let (mut quoted, mut started) = (false, false);
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '\\' if quoted => word.extend(chars.next()),
            c if c.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    let mut placed = false;
    let mut out = Vec::new();
    for w in words {
        match w.as_str() {
            "%u" | "%U" | "%f" | "%F" => {
                out.push(url.to_string());
                placed = true;
            }
            "%i" | "%c" | "%k" => {}
            _ => out.push(w.replace("%%", "%")),
        }
    }
    if !placed {
        out.push(url.to_string());
    }
    out
}

/// How the browser chosen in KDE opens `url`, read from its desktop file.
fn browser(url: &str, home: &Path) -> Option<Vec<String>> {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    let id = [config.join("mimeapps.list"), PathBuf::from("/etc/xdg/mimeapps.list")]
        .iter()
        .find_map(|f| default_in(&fs::read_to_string(f).ok()?, "x-scheme-handler/https"))?;
    let data = std::env::var("XDG_DATA_DIRS").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let exec = std::iter::once(home.join(".local/share"))
        .chain(data.split(':').map(PathBuf::from))
        .find_map(|d| exec_in(&fs::read_to_string(d.join("applications").join(&id)).ok()?))?;
    Some(exec_words(&exec, url)).filter(|w| !w.is_empty())
}

/// Starts things away from the bar. `token` comes from KWin: the opened window may take
/// the front with it, even when the app was already open (Helium, Dolphin).
struct Spawn<'a> {
    home: &'a Path,
    token: Option<&'a str>,
}

impl Spawn<'_> {
    fn detached(&self, program: &str, args: &[&str]) -> io::Result<()> {
        let mut cmd = Command::new(program);
        cmd.args(args).current_dir(self.home).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        if let Some(t) = self.token {
            cmd.env("XDG_ACTIVATION_TOKEN", t).env("DESKTOP_STARTUP_ID", t);
        }
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        cmd.spawn().map(drop)
    }

    fn open(&self, what: &str) -> io::Result<()> {
        self.detached("kde-open", &[what]).or_else(|_| self.detached("xdg-open", &[what]))
    }

    // kde-open would keep the token for itself: a web link goes straight to the browser
    fn link(&self, url: &str) -> io::Result<()> {
        let web = url.starts_with("https://") || url.starts_with("http://");
        match web.then(|| browser(url, self.home)).flatten() {
            Some(words) => {
                let args: Vec<&str> = words[1..].iter().map(String::as_str).collect();
                self.detached(&words[0], &args).or_else(|_| self.open(url))
            }
            None => self.open(url),
        }
    }

    // fish runs the line, then stays open with its prompt; no greeting above the output
    fn terminal(&self, line: &str) -> io::Result<()> {
        self.detached("konsole", &["-e", "fish", "-C", "function fish_greeting; end", "-C", line])
    }
}

fn fish_quoted(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\\', "\\\\").replace('\'', "\\'"))
}

// « sudo -n » never asks for a password: it can stay in the background
fn has_sudo(line: &str) -> bool {
    let mut w = line.split_whitespace();
    w.next() == Some("sudo") && w.next() != Some("-n")
}

pub fn launch(target: &Target, way: Way, home: &Path, token: Option<&str>) -> io::Result<()> {
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let go = Spawn { home, token };
    match (target, way) {
        // Dolphin and Kate refuse sudo: KDE's admin:/ asks for the password itself
        (Target::Folder(p) | Target::File(p), Way::Admin) => go.open(&format!("admin:{}", s(p))),
        (Target::Folder(p), Way::Terminal) => go.detached("konsole", &["--workdir", &s(p)]),
        (Target::Folder(p) | Target::File(p), _) => go.open(&s(p)),
        (Target::Link(url), _) => go.link(url),
        (Target::Program(p), Way::Plain) => go.detached(&s(p), &[]),
        (Target::Program(p), Way::Terminal) => go.terminal(&fish_quoted(p)),
        (Target::Program(p), Way::Admin) => go.terminal(&format!("sudo {}", fish_quoted(p))),
        (Target::Command(c), Way::Plain) if !has_sudo(c) => go.detached("sh", &["-c", c]),
        (Target::Command(c), Way::Admin) if !has_sudo(c) => go.terminal(&format!("sudo {c}")),
        // sudo needs a terminal to ask for the password
        (Target::Command(c), _) => go.terminal(c),
    }
}

/// What a clipboard holds, made ready for the line: one line, file URLs as paths.
pub fn from_clipboard(text: &str, uri_list: bool) -> String {
    let line = if uri_list {
        text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).unwrap_or("")
    } else {
        text.trim()
    };
    let line = line.replace(['\r', '\n', '\t'], " ");
    from_file_url(&line).unwrap_or(line)
}

/// Worth putting in the line before anything is typed: a path or a link.
pub fn worth_offering(t: &str) -> bool {
    !t.is_empty() && t.len() < 4096 && (t.starts_with(['/', '~']) || is_link(t) || t.starts_with("www."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("executer-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("Mes documents")).unwrap();
        fs::write(dir.join("planche.png"), b"\x89PNG").unwrap();
        fs::write(dir.join("lance.sh"), b"#!/bin/sh\n").unwrap();
        fs::set_permissions(dir.join("lance.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        dir
    }

    #[test]
    fn paths_folders_files_programs() {
        let home = scratch("paths");
        let h = home.to_str().unwrap().to_string();
        let path = "/usr/bin";
        assert_eq!(understand("~/Mes documents", &home, path), Some(Target::Folder(home.join("Mes documents"))));
        assert_eq!(understand(&format!("  \"{h}/planche.png\"\n"), &home, path), Some(Target::File(home.join("planche.png"))));
        assert_eq!(understand("~/lance.sh", &home, path), Some(Target::Program(home.join("lance.sh"))));
        assert_eq!(understand("~/planche.pn", &home, path), None);
        assert_eq!(understand("Mes documents", &home, path), Some(Target::Folder(home.join("Mes documents"))));
        let url = format!("file://{}/Mes%20documents", h);
        assert_eq!(understand(&url, &home, path), Some(Target::Folder(home.join("Mes documents"))));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn commands_and_links() {
        let home = scratch("commands");
        let path = "/nowhere:/usr/bin";
        assert_eq!(understand("ls -la /", &home, path), Some(Target::Command("ls -la /".into())));
        assert_eq!(understand("~/lance.sh --vite", &home, path), Some(Target::Command("~/lance.sh --vite".into())));
        assert_eq!(understand("zzzq", &home, path), None);
        assert_eq!(understand("https://claude.ai", &home, path), Some(Target::Link("https://claude.ai".into())));
        assert_eq!(understand("www.wikipedia.org", &home, path), Some(Target::Link("https://www.wikipedia.org".into())));
        assert_eq!(understand("admin:/etc", &home, path), Some(Target::Link("admin:/etc".into())));
        assert_eq!(understand("   ", &home, path), None);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn claude_lines_go_to_konsole() {
        let home = Path::new("/nowhere");
        let terminal = |line: &str| Some((Target::Command(line.to_string()), Way::Terminal));
        assert_eq!(decide("! sh ~/x/installer.sh", Way::Plain, home, "/usr/bin"), terminal("sh ~/x/installer.sh"));
        assert_eq!(decide("`!dodo etat`", Way::Terminal, home, "/usr/bin"), terminal("dodo etat"));
        assert_eq!(decide("! pacman -Syu", Way::Admin, home, "/usr/bin"), Some((Target::Command("pacman -Syu".into()), Way::Admin)));
        assert_eq!(decide("!", Way::Plain, home, "/usr/bin"), None);
        assert_eq!(understand("`/`", home, "/usr/bin"), Some(Target::Folder("/".into())));
    }

    #[test]
    fn sentence_ends_go() {
        let home = scratch("tidy");
        fs::write(home.join("vrai."), b"").unwrap();
        let path = "/usr/bin";
        assert_eq!(tidy("~/planche.png.", &home, path), "~/planche.png");
        assert_eq!(tidy(" \u{a0}~/planche.png ; ", &home, path), "~/planche.png");
        assert_eq!(tidy("• (~/Mes documents).", &home, path), "~/Mes documents");
        assert_eq!(tidy("« ~/planche.png »,", &home, path), "~/planche.png");
        assert_eq!(tidy("~/planche.png).", &home, path), "~/planche.png");
        assert_eq!(tidy("~/vrai.", &home, path), "~/vrai.");
        assert_eq!(tidy("~/rien.", &home, path), "~/rien.");
        assert_eq!(tidy("ls -la.", &home, path), "ls -la");
        assert_eq!(tidy("ls vrai.", &home, path), "ls vrai.");
        assert_eq!(tidy("ls ..", &home, path), "ls ..");
        assert_eq!(tidy("! sh ~/lance.sh.", &home, path), "! sh ~/lance.sh");
        assert_eq!(tidy("https://claude.ai/a.", &home, path), "https://claude.ai/a");
        assert_eq!(decide("~/planche.png.", Way::Plain, &home, path), Some((Target::File(home.join("planche.png")), Way::Plain)));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn stray_letter_goes() {
        let home = scratch("lettre");
        fs::create_dir(home.join("relais")).unwrap();
        fs::write(home.join("d planche"), b"").unwrap();
        let bin = home.join("bin");
        fs::create_dir(&bin).unwrap();
        let w = bin.join("w");
        fs::write(&w, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(&w, fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("/usr/bin:{}", bin.display());
        let relais = format!("{}/relais", home.display());
        assert_eq!(tidy(&format!("d {relais}"), &home, &path), relais);
        assert_eq!(tidy(&format!("d  {relais}."), &home, &path), relais);
        assert_eq!(tidy("● ls -la", &home, &path), "ls -la");
        assert_eq!(tidy("● ! sh ~/lance.sh", &home, &path), "! sh ~/lance.sh");
        assert_eq!(tidy("w ~/relais", &home, &path), "~/relais");
        assert_eq!(tidy("w ls", &home, &path), "w ls");
        assert_eq!(tidy("d planche", &home, &path), "d planche");
        assert_eq!(tidy("d rien", &home, &path), "d rien");
        assert_eq!(tidy("! ls", &home, &path), "! ls");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn browser_from_desktop_files() {
        let list = "[Added Associations]\nx-scheme-handler/https=firefox.desktop;\n[Default Applications]\nx-scheme-handler/http=helium.desktop;\nx-scheme-handler/https=helium.desktop;firefox.desktop;\n";
        assert_eq!(default_in(list, "x-scheme-handler/https").as_deref(), Some("helium.desktop"));
        assert_eq!(default_in(list, "x-scheme-handler/ftp"), None);
        let desktop = "[Desktop Entry]\nName=Helium\nExec=env GTK_THEME=HeliumOLED helium-browser %U\n[Desktop Action new]\nExec=helium-browser --new-window\n";
        let exec = exec_in(desktop).unwrap();
        assert_eq!(exec_words(&exec, "https://mail.google.com/"), ["env", "GTK_THEME=HeliumOLED", "helium-browser", "https://mail.google.com/"]);
        assert_eq!(exec_words("\"/opt/my app/run\" --x %i %u", "u"), ["/opt/my app/run", "--x", "u"]);
        assert_eq!(exec_words("browser", "u"), ["browser", "u"]);
    }

    #[test]
    fn clipboard_lines() {
        assert_eq!(from_clipboard("file:///home/x/a%C3%A9.png\r\n", true), "/home/x/aé.png");
        assert_eq!(from_clipboard("# comment\nfile:///tmp/a\nfile:///tmp/b\n", true), "/tmp/a");
        assert_eq!(from_clipboard("  ~/claude \n", false), "~/claude");
        assert!(worth_offering("/home/x"));
        assert!(worth_offering("https://x.org/a"));
        assert!(!worth_offering("bonjour à tous"));
        assert!(!worth_offering(""));
    }

    #[test]
    fn decode_keeps_odd_percents() {
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("a%2"), "a%2");
        assert_eq!(decode("a%20b"), "a b");
    }
}
