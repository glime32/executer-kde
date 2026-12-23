// The grey end of the line, the way fish shows it: the newest matching line of the history,
// then a word, then a file name or a program, then an argument of the command.
// → writes the next word of it, Tab or End all of it.
use std::fs;
use std::path::{Path, PathBuf};

use crate::options::Options;
use crate::words::{fold, Words};

/// Program names found in PATH, read once, the first time they are needed, and their options.
#[derive(Default)]
pub struct Programs {
    names: Option<Vec<String>>,
    options: Options,
}

impl Programs {
    fn names(&mut self, path: &str) -> &[String] {
        self.names.get_or_insert_with(|| {
            let mut names: Vec<String> = path
                .split(':')
                .filter_map(|d| fs::read_dir(d).ok())
                .flatten()
                .filter_map(|e| e.ok()?.file_name().into_string().ok())
                .collect();
            names.sort_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
            names.dedup();
            names
        })
    }
}

fn longer(full: &str, typed: &str) -> bool {
    full.chars().count() > typed.chars().count()
}

fn folder(dir: &str, home: &Path) -> Option<PathBuf> {
    if let Some(rest) = dir.strip_prefix("~/") {
        return Some(home.join(rest));
    }
    dir.starts_with('/').then(|| PathBuf::from(dir))
}

// "~/cl" → "~/claude/"; folders before files, same case before any case
fn complete_path(token: &str, home: &Path) -> Option<String> {
    let cut = token.rfind('/')? + 1;
    let (dir, start) = token.split_at(cut);
    if start.is_empty() {
        return None;
    }
    let mut names: Vec<(String, bool)> = fs::read_dir(folder(dir, home)?)
        .ok()?
        .filter_map(|e| {
            let e = e.ok()?;
            let name = e.file_name().into_string().ok()?;
            let is_dir = e.file_type().ok()?.is_dir() || e.path().is_dir();
            Some((name, is_dir))
        })
        .filter(|(n, _)| start.starts_with('.') || !n.starts_with('.'))
        .collect();
    names.sort_by(|(a, a_dir), (b, b_dir)| b_dir.cmp(a_dir).then_with(|| a.cmp(b)));
    let folded = fold(start);
    let (name, is_dir) = names
        .iter()
        .find(|(n, _)| n.starts_with(start) && n.len() > start.len())
        .or_else(|| names.iter().find(|(n, _)| fold(n).starts_with(&folded) && longer(n, start)))?;
    Some(format!("{dir}{name}{}", if *is_dir { "/" } else { "" }))
}

pub fn suggest(text: &str, history: &[String], words: &Words, home: &Path, path: &str, programs: &mut Programs) -> Option<String> {
    if text.trim().is_empty() {
        return None;
    }
    let found = history
        .iter()
        .rev()
        .filter(|h| h.starts_with(text))
        .map(|h| mend(h, programs, home, path))
        .find(|h| h.starts_with(text) && h.len() > text.len());
    if found.is_some() {
        return found;
    }
    if let Some(word) = words.complete(text) {
        return Some(word.to_string());
    }
    let whole_path = text.starts_with(['/', '~']);
    let token_start = if whole_path { 0 } else { text.rfind(char::is_whitespace).map_or(0, |i| i + 1) };
    let token = &text[token_start..];
    if whole_path || token.starts_with('~') || token.contains('/') {
        return complete_path(token, home).map(|done| format!("{}{done}", &text[..token_start]));
    }
    if token_start == 0 {
        let name = programs.names(path).iter().find(|n| n.starts_with(text) && n.len() > text.len()).cloned();
        if name.is_some() {
            return name;
        }
    }
    argument(text, history, programs, home, path)
}

/// The command of a line, past « ! » and sudo.
fn command(line: &str) -> Option<&str> {
    line.split_whitespace().find(|w| !matches!(*w, "!" | "sudo" | "-n"))
}

// An option written short in the history (« --question ») becomes the one the command knows.
fn mend(line: &str, programs: &mut Programs, home: &Path, path: &str) -> String {
    let Some(cmd) = command(line) else { return line.to_string() };
    let known = programs.options.of(cmd, home, path);
    if known.is_empty() {
        return line.to_string();
    }
    line.split(' ')
        .map(|w| {
            let name = w.split('=').next().unwrap_or(w);
            if name.len() < 3 || !name.starts_with("--") || known.iter().any(|k| k == name) {
                return w.to_string();
            }
            match known.iter().filter(|k| k.starts_with(name)).min_by_key(|k| k.len()) {
                Some(k) => format!("{k}{}", &w[name.len()..]),
                None => w.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// What follows the command: the arguments it was given in the history, newest first,
// then the options it knows. One already on the line is not offered again.
fn argument(text: &str, history: &[String], programs: &mut Programs, home: &Path, path: &str) -> Option<String> {
    let cmd = command(text)?.to_string();
    let (head, token) = match text.rfind(char::is_whitespace) {
        Some(i) => (text[..=i].to_string(), &text[i + 1..]),
        None => (format!("{text} "), ""),
    };
    let used: Vec<&str> = text.split_whitespace().collect();
    let mut seen: Vec<String> = Vec::new();
    for line in history.iter().rev() {
        if command(line) == Some(cmd.as_str()) {
            let line = mend(line, programs, home, path);
            let args = line.split_whitespace().skip_while(|w| *w != cmd).skip(1);
            seen.extend(args.map(str::to_string));
        }
    }
    seen.extend(programs.options.of(&cmd, home, path).iter().cloned());
    let arg = seen
        .into_iter()
        .find(|a| a.starts_with(token) && a.len() > token.len() && !used.contains(&a.as_str()))?;
    Some(format!("{head}{arg}"))
}

#[derive(Clone, Copy)]
pub enum Take {
    All,
    /// up to the next space: the command, then each argument
    Arg,
    /// up to the next letter that is not a letter or a digit
    Word,
}

/// What →, Ctrl+→ or Tab writes, from the line and its suggestion.
pub fn accepted(text: &str, full: &str, take: Take) -> String {
    let typed = text.chars().count();
    let rest: Vec<char> = full.chars().skip(typed).collect();
    let mut n = 0;
    match take {
        Take::All => return full.to_string(),
        Take::Arg => {
            while n < rest.len() && rest[n].is_whitespace() {
                n += 1;
            }
            while n < rest.len() && !rest[n].is_whitespace() {
                n += 1;
            }
        }
        Take::Word => {
            while n < rest.len() && !rest[n].is_alphanumeric() {
                n += 1;
            }
            while n < rest.len() && rest[n].is_alphanumeric() {
                n += 1;
            }
            if n < rest.len() && rest[n] == '/' {
                n += 1;
            }
        }
    }
    full.chars().take(typed + n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_then_words_then_files_then_programs() {
        let home = std::env::temp_dir().join(format!("executer-suggest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("claude/tools")).unwrap();
        fs::create_dir_all(home.join("Documents")).unwrap();
        fs::write(home.join(".cache"), "").unwrap();
        fs::write(home.join("clash.zip"), "").unwrap();
        let words = Words::parse("dodo = ! dodo\nécran = ecran\n");
        let history = vec!["konsole".to_string(), "dodo etat".to_string()];
        let mut programs = Programs {
            names: Some(vec!["ls".into(), "konsole".into(), "kontact".into()]),
            options: Options::known(&[("konsole", &[]), ("dodo", &[]), ("kontact", &[]), ("~/", &[])]),
        };
        let mut s = |t: &str| suggest(t, &history, &words, &home, "", &mut programs);
        assert_eq!(s("do").as_deref(), Some("dodo etat"));
        assert_eq!(s("ec").as_deref(), Some("écran"));
        assert_eq!(s("~/cl").as_deref(), Some("~/claude/"));
        assert_eq!(s("~/claude/t").as_deref(), Some("~/claude/tools/"));
        assert_eq!(s("~/doc").as_deref(), Some("~/Documents/"));
        assert_eq!(s("~/.c").as_deref(), Some("~/.cache"));
        assert_eq!(s("~/"), None);
        assert_eq!(s("kont").as_deref(), Some("kontact"));
        assert_eq!(s("   "), None);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn arguments_from_history_then_options() {
        let home = std::env::temp_dir();
        let words = Words::default();
        let history = vec!["ouvrir-page --fermer a.html".to_string(), "ouvrir-page --question".to_string()];
        let mut programs = Programs {
            names: Some(vec!["ouvrir-page".into(), "ls".into()]),
            options: Options::known(&[
                ("ouvrir-page", &["--doublons", "--fermer", "--questions"]),
                ("ls", &["--all", "--color"]),
            ]),
        };
        let mut s = |t: &str| suggest(t, &history, &words, &home, "", &mut programs);
        assert_eq!(s("ouv").as_deref(), Some("ouvrir-page --questions"));
        assert_eq!(s("ouvrir-page").as_deref(), Some("ouvrir-page --questions"));
        assert_eq!(s("ouvrir-page --d").as_deref(), Some("ouvrir-page --doublons"));
        assert_eq!(s("ouvrir-page --questions"), None);
        assert_eq!(s("ls").as_deref(), Some("ls --all"));
        assert_eq!(s("ls --all ").as_deref(), Some("ls --all --color"));
        assert_eq!(s("sudo ls --c").as_deref(), Some("sudo ls --color"));
    }

    #[test]
    fn one_word_at_a_time() {
        assert_eq!(accepted("~/", "~/claude/apercus-a54/planche.png", Take::Word), "~/claude/");
        assert_eq!(accepted("~/claude/", "~/claude/apercus-a54/planche.png", Take::Word), "~/claude/apercus");
        assert_eq!(accepted("do", "dodo etat", Take::All), "dodo etat");
        assert_eq!(accepted("~/doc", "~/Documents/", Take::Word), "~/Documents/");
        assert_eq!(accepted("ouv", "ouvrir-page --questions", Take::Arg), "ouvrir-page");
        assert_eq!(accepted("ouvrir-page", "ouvrir-page --questions", Take::Arg), "ouvrir-page --questions");
        assert_eq!(accepted("~/", "~/claude/apercus-a54/planche.png", Take::Arg), "~/claude/apercus-a54/planche.png");
    }
}
