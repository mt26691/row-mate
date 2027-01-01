//! Cuts SQL into tokens by the rules of PostgreSQL's own scanner (`scan.l`, in this respect the same from 15 to 19).
//!
//! `pg_query` contains that scanner, but it reports nothing at all for a text in which one string is not finished yet.
//! That is the normal state of a text somebody is typing.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Comment,
    /// A name or a keyword, without quotes.
    Word,
    Open,
    Close,
    Dot,
    Semicolon,
    /// No SQL outside quotes. `psql` starts its own commands with it.
    Backslash,
    /// A string, a quoted name, a number, a parameter, or one character of an operator.
    Other,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Token {
    pub kind: Kind,
    pub start: usize,
    pub end: usize,
    /// `false` for a string, quoted name or comment that reaches to the end of the text because nothing closes it.
    pub finished: bool,
}

pub(super) struct Scanner<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Scanner<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { text, at: 0 }
    }

    /// Goes on behind something that is not SQL.
    pub fn skip_to(&mut self, at: usize) {
        self.at = at;
    }

    fn ahead(&self, by: usize) -> Option<u8> {
        self.text.as_bytes().get(self.at + by).copied()
    }

    /// Moves to the next byte for which `found` is true, or to the end of the text.
    fn seek(&mut self, found: impl Fn(u8) -> bool) {
        let rest = &self.text.as_bytes()[self.at..];
        let distance = rest.iter().position(|byte| found(*byte));
        self.at += distance.unwrap_or(rest.len());
    }

    fn rest_of_word(&mut self) {
        self.seek(|byte| !is_in_word(byte));
    }

    /// From an opening quote to behind the closing one.
    fn quoted(&mut self, quote: u8) -> bool {
        self.at += 1;
        loop {
            self.seek(|byte| byte == quote);
            if self.ahead(0).is_none() {
                return false;
            }
            if self.ahead(1) != Some(quote) {
                self.at += 1;
                return true;
            }
            self.at += 2;
        }
    }

    /// The same for `E'…'`, in which a backslash protects the next character.
    fn escaped(&mut self) -> bool {
        self.at += 1;
        loop {
            self.seek(|byte| byte == b'\'' || byte == b'\\');
            match (self.ahead(0), self.ahead(1)) {
                (None, _) | (Some(b'\\'), None) => {
                    self.at = self.text.len();
                    return false;
                }
                (Some(b'\\'), _) | (_, Some(b'\'')) => self.at += 2,
                _ => {
                    self.at += 1;
                    if !self.goes_on() {
                        return true;
                    }
                }
            }
        }
    }

    /// Two strings with a line break between them are one, and the second then keeps the rules of the first. That only
    /// matters for `E'…'`, because of its backslashes. Moves behind the next opening quote if there is one.
    fn goes_on(&mut self) -> bool {
        let end = self.at;
        let mut lines = 0;
        loop {
            match (self.ahead(0), self.ahead(1)) {
                (Some(b'-'), Some(b'-')) => self.seek(is_line_end),
                (Some(byte), _) if is_space(byte) => {
                    lines += usize::from(is_line_end(byte));
                    self.at += 1;
                }
                (Some(b'\''), _) if lines > 0 => {
                    self.at += 1;
                    return true;
                }
                _ => {
                    self.at = end;
                    return false;
                }
            }
        }
    }

    /// Comments of this kind contain each other.
    fn block_comment(&mut self) -> bool {
        let mut depth = 0_usize;
        loop {
            match (self.ahead(0), self.ahead(1)) {
                (Some(b'/'), Some(b'*')) => depth += 1,
                (Some(b'*'), Some(b'/')) => depth -= 1,
                (None, _) => return false,
                _ => {
                    self.at += 1;
                    self.seek(|byte| byte == b'/' || byte == b'*');
                    continue;
                }
            }
            self.at += 2;
            if depth == 0 {
                return true;
            }
        }
    }

    /// `$tag$ … $tag$`, the parameter `$1`, or a lone dollar sign.
    fn dollar(&mut self) -> bool {
        let start = self.at;
        self.at += 1;
        if self.ahead(0).is_some_and(|byte| byte.is_ascii_digit()) {
            self.digits();
            self.junk();
            return true;
        }
        self.seek(|byte| !is_in_word(byte) || byte == b'$');
        if self.ahead(0) != Some(b'$') {
            self.at = start + 1;
            return true;
        }
        self.at += 1;
        let tag = &self.text[start..self.at];
        let end = self.text[self.at..].find(tag);
        self.at = end.map_or(self.text.len(), |end| self.at + end + tag.len());
        end.is_some()
    }

    /// What stands behind an exponent's sign is a number of its own here, which makes no difference.
    fn number(&mut self) {
        self.digits();
        if self.ahead(0) == Some(b'.') {
            self.at += 1;
            self.digits();
        }
        self.junk();
    }

    fn digits(&mut self) {
        self.seek(|byte| !byte.is_ascii_digit());
    }

    /// Letters that stick to a number belong to it, and so do the dollar signs behind them: `1a$$` opens no string.
    fn junk(&mut self) {
        if self.ahead(0).is_some_and(starts_word) {
            self.rest_of_word();
        }
    }
}

impl Iterator for Scanner<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        self.seek(|byte| !is_space(byte));
        let start = self.at;
        let mut finished = true;
        let kind = match (self.ahead(0)?, self.ahead(1), self.ahead(2)) {
            (b'-', Some(b'-'), _) => {
                self.seek(is_line_end);
                Kind::Comment
            }
            (b'/', Some(b'*'), _) => {
                finished = self.block_comment();
                Kind::Comment
            }
            (quote @ (b'\'' | b'"'), ..) => {
                finished = self.quoted(quote);
                Kind::Other
            }
            // The other letters a string can have in front change what it contains, but not where it ends.
            (b'e' | b'E', Some(b'\''), _) => {
                self.at += 1;
                finished = self.escaped();
                Kind::Other
            }
            (b'$', ..) => {
                finished = self.dollar();
                Kind::Other
            }
            (b'0'..=b'9', ..) => {
                self.number();
                Kind::Other
            }
            (b'.', Some(b'0'..=b'9'), _) => {
                self.at += 1;
                self.number();
                Kind::Other
            }
            (byte, ..) if starts_word(byte) => {
                self.rest_of_word();
                Kind::Word
            }
            (byte, ..) => {
                self.at += 1;
                match byte {
                    b'(' => Kind::Open,
                    b')' => Kind::Close,
                    b'.' => Kind::Dot,
                    b';' => Kind::Semicolon,
                    b'\\' => Kind::Backslash,
                    _ => Kind::Other,
                }
            }
        };
        Some(Token {
            kind,
            start,
            end: self.at,
            finished,
        })
    }
}

/// Only these. A no-break space is part of a name for PostgreSQL.
fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// A carriage return alone ends a `--` comment too.
fn is_line_end(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\r')
}

/// Every byte of a character outside ASCII counts as a letter. So a token never ends inside a character.
fn starts_word(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || !byte.is_ascii()
}

fn is_in_word(byte: u8) -> bool {
    starts_word(byte) || byte.is_ascii_digit() || byte == b'$'
}
