//! The one thread on which `pg_query` runs. Everything in this crate that parses or scans goes through here.
//!
//! Every thread that calls `pg_query` takes one of the process's 1,024 keys for data per thread and never gives it back.
//! Worker threads of a pool come and go all day, and without keys other libraries stop working. And a thread with a very
//! small stack overflows in there, which ends the whole app.
//!
//! One thread means one queue, and a person must not stand behind an agent in it. So there are two, see [`later`].

use std::cell::Cell;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::sync_channel;
use std::sync::{Condvar, LazyLock, Mutex, PoisonError};
use std::thread;

use pg_query::protobuf::{ParseResult, ScanToken};
use tokio::sync::oneshot;

/// One statement waits for another, and this many bytes take up to two seconds. Nobody types that much by hand.
const LONGEST: usize = 1 << 20;

/// PostgreSQL's scanner reads the rest of such a run again at every `/*` or `+` in it: 10,000 comments inside each other
/// take two seconds, 200,000 take minutes, and nothing could stop it. Lines made of stars stay far below.
const LONGEST_OPERATOR_RUN: usize = 256;

/// `pg_query` uses at most 2 MB and wants half a megabyte in reserve.
const STACK: usize = 4 << 20;

type Job = Box<dyn FnOnce() + Send>;

#[derive(Clone, Copy)]
pub(super) enum Turn {
    /// A person sits in front of it.
    First,
    Later,
}

/// What waits for the thread.
pub(super) struct Queue {
    /// Those that go first, and the others.
    waiting: Mutex<(VecDeque<Job>, VecDeque<Job>)>,
    has_more: Condvar,
}

static QUEUE: Queue = Queue::new();

/// `false` if the system gives us no thread.
static HAS_PARSER: LazyLock<bool> = LazyLock::new(|| {
    let thread = thread::Builder::new()
        .name("sql-parser".into())
        .stack_size(STACK);
    let works = thread.spawn(|| {
        IS_PARSER.set(true);
        loop {
            // The Rust side of `pg_query` takes some shapes of a tree for granted.
            let _ = catch_unwind(AssertUnwindSafe(QUEUE.next()));
        }
    });
    works.is_ok()
});

thread_local! {
    static IS_PARSER: Cell<bool> = const { Cell::new(false) };
}

fn queue() -> Option<&'static Queue> {
    HAS_PARSER.then_some(&QUEUE)
}

impl Queue {
    pub(super) const fn new() -> Self {
        Self {
            waiting: Mutex::new((VecDeque::new(), VecDeque::new())),
            has_more: Condvar::new(),
        }
    }

    pub(super) fn add(&self, turn: Turn, job: impl FnOnce() + Send + 'static) {
        // Nothing can be half done in there, whatever happened to somebody who held it.
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        match turn {
            Turn::First => waiting.0.push_back(Box::new(job)),
            Turn::Later => waiting.1.push_back(Box::new(job)),
        }
        self.has_more.notify_one();
    }

    /// Waits until there is one.
    pub(super) fn next(&self) -> Job {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            let first = waiting.0.pop_front();
            if let Some(job) = first.or_else(|| waiting.1.pop_front()) {
                return job;
            }
            let woken = self.has_more.wait(waiting);
            waiting = woken.unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// Does something with [`parse`] and [`tokens`] on their thread, once no person waits for it. `None` if that fails.
///
/// It is for what an agent sends, and for what happens in the background. Whoever does not want to wait any longer drops
/// the future, and then it is not done at all, unless it has begun. A person who comes meanwhile waits for what has begun
/// and for nothing else, so do one thing at a time.
pub(crate) async fn later<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (answer, result) = oneshot::channel();
    let job = move || {
        if !answer.is_closed() {
            // Somebody may have stopped waiting only now.
            let _ = answer.send(work());
        }
    };
    queue()?.add(Turn::Later, job);
    result.await.ok()
}

/// The tree of a text by the grammar of PostgreSQL 18. `None` if it does not parse, if it is too long or too deep, or
/// if something went wrong. The reason stays here, because the message quotes the text.
pub(super) fn parse(text: &str) -> Option<ParseResult> {
    let parsed = ask(text, |text| {
        pg_query::parse(text, pg_query::ParserOptions::DEFAULT)
    });
    Some(parsed?.protobuf)
}

/// The tokens of a text by the scanner of PostgreSQL 18, comments included. `None` for the same reasons, and if there
/// is a string, a quoted name or a comment that does not end.
///
/// Both wait for their turn, behind everybody else who did not go through [`later`].
pub(crate) fn tokens(text: &str) -> Option<Vec<ScanToken>> {
    Some(ask(text, pg_query::scan)?.tokens)
}

/// What `pg_query` makes of a text, on its thread.
fn ask<T: Send + 'static>(
    text: &str,
    question: impl FnOnce(&str) -> pg_query::Result<T> + Send + 'static,
) -> Option<T> {
    if text.len() > LONGEST || has_long_operator_run(text) {
        return None;
    }
    if IS_PARSER.get() {
        return question(text).ok();
    }
    let text = text.to_owned();
    first(move || question(&text))?.ok()
}

/// Waits until it is done.
fn first<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (answer, result) = sync_channel(1);
    let job = move || {
        // Whoever asked stands still until this is there.
        let _ = answer.send(work());
    };
    queue()?.add(Turn::First, job);
    result.recv().ok()
}

/// Whatever else a test wants to do with `pg_query`.
#[cfg(test)]
pub(crate) fn on_the_thread_of_the_parser<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    first(work)
}

fn has_long_operator_run(text: &str) -> bool {
    text.as_bytes()
        .split(|byte| !b"~!@#^&|`?+-*/%<>=".contains(byte))
        .any(|run| run.len() > LONGEST_OPERATOR_RUN)
}
