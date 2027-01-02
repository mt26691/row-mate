//! What a source contains, read from the server's own tables.
//!
//! **Questions are about many tables at once.** A schema is opened with one question for its list of tables. Then come
//! pages of some hundred tables, each with a handful of questions in one text, and at the end the functions and types.
//! The next page is asked for while one is read, so the way over the network counts two times and not once per page.
//!
//! **All of it is one moment.** One transaction sees one state of the server's tables. Otherwise a key could name a
//! column that is called differently by now, or a partition could stand with its parent and beside it. Only the
//! functions that write out types and expressions look at the present. If something has gone in the meantime, most of
//! them answer with nothing, and `pg_get_expr` with an error that ends the transaction. Then a new one goes on behind
//! the last table that was handed over, and with smaller pages. What fails alone comes without its expressions. So
//! neither a migration next door nor a damaged table ends the reading.
//!
//! **No table of the human is locked, and none is waited for.** To write out an expression with columns in it, the
//! server locks the table for a moment. Behind a migration that would take as long as the migration. So such an
//! expression is only asked for if nobody has the table to himself, and otherwise [`NOT_READ`] stands for it.
//!
//! **The session stays as it was.** Settings are `LOCAL`, and the transaction is read-only and rolled back. Every
//! function, type and operator is named with its schema: with a `search_path` of the human's, `=` could be code of
//! anybody. It is not changed for us either, because names of types are written as in a result, with their schema only
//! where the path does not lead to them.

mod ask;
mod code;
mod page;
mod partitions;
mod schemas;
#[cfg(test)]
mod tests;

use std::collections::{HashSet, VecDeque};
use std::time::Instant;

use tandem_connector_api::{
    CatalogPart, CatalogScope, CatalogSink, DatabaseCause, DatabaseError, RelationKind, RunError,
};

use crate::read::roll_back;
use crate::session::PostgresSession;
use ask::Asker;
use page::Page;
use schemas::Opened;

/// Stands for an expression that is there and that nobody can read now: somebody else has the table to himself, or
/// something in the expression is gone. A comment, so that it is no SQL that means something else.
pub(crate) const NOT_READ: &str = "/* could not be read */";

pub(crate) async fn read(
    session: &PostgresSession,
    scope: &CatalogScope,
    found: &mut dyn CatalogSink,
) -> Result<(), RunError> {
    // First, so that a cancel counts from the beginning.
    let _turn = session.turn().await;
    if !session.is_ready() {
        return Err(RunError::ConnectionLost);
    }
    let began = Instant::now();
    let asker = Asker::new(session);
    let end = match scope {
        CatalogScope::Schemas => schemas::read(&asker).await.map(|list| {
            found.take(CatalogPart::Schemas(list));
        }),
        CatalogScope::Schema(name) => Reading::of(&asker, name).carry_out(found).await,
        // Nobody has to ask for one here, because all of them come with their schema. Whoever does gets the same one.
        CatalogScope::Relation { schema, name } => {
            let reading = Reading {
                only: Some(name),
                ..Reading::of(&asker, schema)
            };
            reading.carry_out(found).await
        }
    };
    let took = began.elapsed();
    match &end {
        Ok(()) => tracing::debug!(?took, "read the catalog"),
        Err(error) => tracing::warn!(?took, ?error, "the catalog was not read"),
    }
    // After an error, answers can still be on their way, and then the last word of the server is not the last one. Also
    // after a cancel that came too late for everything but the end.
    if end.is_err() || !session.heard.is_idle() {
        roll_back(session).await?;
    }
    end
}

/// How many tables one page has. The first ones are there at once, and the later ones do not ask too often.
const FIRST: usize = 100;
const MOST: usize = 500;

/// How many pages are on their way.
const AHEAD: usize = 2;

/// The reading of one schema.
struct Reading<'a> {
    asker: &'a Asker<'a>,
    schema: &'a str,
    /// Nothing else in it is wanted.
    only: Option<&'a str>,
    /// The last one that was handed over. All names up to this one are done.
    last: Option<String>,
    /// All that were handed over, so that one that gets another name meanwhile does not come twice.
    done: HashSet<u32>,
    next: Size,
}

#[derive(Clone, Copy)]
enum Size {
    Tables(usize),
    /// One table, without what can fail.
    OneWithoutExpressions,
}

impl Size {
    fn tables(self) -> usize {
        match self {
            Self::Tables(tables) => tables,
            Self::OneWithoutExpressions => 1,
        }
    }

    fn larger(self) -> Self {
        Self::Tables((self.tables() * 2).min(MOST))
    }

    /// `None` if no page can be smaller.
    fn smaller(self) -> Option<Self> {
        match self {
            Self::OneWithoutExpressions => None,
            Self::Tables(1) => Some(Self::OneWithoutExpressions),
            Self::Tables(tables) => Some(Self::Tables((tables / 8).max(1))),
        }
    }
}

/// A table that stands in the list of its schema. What it looks like comes with its page.
struct Entry {
    number: u32,
    name: String,
    kind: RelationKind,
    rows: Option<u64>,
    extension: Option<String>,
}

impl<'a> Reading<'a> {
    fn of(asker: &'a Asker<'a>, schema: &'a str) -> Self {
        Self {
            asker,
            schema,
            only: None,
            last: None,
            done: HashSet::new(),
            next: Size::Tables(FIRST),
        }
    }

    async fn carry_out(mut self, found: &mut dyn CatalogSink) -> Result<(), RunError> {
        loop {
            let (size, error) = match self.go_on(found).await {
                Ok(()) => return Ok(()),
                Err(Stop::Ended(error)) => return Err(error),
                Err(Stop::AtPage(size, error)) => (size, error),
            };
            match size.smaller().filter(|_| may_work_later(&error)) {
                Some(smaller) => self.next = smaller,
                None => return Err(error),
            }
            tracing::debug!(
                ?error,
                tables = size.tables(),
                "reads a part of the catalog again"
            );
            roll_back(self.asker.session).await?;
        }
    }

    /// From the last table that was handed over to the end, in a transaction of its own.
    async fn go_on(&mut self, found: &mut dyn CatalogSink) -> Result<(), Stop> {
        let opened = self.open().await?;
        let mut to_ask = opened.tables.as_slice();
        let mut asked = VecDeque::new();
        let mut rest = None;
        loop {
            while asked.len() < AHEAD && !to_ask.is_empty() {
                let size = self.next;
                let (tables, later) = to_ask.split_at(size.tables().min(to_ask.len()));
                let has_expressions = !matches!(size, Size::OneWithoutExpressions);
                let page = Page::ask(self.asker, self.schema, tables, has_expressions).await?;
                asked.push_back((size, page));
                to_ask = later;
                self.next = size.larger();
            }
            if to_ask.is_empty() && rest.is_none() && self.only.is_none() {
                rest = Some(code::ask(self.asker, opened.number).await?);
            }
            let Some((size, page)) = asked.pop_front() else {
                break;
            };
            let relations = page.read(&opened.strict_domains).await;
            let relations = relations.map_err(|error| Stop::AtPage(size, error))?;
            self.asker.expect_no_cancel()?;
            if let Some(last) = relations.last() {
                self.last = Some(last.relation.name.clone());
            }
            let numbers = relations.iter().filter_map(|one| one.relation.number);
            self.done.extend(numbers);
            found.take(CatalogPart::Relations(relations));
        }
        if let Some(rest) = rest {
            rest.read(&opened.extensions, found).await?;
        }
        Ok(())
    }

    /// With the tables that are still to come.
    async fn open(&self) -> Result<Opened, RunError> {
        let mut opened = schemas::open(self.asker, self.schema).await?;
        if let Some(only) = self.only {
            opened.tables.retain(|one| one.name == only);
            if opened.tables.is_empty() && self.last.is_none() {
                return Err(schemas::no_such_relation(self.schema, only));
            }
        }
        opened.tables.retain(|one| {
            let is_later = self.last.as_ref().is_none_or(|last| one.name > *last);
            is_later && !self.done.contains(&one.number)
        });
        // Not by the server, because it compares in the encoding of the database.
        opened.tables.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        Ok(opened)
    }
}

/// Why a schema was not read to its end.
enum Stop {
    Ended(RunError),
    /// With a page of this size. All before it were handed over.
    AtPage(Size, RunError),
}

impl From<RunError> for Stop {
    fn from(error: RunError) -> Self {
        Self::Ended(error)
    }
}

/// Everything but a cancel and a lost connection. A time limit too, because a smaller page takes less time.
fn may_work_later(error: &RunError) -> bool {
    match error {
        RunError::Database(said) => !is_cancelled(said),
        _ => false,
    }
}

/// By us or by somebody else, and not by a limit of the server. All of them have the same code.
fn is_cancelled(said: &DatabaseError) -> bool {
    said.code == "57014" && !matches!(said.cause, Some(DatabaseCause::TimeLimit { .. }))
}
