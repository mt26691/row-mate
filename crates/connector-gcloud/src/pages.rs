//! Goes back in time page by page, so that each entry comes once and none is left out.
//!
//! The next page begins at the oldest timestamp we have, and that one is asked for again, because more entries than we
//! have can stand there. What we had of it is dropped. So much of a page is lost by that, and it is asked for so much
//! more: then each page brings something new, also if thousands of entries have one timestamp. Only if that would cost
//! another request for the sake of a few, they are not asked for, and the page brings those few less.
//!
//! **What is not an entry** has no id, and nobody knows its time. It counts as having the time of the entry before it
//! or of the one behind it. If the same bytes come again at the same border, as often as before, they are dropped. So
//! the human never sees it twice. But of two that are equal to the byte and stand at the same border, the second may
//! be missing. For one that was too large, the same size says so.
//!
//! **What Google receives late** is missing until the next run, if it is newer than the oldest entry we have. Nobody
//! asks for that time again.

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::mem;

use crate::budget::ENTRIES;
use crate::entries::{Item, SentTime};

/// So many that come again are not worth a request. Everybody who reads the project shares those.
const FEW: u64 = 100;

/// What the next call has to ask for.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Ask {
    pub(crate) limit: u64,
    /// Nothing newer than this, but this one too.
    pub(crate) up_to: Option<SentTime>,
}

/// The pages of one run.
#[derive(Default)]
pub(crate) struct Pages {
    oldest: Option<SentTime>,
    /// Everything we have that stands at the oldest timestamp or may stand there, and how often. The next call brings it
    /// again.
    border: HashMap<Mark, u64>,
    /// So much of it this call has brought.
    again: HashMap<Mark, u64>,
    /// What came since the last entry and is none.
    untimed: Vec<Mark>,
    limit: u64,
    /// How many items this call has brought, those included that we had.
    came: u64,
    keys: RandomState,
}

/// By this an item at the border is known when it comes again.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Mark {
    /// The name of the log and the id. They are enough, because the time is that of the border.
    Entry(Option<String>, String),
    /// A hash with keys of our own, so nobody can write two texts on purpose that have the same.
    Bytes(u64),
    Size(u64),
}

impl Pages {
    /// Begins the next call. If there are so many, it brings as many new ones as wanted, or up to [`FEW`] less where the
    /// others would cost a request. It can be a few more only if something that is no entry stands at the border.
    ///
    /// A page that is full and brings less than wanted is still a page. Nobody has to ask for the rest at once.
    pub(crate) fn ask(&mut self, wanted: u64) -> Ask {
        let again = self.border.values().sum::<u64>();
        self.limit = wanted + again;
        if again <= FEW {
            self.limit = self.limit.min(wanted.div_ceil(ENTRIES) * ENTRIES);
        }
        self.came = 0;
        self.again.clear();
        self.untimed.clear();
        Ask {
            limit: self.limit,
            up_to: self.oldest.clone(),
        }
    }

    /// What of this we did not have yet. Everything that the call brings must go through here, in its order.
    pub(crate) fn only_new(&mut self, items: Vec<Item>) -> Vec<Item> {
        let items = items.into_iter();
        items.filter(|item| self.is_new(item)).collect()
    }

    /// Whether the last call came to the end of the range. Ask when it is over, and only if gcloud says that it worked.
    pub(crate) fn all_came(&self) -> bool {
        self.came < self.limit
    }

    fn is_new(&mut self, item: &Item) -> bool {
        self.came += 1;
        let mark = self.mark(item);
        if let Item::Entry(entry) = item {
            let oldest = self.oldest.as_ref().map(|oldest| oldest.moment);
            let moment = entry.time.moment;
            if oldest.is_none_or(|oldest| moment < oldest) {
                self.oldest = Some(entry.time.clone());
                self.again.clear();
                for mark in mem::take(&mut self.untimed) {
                    *self.again.entry(mark).or_default() += 1;
                }
                self.border = self.again.clone();
            } else if oldest.is_some_and(|oldest| moment > oldest) {
                return true;
            }
            self.untimed.clear();
        } else {
            self.untimed.push(mark.clone());
        }

        let again = self.again.entry(mark.clone()).or_default();
        *again += 1;
        let has_id = matches!(mark, Mark::Entry(..));
        let had = self.border.entry(mark).or_default();
        let is_new = *had == 0 || !has_id && *again > *had;
        *had = (*had).max(*again);
        is_new
    }

    fn mark(&self, item: &Item) -> Mark {
        match item {
            Item::Entry(entry) => match &entry.insert_id {
                Some(id) => Mark::Entry(entry.log_name.clone(), id.clone()),
                None => Mark::Bytes(self.keys.hash_one(&entry.json)),
            },
            Item::Raw(text) => Mark::Bytes(self.keys.hash_one(text)),
            Item::TooLarge { bytes } => Mark::Size(*bytes),
        }
    }
}
