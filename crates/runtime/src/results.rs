//! The rows of each run, from the connector straight to whoever shows them.
//!
//! One [`Writer`] per run adds to them. Everybody else reads what is there, without a lock and without a copy. All
//! results share one cap, and [`store`] decides who has to go.

mod grown;
mod memory;
mod store;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::fmt;
use std::mem;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize};
use std::sync::{Arc, OnceLock, Weak};

use arrow::array::{Array, ArrayRef, AsArray};
use arrow::datatypes::{
    DataType, Date32Type, Int8Type, Int16Type, Int32Type, Int64Type, TimeUnit,
    TimestampMicrosecondType, UInt8Type, UInt16Type, UInt32Type,
};
use tandem_connector_api::{ColumnMeta, RowBatch};
use tandem_core::RunId;

use crate::guard::Broke;
use grown::Grown;
use memory::Garbage;

pub use memory::MEMORY_CAP;
pub(crate) use memory::{Memory, sweep};
pub(crate) use store::{Parcel, Store, Writer, report};

/// The results as the human sees them, with every value in full. Only the interface has one: what an agent may see
/// takes another way.
///
/// All of them together stay under [`MEMORY_CAP`]. When it is reached, the result that was viewed least recently goes,
/// and [`Event::RunChanged`](tandem_core::Event::RunChanged) says so. No method waits for anything.
pub struct HumanResults {
    /// Weak, so that the runtime alone decides how long rows stay in memory.
    by_run: HashMap<RunId, Weak<Rows>>,
    memory: Arc<Memory>,
}

/// Empty, and not connected to any runtime.
impl Default for HumanResults {
    fn default() -> Self {
        Self::new(Memory::new(MEMORY_CAP).0)
    }
}

impl HumanResults {
    pub(crate) fn new(memory: Arc<Memory>) -> Self {
        Self {
            by_run: HashMap::new(),
            memory,
        }
    }

    /// The rows that have arrived by now. `None` while the server has not described the columns yet, and once the rows
    /// are gone from memory.
    ///
    /// Ask again at every [`Event::RunChanged`](tandem_core::Event::RunChanged): the answer does not grow by itself.
    /// Whoever keeps one keeps its rows in memory too. So let go of it when the next answer is `None`, or runs that
    /// need the room stop early.
    pub fn rows(&self, run: RunId) -> Option<ResultRows> {
        let rows = self.look_at(run)?;
        ResultRows::of(rows)
    }

    /// Says that this result is on the screen now. Call it whenever a view of it is painted, and never for a hidden
    /// one: the last result that was named here is not evicted, whatever other runs need.
    pub fn viewed(&self, run: RunId) {
        self.memory.show(run);
        let _ = self.look_at(run);
    }

    /// The bytes that all results take at this moment, with what was evicted and is still held by somebody.
    pub fn memory(&self) -> usize {
        self.memory.used()
    }

    fn look_at(&self, run: RunId) -> Option<Arc<Rows>> {
        let rows = self.by_run.get(&run)?.upgrade()?;
        rows.last_look.store(self.memory.look(), Relaxed);
        (!rows.is_leaving()).then_some(rows)
    }

    /// Makes room for the rows of a run that starts.
    pub(crate) fn expect(&mut self, run: RunId) -> Arc<Rows> {
        // Evicted ones are not forgotten otherwise, because nobody asks for that.
        self.by_run.retain(|_, rows| rows.strong_count() > 0);
        let rows = Arc::new(Rows::new(run, self.memory.clone()));
        self.by_run.insert(run, Arc::downgrade(&rows));
        rows
    }

    pub(crate) fn forget(&mut self, run: RunId) {
        self.by_run.remove(&run);
    }

    pub(crate) fn keep_within(&self, bytes: usize) {
        self.memory.cap.store(bytes, Relaxed);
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
        let rows = last.map_or(0, |batch| batch.end);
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
        let values = batch.columns.get(column)?;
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
pub(crate) struct Rows {
    run: RunId,
    columns: OnceLock<Vec<ColumnMeta>>,
    batches: Grown<Batch>,

    memory: Arc<Memory>,
    bytes: AtomicUsize,
    /// Nobody is meant to see the rows any more. They are here only because somebody still holds them.
    leaving: AtomicBool,
    last_look: AtomicU64,
}

impl Rows {
    /// Counts as viewed now: a result that the human has not seen yet is not the first to go.
    pub fn new(run: RunId, memory: Arc<Memory>) -> Self {
        Self {
            run,
            columns: OnceLock::new(),
            batches: Grown::default(),
            bytes: AtomicUsize::new(0),
            leaving: AtomicBool::new(false),
            last_look: AtomicU64::new(memory.look()),
            memory,
        }
    }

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

    fn bytes(&self) -> usize {
        self.bytes.load(Relaxed)
    }

    fn last_look(&self) -> u64 {
        self.last_look.load(Relaxed)
    }

    fn is_leaving(&self) -> bool {
        self.leaving.load(Relaxed)
    }

    /// This and [`Self::leave`] are for the [`Store`] alone, which does one after the other.
    fn take(&self, bytes: usize) {
        self.memory.take(bytes);
        self.bytes.fetch_add(bytes, Relaxed);
        if self.is_leaving() {
            self.memory.leave(bytes);
        }
    }

    fn leave(&self) {
        if !self.leaving.swap(true, Relaxed) {
            self.memory.leave(self.bytes());
        }
    }
}

impl Drop for Rows {
    fn drop(&mut self) {
        self.memory.throw_away(Garbage {
            batches: mem::take(&mut self.batches),
            bytes: self.bytes(),
            leaving: self.is_leaving(),
            memory: self.memory.clone(),
        });
    }
}

pub(crate) struct Batch {
    /// The numbers of its first row in the result, and of the first one behind it.
    start: usize,
    end: usize,
    columns: Box<[ArrayRef]>,
}
