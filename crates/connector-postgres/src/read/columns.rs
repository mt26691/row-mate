//! How the columns of a result are called, and what is in them.

use std::fmt::Write;

use tandem_connector_api::{ColumnKind, ColumnMeta};
use tokio_postgres::Column;

/// A question for the names of the types, as the server writes them. `None` without a column.
///
/// The server describes a domain as the type behind it, so for a column of a table or a view its own type is looked up.
/// For an expression it does not tell.
pub(super) fn ask_for_names(columns: &[Column], types: &[u32]) -> Option<String> {
    if columns.is_empty() {
        return None;
    }
    let mut list = String::new();
    for (at, (column, of)) in columns.iter().zip(types).enumerate() {
        let _ = write!(
            list,
            "{}({at}, {of}::pg_catalog.oid, {}, {}::pg_catalog.oid, {})",
            if at == 0 { "" } else { ", " },
            column.type_modifier(),
            column.table_oid().unwrap_or(0),
            column.column_id().unwrap_or(0),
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

pub(super) fn describe(
    columns: &[Column],
    types: &[u32],
    names: &[Option<String>],
) -> Vec<ColumnMeta> {
    let described = columns.iter().zip(types).zip(names);
    described
        .map(|((column, of), name)| ColumnMeta {
            name: column.name().into(),
            type_name: name.clone().unwrap_or_default(),
            kind: kind(*of),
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
