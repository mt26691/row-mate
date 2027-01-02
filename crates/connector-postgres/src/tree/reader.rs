//! Reads the text of a tree. Nothing is skipped and nothing is guessed: what does not fit exactly is a [`Doubt`].
//!
//! The text holds names that somebody chose, without quotes around them. So it is read as the server would read it back:
//! only blanks and `( ) { }` end a word, and a backslash protects the next character. A name then stays one word,
//! whatever is in it, and a label is followed by exactly one value, so a name such as `:resjunk` stays a value.
//!
//! One thing breaks that: the server wraps its lines, and cuts through a name that has no blank. See [`is_cut`].

use std::fmt;
use std::str::FromStr;

use super::Doubt;
use super::nodes::{Kind, Label, Role};

/// More than any statement that a person writes. Whoever walks the tree can rely on it, and so can dropping it.
const DEPTH: usize = 200;

/// How long the lines of the server are, less one: a blank at the beginning of a line is no place to wrap it.
const UNBROKEN: usize = 78 - 1;

/// By-value constants are written with everything that is in the register.
const REGISTER: usize = 8;

/// What the server writes for nothing.
pub(crate) const NOTHING: &str = "<>";

/// A node of the tree. `Debug` shows only what kind it is, because the rest can be a part of the statement.
pub(crate) struct Node<'a> {
    pub kind: Kind,
    fields: Vec<(Label, Role, Value<'a>)>,
}

impl<'a> Node<'a> {
    /// `None` if this version of the server writes no such label, and also if no node of this kind has it.
    pub fn get(&self, label: Label) -> Option<&Value<'a>> {
        let mut fields = self.fields.iter();
        fields.find_map(|(of, _, value)| (*of == label).then_some(value))
    }

    /// In the order of the server.
    pub fn fields(&self) -> &[(Label, Role, Value<'a>)] {
        &self.fields
    }

    pub fn word(&self, label: Label) -> Option<&'a str> {
        match self.get(label)? {
            Value::Word(word) => Some(word),
            _ => None,
        }
    }

    /// For what every version of the server writes.
    pub fn need(&self, label: Label) -> Result<&'a str, Doubt> {
        self.word(label).ok_or(Doubt::Shape)
    }

    /// Zero if there is none, which is also what the server writes then.
    pub fn number<N: FromStr + Default>(&self, label: Label) -> N {
        let word = self.word(label);
        word.and_then(|word| word.parse().ok()).unwrap_or_default()
    }

    pub fn node(&self, label: Label) -> Option<&Node<'a>> {
        match self.get(label)? {
            Value::Node(node) => Some(node),
            _ => None,
        }
    }

    /// Empty if there is none.
    pub fn list(&self, label: Label) -> &[Value<'a>] {
        match self.get(label) {
            Some(Value::List(values)) => values,
            _ => &[],
        }
    }

    /// The nodes in a list.
    pub fn nodes(&self, label: Label) -> impl Iterator<Item = &Node<'a>> {
        self.list(label).iter().filter_map(Value::as_node)
    }

    /// The numbers in a list such as `(o 23 25)`.
    pub fn numbers(&self, label: Label) -> impl Iterator<Item = u32> {
        self.list(label).iter().filter_map(|value| match value {
            Value::Word(word) => word.parse().ok(),
            _ => None,
        })
    }
}

pub(crate) enum Value<'a> {
    Node(Node<'a>),
    List(Vec<Value<'a>>),
    /// As the server wrote it, [`NOTHING`] included. In a name, a backslash stands before every character that has a
    /// meaning here, and a line break can have been a blank.
    Word(&'a str),
    /// The value of a constant, as the server keeps it in memory. Only [`Label::constvalue`] has one.
    Bytes(Vec<u8>),
}

impl<'a> Value<'a> {
    pub fn as_node(&self) -> Option<&Node<'a>> {
        match self {
            Self::Node(node) => Some(node),
            _ => None,
        }
    }
}

impl fmt::Debug for Node<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{{:?} …}}", self.kind)
    }
}

impl fmt::Debug for Value<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Node(node) => node.fmt(f),
            Self::List(values) => write!(f, "(… {} …)", values.len()),
            Self::Word(_) => f.write_str("a word"),
            Self::Bytes(_) => f.write_str("a constant"),
        }
    }
}

/// The queries that the server makes of one statement. Most have one, and a rule of a table can add more.
///
/// A long text takes a while, so call it away from the threads that serve connections.
pub(crate) fn read(text: &str) -> Result<Vec<Node<'_>>, Doubt> {
    let Value::List(queries) = read_all(text)? else {
        return Err(Doubt::Shape);
    };
    if queries.is_empty() {
        return Err(Doubt::Shape);
    }
    let queries = queries.into_iter().map(|query| match query {
        Value::Node(node) if node.kind == Kind::QUERY => Ok(node),
        _ => Err(Doubt::Shape),
    });
    queries.collect()
}

/// An expression as a catalog keeps it, or a list of them.
pub(crate) fn read_expression(text: &str) -> Result<Vec<Node<'_>>, Doubt> {
    let values = match read_all(text)? {
        Value::List(values) => values,
        one => vec![one],
    };
    let nodes = values.into_iter().map(|value| match value {
        Value::Node(node) => Ok(node),
        _ => Err(Doubt::Shape),
    });
    nodes.collect()
}

fn read_all(text: &str) -> Result<Value<'_>, Doubt> {
    if is_cut(text.as_bytes()) {
        return Err(Doubt::Cut);
    }
    let mut reader = Reader { text, at: 0 };
    let value = reader.value(0)?;
    if reader.token()?.is_some() {
        return Err(Doubt::Shape);
    }
    Ok(value)
}

/// Whether the server may have cut through a name.
///
/// It wraps a line at the last blank that fits. If there is none, it cuts after 78 bytes. Between a backslash and the
/// bracket that it protects, this sets the bracket free, and then the name can close nodes and open others. So no run of
/// bytes may be as long as a line. A line break behind a backslash does not end a run: it can belong to the name, or be
/// exactly such a cut.
fn is_cut(text: &[u8]) -> bool {
    let (mut unbroken, mut before) = (0, b' ');
    for &byte in text {
        let goes_on = match byte {
            b' ' => false,
            b'\n' => before == b'\\',
            _ => true,
        };
        unbroken = if goes_on { unbroken + 1 } else { 0 };
        if unbroken == UNBROKEN {
            return true;
        }
        before = byte;
    }
    false
}

enum Token<'a> {
    Bracket(u8),
    Word(&'a str),
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    /// `None` at the end.
    fn token(&mut self) -> Result<Option<Token<'a>>, Doubt> {
        let bytes = self.text.as_bytes();
        while matches!(bytes.get(self.at), Some(b' ' | b'\n' | b'\t')) {
            self.at += 1;
        }
        let start = self.at;
        while let Some(byte) = bytes.get(self.at) {
            match byte {
                b' ' | b'\n' | b'\t' => break,
                b'(' | b')' | b'{' | b'}' if self.at > start => break,
                b'(' | b')' | b'{' | b'}' => {
                    self.at += 1;
                    return Ok(Some(Token::Bracket(*byte)));
                }
                // Of a character with several bytes this takes the first, and the others have no meaning of their own.
                b'\\' if self.at + 1 < bytes.len() => self.at += 2,
                b'\\' => return Err(Doubt::Shape),
                _ => self.at += 1,
            }
        }
        if self.at == start {
            return Ok(None);
        }
        let word = self.text.get(start..self.at).ok_or(Doubt::Shape)?;
        Ok(Some(Token::Word(word)))
    }

    fn next(&mut self) -> Result<Token<'a>, Doubt> {
        self.token()?.ok_or(Doubt::Shape)
    }

    fn word(&mut self) -> Result<&'a str, Doubt> {
        match self.next()? {
            Token::Word(word) => Ok(word),
            Token::Bracket(_) => Err(Doubt::Shape),
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value<'a>, Doubt> {
        let token = self.next()?;
        self.value_from(token, depth)
    }

    fn value_from(&mut self, token: Token<'a>, depth: usize) -> Result<Value<'a>, Doubt> {
        if depth > DEPTH {
            return Err(Doubt::TooDeep);
        }
        match token {
            Token::Word(word) => Ok(Value::Word(word)),
            Token::Bracket(b'{') => self.node(depth).map(Value::Node),
            Token::Bracket(b'(') => self.list(depth).map(Value::List),
            Token::Bracket(_) => Err(Doubt::Shape),
        }
    }

    /// Behind its `(`.
    fn list(&mut self, depth: usize) -> Result<Vec<Value<'a>>, Doubt> {
        let mut values = Vec::new();
        loop {
            match self.next()? {
                Token::Bracket(b')') => return Ok(values),
                token => values.push(self.value_from(token, depth + 1)?),
            }
        }
    }

    /// Behind its `{`.
    fn node(&mut self, depth: usize) -> Result<Node<'a>, Doubt> {
        let kind = Kind::named(self.word()?).ok_or(Doubt::UnknownNode)?;
        let mut fields: Vec<(Label, Role, Value<'a>)> = Vec::new();
        loop {
            let name = match self.next()? {
                Token::Bracket(b'}') => return Ok(Node { kind, fields }),
                Token::Bracket(_) => return Err(Doubt::Shape),
                Token::Word(word) => word.strip_prefix(':').ok_or(Doubt::UnknownLabel)?,
            };
            let mut labels = kind.labels().iter().copied();
            let (label, role) = labels
                .find(|(label, _)| label.name() == name)
                .ok_or(Doubt::UnknownLabel)?;
            if fields.iter().any(|(known, ..)| *known == label) {
                return Err(Doubt::UnknownLabel);
            }
            let value = if label == Label::constvalue {
                self.constant(depth + 1)?
            } else {
                self.value(depth + 1)?
            };
            fields.push((label, role, value));
        }
    }

    /// `4 [ 1 0 0 0 0 0 0 0 ]`. Nowhere else do square brackets have a meaning, because a name can be one.
    fn constant(&mut self, depth: usize) -> Result<Value<'a>, Doubt> {
        let length = self.word()?;
        if depth > DEPTH {
            return Err(Doubt::TooDeep);
        }
        if length == NOTHING {
            return Ok(Value::Word(length));
        }
        let length = number(length, 10).ok_or(Doubt::Shape)?;
        if self.word()? != "[" {
            return Err(Doubt::Shape);
        }
        let mut bytes = Vec::new();
        loop {
            match self.word()? {
                "]" => break,
                byte => bytes.push(byte_from(byte).ok_or(Doubt::Shape)?),
            }
        }
        if bytes.len() != length && bytes.len() != REGISTER {
            return Err(Doubt::Shape);
        }
        Ok(Value::Bytes(bytes))
    }
}

/// Only digits, and no more than `longest`.
fn number(text: &str, longest: usize) -> Option<usize> {
    let is_number = text.len() <= longest && text.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| text.parse().ok()).flatten()
}

/// Whether a byte above 127 is written as a negative number depends on the processor of the server.
fn byte_from(text: &str) -> Option<u8> {
    match text.strip_prefix('-') {
        Some(text) => number(text, 3)?
            .try_into()
            .ok()
            .and_then(|number: i16| i8::try_from(-number).ok())
            .map(i8::cast_unsigned),
        None => number(text, 3)?.try_into().ok(),
    }
}
