// The long options a command knows, without running it: its fish completions (those made
// from man pages too), the options a shell or Python script tests for, or its zsh completions.
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::target::find_program;

#[derive(Default)]
pub struct Options(HashMap<String, Vec<String>>);

impl Options {
    pub fn of(&mut self, cmd: &str, home: &Path, path: &str) -> &[String] {
        self.0.entry(cmd.to_string()).or_insert_with(|| read(cmd, home, path))
    }

    #[cfg(test)]
    pub fn known(list: &[(&str, &[&str])]) -> Options {
        Options(list.iter().map(|(c, o)| (c.to_string(), o.iter().map(|s| s.to_string()).collect())).collect())
    }
}

fn read(cmd: &str, home: &Path, path: &str) -> Vec<String> {
    if cmd.is_empty() || cmd.contains('/') || cmd.starts_with('.') {
        return Vec::new();
    }
    let fish: [PathBuf; 4] = [
        home.join(".config/fish/completions"),
        "/usr/share/fish/vendor_completions.d".into(),
        "/usr/share/fish/completions".into(),
        home.join(".cache/fish/generated_completions"),
    ];
    for dir in fish {
        if let Ok(text) = fs::read_to_string(dir.join(format!("{cmd}.fish"))) {
            let found = fish_longs(&text);
            if !found.is_empty() {
                return found;
            }
        }
    }
    if let Some(file) = find_program(cmd, home, path) {
        if let Some(text) = script(&file) {
            let found = longs(&text, true);
            if !found.is_empty() {
                return found;
            }
        }
    }
    fs::read_to_string(format!("/usr/share/zsh/site-functions/_{cmd}")).map_or(Vec::new(), |t| longs(&t, false))
}

fn script(file: &Path) -> Option<String> {
    if fs::metadata(file).ok()?.len() > 256 * 1024 {
        return None;
    }
    let text = fs::read_to_string(file).ok()?;
    text.starts_with("#!").then_some(text)
}

fn push(found: &mut Vec<String>, name: &str) {
    let name = format!("--{}", name.trim_matches(['\'', '"']));
    if name.len() > 3 && !found.contains(&name) {
        found.push(name);
    }
}

fn fish_longs(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in text.lines().filter(|l| l.trim_start().starts_with("complete")) {
        let mut parts = line.split_whitespace();
        while let Some(p) = parts.next() {
            if let Some(name) = p.strip_prefix("--long-option=").or_else(|| p.strip_prefix("--long=")) {
                push(&mut found, name);
            } else if matches!(p, "-l" | "--long-option" | "--long") {
                if let Some(name) = parts.next() {
                    push(&mut found, name);
                }
            }
        }
    }
    found
}

// In a script, only the options it compares with ("$1" = --x, --x), "--x" …), not the
// ones it hands to the programs it calls.
fn longs(text: &str, tested: bool) -> Vec<String> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(i) = text[at..].find("--") {
        let start = at + i + 2;
        let name: String = text[start..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        at = start + name.len();
        if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            continue;
        }
        let before = text[..start - 2].trim_end_matches(' ').chars().next_back().unwrap_or(' ');
        let after = text[at..].chars().next().unwrap_or(' ');
        let compared = matches!(before, '"' | '\'' | '|' | '(' | '=') || matches!(after, ')' | '|' | '"' | '\'');
        if !tested || compared {
            push(&mut found, &name);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fish_completion_lines() {
        let t = "# ls\ncomplete -c ls -s a -l all -d 'x'\ncomplete -c ls --long-option=color -r\ncomplete -c ls -l 'all'\n";
        assert_eq!(fish_longs(t), ["--all", "--color"]);
    }

    #[test]
    fn options_a_script_tests_for() {
        let t = "#!/bin/sh\nif [ \"$1\" = --doublons ]; then\n  helium --app=\"$u\"\nfi\ncase $1 in --fermer) ;; esac\necho 'usage : x | --questions | --tout'\nparser.add_argument(\"--vite\")\n";
        assert_eq!(longs(t, true), ["--doublons", "--fermer", "--questions", "--tout", "--vite"]);
    }
}
