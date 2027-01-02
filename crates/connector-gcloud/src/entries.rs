//! Takes the entries out of what `gcloud logging read --format=json` writes, while it still writes.
//!
//! Strangers write the text of an entry. So nothing in it has a say here, and no error and no `Debug` shows any of it.

mod entry;
#[cfg(test)]
mod tests;
mod time;

pub(crate) use entry::Entry;
pub(crate) use time::SentTime;

use std::fmt;
use std::mem;

/// An entry may have this many bytes, as gcloud writes it. Google lets nobody write one that comes near it.
const LARGEST: u64 = 16 * 1024 * 1024;

/// One piece of the list, in its order.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Item {
    Entry(Box<Entry>),
    /// What is no entry, as it came. It can be anything, also no JSON.
    Raw(String),
    /// It was larger than an entry may be. Nothing of it was kept.
    TooLarge {
        bytes: u64,
    },
}

impl fmt::Debug for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Entry(entry) => entry.fmt(f),
            Self::Raw(text) => write!(f, "Raw({} bytes)", text.len()),
            Self::TooLarge { bytes } => write!(f, "TooLarge({bytes} bytes)"),
        }
    }
}

/// How the output ended. Whether the call worked is another question, which only its exit code answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub(crate) enum End {
    /// The list is closed, and nothing stands behind it.
    Whole,
    /// It broke off, perhaps in an entry. Of that one nothing came out.
    Cut,
    /// There is something before or behind the list, or no list at all.
    NoList,
}

/// Gives the same items however its input was cut.
pub(crate) struct EntryReader {
    place: Place,
    /// The start of the item that is still coming, as long as it is not too large.
    item: Vec<u8>,
    /// How much of it has come.
    size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    BeforeList,
    /// In the list, and in no item.
    Between,
    /// In a number, in `null`, or in something that JSON does not know. Only what follows ends it.
    Bare,
    /// In an item with this many brackets open.
    Nested(u64),
    /// In a string, with this many brackets open around it.
    Text {
        brackets: u64,
        escaped: bool,
    },
    BehindList,
    NoList,
}

impl Place {
    fn in_item(self) -> bool {
        matches!(self, Self::Bare | Self::Nested(_) | Self::Text { .. })
    }

    fn behind(self, byte: u8) -> Self {
        let blank = byte.is_ascii_whitespace();
        match (self, byte) {
            (Self::Text { brackets, escaped }, _) if escaped || !matches!(byte, b'"' | b'\\') => {
                Self::Text {
                    brackets,
                    escaped: false,
                }
            }
            (Self::Text { brackets, .. }, b'\\') => Self::Text {
                brackets,
                escaped: true,
            },
            (Self::Text { brackets: 0, .. }, _) => Self::Between,
            (Self::Text { brackets, .. }, _) => Self::Nested(brackets),

            (Self::BeforeList, b'[') => Self::Between,
            (Self::BeforeList | Self::BehindList, _) if blank => self,
            (Self::BeforeList | Self::BehindList | Self::NoList, _) => Self::NoList,

            (Self::Nested(1), b']' | b'}') => Self::Between,
            (Self::Nested(brackets), b']' | b'}') => Self::Nested(brackets - 1),
            (Self::Nested(brackets), b'[' | b'{') => Self::Nested(brackets + 1),
            (Self::Nested(brackets), b'"') => Self::Text {
                brackets,
                escaped: false,
            },
            (Self::Nested(_) | Self::Bare, _) => self,

            (Self::Between, b']') => Self::BehindList,
            (Self::Between, b'[' | b'{') => Self::Nested(1),
            (Self::Between, b'"') => Self::Text {
                brackets: 0,
                escaped: false,
            },
            (Self::Between, b',') => self,
            (Self::Between, _) if blank => self,
            (Self::Between, _) => Self::Bare,
        }
    }
}

impl EntryReader {
    pub(crate) fn new() -> Self {
        Self {
            place: Place::BeforeList,
            item: Vec::new(),
            size: 0,
        }
    }

    /// Takes the next bytes and gives every item whose last byte is among them.
    ///
    /// Brackets are only counted, so however many there are, they take neither memory nor stack. If those of an item do
    /// not match, it takes along what follows. gcloud writes each item in one go, so that cannot come from there.
    pub(crate) fn read(&mut self, bytes: &[u8]) -> Vec<Item> {
        let mut items = Vec::new();
        // Where the part of an item begins that is not in `self.item` yet.
        let mut from = 0;
        for (at, &byte) in bytes.iter().enumerate() {
            if self.place == Place::Bare && matches!(byte, b',' | b'[' | b']' | b'{' | b'"') {
                items.push(self.end_item(&bytes[from..at]));
                self.place = Place::Between;
            }
            let was = self.place;
            self.place = was.behind(byte);
            match (was.in_item(), self.place.in_item()) {
                (false, true) => from = at,
                (true, false) => items.push(self.end_item(&bytes[from..=at])),
                _ => {}
            }
        }
        if self.place.in_item() {
            self.keep(&bytes[from..]);
        }
        items
    }

    pub(crate) fn finish(self) -> End {
        match self.place {
            Place::BehindList => End::Whole,
            Place::NoList => End::NoList,
            _ => End::Cut,
        }
    }

    fn keep(&mut self, bytes: &[u8]) {
        self.size += bytes.len() as u64;
        if self.size > LARGEST {
            self.item = Vec::new();
        } else {
            self.item.extend_from_slice(bytes);
        }
    }

    fn end_item(&mut self, rest: &[u8]) -> Item {
        self.keep(rest);
        let item = mem::take(&mut self.item);
        match mem::take(&mut self.size) {
            bytes if bytes > LARGEST => Item::TooLarge { bytes },
            _ => read_item(item),
        }
    }
}

fn read_item(bytes: Vec<u8>) -> Item {
    match String::from_utf8(bytes) {
        Ok(text) => match Entry::read(text) {
            Ok(entry) => Item::Entry(Box::new(entry)),
            // Only something without quotes and brackets can have space behind it.
            Err(text) => Item::Raw(text.trim_ascii_end().to_owned()),
        },
        Err(text) => Item::Raw(String::from_utf8_lossy(text.as_bytes()).into_owned()),
    }
}
