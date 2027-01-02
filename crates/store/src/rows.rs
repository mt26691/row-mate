//! Writes one row, and of that only what has changed.
//!
//! What changed follows from what this version understands. So an entry that only a newer version can read stays as it
//! is, unless the human changed that very thing here.

use rusqlite::types::Value;
use rusqlite::{Connection, Error, params_from_iter};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// The name of each column beside `id`, and what stands in it. Always all of a table, in the same order.
pub type Columns = Vec<(&'static str, Value)>;

/// Without `before`, the row is new, or nobody knows what is in it. It never replaces a row: SQLite would delete the old
/// one first, and everything that belongs to it.
///
/// It is an error if `before` names a row that is not there. Otherwise a tab could be gone without a word.
pub fn save(
    data: &Connection,
    table: &str,
    id: i64,
    now: Columns,
    before: Option<Columns>,
) -> rusqlite::Result<()> {
    let Some(before) = before else {
        return insert(data, table, id, now);
    };
    let (names, values): (Vec<_>, Vec<_>) = now
        .into_iter()
        .zip(before)
        .filter(|(now, before)| now != before)
        .map(|(now, _)| now)
        .unzip();
    if names.is_empty() {
        return Ok(());
    }
    let set = format!(
        "UPDATE {table} SET {} = ? WHERE id = ?",
        names.join(" = ?, ")
    );
    let values = values.into_iter().chain([id.into()]);
    match data
        .prepare_cached(&set)?
        .execute(params_from_iter(values))?
    {
        1 => Ok(()),
        rows => Err(Error::StatementChangedRows(rows)),
    }
}

fn insert(data: &Connection, table: &str, id: i64, row: Columns) -> rusqlite::Result<()> {
    let (names, values): (Vec<_>, Vec<_>) = row.into_iter().unzip();
    let set: Vec<_> = names
        .iter()
        .map(|name| format!("{name} = excluded.{name}"))
        .collect();
    let add = format!(
        "INSERT INTO {table} ({}, id) VALUES (?{}) ON CONFLICT (id) DO UPDATE SET {}",
        names.join(", "),
        ", ?".repeat(names.len()),
        set.join(", ")
    );
    let values = values.into_iter().chain([id.into()]);
    data.prepare_cached(&add)?
        .execute(params_from_iter(values))
        .map(drop)
}

/// The name that `serde` gives a variant without fields.
pub fn word(value: &impl Serialize) -> serde_json::Result<String> {
    serde_json::from_value(serde_json::to_value(value)?)
}

/// `None` if this version does not know the word.
pub fn from_word<T: DeserializeOwned>(word: String) -> Option<T> {
    serde_json::from_value(word.into()).ok()
}

/// So that a value which cannot be written ends the whole transaction.
pub fn not_json(error: serde_json::Error) -> Error {
    Error::ToSqlConversionFailure(error.into())
}
