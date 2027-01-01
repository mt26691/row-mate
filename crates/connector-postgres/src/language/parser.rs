//! The one thread on which `pg_query` runs. Everything in this crate that parses goes through here.
//!
//! Every thread that calls `pg_query` takes one of the process's 1,024 keys for data per thread and never gives it back.
//! Worker threads of a pool come and go all day, and without keys other libraries stop working. And a thread with a very
//! small stack overflows in there, which ends the whole app.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::LazyLock;
use std::sync::mpsc::{Sender, channel, sync_channel};
use std::thread;

use pg_query::protobuf::ParseResult;

/// One statement waits for another, and this many bytes take up to half a second. Nobody types that much by hand.
const LONGEST: usize = 1 << 20;

/// PostgreSQL's scanner reads the rest of such a run again at every `/*` or `+` in it: 10,000 comments inside each other
/// take two seconds, 200,000 take minutes, and nothing could stop it. Lines made of stars stay far below.
const LONGEST_OPERATOR_RUN: usize = 256;

/// `pg_query` uses at most 2 MB and wants half a megabyte in reserve.
const STACK: usize = 4 << 20;

type Job = Box<dyn FnOnce() + Send>;

static JOBS: LazyLock<Option<Sender<Job>>> = LazyLock::new(|| {
    let (sender, jobs) = channel::<Job>();
    thread::Builder::new()
        .name("sql-parser".into())
        .stack_size(STACK)
        .spawn(move || {
            for job in jobs {
                // The Rust side of `pg_query` takes some shapes of a tree for granted.
                let _ = catch_unwind(AssertUnwindSafe(job));
            }
        })
        .ok()
        .map(|_| sender)
});

/// The tree of a text by the grammar of PostgreSQL 18. `None` if it does not parse, if it is too long or too deep, or
/// if something went wrong. The reason stays here, because the message quotes the text.
pub(super) fn parse(text: &str) -> Option<ParseResult> {
    if text.len() > LONGEST || has_long_operator_run(text) {
        return None;
    }
    let text = text.to_owned();
    let (answer, result) = sync_channel(1);
    let job = move || {
        // Nobody waits any longer if this fails.
        let _ = answer.send(pg_query::parse(&text, pg_query::ParserOptions::DEFAULT));
    };
    JOBS.as_ref()?.send(Box::new(job)).ok()?;
    Some(result.recv().ok()?.ok()?.protobuf)
}

fn has_long_operator_run(text: &str) -> bool {
    text.as_bytes()
        .split(|byte| !b"~!@#^&|`?+-*/%<>=".contains(byte))
        .any(|run| run.len() > LONGEST_OPERATOR_RUN)
}
