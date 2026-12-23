// The line being typed, with its cursor and selection. Positions are byte offsets.

#[derive(Default, Debug)]
pub struct Field {
    pub text: String,
    pub cursor: usize,
    anchor: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub enum Move {
    Left,
    Right,
    WordLeft,
    WordRight,
    Home,
    End,
}

fn before(text: &str, i: usize) -> usize {
    text[..i].char_indices().next_back().map_or(0, |(j, _)| j)
}

fn after(text: &str, i: usize) -> usize {
    text[i..].chars().next().map_or(i, |c| i + c.len_utf8())
}

// in a path, a word stops at a slash, a dot or a dash
fn wordy(c: Option<char>) -> bool {
    c.is_some_and(char::is_alphanumeric)
}

fn word_before(text: &str, mut i: usize) -> usize {
    while i > 0 && !wordy(text[..i].chars().next_back()) {
        i = before(text, i);
    }
    while i > 0 && wordy(text[..i].chars().next_back()) {
        i = before(text, i);
    }
    i
}

fn word_after(text: &str, mut i: usize) -> usize {
    while i < text.len() && !wordy(text[i..].chars().next()) {
        i = after(text, i);
    }
    while i < text.len() && wordy(text[i..].chars().next()) {
        i = after(text, i);
    }
    i
}

impl Field {
    pub fn set(&mut self, text: &str, selected: bool) {
        self.text = text.to_string();
        self.cursor = self.text.len();
        self.anchor = selected.then_some(0);
    }

    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        (a != self.cursor).then(|| (a.min(self.cursor), a.max(self.cursor)))
    }

    pub fn selected(&self) -> Option<&str> {
        self.selection().map(|(a, b)| &self.text[a..b])
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cursor = self.text.len();
    }

    pub fn take_selection(&mut self) -> Option<String> {
        let (a, b) = self.selection()?;
        let gone = self.text[a..b].to_string();
        self.text.replace_range(a..b, "");
        self.cursor = a;
        self.anchor = None;
        Some(gone)
    }

    pub fn insert(&mut self, s: &str) {
        self.take_selection();
        self.anchor = None;
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
    }

    pub fn backspace(&mut self, word: bool) {
        if self.take_selection().is_some() {
            return;
        }
        self.anchor = None;
        let from = if word { word_before(&self.text, self.cursor) } else { before(&self.text, self.cursor) };
        self.text.replace_range(from..self.cursor, "");
        self.cursor = from;
    }

    pub fn delete(&mut self, word: bool) {
        if self.take_selection().is_some() {
            return;
        }
        self.anchor = None;
        let to = if word { word_after(&self.text, self.cursor) } else { after(&self.text, self.cursor) };
        self.text.replace_range(self.cursor..to, "");
    }

    pub fn go(&mut self, m: Move, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else if let Some((a, b)) = self.selection() {
            self.anchor = None;
            match m {
                Move::Left | Move::Right => {
                    self.cursor = if matches!(m, Move::Left) { a } else { b };
                    return;
                }
                _ => {}
            }
        } else {
            self.anchor = None;
        }
        self.cursor = match m {
            Move::Left => before(&self.text, self.cursor),
            Move::Right => after(&self.text, self.cursor),
            Move::WordLeft => word_before(&self.text, self.cursor),
            Move::WordRight => word_after(&self.text, self.cursor),
            Move::Home => 0,
            Move::End => self.text.len(),
        };
    }

    /// A click at `at`; with Shift it stretches the selection instead.
    pub fn press(&mut self, at: usize, extend: bool) {
        if !extend || self.anchor.is_none() {
            self.anchor = Some(if extend { self.cursor } else { at });
        }
        self.cursor = at;
    }

    pub fn drag(&mut self, at: usize) {
        self.anchor.get_or_insert(self.cursor);
        self.cursor = at;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(text: &str) -> Field {
        let mut f = Field::default();
        f.set(text, false);
        f
    }

    #[test]
    fn typing_replaces_a_selection() {
        let mut f = Field::default();
        f.set("/home/x.png", true);
        f.insert("k");
        assert_eq!(f.text, "k");
        assert_eq!(f.cursor, 1);
    }

    #[test]
    fn word_backspace_stops_at_a_slash() {
        let mut f = field("~/claude/apercus-a54/");
        f.backspace(true);
        assert_eq!(f.text, "~/claude/apercus-");
        f.backspace(true);
        assert_eq!(f.text, "~/claude/");
    }

    #[test]
    fn accents_are_one_step() {
        let mut f = field("Téléchargements");
        f.go(Move::Home, false);
        f.go(Move::Right, false);
        f.go(Move::Right, false);
        assert_eq!(&f.text[..f.cursor], "Té");
        f.backspace(false);
        assert_eq!(f.text, "Tléchargements");
        f.go(Move::End, false);
        f.go(Move::WordLeft, false);
        assert_eq!(f.cursor, 0);
    }

    #[test]
    fn arrows_close_a_selection_on_its_side() {
        let mut f = field("abc def");
        f.go(Move::WordLeft, true);
        assert_eq!(f.selected(), Some("def"));
        f.go(Move::Left, false);
        assert_eq!(f.cursor, 4);
        assert_eq!(f.selection(), None);
    }

    #[test]
    fn cut_and_drag() {
        let mut f = field("konsole --hold");
        f.press(2, false);
        f.drag(7);
        assert_eq!(f.take_selection().as_deref(), Some("nsole"));
        assert_eq!(f.text, "ko --hold");
        f.delete(true);
        assert_eq!(f.text, "ko");
    }
}
