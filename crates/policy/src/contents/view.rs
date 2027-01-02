use std::ops::Range;

use tandem_core::read_as;

/// A letter or a digit of another script that looks like none of ours.
pub(super) const LETTER: u8 = 0x80;
/// Any other character that is not in ASCII.
const SIGN: u8 = 0x81;
/// A piece of JSON that was read and looked through already.
pub(super) const PIECE: u8 = 0x82;

/// A text as a reader takes it: one byte for each sign, whatever script or writing it comes in, and the way back to the
/// place where it stands.
pub(super) struct View<'t> {
    text: &'t str,
    pub signs: Vec<u8>,
    /// Where each sign begins. Empty if that is the place of the sign itself.
    at: Vec<usize>,
}

impl<'t> View<'t> {
    /// The text as it is written. `pieces` are in order and do not overlap.
    pub fn of(text: &'t str, pieces: &[Range<usize>]) -> Self {
        if text.is_ascii() && pieces.is_empty() {
            return Self {
                text,
                signs: text.as_bytes().to_vec(),
                at: Vec::new(),
            };
        }
        Self::read(text, pieces, false)
    }

    /// The same once more for a text that holds signs in another writing: `%40` and `\u0040` are `@`, a backslash in front
    /// of a quote is nothing, and neither is a comment between `/*` and `*/`. Both are needed, because what looks like such
    /// a writing need not be one.
    pub fn unwritten(text: &'t str, pieces: &[Range<usize>]) -> Option<Self> {
        let has_some = text.contains(['%', '\\']) || text.contains("/*");
        has_some.then(|| Self::read(text, pieces, true))
    }

    fn read(text: &'t str, pieces: &[Range<usize>], unwrite: bool) -> Self {
        let mut view = Self {
            text,
            signs: Vec::with_capacity(text.len()),
            at: Vec::with_capacity(text.len()),
        };
        let mut pieces = pieces.iter().peekable();
        // Without an end, no comment behind it has one either.
        let mut has_comments = unwrite;
        let mut next = 0;
        while let Some(character) = text.get(next..).and_then(|rest| rest.chars().next()) {
            let at = next;
            if let Some(piece) = pieces.next_if(|piece| piece.start == at) {
                view.push(PIECE, at);
                next = piece.end.max(at + 1);
                continue;
            }
            next += character.len_utf8();
            if has_comments && character == '/' && text.as_bytes().get(next) == Some(&b'*') {
                let end = text.get(next + 1..).and_then(|rest| rest.find("*/"));
                if let Some(end) = end.map(|end| next + 1 + end + 2) {
                    while pieces.next_if(|piece| piece.start < end).is_some() {}
                    next = end;
                    continue;
                }
                has_comments = false;
            }
            if unwrite && let Some((written, end)) = written(text.as_bytes(), at) {
                next = end;
                if let Some(character) = written {
                    view.push_character(character, at);
                }
                continue;
            }
            view.push_character(character, at);
        }
        view
    }

    fn push_character(&mut self, character: char, at: usize) {
        read_as(character, |plain| {
            let sign = match u8::try_from(plain) {
                Ok(sign) if sign.is_ascii() => sign,
                _ if plain.is_alphanumeric() => LETTER,
                _ => SIGN,
            };
            self.push(sign, at);
        });
    }

    fn push(&mut self, sign: u8, at: usize) {
        self.signs.push(sign);
        self.at.push(at);
    }

    /// The part of the text that these signs stand for, which is at least one sign.
    pub fn range(&self, signs: Range<usize>) -> Range<usize> {
        if self.at.is_empty() {
            return signs;
        }
        let begins = |sign: usize| self.at.get(sign).copied();
        let start = begins(signs.start).unwrap_or(self.text.len());
        let last = begins(signs.end.saturating_sub(1)).unwrap_or(start);
        // One character can be several signs.
        let mut behind = (signs.end..).map_while(begins);
        let end = behind.find(|at| *at > last).unwrap_or(self.text.len());
        start..end
    }
}

/// The sign that is written at this place in another way, and where its writing ends. The sign is `None` for backslashes
/// that only keep the next one from meaning something.
fn written(text: &[u8], at: usize) -> Option<(Option<char>, usize)> {
    match text.get(at)? {
        b'%' => {
            let mut number = at + 1;
            // `%2540` is `%40` that was written once more.
            while text.get(number..number + 2) == Some(b"25") && hex(text, number + 2, 2).is_some()
            {
                number += 2;
            }
            let sign = u8::try_from(hex(text, number, 2)?).ok()?;
            let sign = sign.is_ascii().then_some(char::from(sign))?;
            Some((Some(sign), number + 2))
        }
        b'\\' => {
            let slashes = text.get(at..)?.iter().take_while(|sign| **sign == b'\\');
            let next = at + slashes.count();
            let number = |digits: usize| {
                let character = char::from_u32(hex(text, next + 1, digits)?)?;
                Some((Some(character), next + 1 + digits))
            };
            let other = (None, next);
            Some(match text.get(next) {
                Some(b'n' | b'r' | b't') => (Some('\n'), next + 1),
                Some(b'u') => number(4).unwrap_or(other),
                Some(b'x') => number(2).unwrap_or(other),
                _ => other,
            })
        }
        _ => None,
    }
}

fn hex(text: &[u8], at: usize, digits: usize) -> Option<u32> {
    let digits = text.get(at..at + digits)?;
    digits.iter().try_fold(0, |number, digit| {
        Some(number * 16 + char::from(*digit).to_digit(16)?)
    })
}
