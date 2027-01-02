use std::ops::{Bound, Range, RangeBounds};
use std::sync::Arc;

use ropey::Rope;
use serde::{Deserialize, Serialize};

use crate::naming::all_of_the_name;
use crate::{ClientId, Hidden, RunId, Side, SourceId, TabId, Timestamp};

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
    /// `None` until someone names it, and then [`Self::from_text`] is its name. Hidden in logs, because a name can come
    /// from the text.
    pub title: Option<Hidden<String>>,
    /// What the text calls itself: the comment on its first line, else its main table. Follows the text, and is kept
    /// here because the tab bar asks for it all the time. `None` if the text says neither.
    ///
    /// `core` has no parser, so it only looks at words, and only near the beginning.
    pub from_text: Option<Hidden<String>>,
    /// The half of the window that it is in. Its place there follows from the order of all tabs.
    pub side: Side,
    pub text: TabText,
    /// Goes on after a restart, so that nobody takes two texts for the same one.
    pub revision: Revision,
    /// The newest run of this tab since it was opened or got its source, whatever its state. The workspace knows it.
    pub run: Option<RunId>,
    /// Why there is no run, while there is none.
    pub no_run: NoRun,
    /// The agent that opened it, or `None` for the human. It sees the tab also where the human shares nothing.
    pub opened_by: Option<ClientId>,
}

/// What stands in the place of the rows of a tab that has no run. Results are never stored, and the human should not
/// have to guess where they went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoRun {
    /// Nothing ever ran here.
    Never,
    /// Something had run before the app ended.
    Restarted,
    /// Something had run before the tab was closed.
    Reopened,
    /// The tab got another source, and nothing has run there.
    OtherSource,
}

impl Tab {
    /// `None` if nobody named it and its text does not either. Then the interface calls it after its source.
    pub fn name(&self) -> Option<&Hidden<String>> {
        self.title.as_ref().or(self.from_text.as_ref())
    }

    /// As [`Self::name`], and not cut. For whoever has to find a secret in it: the first half of one does not look like
    /// one.
    pub fn whole_name(&self) -> Option<Hidden<String>> {
        let from_text = || all_of_the_name(&self.text).map(Hidden::from);
        self.title.clone().or_else(from_text)
    }

    /// Why this tab has no rows, now that the app has ended or the tab was closed. Without any text there is nothing
    /// that could run again, so nobody is told to.
    pub(crate) fn no_run_after(&self, why: NoRun) -> NoRun {
        if self.text.chars().all(char::is_whitespace) {
            NoRun::Never
        } else if self.run.is_some() {
            why
        } else {
            self.no_run
        }
    }
}

/// A tab that can be reopened, with everything in [`Tab`] but the rows of its run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosedTab {
    /// Keeps its id, also when it is reopened: runs, agents and the list of activity name it.
    pub tab: Arc<Tab>,
    pub closed_at: Timestamp,
    /// How many tabs stood before it on its side. It goes back there, or to the end if there are fewer now.
    pub index: usize,
}

impl ClosedTab {
    /// The next one drops the oldest, for good.
    pub const MOST: usize = 100;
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

    /// For the first change of a stored text. A crash can lose what was typed last, and an agent may have read it under
    /// one of the next numbers. So none of those comes again.
    pub(crate) const fn first_after_a_restart(self) -> Self {
        Self(self.0.saturating_add(1_000))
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
