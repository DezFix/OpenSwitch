// SPDX-License-Identifier: GPL-3.0-or-later
//! Full word lists for the spelling module: every form of every word (настрою, подключениями,
//! breakfasts), so a correct word is never "fixed" only because it is rare, and a common
//! misspelling (recieve, вообщем) is not taken for a word because people often type it.
//!
//! Built by `tools/gen_lexicon.py` + `examples/build_lexicon.rs` from open dictionaries
//! (licences in `data/LEXICON-LICENSES.txt`) and stored as compact automata (`fst`): they are
//! searched in place inside the program file, nothing is unpacked into memory. Each letter is
//! one byte (its index in the alphabet), which keeps them smaller than UTF-8 would.

use crate::layout::Language;
use std::sync::OnceLock;

static EN_FST: &[u8] = include_bytes!("../data/en.fst");
static RU_FST: &[u8] = include_bytes!("../data/ru.fst");
static UK_FST: &[u8] = include_bytes!("../data/uk.fst");

const EN_LETTERS: &str = "abcdefghijklmnopqrstuvwxyz'";
const RU_LETTERS: &str = "абвгдежзийклмнопрстуфхцчшщъыьэюя";
const UK_LETTERS: &str = "абвгґдеєжзиіїйклмнопрстуфхцчшщьюя'";

fn letters(lang: Language) -> &'static str {
    match lang {
        Language::En => EN_LETTERS,
        Language::Ru => RU_LETTERS,
        Language::Uk => UK_LETTERS,
    }
}

/// The bytes a word is stored under: each letter is its index in the alphabet + 1. `None` if
/// the word has a sign that is not a letter of the language. The word must be lower case
/// (ё as е for Russian), as `LangModel::clean` gives it.
pub fn encode(lang: Language, word: &str) -> Option<Vec<u8>> {
    let abc = letters(lang);
    word.chars().map(|c| abc.chars().position(|a| a == c).map(|i| i as u8 + 1)).collect()
}

/// The full dictionary of a language.
pub struct Lexicon {
    lang: Language,
    set: Option<fst::Set<&'static [u8]>>,
}

impl Lexicon {
    fn load(lang: Language) -> Self {
        let bytes = match lang {
            Language::En => EN_FST,
            Language::Ru => RU_FST,
            Language::Uk => UK_FST,
        };
        let set = fst::Set::new(bytes).ok();
        if set.is_none() {
            log::warn!("spelling dictionary {lang:?} is damaged");
        }
        Lexicon { lang, set }
    }

    /// The dictionary of `lang` (opened on first use; it stays in the program file).
    pub fn get(lang: Language) -> &'static Lexicon {
        static ALL: [OnceLock<Lexicon>; 3] = [OnceLock::new(), OnceLock::new(), OnceLock::new()];
        let i = match lang {
            Language::En => 0,
            Language::Ru => 1,
            Language::Uk => 2,
        };
        ALL[i].get_or_init(|| Lexicon::load(lang))
    }

    /// Is this lower-case word a correct word of the language? Hyphenated words count when
    /// every part is a word (кто-то, по-моему).
    pub fn contains(&self, word: &str) -> bool {
        let Some(set) = &self.set else { return false };
        if word.contains('-') {
            let mut parts = word.split('-').filter(|p| !p.is_empty()).peekable();
            return parts.peek().is_some() && parts.all(|p| self.contains(p));
        }
        encode(self.lang, word).is_some_and(|k| set.contains(k))
    }

    /// Number of words.
    pub fn len(&self) -> usize {
        self.set.as_ref().map_or(0, |s| s.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_are_known() {
        let ru = Lexicon::get(Language::Ru);
        for w in ["настрою", "подключениями", "программированием", "красивому", "кто-то", "елка"]
        {
            assert!(ru.contains(w), "{w}");
        }
        for w in ["сдесь", "зделать", "вообщем", "агенство", "обьявление", "ёлка"]
        {
            assert!(!ru.contains(w), "{w}");
        }
        let en = Lexicon::get(Language::En);
        assert!(en.contains("breakfasts") && en.contains("receive") && en.contains("don't"));
        for w in ["recieve", "definately", "seperate", "thier", "teh", "becuase"] {
            assert!(!en.contains(w), "{w}");
        }
        let uk = Lexicon::get(Language::Uk);
        assert!(uk.contains("привіт") && uk.contains("здобувають") && uk.contains("п'ять"));
        assert!(!uk.contains("привет"));
    }

    #[test]
    fn encoding() {
        assert_eq!(encode(Language::En, "ab'"), Some(vec![1, 2, 27]));
        assert_eq!(encode(Language::Ru, "ёж"), None); // ё is stored as е
        assert_eq!(encode(Language::Uk, "ї"), Some(vec![13]));
    }
}
