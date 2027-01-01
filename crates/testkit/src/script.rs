use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use arrow::array::{ArrayRef, Int64Array, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::record_batch::RecordBatch;
use tandem_connector_api::{
    ColumnKind, ColumnMeta, ConnectCause, ConnectError, DatabaseError, RunError,
};

use crate::Gate;

/// Starts a [`Script`]. Alone, it is a statement that succeeds without any column, such as `SET`.
pub fn script() -> Script {
    Script { steps: Vec::new() }
}

/// What the [`FakeConnector`](crate::FakeConnector) does with a statement or a connection, one step after the other.
///
/// ```
/// # use std::time::Duration;
/// # use tandem_testkit::{database_error, script};
/// // The first rows come at once, the rest after two seconds.
/// script().rows(500).wait(Duration::from_secs(2)).rows(500);
/// // Fails in the middle of its rows.
/// script().rows(3).fail(database_error("22012", "division by zero"));
/// ```
///
/// The columns arrive with the first step that has rows. `rows(0)` sends them alone.
#[derive(Clone)]
pub struct Script {
    pub(crate) steps: Vec<Step>,
}

#[derive(Clone)]
pub(crate) enum Step {
    Wait(Duration),
    Hold(Gate),
    Deaf,
    Hang,
    Table(Table),
    Fail(RunError),
    LoseConnection,
    Panic,
}

/// Rows that exist only while they are sent.
#[derive(Clone)]
pub(crate) struct Table {
    pub columns: Arc<[ColumnMeta]>,
    pub count: u64,
    make: Arc<dyn Fn(Range<u64>) -> RecordBatch + Send + Sync>,
}

impl Table {
    pub fn records(&self, rows: Range<u64>) -> RecordBatch {
        let asked = rows.end - rows.start;
        let records = (self.make)(rows);
        assert_eq!(
            (records.num_rows() as u64, records.num_columns()),
            (asked, self.columns.len()),
            "the script made another number of rows or columns than it was asked for"
        );
        records
    }
}

impl Script {
    /// Takes this long. Uses tokio's clock, so with `#[tokio::test(start_paused = true)]` no time passes.
    pub fn wait(self, time: Duration) -> Self {
        self.then(Step::Wait(time))
    }

    /// Takes until the test opens the gate.
    pub fn hold(self, gate: &Gate) -> Self {
        self.then(Step::Hold(gate.clone()))
    }

    /// From here on a cancel comes too late, and the run ends as if nobody had asked. Real servers do this all the time.
    /// Only a run that waits at its limit still ends there.
    ///
    /// ```
    /// # use std::time::Duration;
    /// # use tandem_testkit::script;
    /// // Needs three more seconds after a cancel, and succeeds.
    /// script().deaf().wait(Duration::from_secs(3)).rows(1);
    /// ```
    pub fn deaf(self) -> Self {
        self.then(Step::Deaf)
    }

    /// The server never answers again, not even to a cancel. Only dropping the run or the connection helps.
    pub fn hang(self) -> Self {
        self.then(Step::Hang)
    }

    /// Sends `count` rows with the columns `id` and `name`: 1 and `row 1`, 2 and `row 2`, and so on through the whole
    /// script. They are made while they are sent, so a million need no memory.
    pub fn rows(self, count: u64) -> Self {
        let before: u64 = self.tables().map(|table| table.count).sum();
        let columns = vec![
            column("id", "bigint", ColumnKind::Integer),
            column("name", "text", ColumnKind::Text),
        ];
        self.made(columns, count, move |rows| {
            let ids = before as i64 + rows.start as i64 + 1..before as i64 + rows.end as i64 + 1;
            let names = StringArray::from_iter_values(ids.clone().map(|id| format!("row {id}")));
            records(vec![
                Arc::new(Int64Array::from_iter_values(ids)),
                Arc::new(names),
            ])
        })
    }

    /// Sends these rows as text. `None` is NULL.
    ///
    /// ```
    /// # use tandem_testkit::script;
    /// script().text(["status", "note"], &[[Some("paid"), None], [Some(""), Some("NULL")]]);
    /// ```
    pub fn text<const N: usize>(self, names: [&str; N], rows: &[[Option<&str>; N]]) -> Self {
        let columns = names.map(|name| column(name, "text", ColumnKind::Text));
        let cells = |at| Arc::new(StringArray::from_iter(rows.iter().map(|row| row[at]))) as _;
        let all = records((0..N).map(cells).collect());
        self.made(columns.to_vec(), rows.len() as u64, move |rows| {
            all.slice(rows.start as usize, (rows.end - rows.start) as usize)
        })
    }

    /// Sends `count` rows of your own. `make` is asked for each batch when it is sent, and gets the rows by number,
    /// from 0.
    pub fn made(
        self,
        columns: Vec<ColumnMeta>,
        count: u64,
        make: impl Fn(Range<u64>) -> RecordBatch + Send + Sync + 'static,
    ) -> Self {
        if let Some(before) = self.tables().next() {
            assert_eq!(
                *before.columns, *columns,
                "one statement has one list of columns"
            );
        }
        self.then(Step::Table(Table {
            columns: columns.into(),
            count,
            make: Arc::new(make),
        }))
    }

    /// Ends with this error: a [`DatabaseError`] or another [`RunError`] for a statement, a [`ConnectError`] for a
    /// connection.
    pub fn fail(self, error: impl Into<RunError>) -> Self {
        self.then(Step::Fail(error.into()))
    }

    /// The network drops. The session is gone for good, and every later run in it says so.
    pub fn lose_connection(self) -> Self {
        self.then(Step::LoseConnection)
    }

    /// The connector itself has a fault.
    pub fn panic(self) -> Self {
        self.then(Step::Panic)
    }

    fn then(mut self, step: Step) -> Self {
        self.steps.push(step);
        self
    }

    fn tables(&self) -> impl Iterator<Item = &Table> {
        self.steps.iter().filter_map(|step| match step {
            Step::Table(table) => Some(table),
            _ => None,
        })
    }

    /// Panics if no session may do this, so that no test relies on something that cannot happen.
    pub(crate) fn for_statement(self) -> Self {
        for step in &self.steps {
            if let Step::Fail(error @ (RunError::Connect(_) | RunError::Broken)) = step {
                panic!(
                    "a session never returns {error:?}, see `Session::run`. Use `on_connect` or `panic()`"
                );
            }
        }
        self
    }

    pub(crate) fn for_connecting(self) -> Self {
        for step in &self.steps {
            let possible = match step {
                Step::Wait(_) | Step::Hold(_) | Step::Hang | Step::Panic => true,
                Step::Fail(error) => matches!(error, RunError::Connect(_)),
                Step::Deaf | Step::Table(_) | Step::LoseConnection => false,
            };
            assert!(
                possible,
                "connecting can wait, hang, panic, or fail with a `ConnectError`, and nothing else"
            );
        }
        self
    }
}

pub fn column(name: &str, type_name: &str, kind: ColumnKind) -> ColumnMeta {
    ColumnMeta {
        name: name.into(),
        type_name: type_name.into(),
        kind,
    }
}

/// Puts columns of equal length side by side, for [`Script::made`].
pub fn records(columns: Vec<ArrayRef>) -> RecordBatch {
    let fields: Vec<Field> = columns
        .iter()
        .map(|column| Field::new("", DataType::clone(column.data_type()), true))
        .collect();
    RecordBatch::try_new(Arc::new(Schema::new(fields)), columns)
        .expect("columns of equal length, and at least one")
}

pub fn connect_error(cause: ConnectCause) -> ConnectError {
    ConnectError {
        message: format!("the fake server says: {cause:?}"),
        code: None,
        cause,
    }
}

/// An error of a statement that had begun. For more, `DatabaseError { position: Some(7), ..database_error(…) }`.
pub fn database_error(code: &str, message: &str) -> DatabaseError {
    DatabaseError {
        code: code.into(),
        message: message.into(),
        detail: None,
        hint: None,
        position: None,
        schema: None,
        table: None,
        column: None,
        constraint: None,
        cause: None,
        ran: true,
    }
}
