// SPDX-License-Identifier: GPL-3.0-or-later
//! "My words" for the spelling module: words the user types often are their own words (names,
//! terms, slang) and are never "fixed"; among several fixes the one the user often types wins.
//!
//! Privacy: no word is kept as text. Each word becomes a 64-bit keyed hash; the key is random
//! for each installation and is kept only together with the counts (the host stores both
//! encrypted for the Windows account, see `sys::save_personal`). The counts never leave the
//! computer, are not exported with the settings and are cleared by one button. Nothing is
//! learned where automatic fixes are not allowed (password fields, programs set to "manual").

use std::collections::hash_map::{DefaultHasher, RandomState};
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};

/// A word typed this many times (and left as typed) is the user's own word.
pub const OWN_WORD: u16 = 3;
/// At most this many words are kept; beyond it every count is halved and the rare ones go.
pub const MAX_WORDS: usize = 20_000;
/// Shortest word that is counted.
pub const MIN_LEN: usize = 3;
const MAGIC: &[u8; 4] = b"OSW1";

pub struct Personal {
    key: [u64; 2],
    counts: HashMap<u64, u16>,
    /// Changed since the last save.
    pub dirty: bool,
}

impl Default for Personal {
    fn default() -> Self {
        Personal::new()
    }
}

impl Personal {
    /// Empty, with a new random key.
    pub fn new() -> Self {
        let r = RandomState::new();
        let key = [r.hash_one(1u8), r.hash_one(2u8)];
        Personal { key, counts: HashMap::new(), dirty: false }
    }

    fn hash(&self, word: &str) -> u64 {
        let mut h = DefaultHasher::new();
        h.write_u64(self.key[0]);
        h.write(word.as_bytes());
        h.write_u64(self.key[1]);
        h.finish()
    }

    /// Lower-case word of letters (and inner apostrophes / hyphens) worth counting.
    fn countable(word: &str) -> Option<String> {
        let w = word.to_lowercase().replace('ё', "е");
        let ok = w.chars().count() >= MIN_LEN
            && w.chars().all(|c| c.is_alphabetic() || c == '\'' || c == '-')
            && w.starts_with(char::is_alphabetic);
        ok.then_some(w)
    }

    /// How many times the user typed this word (and left it as typed).
    pub fn count(&self, word: &str) -> u16 {
        Self::countable(word).and_then(|w| self.counts.get(&self.hash(&w)).copied()).unwrap_or(0)
    }

    /// Is this the user's own word (typed often enough)?
    pub fn is_own(&self, word: &str) -> bool {
        self.count(word) >= OWN_WORD
    }

    /// The user typed `word` and kept it.
    pub fn add(&mut self, word: &str) {
        let Some(w) = Self::countable(word) else { return };
        let h = self.hash(&w);
        let c = self.counts.entry(h).or_insert(0);
        *c = c.saturating_add(1);
        self.dirty = true;
        if self.counts.len() > MAX_WORDS {
            self.counts.retain(|_, c| {
                *c /= 2;
                *c > 0
            });
        }
    }

    /// Forget everything (and make a new key, so old copies of the file mean nothing).
    pub fn clear(&mut self) {
        *self = Personal::new();
        self.dirty = true;
    }

    pub fn len(&self) -> usize {
        self.counts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }

    /// The bytes to store (before encryption): magic, key, then (hash, count) pairs.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(20 + self.counts.len() * 10);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&self.key[0].to_le_bytes());
        out.extend_from_slice(&self.key[1].to_le_bytes());
        for (h, c) in &self.counts {
            out.extend_from_slice(&h.to_le_bytes());
            out.extend_from_slice(&c.to_le_bytes());
        }
        out
    }

    /// Read what `to_bytes` wrote; `None` if it is not that.
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        let rest = b.strip_prefix(MAGIC)?;
        if rest.len() < 16 || (rest.len() - 16) % 10 != 0 {
            return None;
        }
        let u64_at = |i: usize| u64::from_le_bytes(rest[i..i + 8].try_into().unwrap());
        let key = [u64_at(0), u64_at(8)];
        let counts = rest[16..]
            .as_chunks::<10>()
            .0
            .iter()
            .map(|c| (u64::from_le_bytes(c[..8].try_into().unwrap()), u16::from_le_bytes([c[8], c[9]])))
            .collect();
        Some(Personal { key, counts, dirty: false })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_own_words() {
        let mut p = Personal::new();
        assert!(!p.is_own("Ксенофонт"));
        for _ in 0..OWN_WORD {
            p.add("Ксенофонт");
        }
        assert!(p.is_own("ксенофонт") && p.dirty);
        p.add("ok"); // too short
        p.add("123");
        assert_eq!(p.len(), 1);
        // no text is stored
        let bytes = p.to_bytes();
        assert!(!String::from_utf8_lossy(&bytes).to_lowercase().contains("ксенофонт"));
        let q = Personal::from_bytes(&bytes).unwrap();
        assert_eq!(q.count("Ксенофонт"), OWN_WORD);
        assert!(Personal::from_bytes(b"junk").is_none());
        // another installation has another key: the same word has another hash
        assert_ne!(Personal::new().hash("ксенофонт"), q.hash("ксенофонт"));
        let mut q = q;
        q.clear();
        assert!(q.is_empty() && !q.is_own("ксенофонт"));
    }

    #[test]
    fn capped() {
        let mut p = Personal::new();
        p.add("слово");
        p.add("слово");
        for mut i in 0..MAX_WORDS + 10 {
            let mut w = String::from("abc");
            while i > 0 {
                w.push((b'a' + (i % 26) as u8) as char);
                i /= 26;
            }
            p.add(&w);
        }
        assert!(p.len() <= MAX_WORDS);
        assert_eq!(p.count("слово"), 1); // halved, kept
    }
}
