//! What the server answers, one row after the other.

use std::future::poll_fn;
use std::pin::Pin;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use futures_core::Stream;
use tokio::time::{Instant, sleep_until};
use tokio_postgres::{CopyOutStream, SimpleQueryMessage, SimpleQueryRow, SimpleQueryStream};

use super::batch::Batch;
use super::errors::Fault;

/// How long rows may wait for others before the human sees them. The first ones do not wait.
const TOGETHER: Duration = Duration::from_millis(20);

pub(super) struct Answer {
    from: From,
    /// Nobody has seen anything yet.
    is_first: bool,
}

enum From {
    Rows(Pin<Box<SimpleQueryStream>>),
    /// Of `COPY … TO STDOUT`. In the binary format they are no text, which the first one tells.
    Lines(Pin<Box<CopyOutStream>>, Option<Format>),
}

#[derive(Clone, Copy)]
enum Format {
    Text,
    Binary,
}

pub(super) enum Row {
    Values(SimpleQueryRow),
    Line(String),
}

pub(super) enum Filled {
    ToTheEnd,
    /// The batch is as large as it should be, or its rows have waited long enough.
    Enough,
}

impl Answer {
    pub fn of_rows(rows: SimpleQueryStream) -> Self {
        Self {
            from: From::Rows(Box::pin(rows)),
            is_first: true,
        }
    }

    pub fn of_lines(lines: CopyOutStream) -> Self {
        Self {
            from: From::Lines(Box::pin(lines), None),
            is_first: true,
        }
    }

    /// Adds rows until the batch is full, has `most` rows, or the next row takes its time.
    pub async fn fill(&mut self, batch: &mut Batch, most: u64) -> Result<Filled, Fault> {
        let wait = if self.is_first {
            Duration::ZERO
        } else {
            TOGETHER
        };
        self.is_first = false;
        let mut waited = None;
        poll_fn(|context| {
            while batch.rows() < most && !batch.is_full() {
                match self.poll_row(context) {
                    Poll::Ready(Ok(Some(row))) => batch.push(&row)?,
                    Poll::Ready(Ok(None)) => return Poll::Ready(Ok(Filled::ToTheEnd)),
                    Poll::Ready(Err(fault)) => return Poll::Ready(Err(fault)),
                    Poll::Pending if batch.rows() == 0 => return Poll::Pending,
                    Poll::Pending if wait.is_zero() => break,
                    Poll::Pending => {
                        let waited = waited
                            .get_or_insert_with(|| Box::pin(sleep_until(Instant::now() + wait)));
                        ready!(waited.as_mut().poll(context));
                        break;
                    }
                }
            }
            Poll::Ready(Ok(Filled::Enough))
        })
        .await
    }

    /// `None` after the last one. Do not ask again then.
    pub async fn row(&mut self) -> Result<Option<Row>, Fault> {
        poll_fn(|context| self.poll_row(context)).await
    }

    /// Reads what is left and keeps nothing. Returns whether there was a row, or something that kept it from coming.
    pub async fn skip(&mut self) -> Result<bool, Fault> {
        let mut has_more = false;
        loop {
            match self.row().await {
                Ok(Some(_)) => has_more = true,
                Ok(None) => return Ok(has_more),
                // Most likely our own cancel. Whatever it is, it came after the last row that somebody wanted.
                Err(Fault::Said(_) | Fault::SaidToUs(_)) => return Ok(true),
                Err(Fault::Unreadable) => {}
                Err(Fault::Lost) => return Err(Fault::Lost),
            }
        }
    }

    fn poll_row(&mut self, context: &mut Context<'_>) -> Poll<Result<Option<Row>, Fault>> {
        match &mut self.from {
            From::Rows(rows) => loop {
                match ready!(rows.as_mut().poll_next(context)) {
                    Some(Ok(SimpleQueryMessage::Row(row))) => {
                        return Poll::Ready(Ok(Some(Row::Values(row))));
                    }
                    // How many rows it was, and the names of the columns, which we know.
                    Some(Ok(_)) => {}
                    Some(Err(error)) => return Poll::Ready(Err(error.into())),
                    None => return Poll::Ready(Ok(None)),
                }
            },
            From::Lines(lines, format) => match ready!(lines.as_mut().poll_next(context)) {
                Some(Ok(line)) => Poll::Ready(Ok(Some(Row::Line(text_of(&line, format))))),
                Some(Err(error)) => Poll::Ready(Err(error.into())),
                None => Poll::Ready(Ok(None)),
            },
        }
    }
}

/// Binary data is shown as PostgreSQL writes `bytea`.
fn text_of(line: &[u8], format: &mut Option<Format>) -> String {
    let text = str::from_utf8(line).ok();
    let found = if text.is_some() {
        Format::Text
    } else {
        Format::Binary
    };
    match (*format.get_or_insert(found), text) {
        (Format::Text, Some(text)) => text.strip_suffix('\n').unwrap_or(text).to_owned(),
        _ => {
            let digits = line.iter().map(|byte| format!("{byte:02x}"));
            format!("\\x{}", digits.collect::<String>())
        }
    }
}

/// Reads the answer to something of our own to its end. Returns all its values, one after the other.
pub(super) async fn read_all(answer: SimpleQueryStream) -> Result<Vec<Option<String>>, Fault> {
    let mut answer = Answer::of_rows(answer);
    let mut values = Vec::new();
    while let Some(row) = answer.row().await.map_err(|fault| match fault {
        Fault::Said(said) => Fault::SaidToUs(said),
        // The encoding was set right before.
        Fault::Unreadable => Fault::Lost,
        other => other,
    })? {
        let Row::Values(row) = row else {
            continue;
        };
        for at in 0..row.len() {
            let value = row.try_get(at).map_err(|_| Fault::Lost)?;
            values.push(value.map(ToOwned::to_owned));
        }
    }
    Ok(values)
}
