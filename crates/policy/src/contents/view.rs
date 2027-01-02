use std::ops::Range;

use tandem_core::read_as;

/// A letter or a digit of another script that looks like none of ours.
pub(super) const LETTER: u8 = 0x80;
/// Any other character that is not in ASCII.
const SIGN: u8 = 0x81;
/// A piece of JSON that was read and looked through already.
pub(super) const PIECE: u8 = 0x82;

/// What is taken for another writing of something else, and not for the signs that stand there.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Writing {
    /// `%40` is `@`.
    percent: bool,
    slashes: Slashes,
    comments: Comments,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Slashes {
    /// A backslash is a sign like any other.
    Signs,
    /// `\u0040` is `@`, and any other backslash is nothing, as in `\"` and in `C:\token`.
    Numbers,
    /// The same, and `\n`, `\r` and `\t` are gaps.
    Gaps,
}

/// What `/*` and `*/` do. Comments in comments are one or several, and nobody can tell.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Comments {
    Signs,
    /// What stands between the first and the next end is nothing.
    FromFirst,
    /// The same for the last one in front of an end.
    FromLast,
}

/// A text as a reader takes it: one byte for each sign, whatever script or writing it comes in, and the way back to the
/// place where it stands.
pub(super) struct View<'t> {
    text: &'t str,
    pub signs: Vec<u8>,
    /// Where each sign begins. Empty if that is the place of the sign itself.
    at: Vec<usize>,
    /// The backslashes that were left out, in order.
    left_out: Vec<Range<usize>>,
}

impl<'t> View<'t> {
    /// The text as it is written, and once more for each way to take what is in it for another writing. What looks like one
    /// need not be one, so none of them stands for the others, and what a comment hides can be the secret itself.
    /// `pieces` are in order and do not overlap.
    pub fn all(text: &'t str, pieces: &[Range<usize>]) -> impl Iterator<Item = Self> {
        // The first way is always there, and the others if the text has something for them.
        let percent = [false, true].into_iter();
        let percent = percent.take(if text.contains('%') { 2 } else { 1 });
        let slashes = [Slashes::Signs, Slashes::Numbers, Slashes::Gaps].into_iter();
        let slashes = slashes.take(match text.contains('\\') {
            true if ["\\n", "\\r", "\\t"].iter().any(|gap| text.contains(gap)) => 3,
            true => 2,
            false => 1,
        });
        let has_comments = text.contains("/*") && text.contains("*/");
        let comments = [Comments::Signs, Comments::FromFirst, Comments::FromLast].into_iter();
        let comments = comments.take(if has_comments { 3 } else { 1 });
        let mut writings = Vec::new();
        for percent in percent {
            for slashes in slashes.clone() {
                writings.extend(comments.clone().map(|comments| Writing {
                    percent,
                    slashes,
                    comments,
                }));
            }
        }
        let writings = writings.into_iter();
        writings.map(move |writing| Self::of(text, pieces, writing))
    }

    fn of(text: &'t str, pieces: &[Range<usize>], writing: Writing) -> Self {
        let as_it_is = Writing {
            percent: false,
            slashes: Slashes::Signs,
            comments: Comments::Signs,
        };
        if text.is_ascii() && pieces.is_empty() && writing == as_it_is {
            return Self {
                text,
                signs: text.as_bytes().to_vec(),
                at: Vec::new(),
                left_out: Vec::new(),
            };
        }
        let mut view = Self {
            text,
            signs: Vec::with_capacity(text.len()),
            at: Vec::with_capacity(text.len()),
            left_out: Vec::new(),
        };
        let mut pieces = pieces.iter().peekable();
        // Where the next comment ends. Remembered, because a text can hold many beginnings and no end.
        let mut comment_ends = Some(0);
        let mut next = 0;
        while let Some(character) = text.get(next..).and_then(|rest| rest.chars().next()) {
            let at = next;
            if let Some(piece) = pieces.next_if(|piece| piece.start == at) {
                view.push(PIECE, at);
                next = piece.end.max(at + 1);
                continue;
            }
            next += character.len_utf8();
            let begins = character == '/' && text.as_bytes().get(next) == Some(&b'*');
            if begins && writing.comments != Comments::Signs {
                let inside = next + 1;
                let find = |sign: &str, from: usize| Some(from + text.get(from..)?.find(sign)?);
                if comment_ends.is_some_and(|end| end < inside) {
                    comment_ends = find("*/", inside);
                }
                let is_last = || {
                    let another = find("/*", inside);
                    another.is_none() || another > comment_ends
                };
                if let Some(end) = comment_ends
                    && (writing.comments == Comments::FromFirst || is_last())
                {
                    next = end + 2;
                    while pieces.next_if(|piece| piece.start < next).is_some() {}
                    continue;
                }
            }
            if let Some((written, end)) = writing.at(text.as_bytes(), at) {
                next = end;
                match written {
                    Some(character) => view.push_character(character, at),
                    None => view.left_out.push(at..end),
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

    /// What stands in a [`PIECE`] like `["password"]`, which is a list, or the name of an element.
    pub fn element(&self, sign: usize) -> Option<&'t str> {
        let piece = self.text.get(self.range(sign..sign + 1))?;
        let name = piece.strip_prefix("[\"")?.strip_suffix("\"]")?;
        (!name.contains('"')).then_some(name)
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
        // One in front of the next sign belongs to that one.
        let place = self.left_out.binary_search_by(|out| out.end.cmp(&end));
        let out = place.ok().and_then(|place| self.left_out.get(place));
        start..out.map_or(end, |out| out.start)
    }
}

impl Writing {
    /// The sign that is written at this place in another way, and where its writing ends. The sign is `None` for backslashes
    /// that only keep the next one from meaning something.
    fn at(self, text: &[u8], at: usize) -> Option<(Option<char>, usize)> {
        match text.get(at)? {
            b'%' if self.percent => {
                let mut number = at + 1;
                // `%2540` is `%40` that was written once more.
                while text.get(number..number + 2) == Some(b"25")
                    && hex(text, number + 2, 2).is_some()
                {
                    number += 2;
                }
                let sign = u8::try_from(hex(text, number, 2)?).ok()?;
                let sign = sign.is_ascii().then_some(char::from(sign))?;
                Some((Some(sign), number + 2))
            }
            b'\\' if self.slashes != Slashes::Signs => {
                let slashes = text.get(at..)?.iter().take_while(|sign| **sign == b'\\');
                let next = at + slashes.count();
                let number = |digits: usize| {
                    let character = char::from_u32(hex(text, next + 1, digits)?)?;
                    Some((Some(character), next + 1 + digits))
                };
                let other = (None, next);
                Some(match text.get(next) {
                    Some(b'n' | b'r' | b't') if self.slashes == Slashes::Gaps => {
                        (Some('\n'), next + 1)
                    }
                    Some(b'u') => number(4).unwrap_or(other),
                    Some(b'x') => number(2).unwrap_or(other),
                    _ => other,
                })
            }
            _ => None,
        }
    }
}

fn hex(text: &[u8], at: usize, digits: usize) -> Option<u32> {
    let digits = text.get(at..at + digits)?;
    digits.iter().try_fold(0, |number, digit| {
        Some(number * 16 + char::from(*digit).to_digit(16)?)
    })
}
