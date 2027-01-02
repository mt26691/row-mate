use std::borrow::Cow;
use std::ops::Range;

use tandem_core::NameRule;

use super::find::Header;

/// An object or an array in JSON that was read to its end, or a single text.
pub(super) struct Json<'n> {
    pub at: Range<usize>,
    /// The values behind sensitive keys, and the word that makes each key one. None of them is inside another.
    pub hidden: Vec<(Range<usize>, &'n str)>,
    /// Every key, and the other texts and numbers. Somebody still has to look into them: a key can hold an email or a
    /// whole address. A text stands here with its quotes, and what is behind the name of a header with that header.
    pub open: Vec<(Range<usize>, Option<Header>)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Inside {
    Object,
    Array,
}

/// What may come now.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Value,
    /// Or the end of an array that has none.
    FirstValue,
    Key,
    /// Or the end of an object that has none.
    FirstKey,
    /// A comma, or the end of the array or object.
    Behind,
}

/// Reads the value that begins here, however deep it is nested. If it cannot be read, the error is the place that says so.
/// It is never in front of `from`.
///
/// This lets more through than the standard does, such as a line break in a text or `007`. What we can read keeps the parts
/// that are harmless, and what we cannot is masked as a whole.
pub(super) fn read<'n>(text: &str, from: usize, names: &'n NameRule) -> Result<Json<'n>, usize> {
    let signs = text.as_bytes();
    let mut hidden = Vec::new();
    let mut open = Vec::new();
    let mut inside = Vec::new();
    // How deep the sensitive key stands that we are behind, where its value begins, and its word.
    let mut hiding: Option<(usize, usize, &str)> = None;
    // The same for the name of a header. Its value can be a list, as in the headers of Node and of Go.
    let mut header: Option<(usize, Header)> = None;
    let mut next = Next::Value;
    let mut at = from;
    loop {
        at = behind_gap(signs, at);
        let Some(sign) = signs.get(at) else {
            return Err(at);
        };
        let start = at;
        let is_value = matches!(next, Next::Value | Next::FirstValue);
        match (sign, inside.last()) {
            (b'{', _) if is_value => {
                inside.push(Inside::Object);
                next = Next::FirstKey;
                at += 1;
                continue;
            }
            (b'[', _) if is_value => {
                inside.push(Inside::Array);
                next = Next::FirstValue;
                at += 1;
                continue;
            }
            (b'"', _) if is_value => at = end_of_text(signs, at).ok_or(signs.len())?,
            (b'-' | b'0'..=b'9', _) if is_value => at = behind(signs, at, is_in_number),
            (b'A'..=b'Z' | b'a'..=b'z', _) if is_value => {
                at = behind(signs, at, u8::is_ascii_alphabetic);
                if !matches!(text.get(start..at), Some("true" | "false" | "null" | "NaN")) {
                    return Err(start);
                }
            }
            (b'"', _) if matches!(next, Next::Key | Next::FirstKey) => {
                let end = end_of_text(signs, at).ok_or(signs.len())?;
                at = behind_gap(signs, end);
                if signs.get(at) != Some(&b':') {
                    return Err(at);
                }
                at = behind_gap(signs, at + 1);
                if hiding.is_none() {
                    open.push((start..end, None));
                    let key = Said::of(text, start..end).text;
                    let word = names.word_in(&key);
                    hiding = word.map(|word| (inside.len(), at, word));
                    let of_key = || Header::named(key.as_bytes());
                    header = header.or_else(|| Some((inside.len(), of_key()?)));
                }
                next = Next::Value;
                continue;
            }
            (b'}', Some(Inside::Object)) if matches!(next, Next::FirstKey | Next::Behind) => {
                inside.pop();
                at += 1;
            }
            (b']', Some(Inside::Array)) if matches!(next, Next::FirstValue | Next::Behind) => {
                inside.pop();
                at += 1;
            }
            (b',', Some(within)) if next == Next::Behind => {
                next = match within {
                    Inside::Object => Next::Key,
                    Inside::Array => Next::Value,
                };
                at += 1;
                continue;
            }
            _ => return Err(at),
        }
        // A value has ended.
        match hiding {
            Some((depth, value, word)) if depth == inside.len() => {
                // `has_phone` is no phone number.
                if !matches!(text.get(value..at), Some("true" | "false")) {
                    hidden.push((value..at, word));
                }
                hiding = None;
            }
            None if is_value => open.push((start..at, header.map(|(_, header)| header))),
            _ => {}
        }
        header = header.filter(|(depth, _)| *depth < inside.len());
        if inside.is_empty() {
            return Ok(Json {
                at: from..at,
                hidden,
                open,
            });
        }
        next = Next::Behind;
    }
}

fn behind(signs: &[u8], at: usize, belongs: impl Fn(&u8) -> bool) -> usize {
    let rest = signs.get(at..).unwrap_or_default();
    at + rest.iter().take_while(|sign| belongs(sign)).count()
}

pub(super) fn behind_gap(signs: &[u8], at: usize) -> usize {
    behind(signs, at, u8::is_ascii_whitespace)
}

fn is_in_number(sign: &u8) -> bool {
    matches!(sign, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
}

/// Behind the closing quote.
pub(super) fn end_of_text(signs: &[u8], quote: usize) -> Option<usize> {
    let mut at = quote + 1;
    loop {
        match signs.get(at)? {
            b'"' => return Some(at + 1),
            b'\\' => at += 2,
            _ => at += 1,
        }
    }
}

/// What a text with quotes around it says, and the way back to the place where it stands. Anything else says what is
/// written.
pub(super) struct Said<'t> {
    pub text: Cow<'t, str>,
    pub is_text: bool,
    /// Places in `text`, in order, and where the same place is as it was written. Between two of them every sign is written
    /// as itself.
    places: Vec<(usize, usize)>,
}

impl<'t> Said<'t> {
    pub fn of(text: &'t str, at: Range<usize>) -> Self {
        let raw = text.get(at.clone()).unwrap_or_default();
        let inner = raw.strip_prefix('"').and_then(|raw| raw.strip_suffix('"'));
        let Some(inner) = inner else {
            return Self {
                text: raw.into(),
                is_text: false,
                places: vec![(0, at.start)],
            };
        };
        let begins = at.start + 1;
        let mut places = vec![(0, begins)];
        if !inner.contains('\\') {
            return Self {
                text: inner.into(),
                is_text: true,
                places,
            };
        }
        let mut said = String::with_capacity(inner.len());
        let mut rest = inner;
        while let Some((plain, escape)) = rest.split_once('\\') {
            said.push_str(plain);
            let (character, behind) = unescape(escape);
            match character {
                Some(character) => said.push(character),
                // No JSON, so nobody knows what it means. Whoever looks into this must still see it.
                None => said.push('\\'),
            }
            places.push((said.len(), begins + inner.len() - behind.len()));
            rest = behind;
        }
        said.push_str(rest);
        Self {
            text: said.into(),
            is_text: true,
            places,
        }
    }

    /// Where a part of what it says is written. It begins and ends at whole characters.
    pub fn written(&self, part: Range<usize>) -> Range<usize> {
        let place = |said: usize| {
            let next = self.places.partition_point(|(place, _)| *place <= said);
            let last = next.checked_sub(1).and_then(|at| self.places.get(at));
            last.map_or(said, |(place, written)| written + said - place)
        };
        place(part.start)..place(part.end)
    }
}

/// What stands behind a backslash, and what comes after that. `None` if the standard knows no such thing.
fn unescape(escape: &str) -> (Option<char>, &str) {
    let mut behind = escape.chars();
    let character = match behind.next() {
        Some('n') => '\n',
        Some('r') => '\r',
        Some('t') => '\t',
        Some('b') => '\u{8}',
        Some('f') => '\u{c}',
        Some('u') => {
            let Some((first, behind)) = unit(behind.as_str()) else {
                return (None, escape);
            };
            let second = behind.strip_prefix("\\u").and_then(unit);
            let pair = second.and_then(|(second, behind)| {
                let both = char::decode_utf16([first, second]).next()?.ok()?;
                (both.len_utf16() == 2).then_some((Some(both), behind))
            });
            // Half a pair stands for nothing. PostgreSQL's `json` keeps it all the same.
            let single = char::from_u32(first.into()).unwrap_or(char::REPLACEMENT_CHARACTER);
            return pair.unwrap_or((Some(single), behind));
        }
        Some(other @ ('"' | '\\' | '/')) => other,
        _ => return (None, escape),
    };
    (Some(character), behind.as_str())
}

fn unit(digits: &str) -> Option<(u16, &str)> {
    let (digits, behind) = digits.split_at_checked(4)?;
    let is_number = digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    let unit = u16::from_str_radix(digits, 16).ok()?;
    is_number.then_some((unit, behind))
}

pub(super) fn write(text: &str) -> String {
    format!("\"{}\"", escaped(text))
}

/// The same without the quotes, for a part of a text.
pub(super) fn escaped(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '"' => written.push_str("\\\""),
            '\\' => written.push_str("\\\\"),
            '\n' => written.push_str("\\n"),
            '\r' => written.push_str("\\r"),
            '\t' => written.push_str("\\t"),
            '\0'..='\u{1f}' => {
                written.push_str("\\u00");
                let number = u32::from(character);
                written.extend(
                    [number / 16, number % 16]
                        .map(|digit| char::from_digit(digit, 16).unwrap_or('0')),
                );
            }
            other => written.push(other),
        }
    }
    written
}
