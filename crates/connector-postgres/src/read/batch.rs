//! Rows on their way from the driver to the sink.
//!
//! Every column is the server's text for now. T115 makes the types native whose exact text can be built again, here
//! and nowhere else: what comes in is a row of texts, and what goes out is a [`RowBatch`].

use std::sync::Arc;

use arrow::array::{ArrayRef, RecordBatch, RecordBatchOptions, StringBuilder};
use arrow::datatypes::{DataType, Field, Schema};
use tandem_connector_api::RowBatch;

use super::answer::Row;
use super::errors::Fault;

/// Large enough that handing one over costs next to nothing for each row, and small enough that the human sees rows
/// move, and that the cap of the memory, which counts whole batches, is exceeded by little.
const MOST_ROWS: u64 = 8_192;
const MOST_BYTES: usize = 1 << 20;

/// What a cell takes even if it is empty: where its text ends.
const CELL: usize = size_of::<i32>();

pub(super) struct Batch {
    schema: Arc<Schema>,
    columns: Vec<StringBuilder>,
    rows: u64,
    bytes: usize,
}

impl Batch {
    pub fn new(columns: usize) -> Self {
        // By number, because a name can be anything and there twice.
        let fields = (0..columns).map(|at| Field::new(at.to_string(), DataType::Utf8, true));
        Self {
            schema: Arc::new(Schema::new(fields.collect::<Vec<_>>())),
            columns: (0..columns)
                .map(|_| StringBuilder::with_capacity(0, 0))
                .collect(),
            rows: 0,
            bytes: 0,
        }
    }

    pub fn rows(&self) -> u64 {
        self.rows
    }

    pub fn is_full(&self) -> bool {
        self.rows >= MOST_ROWS || self.bytes >= MOST_BYTES
    }

    /// Fails if the row does not have the columns that were announced, or is no text at all.
    pub fn push(&mut self, row: &Row) -> Result<(), Fault> {
        match row {
            Row::Values(row) if row.len() == self.columns.len() => {
                for (at, column) in self.columns.iter_mut().enumerate() {
                    let value = row.try_get(at)?;
                    column.append_option(value);
                    self.bytes += CELL + value.map_or(0, str::len);
                }
            }
            Row::Line(line) if self.columns.len() == 1 => {
                self.columns[0].append_value(line);
                self.bytes += CELL + line.len();
            }
            _ => return Err(Fault::Lost),
        }
        self.rows += 1;
        Ok(())
    }

    /// Hands over what was collected, and is empty afterwards. `None` if nothing was.
    pub fn take(&mut self) -> Result<Option<RowBatch>, Fault> {
        if self.rows == 0 {
            return Ok(None);
        }
        let columns = self.columns.iter_mut();
        let columns = columns.map(|column| Arc::new(column.finish()) as ArrayRef);
        // A row can have no column at all, so the number of rows is said aloud.
        let options = RecordBatchOptions::new().with_row_count(usize::try_from(self.rows).ok());
        let records =
            RecordBatch::try_new_with_options(self.schema.clone(), columns.collect(), &options);
        (self.rows, self.bytes) = (0, 0);
        // Cannot happen: all columns have as many values.
        records
            .map(|records| Some(records.into()))
            .map_err(|_| Fault::Lost)
    }
}
