//! What passes between a connector and the app shows no password, host, statement or cell in `Debug` or `Display`.
#![cfg(test)]

use std::sync::Arc;
use std::time::Duration;

use arrow::array::{ArrayRef, RecordBatch, StringArray};
use tandem_connector_api::*;

const MARKER: &str = "zq-marker";

fn assert_clean(what: &str, shown: String) {
    assert!(!shown.contains(MARKER), "{what} shows the marker: {shown}");
}

#[test]
fn a_statement_and_its_rows_stay_hidden() {
    let statement = Statement {
        text: MARKER.into(),
    };
    assert_clean("a statement", format!("{statement:?}"));

    let cells: ArrayRef = Arc::new(StringArray::from(vec![Some(MARKER), None]));
    let batch: RowBatch = RecordBatch::try_from_iter([(MARKER, cells)])
        .unwrap()
        .into();
    assert_eq!(batch.rows(), 2);
    assert_eq!(format!("{batch:?}"), "RowBatch { rows: 2, columns: 1 }");

    let column = ColumnMeta {
        name: MARKER.into(),
        type_name: "text".into(),
        kind: ColumnKind::Text,
    };
    assert_clean("a column", format!("{column:?}"));
}

#[test]
fn a_source_stays_hidden_while_it_is_found_and_tested() {
    let draft = SourceDraft {
        config: SourceConfig::Postgres(PostgresConfig {
            host: MARKER.into(),
            port: 5432,
            database: MARKER.into(),
            role: MARKER.into(),
            schema: None,
            tls: TlsMode::VerifyFull,
            authority: None,
            instance: None,
        }),
        password: Some(Secret::new(MARKER)),
    };
    let found = FoundSources {
        sources: vec![FoundSource {
            name: MARKER.into(),
            place: "~/.pgpass".into(),
            draft: draft.clone(),
        }],
        ignored: vec![],
    };
    let report = SourceReport {
        took: Duration::from_millis(42),
        found: Findings::Database(DatabaseReport {
            server: "PostgreSQL 16.4".into(),
            tls: None,
            role: MARKER.into(),
            readable_tables: 18,
            writable_tables: 0,
        }),
    };
    // Google names the account and the project in what it says.
    let refused = ConnectError {
        cause: ConnectCause::Cloud(CloudRefusal::NoPermission {
            said: MARKER.into(),
        }),
        code: None,
        message: MARKER.into(),
    };
    let of_big_query = SourceReport {
        took: Duration::from_millis(42),
        found: Findings::BigQuery(BigQueryReport {
            datasets: Err(refused.clone()),
            queries: Err(refused),
        }),
    };
    assert_clean("a draft", format!("{draft:?}"));
    assert_clean("found sources", format!("{found:?}"));
    assert_clean("a report", format!("{report:?}"));
    assert_clean("a report of BigQuery", format!("{of_big_query:?}"));
}

#[test]
fn the_cursor_means_one_statement() {
    // "a;" and on the next line "b"
    let spans = [
        StatementSpan {
            range: TextRange::new(0, 1),
            reach: TextRange::new(0, 2),
        },
        StatementSpan {
            range: TextRange::new(3, 4),
            reach: TextRange::new(2, 4),
        },
    ];
    assert_eq!(statement_at(&spans, 1), Some(&spans[0]));
    assert_eq!(
        statement_at(&spans, 2),
        Some(&spans[0]),
        "after the semicolon it is the one above"
    );
    assert_eq!(
        statement_at(&spans, 4),
        Some(&spans[1]),
        "the end of the text still counts"
    );
    assert_eq!(statement_at(&spans, 9), None);
    assert_eq!(statement_at(&[], 0), None);
}
