//! The rows of each run, from the connector straight to whoever shows them.
//!
//! One [`Writer`] per run adds to them. Everybody else reads what is there, without a lock and without a copy.

mod grown;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, OnceLock, Weak};

use arrow::array::{Array, AsArray, RecordBatch};
use arrow::datatypes::{
    DataType, Date32Type, Int8Type, Int16Type, Int32Type, Int64Type, TimeUnit,
    TimestampMicrosecondType, UInt8Type, UInt16Type, UInt32Type,
};
use tandem_connector_api::{ColumnMeta, Flow, RowBatch};
use tandem_core::RunId;

use crate::guard::Broke;
use grown::Grown;

/// The results as the human sees them, with every value in full. Only the interface has one: what an agent may see
/// takes another way.
#[derive(Default)]
pub struct HumanResults {
    /// Weak, so that the runtime alone decides how long rows stay in memory.
    by_run: HashMap<RunId, Weak<Rows>>,
}

impl HumanResults {
    /// The rows that have arrived by now. `None` while the server has not described the columns yet, and once the rows
    /// are gone from memory.
    ///
    /// Ask again at every [`Event::RunChanged`](tandem_core::Event::RunChanged): the answer does not grow by itself.
    /// Whoever keeps one keeps its rows in memory too.
    pub fn rows(&self, run: RunId) -> Option<ResultRows> {
        ResultRows::of(self.by_run.get(&run)?.upgrade()?)
    }

    /// Makes room for the rows of a run that starts.
    pub(crate) fn expect(&mut self, run: RunId) -> Arc<Rows> {
        let rows = Arc::default();
        self.by_run.insert(run, Arc::downgrade(&rows));
        rows
    }

    pub(crate) fn forget(&mut self, run: RunId) {
        self.by_run.remove(&run);
    }
}

/// What had arrived of one result at one moment. It never changes, and a clone costs next to nothing.
#[derive(Clone)]
pub struct ResultRows {
    all: Arc<Rows>,
    batches: usize,
    rows: usize,
}

impl ResultRows {
    fn of(all: Arc<Rows>) -> Option<Self> {
        all.columns.get()?;
        let batches = all.batches.len();
        let last = batches.checked_sub(1).and_then(|at| all.batches.get(at));
        let rows = last.map_or(0, Batch::end);
        Some(Self { all, batches, rows })
    }

    /// Empty for a statement that returns nothing, such as `SET`.
    pub fn columns(&self) -> &[ColumnMeta] {
        self.all.columns.get().map_or(&[], |columns| columns)
    }

    pub fn len(&self) -> usize {
        self.rows
    }

    pub fn is_empty(&self) -> bool {
        self.rows == 0
    }

    /// Both count from 0. `None` outside of the result.
    pub fn cell(&self, row: usize, column: usize) -> Option<Cell<'_>> {
        let batch = self.batch_with(row)?;
        let values = batch.records.columns().get(column)?;
        cell(values, row - batch.start)
    }

    fn batch_with(&self, row: usize) -> Option<&Batch> {
        if row >= self.rows {
            return None;
        }
        let (mut from, mut to) = (0, self.batches);
        while to - from > 1 {
            let middle = from + (to - from) / 2;
            if self.all.batches.get(middle)?.start <= row {
                from = middle;
            } else {
                to = middle;
            }
        }
        self.all.batches.get(from)
    }
}

impl fmt::Debug for ResultRows {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResultRows")
            .field("rows", &self.rows)
            .field("columns", &self.columns().len())
            .finish()
    }
}

/// One value, exactly as the server sent it.
///
/// Which variant a column has can change from row to row, and not only because of NULL: dates are [`Self::Date`] except
/// for `infinity`, which is [`Self::Text`]. What the column is as a whole says [`ColumnMeta::kind`].
#[derive(Clone, Copy, PartialEq)]
pub enum Cell<'a> {
    Null,
    Boolean(bool),
    Integer(i64),
    /// Days since 1970-01-01.
    Date(i32),
    /// Microseconds since 1970-01-01 00:00, in UTC for a [`TimestampTz`](crate::ColumnKind::TimestampTz) and without
    /// any time zone for a [`Timestamp`](crate::ColumnKind::Timestamp).
    Timestamp(i64),
    /// The server's own text.
    Text(&'a str),
}

/// Says what it is, and no value.
impl fmt::Debug for Cell<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Null => "Null",
            Self::Boolean(_) => "Boolean([hidden])",
            Self::Integer(_) => "Integer([hidden])",
            Self::Date(_) => "Date([hidden])",
            Self::Timestamp(_) => "Timestamp([hidden])",
            Self::Text(_) => "Text([hidden])",
        })
    }
}

fn cell(values: &dyn Array, row: usize) -> Option<Cell<'_>> {
    if values.is_null(row) {
        return Some(Cell::Null);
    }
    Some(match values.data_type() {
        DataType::Boolean => Cell::Boolean(values.as_boolean().value(row)),
        DataType::Int8 => Cell::Integer(values.as_primitive::<Int8Type>().value(row).into()),
        DataType::Int16 => Cell::Integer(values.as_primitive::<Int16Type>().value(row).into()),
        DataType::Int32 => Cell::Integer(values.as_primitive::<Int32Type>().value(row).into()),
        DataType::Int64 => Cell::Integer(values.as_primitive::<Int64Type>().value(row)),
        DataType::UInt8 => Cell::Integer(values.as_primitive::<UInt8Type>().value(row).into()),
        DataType::UInt16 => Cell::Integer(values.as_primitive::<UInt16Type>().value(row).into()),
        DataType::UInt32 => Cell::Integer(values.as_primitive::<UInt32Type>().value(row).into()),
        DataType::Date32 => Cell::Date(values.as_primitive::<Date32Type>().value(row)),
        DataType::Timestamp(TimeUnit::Microsecond, _) => {
            Cell::Timestamp(values.as_primitive::<TimestampMicrosecondType>().value(row))
        }
        DataType::Utf8 => Cell::Text(values.as_string::<i32>().value(row)),
        DataType::LargeUtf8 => Cell::Text(values.as_string::<i64>().value(row)),
        DataType::Utf8View => Cell::Text(values.as_string_view().value(row)),
        _ => return None,
    })
}

/// Whether [`cell`] can show every value of this type. The interface must never meet another one.
fn is_shown(values: &DataType) -> bool {
    matches!(
        values,
        DataType::Boolean
            | DataType::Int8
            | DataType::Int16
            | DataType::Int32
            | DataType::Int64
            | DataType::UInt8
            | DataType::UInt16
            | DataType::UInt32
            | DataType::Date32
            | DataType::Timestamp(TimeUnit::Microsecond, _)
            | DataType::Utf8
            | DataType::LargeUtf8
            | DataType::Utf8View
    )
}

/// All rows of one run, and its columns.
#[derive(Default)]
pub(crate) struct Rows {
    columns: OnceLock<Vec<ColumnMeta>>,
    batches: Grown<Batch>,
}

impl Rows {
    /// Fails if they came before.
    pub fn describe(&self, columns: Vec<ColumnMeta>) -> Result<(), Broke> {
        self.columns.set(columns).map_err(|_| Broke)
    }

    /// Whether the batch has the columns that were described, in types that [`cell`] can show.
    pub fn accept(&self, batch: &RowBatch) -> bool {
        let values = batch.records().columns();
        self.columns.get().is_some_and(|columns| {
            columns.len() == values.len()
                && values.iter().all(|values| is_shown(values.data_type()))
        })
    }
}

struct Batch {
    /// The number of its first row in the result.
    start: usize,
    records: RecordBatch,
}

impl Batch {
    fn end(&self) -> usize {
        self.start + self.records.num_rows()
    }
}

/// The only one who adds rows to a result.
pub(crate) struct Writer {
    rows: Arc<Rows>,
    count: usize,
}

impl Writer {
    pub fn new(rows: Arc<Rows>) -> Self {
        Self { rows, count: 0 }
    }

    /// Takes a batch that was accepted. `Stop` means that no more fit. T116 decides when that is; until then there is
    /// no limit.
    pub fn append(&mut self, batch: RowBatch) -> Flow {
        let records = batch.into_records();
        if records.num_rows() > 0 {
            let start = self.count;
            self.count += records.num_rows();
            self.rows.batches.push(Batch { start, records });
        }
        Flow::GoOn
    }

    pub fn count(&self) -> u64 {
        self.count as u64
    }
}
