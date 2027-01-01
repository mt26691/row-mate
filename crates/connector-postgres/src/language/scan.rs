//! Cuts SQL into tokens by the rules of PostgreSQL's own scanner (`scan.l`, in this respect the same from 15 to 19).
//!
//! `pg_query` contains that scanner, but it reports nothing at all for a text in which one string is not finished yet.
//! That is the normal state of a text somebody is typing.
//!
//! A text can also be read line by line, which an editor needs for its colors: what is [`Open`] at the end of one line
//! is handed to [`Scanner::inside`] for the next. Nothing but strings, quoted names and comments goes over a line break.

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
    /// A string of any kind, with the letters that belong in front of it.
    Text,
    /// A name in quotes.
    Quoted,
    /// A number or a parameter such as `$1`.
    Number,
    /// One character of an operator, a comma or a bracket.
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

/// What ends a string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rules {
    /// A quote. Two of them are one in the string.
    Plain,
    /// The same, and in `E'…'` a backslash protects the next character.
    Escaped,
    /// Every quote, in `B'…'` and `X'…'`.
    Bits,
}

/// What the text before a place leaves open there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Open<'a> {
    #[default]
    Nothing,
    Text(Rules),
    /// Such a string has ended, and a quote on a later line goes on with it.
    Before(Rules),
    /// A name in quotes.
    Quoted,
    /// So many comments.
    Comment(usize),
    /// A string that ends with this tag, both its dollar signs included.
    Dollar(&'a str),
}

pub(super) struct Scanner<'a> {
    text: &'a str,
    at: usize,
    before: Open<'a>,
    open: Open<'a>,
}

impl<'a> Scanner<'a> {
    pub fn new(text: &'a str) -> Self {
        Self::inside(text, Open::Nothing)
    }

    /// Reads a text that stands on the lines below another one, which leaves this open.
    pub fn inside(text: &'a str, before: Open<'a>) -> Self {
        Self {
            text,
            at: 0,
            before,
            open: Open::Nothing,
        }
    }

    /// What the text leaves open. Known once all its tokens are read.
    pub fn open(&self) -> Open<'a> {
        self.open
    }

    /// Goes on behind something that is not SQL.
    pub fn skip_to(&mut self, at: usize) {
        self.at = at;
    }

    fn ahead(&self, by: usize) -> Option<u8> {
        self.text.as_bytes().get(self.at + by).copied()
    }

    /// What was open before this text, up to where it ends.
    fn rest_of_before(&mut self) -> Option<Token> {
        let before = std::mem::take(&mut self.before);
        let start = self.at;
        let (kind, finished) = match before {
            Open::Nothing => return None,
            Open::Text(rules) => (Kind::Text, self.string(rules)),
            Open::Quoted => (Kind::Quoted, self.name()),
            Open::Comment(depth) => (Kind::Comment, self.block_comment(depth)),
            Open::Dollar(tag) => (Kind::Text, self.in_dollars(tag)),
            Open::Before(rules) => return self.goes_on_here(rules),
        };
        // An empty line in a string is no token.
        (self.at > start).then_some(Token {
            kind,
            start,
            end: self.at,
            finished,
        })
    }

    /// The comment or the quote that may stand behind a part of a string, see [`Self::goes_on`].
    fn goes_on_here(&mut self, rules: Rules) -> Option<Token> {
        self.seek(|byte| !is_space(byte));
        let start = self.at;
        let (kind, finished) = match (self.ahead(0), self.ahead(1)) {
            (Some(b'-'), Some(b'-')) => {
                self.seek(is_line_end);
                self.before = Open::Before(rules);
                (Kind::Comment, true)
            }
            (Some(b'\''), _) => {
                self.at += 1;
                (Kind::Text, self.string(rules))
            }
            (next, _) => {
                if next.is_none() {
                    self.open = Open::Before(rules);
                }
                return None;
            }
        };
        Some(Token {
            kind,
            start,
            end: self.at,
            finished,
        })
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

    /// From behind the opening quote of a name to behind the closing one.
    fn name(&mut self) -> bool {
        loop {
            self.seek(|byte| byte == b'"');
            if self.ahead(0).is_none() {
                self.open = Open::Quoted;
                return false;
            }
            if self.ahead(1) != Some(b'"') {
                self.at += 1;
                return true;
            }
            self.at += 2;
        }
    }

    /// The same for a string.
    fn string(&mut self, rules: Rules) -> bool {
        loop {
            self.seek(|byte| byte == b'\'' || (byte == b'\\' && rules == Rules::Escaped));
            match (self.ahead(0), self.ahead(1)) {
                (None, _) | (Some(b'\\'), None) => {
                    self.at = self.text.len();
                    self.open = Open::Text(rules);
                    return false;
                }
                (Some(b'\\'), _) => self.at += 2,
                (_, Some(b'\'')) if rules != Rules::Bits => self.at += 2,
                _ => {
                    self.at += 1;
                    if !self.goes_on(rules) {
                        return true;
                    }
                }
            }
        }
    }

    /// Two strings with a line break between them are one, and the second then keeps the rules of the first. That only
    /// matters for the rules that are not plain. Moves behind the next opening quote if there is one.
    fn goes_on(&mut self, rules: Rules) -> bool {
        if rules == Rules::Plain {
            return false;
        }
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
                (next, _) => {
                    if next.is_none() {
                        self.open = Open::Before(rules);
                    }
                    self.at = end;
                    return false;
                }
            }
        }
    }

    /// Comments of this kind contain each other. `depth` of them are open already.
    fn block_comment(&mut self, mut depth: usize) -> bool {
        loop {
            match (self.ahead(0), self.ahead(1)) {
                (Some(b'/'), Some(b'*')) => depth += 1,
                (Some(b'*'), Some(b'/')) => depth -= 1,
                (None, _) => {
                    self.open = Open::Comment(depth);
                    return false;
                }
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
    fn dollar(&mut self) -> (Kind, bool) {
        let start = self.at;
        self.at += 1;
        if self.ahead(0).is_some_and(|byte| byte.is_ascii_digit()) {
            self.seek(|byte| !byte.is_ascii_digit());
            self.junk();
            return (Kind::Number, true);
        }
        self.seek(|byte| !is_in_word(byte) || byte == b'$');
        if self.ahead(0) != Some(b'$') {
            self.at = start + 1;
            return (Kind::Other, true);
        }
        self.at += 1;
        (Kind::Text, self.in_dollars(&self.text[start..self.at]))
    }

    fn in_dollars(&mut self, tag: &'a str) -> bool {
        let end = self.text[self.at..].find(tag);
        self.at = end.map_or(self.text.len(), |end| self.at + end + tag.len());
        if end.is_none() {
            self.open = Open::Dollar(tag);
        }
        end.is_some()
    }

    /// The longest text that PostgreSQL takes for one number. What is wrong with it does not matter here.
    fn number(&mut self) {
        let mut grouped = self.digits();
        // `1..5` is a range of PL/pgSQL.
        if self.ahead(0) == Some(b'.') && self.ahead(1) != Some(b'.') {
            self.at += 1;
            grouped = self.digits();
        }
        if matches!(self.ahead(0), Some(b'e' | b'E'))
            && matches!(self.ahead(1), Some(b'+' | b'-'))
            && self.ahead(2).is_some_and(|byte| byte.is_ascii_digit())
        {
            self.at += 2;
            grouped = self.digits();
        }
        // The `_0$$` in `1_0$$` is a longer word than the group of digits.
        if grouped && self.ahead(0) == Some(b'$') {
            self.rest_of_word();
        }
        self.junk();
    }

    /// True if the last digits are a group behind an underline, as in `1_000`.
    fn digits(&mut self) -> bool {
        let mut grouped = false;
        loop {
            self.seek(|byte| !byte.is_ascii_digit());
            let more = self.ahead(1).is_some_and(|byte| byte.is_ascii_digit());
            if self.ahead(0) != Some(b'_') || !more {
                return grouped;
            }
            grouped = true;
            self.at += 1;
        }
    }

    /// Letters that stick to a number belong to it, as in `0x1F` and `1e5`, and so do the dollar signs behind them:
    /// `1a$$` opens no string.
    fn junk(&mut self) {
        if self.ahead(0).is_some_and(starts_word) {
            self.rest_of_word();
        }
    }
}

impl Iterator for Scanner<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        if let Some(token) = self.rest_of_before() {
            return Some(token);
        }
        self.seek(|byte| !is_space(byte));
        let start = self.at;
        let mut finished = true;
        let kind = match (self.ahead(0)?, self.ahead(1), self.ahead(2)) {
            (b'-', Some(b'-'), _) => {
                self.seek(is_line_end);
                Kind::Comment
            }
            (b'/', Some(b'*'), _) => {
                finished = self.block_comment(0);
                Kind::Comment
            }
            (b'\'', ..) => {
                self.at += 1;
                finished = self.string(Rules::Plain);
                Kind::Text
            }
            (b'"', ..) => {
                self.at += 1;
                finished = self.name();
                Kind::Quoted
            }
            (b'e' | b'E', Some(b'\''), _) => {
                self.at += 2;
                finished = self.string(Rules::Escaped);
                Kind::Text
            }
            (b'b' | b'B' | b'x' | b'X', Some(b'\''), _) => {
                self.at += 2;
                finished = self.string(Rules::Bits);
                Kind::Text
            }
            (b'n' | b'N', Some(b'\''), _) => {
                self.at += 2;
                finished = self.string(Rules::Plain);
                Kind::Text
            }
            (b'u' | b'U', Some(b'&'), Some(b'\'')) => {
                self.at += 3;
                finished = self.string(Rules::Plain);
                Kind::Text
            }
            (b'u' | b'U', Some(b'&'), Some(b'"')) => {
                self.at += 3;
                finished = self.name();
                Kind::Quoted
            }
            (b'$', ..) => {
                let kind;
                (kind, finished) = self.dollar();
                kind
            }
            (b'0'..=b'9', ..) | (b'.', Some(b'0'..=b'9'), _) => {
                self.number();
                Kind::Number
            }
            (b'.', Some(b'.'), _) => {
                self.at += 2;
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
