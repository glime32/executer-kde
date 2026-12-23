// Short words for the tools made in other conversations, read from ~/.config/executer/mots:
// one « mot = commande » per line, # for comments. A command that starts with « ! » opens
// in Konsole. Accents and capitals do not count, and what follows the word is passed on.
use std::fs;
use std::path::Path;

/// Lower case without accents, one char for one char.
pub fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'À' | 'Â' | 'Ä' | 'Á' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'î' | 'ï' | 'í' | 'Î' | 'Ï' | 'Í' => 'i',
            'ô' | 'ö' | 'ó' | 'Ô' | 'Ö' | 'Ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' | 'Ù' | 'Û' | 'Ü' | 'Ú' => 'u',
            'ç' | 'Ç' => 'c',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

#[derive(Default)]
pub struct Words {
    // folded, as written, command
    list: Vec<(String, String, String)>,
}

impl Words {
    pub fn parse(text: &str) -> Words {
        let list = text
            .lines()
            .filter_map(|l| {
                let l = l.trim();
                if l.is_empty() || l.starts_with('#') {
                    return None;
                }
                let (word, command) = l.split_once('=')?;
                let word = word.split_whitespace().collect::<Vec<_>>().join(" ");
                let command = command.trim();
                (!word.is_empty() && !command.is_empty()).then(|| (fold(&word), word, command.to_string()))
            })
            .collect();
        Words { list }
    }

    pub fn load(file: &Path) -> Words {
        Words::parse(&fs::read_to_string(file).unwrap_or_default())
    }

    /// The line with its word replaced by the command; the longest word wins.
    pub fn expand(&self, line: &str) -> Option<String> {
        let t = line.trim();
        let folded = fold(t);
        let (_, word, command) = self
            .list
            .iter()
            .filter(|(f, _, _)| folded == *f || folded.starts_with(&format!("{f} ")))
            .max_by_key(|(f, _, _)| f.len())?;
        let rest: String = t.chars().skip(word.chars().count()).collect();
        Some(format!("{command}{rest}"))
    }

    /// The first word that starts like `typed`, written out in full.
    pub fn complete(&self, typed: &str) -> Option<&str> {
        let folded = fold(typed);
        let n = folded.chars().count();
        self.list
            .iter()
            .find(|(f, _, _)| f.starts_with(&folded) && f.chars().count() > n)
            .map(|(_, w, _)| w.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# essai\nécran = ecran\ndodo = ! dodo\ncharge rapide = sudo -n batterie-mode rapide\ncharge normal = sudo -n batterie-mode normal\n";

    #[test]
    fn words_expand_with_what_follows() {
        let w = Words::parse(SAMPLE);
        assert_eq!(w.expand("Ecran").as_deref(), Some("ecran"));
        assert_eq!(w.expand("dodo etat").as_deref(), Some("! dodo etat"));
        assert_eq!(w.expand("charge rapide").as_deref(), Some("sudo -n batterie-mode rapide"));
        assert_eq!(w.expand("ecrans"), None);
        assert_eq!(w.expand("~/dodo"), None);
    }

    #[test]
    fn words_complete_without_accents() {
        let w = Words::parse(SAMPLE);
        assert_eq!(w.complete("ec"), Some("écran"));
        assert_eq!(w.complete("charge n"), Some("charge normal"));
        assert_eq!(w.complete("écran"), None);
        assert_eq!(w.complete("z"), None);
    }
}
