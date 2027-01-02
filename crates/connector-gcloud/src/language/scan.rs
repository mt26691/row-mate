//! Cuts a filter into its pieces. Everything else here asks this, so no two answers disagree about where a string ends.

/// What a piece is. A string that is open at the end is one all the same, see [`Scanner::inside`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Comment,
    /// `"…"`
    Text,
    /// `'…'`, which may be a string to Google or may be none.
    Unsure,
    /// Whatever needs no quotes: a name with its dots, a value, `AND`.
    Word,
    /// Stands for `NOT`, or is the sign of a number.
    Dash,
    /// Compares a field with something.
    Operator,
    Open,
    Close,
    Comma,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Token {
    pub(super) kind: Kind,
    pub(super) start: usize,
    pub(super) end: usize,
}

/// What is still open at the end of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Inside {
    Nothing,
    Text,
    Unsure,
}

pub(super) struct Scanner<'a> {
    text: &'a str,
    at: usize,
    inside: Inside,
    apostrophes: bool,
}

impl<'a> Scanner<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self::below(text, Inside::Nothing)
    }

    /// Goes on below a line that left something open.
    pub(super) fn below(text: &'a str, inside: Inside) -> Self {
        Self {
            text,
            at: 0,
            inside,
            apostrophes: true,
        }
    }

    /// Takes an apostrophe for a letter like any other.
    pub(super) fn without_apostrophes(text: &'a str) -> Self {
        Self {
            apostrophes: false,
            ..Self::new(text)
        }
    }

    pub(super) fn skip_to(&mut self, at: usize) {
        self.at = at;
    }

    /// What is open behind the last piece.
    pub(super) fn inside(&self) -> Inside {
        self.inside
    }

    /// Reads on behind the first quote, up to the one that ends the string.
    fn string(&mut self, from: usize, quote: u8, inside: Inside) -> usize {
        let mut bytes = self.text.bytes().enumerate().skip(from);
        while let Some((at, byte)) = bytes.next() {
            if byte == quote {
                self.inside = Inside::Nothing;
                return at + 1;
            }
            if byte == b'\\' {
                bytes.next();
            }
        }
        self.inside = inside;
        self.text.len()
    }
}

impl Iterator for Scanner<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        let all = &self.text[self.at..];
        // Other kinds of space are letters here. Nobody says what they are to Google.
        let rest = match self.inside {
            Inside::Nothing => all.trim_ascii_start(),
            Inside::Text | Inside::Unsure => all,
        };
        let start = self.text.len() - rest.len();
        let first = rest.bytes().next()?;
        let (kind, end) = match (self.inside, first) {
            (Inside::Text, _) => (Kind::Text, self.string(start, b'"', Inside::Text)),
            (Inside::Unsure, _) => (Kind::Unsure, self.string(start, b'\'', Inside::Unsure)),
            (_, b'"') => (Kind::Text, self.string(start + 1, b'"', Inside::Text)),
            (_, b'\'') if self.apostrophes => {
                let end = self.string(start + 1, b'\'', Inside::Unsure);
                (Kind::Unsure, end)
            }
            (_, b'-') if rest.starts_with("--") => {
                let length = rest.find('\n').map_or(rest.len(), |at| at + 1);
                (Kind::Comment, start + length)
            }
            (_, b'-') => (Kind::Dash, start + 1),
            (_, b'(') => (Kind::Open, start + 1),
            (_, b')') => (Kind::Close, start + 1),
            (_, b',') => (Kind::Comma, start + 1),
            _ => match operator(rest) {
                0 => (Kind::Word, start + word(rest)),
                length => (Kind::Operator, start + length),
            },
        };
        self.at = end;
        Some(Token { kind, start, end })
    }
}

/// How long the operator is with which `text` begins, or 0. Several signs in a row are one: if Google knows none that
/// looks like this, Google says so.
pub(super) fn operator(text: &str) -> usize {
    let signs = |text: &str| text.len() - text.trim_start_matches(['=', '<', '>', ':', '~']).len();
    match text.strip_prefix('!') {
        Some(rest) if rest.starts_with(['=', '~']) => 1 + signs(rest),
        Some(_) => 0,
        None => signs(text),
    }
}

/// How long the word is with which `text` begins. Dashes, apostrophes and a `!` belong to it, if they are not its start.
fn word(text: &str) -> usize {
    let end = text.char_indices().find(|(at, letter)| {
        letter.is_ascii_whitespace()
            || matches!(letter, '(' | ')' | '"' | ',')
            || operator(&text[*at..]) > 0
    });
    end.map_or(text.len(), |(at, _)| at)
}
