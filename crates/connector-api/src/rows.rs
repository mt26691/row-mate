use std::fmt;
use std::time::Duration;

use arrow::record_batch::RecordBatch;
use async_trait::async_trait;

use crate::Hidden;

/// Takes the rows of one run. `runtime` implements it in front of the result store.
#[async_trait]
pub trait RowSink: Send {
    /// Comes once and first, also if no row follows.
    fn columns(&mut self, columns: Vec<ColumnMeta>);

    /// Rows in the order of the server. While the answer is pending, the connector stops reading, so the server waits
    /// and our memory does not grow. `Stop` means that no more fit.
    async fn rows(&mut self, batch: RowBatch) -> Flow;

    /// The limit is reached and at least one more row exists. `GoOn` means one page more, see `RunLimits::page`.
    ///
    /// The connector waits at most `left`, the time the server lets it. Then it drops this future and ends the read.
    async fn limit_reached(&mut self, left: Duration) -> Flow;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Flow {
    GoOn,
    Stop,
}

/// One column of a result, as the server describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnMeta {
    /// Hidden in logs, because the statement can choose it.
    pub name: Hidden<String>,
    /// The server's own name for the type, such as `numeric(14,0)`.
    pub type_name: String,
    pub kind: ColumnKind,
}

/// How to show, align and compare the values. The app does not know the types of a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColumnKind {
    Boolean,
    /// Often an id, so its digits are never grouped.
    Integer,
    /// Any other number, with the digits the server sent.
    Number,
    Date,
    /// Without a time zone. Shown as stored.
    Timestamp,
    /// A moment. Shown in the time zone of the app.
    TimestampTz,
    Json,
    Binary,
    Text,
    /// Everything else, as the server's text.
    Other,
}

/// Some rows of a result. `Debug` shows how many, never a value.
///
/// The columns are those of [`RowSink::columns`], in that order. A column is either native (integers, booleans, dates,
/// timestamps) or the server's exact text, and **this can change from batch to batch**: a single `infinity` makes one
/// batch of dates a batch of text. So ask each batch for its types.
#[derive(Clone, PartialEq)]
pub struct RowBatch(RecordBatch);

impl RowBatch {
    pub fn rows(&self) -> usize {
        self.0.num_rows()
    }

    pub fn records(&self) -> &RecordBatch {
        &self.0
    }

    pub fn into_records(self) -> RecordBatch {
        self.0
    }
}

impl From<RecordBatch> for RowBatch {
    fn from(records: RecordBatch) -> Self {
        Self(records)
    }
}

impl fmt::Debug for RowBatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RowBatch")
            .field("rows", &self.0.num_rows())
            .field("columns", &self.0.num_columns())
            .finish()
    }
}
