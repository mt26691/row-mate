//! Asks the server something of our own, and reads the answers in the order of the questions.

use std::future::poll_fn;
use std::pin::Pin;
use std::str::FromStr;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use futures_core::Stream;
use tandem_connector_api::RunError;
use tokio_postgres::{Error, SimpleQueryMessage, SimpleQueryRow, SimpleQueryStream};

use crate::read::errors::{Fault, cancelled_early, cause, database_error};
use crate::read::{READING, limit};
use crate::session::PostgresSession;

/// What decides on a limit or a conflict, see [`Asker::begin`].
struct Server {
    statement_limit: Option<Duration>,
    is_replica: bool,
}

pub(super) struct Asker<'a> {
    pub session: &'a PostgresSession,
    server: OnceLock<Server>,
}

impl<'a> Asker<'a> {
    pub fn new(session: &'a PostgresSession) -> Self {
        Self {
            session,
            server: OnceLock::new(),
        }
    }

    /// Sends one text with any number of questions. Read the answers to several texts in the order in which they were
    /// sent: the driver waits until somebody has read the first one.
    pub async fn ask(&self, text: &str) -> Result<Answers<'_>, RunError> {
        self.expect_no_cancel()?;
        let sent = Instant::now();
        let rows = self.session.client.simple_query_raw(text).await;
        // Sending fails only if the connection is gone.
        let rows = rows.map_err(|_| RunError::ConnectionLost)?;
        Ok(Answers {
            asker: self,
            sent,
            rows: Box::pin(rows),
        })
    }

    /// A cancel that comes between two questions hits nothing on the server. So we have to keep to it ourselves, before
    /// every question and before anything is handed over.
    pub fn expect_no_cancel(&self) -> Result<(), RunError> {
        if self.session.was_cancelled() {
            return Err(cancelled_early().into());
        }
        Ok(())
    }

    /// Begins a transaction that sees one moment, whatever the session is set to. Compiling a question takes longer
    /// than any of these questions, and the server would do that for a schema with many tables.
    ///
    /// A text of its own, because the server reads a whole text with the settings from before it.
    pub async fn begin(&self) -> Result<Beginning<'_>, RunError> {
        let text = format!(
            "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;
             {READING};
             SET LOCAL jit = off;
             SELECT pg_catalog.current_setting('statement_timeout'), pg_catalog.pg_is_in_recovery()"
        );
        self.ask(&text).await.map(Beginning)
    }

    fn explain(&self, error: Error, sent: Instant) -> RunError {
        let (Fault::Said(said) | Fault::SaidToUs(said)) = Fault::from(error) else {
            return RunError::ConnectionLost;
        };
        let server = self.server.get();
        let over = server.and_then(|server| server.statement_limit);
        let cause = cause(
            &said,
            None,
            self.session.was_cancelled(),
            over.filter(|limit| sent.elapsed() >= *limit),
            server.is_some_and(|server| server.is_replica),
        );
        database_error(&said, None, cause, true).into()
    }
}

/// Read it before the answers to what was asked behind it.
pub(super) struct Beginning<'a>(Answers<'a>);

impl Beginning<'_> {
    pub async fn read(mut self) -> Result<(), RunError> {
        let mut server = None;
        self.0
            .each(|row| {
                server = Some(Server {
                    statement_limit: limit(row.text(0)?),
                    is_replica: row.is(1)?,
                });
                Some(())
            })
            .await?;
        if let Some(server) = server {
            let _ = self.0.asker.server.set(server);
        }
        self.0.finish().await
    }
}

/// What the server answers to one text. Dropping it is fine at any time.
pub(super) struct Answers<'a> {
    asker: &'a Asker<'a>,
    sent: Instant,
    rows: Pin<Box<SimpleQueryStream>>,
}

impl Answers<'_> {
    /// Hands over every row of the next question that has rows at all. `take` says `None` if a row is not what we asked
    /// for.
    pub async fn each(&mut self, mut take: impl FnMut(&Row) -> Option<()>) -> Result<(), RunError> {
        let mut has_begun = false;
        loop {
            let next = poll_fn(|context| self.rows.as_mut().poll_next(context)).await;
            let is_as_asked = match next {
                Some(Ok(SimpleQueryMessage::RowDescription(_))) => {
                    has_begun = true;
                    true
                }
                Some(Ok(SimpleQueryMessage::Row(row))) => take(&Row(row)).is_some(),
                Some(Ok(SimpleQueryMessage::CommandComplete(_))) if has_begun => return Ok(()),
                // Such as of `BEGIN`.
                Some(Ok(_)) => true,
                Some(Err(error)) => return Err(self.asker.explain(error, self.sent)),
                None => false,
            };
            if !is_as_asked {
                // Somebody between us and the server answers something else. Nothing that follows can be trusted.
                tracing::error!("the answer about the catalog is not what was asked for");
                return Err(RunError::ConnectionLost);
            }
        }
    }

    /// For a text without rows.
    pub async fn finish(mut self) -> Result<(), RunError> {
        while let Some(next) = poll_fn(|context| self.rows.as_mut().poll_next(context)).await {
            next.map_err(|error| self.asker.explain(error, self.sent))?;
        }
        Ok(())
    }
}

/// One row, as text. Every reader gives `None` for what cannot be read as this, and for NULL.
pub(super) struct Row(SimpleQueryRow);

impl Row {
    pub fn text(&self, at: usize) -> Option<&str> {
        self.0.try_get(at).ok()?
    }

    pub fn owned(&self, at: usize) -> Option<String> {
        self.text(at).map(ToOwned::to_owned)
    }

    pub fn number<T: FromStr>(&self, at: usize) -> Option<T> {
        self.text(at)?.parse().ok()
    }

    pub fn is(&self, at: usize) -> Option<bool> {
        match self.text(at)? {
            "t" => Some(true),
            "f" => Some(false),
            _ => None,
        }
    }
}
