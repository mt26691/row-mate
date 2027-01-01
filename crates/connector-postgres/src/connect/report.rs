//! What a session can see, for the test of a source.

use tandem_connector_api::{ConnectError, Hidden};
use tokio_postgres::{Client, SimpleQueryMessage};

use super::login::said;
use super::{one_line, other};

pub(crate) struct Report {
    /// Product and version.
    pub server: String,
    pub role: Hidden<String>,
    pub readable_tables: u64,
    pub writable_tables: u64,
}

/// Counts what can stand behind `FROM` by its own name: tables, views, materialized views and foreign tables, in all
/// schemas but those of the system. A partitioned table counts once, with the rights on any of its partitions.
///
/// One right on one column is enough, and it is about rights alone: a view may still not accept a write. A server that
/// follows another one takes no writes at all.
///
/// Every function, type and operator names its schema. Otherwise a schema of the source could bring its own `count` or
/// `=`, and we would run it with the rights of the human.
///
/// `has_any_column_privilege` looks up every column of every table. So it is only asked where a column has rights of
/// its own, which is rare. With 50,000 tables that is the difference between 1.7 s and 0.4 s.
const LOOK_AROUND: &str = r#"
SELECT pg_catalog.version(),
       current_user,
       pg_catalog.count(DISTINCT t.id) FILTER (WHERE t.readable),
       pg_catalog.count(DISTINCT t.id) FILTER (WHERE t.writable AND NOT pg_catalog.pg_is_in_recovery())
FROM (
    SELECT CASE WHEN c.relispartition
                THEN pg_catalog.pg_partition_root(c.oid)::pg_catalog.oid
                ELSE c.oid
           END AS id,
           pg_catalog.has_table_privilege(c.oid, 'SELECT')
               OR (o.has_own AND pg_catalog.has_any_column_privilege(c.oid, 'SELECT')) AS readable,
           c.relkind OPERATOR(pg_catalog.<>) 'm'::pg_catalog."char"
               AND (pg_catalog.has_table_privilege(c.oid, 'INSERT, UPDATE, DELETE, TRUNCATE')
                    OR (o.has_own AND pg_catalog.has_any_column_privilege(c.oid, 'INSERT, UPDATE'))) AS writable
    FROM pg_catalog.pg_class AS c
    JOIN pg_catalog.pg_namespace AS n ON n.oid OPERATOR(pg_catalog.=) c.relnamespace
    CROSS JOIN LATERAL (
        SELECT c.oid OPERATOR(pg_catalog.=) ANY (
            SELECT a.attrelid FROM pg_catalog.pg_attribute AS a WHERE a.attacl IS NOT NULL
        ) AS has_own
    ) AS o
    WHERE c.relkind OPERATOR(pg_catalog.=) ANY ('{r,p,v,m,f}'::pg_catalog."char"[])
      AND n.nspname OPERATOR(pg_catalog.!~) '^pg_'::pg_catalog.text
      AND n.nspname OPERATOR(pg_catalog.<>) 'information_schema'::pg_catalog.name
      AND pg_catalog.has_schema_privilege(n.oid, 'USAGE')
) AS t
"#;

pub(crate) async fn look_around(client: &Client) -> Result<Report, ConnectError> {
    let answer =
        client
            .simple_query(LOOK_AROUND)
            .await
            .map_err(|error| match error.as_db_error() {
                Some(said_by) => ConnectError {
                    code: Some(one_line(said_by.code().code())),
                    ..unanswered(&said(said_by))
                },
                None => unanswered(&format!("{error}.")),
            })?;
    answer
        .iter()
        .find_map(|message| match message {
            SimpleQueryMessage::Row(row) => Some(row),
            _ => None,
        })
        .and_then(|row| {
            Some(Report {
                server: product(row.get(0)?),
                role: row.get(1)?.into(),
                readable_tables: row.get(2)?.parse().ok()?,
                writable_tables: row.get(3)?.parse().ok()?,
            })
        })
        .ok_or_else(|| unanswered("The answer is not one of PostgreSQL."))
}

fn unanswered(why: &str) -> ConnectError {
    other(format!(
        "The login worked, but the server did not say what is there. {why}"
    ))
}

/// `PostgreSQL 16.4 (Debian 16.4-1) on x86_64-pc-linux-gnu, compiled by …` is too much for a human.
fn product(version: &str) -> String {
    let end = [" (", " on ", ", "]
        .iter()
        .filter_map(|mark| version.find(mark))
        .min()
        .unwrap_or(version.len());
    one_line(&version[..end])
}

#[cfg(test)]
mod tests {
    use super::product;

    #[test]
    fn the_version_ends_where_it_gets_technical() {
        for (said, shown) in [
            (
                "PostgreSQL 16.4 (Debian 16.4-1.pgdg120+1) on x86_64-pc-linux-gnu, compiled by gcc, 64-bit",
                "PostgreSQL 16.4",
            ),
            (
                "PostgreSQL 15.20 on x86_64-pc-linux-gnu, 64-bit",
                "PostgreSQL 15.20",
            ),
            ("PostgreSQL 19beta1", "PostgreSQL 19beta1"),
            ("Something\nelse", "Somethingelse"),
            ("", ""),
        ] {
            assert_eq!(product(said), shown);
        }
    }
}
