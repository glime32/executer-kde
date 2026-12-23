// What was opened before, newest last, one per line. ↑ goes back, ↓ comes forward.
use std::fs;
use std::path::PathBuf;

const KEEP: usize = 200;

pub struct History {
    file: Option<PathBuf>,
    lines: Vec<String>,
    at: Option<usize>,
    draft: String,
}

impl History {
    pub fn load(file: Option<PathBuf>) -> History {
        let lines = file
            .as_ref()
            .and_then(|f| fs::read_to_string(f).ok())
            .map(|t| t.lines().filter(|l| !l.is_empty()).map(String::from).collect())
            .unwrap_or_default();
        History { file, lines, at: None, draft: String::new() }
    }

    pub fn older(&mut self, current: &str) -> Option<&str> {
        let i = match self.at {
            None => {
                let last = self.lines.len().checked_sub(1)?;
                self.draft = current.to_string();
                last
            }
            Some(0) => return None,
            Some(i) => i - 1,
        };
        self.at = Some(i);
        Some(&self.lines[i])
    }

    pub fn newer(&mut self) -> Option<&str> {
        let i = self.at?;
        if i + 1 < self.lines.len() {
            self.at = Some(i + 1);
            Some(&self.lines[i + 1])
        } else {
            self.at = None;
            Some(&self.draft)
        }
    }

    /// Oldest first.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// The line was edited: ↑ starts again from the newest.
    pub fn forget_place(&mut self) {
        self.at = None;
    }

    pub fn remember(&mut self, entry: &str) {
        self.lines.retain(|l| l != entry);
        self.lines.push(entry.to_string());
        let extra = self.lines.len().saturating_sub(KEEP);
        self.lines.drain(..extra);
        let Some(file) = &self.file else { return };
        if let Some(dir) = file.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let fresh = file.with_extension("nouveau");
        let mut text = self.lines.join("\n");
        text.push('\n');
        if fs::write(&fresh, text).is_ok() {
            let _ = fs::rename(&fresh, file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn up_and_down_come_back_to_the_draft() {
        let mut h = History::load(None);
        h.remember("konsole");
        h.remember("~/claude");
        h.remember("konsole");
        assert_eq!(h.older("tap").map(String::from), Some("konsole".into()));
        assert_eq!(h.older("").map(String::from), Some("~/claude".into()));
        assert_eq!(h.older(""), None);
        assert_eq!(h.newer().map(String::from), Some("konsole".into()));
        assert_eq!(h.newer().map(String::from), Some("tap".into()));
        assert_eq!(h.newer(), None);
    }

    #[test]
    fn empty_history_gives_nothing() {
        let mut h = History::load(None);
        assert_eq!(h.older("x"), None);
        assert_eq!(h.newer(), None);
    }
}
