use std::collections::VecDeque;
use std::time::Duration;

use arrow::record_batch::RecordBatch;
use arrow::util::display::{ArrayFormatter, FormatOptions};
use async_trait::async_trait;
use tandem_connector_api::{ColumnMeta, Flow, RowBatch, RowSink};

use crate::Gate;

/// A [`RowSink`] for the tests of a connector. It keeps what arrives, answers as told, and panics when the connector
/// breaks a rule of [`RowSink`].
///
/// ```
/// # use tandem_testkit::{AtLimit, Collector};
/// Collector::new();                                                  // reads everything
/// Collector::new().at_limit([AtLimit::GoOn, AtLimit::Stop]);         // "Load more" once
/// Collector::new().with_room_for(1_000);                             // then says that no more fit
/// ```
pub struct Collector {
    columns: Option<Vec<ColumnMeta>>,
    batches: Vec<RecordBatch>,
    rows: u64,
    answers: VecDeque<AtLimit>,
    asked: Vec<(u64, Duration)>,
    room: u64,
    stopped: bool,
}

/// What a [`Collector`] says when the limit is reached.
#[derive(Clone)]
pub enum AtLimit {
    GoOn,
    Stop,
    /// Nothing until the gate opens, and then to go on.
    Hold(Gate),
}

impl Collector {
    pub fn new() -> Self {
        Self {
            columns: None,
            batches: Vec::new(),
            rows: 0,
            answers: VecDeque::new(),
            asked: Vec::new(),
            room: u64::MAX,
            stopped: false,
        }
    }

    /// One answer each time the limit is reached. The last one stays.
    pub fn at_limit(mut self, answers: impl IntoIterator<Item = AtLimit>) -> Self {
        self.answers = answers.into_iter().collect();
        self
    }

    /// Takes batches until it holds this many rows, and says `Stop` with the one that fills it.
    pub fn with_room_for(mut self, rows: u64) -> Self {
        self.room = rows;
        self
    }

    /// `None` if they never arrived.
    pub fn columns(&self) -> Option<&[ColumnMeta]> {
        self.columns.as_deref()
    }

    pub fn batches(&self) -> &[RecordBatch] {
        &self.batches
    }

    /// How many rows arrived.
    pub fn rows(&self) -> u64 {
        self.rows
    }

    /// Each time the limit was reached: the rows until then, and how long the server lets us wait.
    pub fn asked(&self) -> &[(u64, Duration)] {
        &self.asked
    }

    /// Every cell of one column as text. `None` is NULL.
    pub fn column(&self, at: usize) -> Vec<Option<String>> {
        let options = FormatOptions::default();
        let mut cells = Vec::new();
        for batch in &self.batches {
            let column = batch.column(at);
            let text = ArrayFormatter::try_new(column, &options).expect("a type that has a text");
            cells.extend(
                (0..batch.num_rows())
                    .map(|row| column.is_valid(row).then(|| text.value(row).to_string())),
            );
        }
        cells
    }
}

impl Default for Collector {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl RowSink for Collector {
    fn columns(&mut self, columns: Vec<ColumnMeta>) {
        assert!(self.columns.is_none(), "the columns came twice");
        self.columns = Some(columns);
    }

    async fn rows(&mut self, batch: RowBatch) -> Flow {
        let records = batch.into_records();
        let columns = self.columns.as_ref().expect("rows came before the columns");
        assert!(!self.stopped, "rows came after `Stop`");
        assert_eq!(
            records.num_columns(),
            columns.len(),
            "a batch has other columns than were announced"
        );
        self.rows += records.num_rows() as u64;
        self.batches.push(records);
        self.stopped = self.rows >= self.room;
        if self.stopped { Flow::Stop } else { Flow::GoOn }
    }

    async fn limit_reached(&mut self, left: Duration) -> Flow {
        assert!(!self.stopped, "the limit was reached after `Stop`");
        self.asked.push((self.rows, left));
        let answer = match self.answers.len() {
            0 => AtLimit::GoOn,
            1 => self.answers[0].clone(),
            _ => self.answers.pop_front().unwrap_or(AtLimit::GoOn),
        };
        match answer {
            AtLimit::GoOn => Flow::GoOn,
            AtLimit::Hold(gate) => {
                gate.pass().await;
                Flow::GoOn
            }
            AtLimit::Stop => {
                self.stopped = true;
                Flow::Stop
            }
        }
    }
}
