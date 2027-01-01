use std::ops::{Bound, Range, RangeBounds};

use ropey::Rope;
use serde::{Deserialize, Serialize};

use crate::{Hidden, RunId, SourceId, TabId};

/// The text of a tab. Cloning shares it, so a run and every revision can keep their own.
pub type TabText = Hidden<Rope>;

impl From<&str> for TabText {
    fn from(text: &str) -> Self {
        Rope::from(text).into()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub id: TabId,
    /// May name a source that is gone. Then the tab asks for another one.
    pub source: SourceId,
    /// `None` until someone names it. Hidden in logs, because a name can come from the text.
    pub title: Option<Hidden<String>>,
    pub text: TabText,
    pub revision: Revision,
    /// The newest run of this tab, whatever its state.
    pub run: Option<RunId>,
}

/// Counts the changes of a tab, to its text and its parameter values together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Revision(u64);

impl Revision {
    pub const FIRST: Self = Self(1);

    pub const fn new(number: u64) -> Self {
        Self(number)
    }

    pub const fn number(self) -> u64 {
        self.0
    }

    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

/// A piece of text, from one byte up to another. Never backwards, whichever way it was selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextRange {
    start: usize,
    end: usize,
}

impl TextRange {
    pub fn new(one: usize, other: usize) -> Self {
        Self {
            start: one.min(other),
            end: one.max(other),
        }
    }

    pub const fn start(self) -> usize {
        self.start
    }

    pub const fn end(self) -> usize {
        self.end
    }

    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// Whether a cursor at `at` is in the range or at one of its ends.
    pub const fn touches(self, at: usize) -> bool {
        self.start <= at && at <= self.end
    }

    /// Whether the range lies inside `text` and cuts no character in two.
    ///
    /// Ask this first for every range that comes from outside: behind the end even `Rope::try_slice` panics.
    pub fn fits(self, text: &Rope) -> bool {
        self.end <= text.len()
            && text.is_char_boundary(self.start)
            && text.is_char_boundary(self.end)
    }
}

/// So that a [`Rope`] takes it as it is.
impl RangeBounds<usize> for TextRange {
    fn start_bound(&self) -> Bound<&usize> {
        Bound::Included(&self.start)
    }

    fn end_bound(&self) -> Bound<&usize> {
        Bound::Excluded(&self.end)
    }
}

/// For a `str`, which only takes ranges of its own.
impl From<TextRange> for Range<usize> {
    fn from(range: TextRange) -> Self {
        range.start..range.end
    }
}

/// Puts `text` in the place of `range`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextEdit {
    /// In the text before any edit of the same command.
    pub range: TextRange,
    pub text: Hidden<String>,
}
