//! Hears the trees that the server prints. They come as notices, which belong to no answer.

use std::mem;
use std::sync::{Mutex, MutexGuard, PoisonError};

use tokio_postgres::error::{DbError, Severity};

/// Never translated.
const TITLE: &str = "rewritten parse tree:";

/// The function in the server that prints a tree. Code in SQL or PL/pgSQL can raise a notice with any title, and this
/// says that it was not the server. Today such a notice has a context as well, and would not count for that alone.
const ROUTINE: &str = "elog_node_display";

/// A short statement that names large views often enough has a tree of a hundred million bytes. The driver has all of it
/// in memory by now, so this only keeps the rest of us from working on it.
const LONGEST: usize = 16 << 20;

/// More than one statement of ours and two of the session can have. What comes behind that only has to be counted.
const MOST: usize = 4;

/// Belongs to a session. Nothing is kept unless somebody listens.
#[derive(Default)]
pub(crate) struct Notices(pub(super) Mutex<Option<Vec<Printed>>>);

/// What the server printed for a statement that the session sent itself.
#[derive(PartialEq, Eq)]
pub(super) enum Printed {
    Tree(String),
    TooLong,
}

impl Notices {
    /// Takes every notice of the session, in the order of the server. Whatever it prints for a request has passed here
    /// before the answer to that request arrives.
    pub fn hear(&self, notice: &DbError) {
        let mut heard = self.lock();
        let Some(heard) = heard.as_mut().filter(|heard| heard.len() < MOST) else {
            return;
        };
        if notice.message() != TITLE
            || notice.routine() != Some(ROUTINE)
            || notice.parsed_severity() != Some(Severity::Log)
            // A function that ran while the server looked at the statement has statements of its own. They say nothing
            // that we could rely on: the next time they are prepared already, and then nothing of them is printed.
            || notice.where_().is_some()
        {
            return;
        }
        heard.push(match notice.detail() {
            Some(tree) if tree.len() <= LONGEST => Printed::Tree(tree.to_owned()),
            _ => Printed::TooLong,
        });
    }

    /// Ends when the answer is dropped.
    pub(super) fn listen(&self) -> Listening<'_> {
        *self.lock() = Some(Vec::new());
        Listening(self)
    }

    fn lock(&self) -> MutexGuard<'_, Option<Vec<Printed>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(super) struct Listening<'a>(&'a Notices);

impl Listening<'_> {
    pub fn end(self) -> Vec<Printed> {
        mem::take(&mut *self.0.lock()).unwrap_or_default()
    }
}

impl Drop for Listening<'_> {
    fn drop(&mut self) {
        *self.0.lock() = None;
    }
}
