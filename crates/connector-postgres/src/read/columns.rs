//! How the columns of a result are called, and what is in them.

use std::fmt::Write;

use tandem_connector_api::{ColumnKind, ColumnMeta};
use tokio_postgres::Column;

use super::values::Native;

/// What the server says about a column when it prepares a statement.
pub(super) struct Described {
    name: String,
    /// The number of its type. A domain counts as what it is made of.
    of: u32,
    modifier: i32,
    /// The column of a table or a view that it comes from, or zeros.
    relation: u32,
    number: i16,
}

impl Described {
    pub fn native(&self) -> Option<Native> {
        Native::of(self.of)
    }
}

/// `types` are the real ones, because the driver has been told `text`, see [`Heard`](crate::connect::Heard).
pub(super) fn described(columns: &[Column], types: &[u32]) -> Vec<Described> {
    let columns = columns.iter().zip(types);
    columns
        .map(|(column, of)| Described {
            name: column.name().to_owned(),
            of: *of,
            modifier: column.type_modifier(),
            relation: column.table_oid().unwrap_or(0),
            number: column.column_id().unwrap_or(0),
        })
        .collect()
}

/// A question for the names of the types, as the server writes them. `None` without a column.
///
/// A column of a table can have a domain, and its name is what the human knows. For an expression the server does not
/// tell.
pub(super) fn ask_for_names(columns: &[Described]) -> Option<String> {
    if columns.is_empty() {
        return None;
    }
    let mut list = String::new();
    for (at, column) in columns.iter().enumerate() {
        let Described {
            of,
            modifier,
            relation,
            number,
            ..
        } = column;
        let comma = if at == 0 { "" } else { ", " };
        let _ = write!(
            list,
            "{comma}({at}, {of}::pg_catalog.oid, {modifier}, {relation}::pg_catalog.oid, {number})"
        );
    }
    Some(format!(
        "SELECT CASE WHEN d.oid IS NULL
                     THEN pg_catalog.format_type(c.type, c.modifier)
                     ELSE pg_catalog.format_type(a.atttypid, a.atttypmod)
                END
         FROM (VALUES {list}) AS c (at, type, modifier, relation, number)
         LEFT JOIN pg_catalog.pg_attribute AS a
                ON a.attrelid OPERATOR(pg_catalog.=) c.relation AND a.attnum OPERATOR(pg_catalog.=) c.number
         LEFT JOIN pg_catalog.pg_type AS d
                ON d.oid OPERATOR(pg_catalog.=) a.atttypid AND d.typtype OPERATOR(pg_catalog.=) 'd'::pg_catalog.\"char\"
         ORDER BY c.at USING OPERATOR(pg_catalog.<)"
    ))
}

pub(super) fn named(columns: Vec<Described>, names: Vec<Option<String>>) -> Vec<ColumnMeta> {
    let columns = columns.into_iter().zip(names);
    columns
        .map(|(column, type_name)| ColumnMeta {
            name: column.name.into(),
            type_name: type_name.unwrap_or_default(),
            kind: kind(column.of),
        })
        .collect()
}

/// The only column of `COPY … TO STDOUT`.
pub(super) fn of_lines() -> ColumnMeta {
    ColumnMeta {
        name: "COPY".into(),
        type_name: "text".into(),
        kind: ColumnKind::Text,
    }
}

/// By the numbers that PostgreSQL gives its own types. They never change.
fn kind(of: u32) -> ColumnKind {
    match of {
        16 => ColumnKind::Boolean,
        // int8, int2, int4, oid
        20 | 21 | 23 | 26 => ColumnKind::Integer,
        // float4, float8, numeric
        700 | 701 | 1700 => ColumnKind::Number,
        1082 => ColumnKind::Date,
        1114 => ColumnKind::Timestamp,
        1184 => ColumnKind::TimestampTz,
        // json, jsonb
        114 | 3802 => ColumnKind::Json,
        17 => ColumnKind::Binary,
        // "char", name, text, bpchar, varchar
        18 | 19 | 25 | 1042 | 1043 => ColumnKind::Text,
        _ => ColumnKind::Other,
    }
}
