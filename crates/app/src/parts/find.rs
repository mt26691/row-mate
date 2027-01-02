//! Finds what somebody typed in a short name, whatever its accents and its case: "hoan" finds "Hoàn".

use std::ops::Range;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// A name, prepared for looking into it.
#[derive(Clone, Debug)]
pub struct Findable {
    plain: String,
    /// For every byte of `plain`, the letter of the name that it comes from.
    from: Vec<Range<usize>>,
}

impl Findable {
    pub fn new(name: &str) -> Self {
        let (mut plain, mut from) = (String::new(), Vec::new());
        for (at, letter) in name.char_indices() {
            let whole = at..at + letter.len_utf8();
            for letter in plain_letters(letter) {
                plain.push(letter);
                from.resize(plain.len(), whole.clone());
            }
        }
        Self { plain, from }
    }

    /// Where the first place of `word` is, in bytes of the name. `word` has to be [`plain`].
    pub fn find(&self, word: &str) -> Option<Range<usize>> {
        let at = self.plain.find(word)?;
        let (first, last) = (self.from.get(at)?, self.from.get(at + word.len() - 1)?);
        Some(first.start..last.end)
    }
}

/// The words of what was typed. Each of them has to be somewhere.
pub fn words(typed: &str) -> Vec<String> {
    let words = typed.split_whitespace().map(plain);
    words.filter(|word| !word.is_empty()).collect()
}

/// Small letters without accents. `đ` is a letter of its own and no `d` with an accent, but nobody types it here.
pub(crate) fn plain(text: &str) -> String {
    text.chars().flat_map(plain_letters).collect()
}

fn plain_letters(letter: char) -> impl Iterator<Item = char> {
    let parts = letter.nfd().filter(|part| !is_combining_mark(*part));
    parts.flat_map(char::to_lowercase).map(|part| match part {
        'đ' => 'd',
        part => part,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finds<'a>(name: &'a str, typed: &str) -> Option<&'a str> {
        let word = &words(typed)[0];
        Findable::new(name).find(word).map(|found| &name[found])
    }

    #[test]
    fn accents_and_case_do_not_matter() {
        for (name, typed, found) in [
            ("Đối soát hoàn tiền trong ngày", "hoan", "hoàn"),
            ("Đối soát hoàn tiền trong ngày", "HOÀN", "hoàn"),
            ("Đối soát", "doi", "Đối"),
            ("đơn hoàn nhiều lần", "nhieu", "nhiều"),
            ("failed captures", "Failed", "failed"),
            // Decomposed, as macOS writes file names.
            ("hoa\u{300}n tiền", "hoan", "hoa\u{300}n"),
        ] {
            assert_eq!(finds(name, typed), Some(found), "{typed:?} in {name:?}");
        }
        assert_eq!(finds("hoàn", "hoang"), None);
    }

    #[test]
    fn letters_that_become_several_are_found_whole() {
        assert_eq!(finds("İstanbul", "ist"), Some("İst"));
        assert_eq!(finds("ｈoàn", "oan"), Some("oàn"));
    }

    #[test]
    fn what_was_typed_falls_into_words() {
        assert_eq!(words("  Hoàn  staging "), ["hoan", "staging"]);
        assert!(words(" \u{301} ").is_empty(), "an accent alone is nothing");
    }
}
