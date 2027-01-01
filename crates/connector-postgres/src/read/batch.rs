//! Rows on their way from the driver to the sink.
//!
//! What comes in is a row of texts, and what goes out is a [`RowBatch`]. The texts are kept until then, and a whole
//! column becomes native at once or not at all. So an odd value in the middle costs one look at the texts before it, and
//! nothing has to be built back.

use std::sync::Arc;

use arrow::array::{Array, ArrayRef, RecordBatch, RecordBatchOptions, StringBuilder};
use arrow::datatypes::{Field, Schema};
use tandem_connector_api::RowBatch;

use super::answer::Row;
use super::errors::Fault;
use super::values::Native;

/// Large enough that handing one over costs next to nothing for each row, and small enough that the human sees rows
/// move, and that the cap of the memory, which counts whole batches, is exceeded by little.
const MOST_ROWS: u64 = 8_192;
const MOST_BYTES: usize = 1 << 20;

/// What a cell takes even if it is empty: where its text ends.
const CELL: usize = size_of::<i32>();

pub(super) struct Batch {
    columns: Vec<Column>,
    rows: u64,
    bytes: usize,
}

struct Column {
    texts: StringBuilder,
    /// What they can become. `None` if they always stay texts.
    native: Option<Native>,
}

impl Batch {
    /// Says for each column what its values can become.
    pub fn new(columns: impl IntoIterator<Item = Option<Native>>) -> Self {
        let columns = columns.into_iter().map(|native| Column {
            texts: StringBuilder::with_capacity(0, 0),
            native,
        });
        Self {
            columns: columns.collect(),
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

    /// Fails if the row does not have the columns that were announced, or is no text at all. The rows before it stay.
    pub fn push(&mut self, row: &Row) -> Result<(), Fault> {
        match row {
            Row::Values(row) if row.len() == self.columns.len() => {
                for (at, column) in self.columns.iter_mut().enumerate() {
                    let value = row.try_get(at)?;
                    column.texts.append_option(value);
                    self.bytes += CELL + value.map_or(0, str::len);
                }
            }
            Row::Line(line) if self.columns.len() == 1 => {
                self.columns[0].texts.append_value(line);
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
        let rows = usize::try_from(self.rows).map_err(|_| Fault::Lost)?;
        let columns = self.columns.iter_mut();
        let columns: Vec<_> = columns.map(|column| column.take(rows)).collect();
        // By number, because a name can be anything and there twice.
        let fields = columns.iter().enumerate();
        let fields =
            fields.map(|(at, values)| Field::new(at.to_string(), values.data_type().clone(), true));
        let schema = Arc::new(Schema::new(fields.collect::<Vec<_>>()));
        // A row can have no column at all, so the number of rows is said aloud.
        let options = RecordBatchOptions::new().with_row_count(Some(rows));
        let records = RecordBatch::try_new_with_options(schema, columns, &options);
        (self.rows, self.bytes) = (0, 0);
        // Cannot happen: all columns have as many values.
        records
            .map(|records| Some(records.into()))
            .map_err(|_| Fault::Lost)
    }
}

impl Column {
    fn take(&mut self, rows: usize) -> ArrayRef {
        let mut texts = self.texts.finish();
        // Of a row that failed, the first values can be here.
        if texts.len() > rows {
            texts = texts.slice(0, rows);
        }
        let mut values = match self.native {
            Some(native) => native.read(texts),
            None => Arc::new(texts),
        };
        // Results are counted by what they reserve, and a text grows by doubling.
        values.shrink_to_fit();
        values
    }
}
