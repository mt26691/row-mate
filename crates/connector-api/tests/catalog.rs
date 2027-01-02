//! What the tree, the search and the log ask of the catalog, at the size that SCH-1 names.
#![cfg(test)]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use tandem_connector_api::*;
use tandem_testkit::Watch;

const MARKER: &str = "zq-marker";

fn relation_ref(name: &str) -> RelationRef {
    RelationRef {
        number: Some(16_384),
        schema: Some("public".into()),
        name: name.into(),
    }
}

fn column(number: u32) -> Column {
    Column {
        number: Some(number),
        name: format!("column_{number}"),
        type_name: "timestamptz".into(),
        nullable: true,
        default: Some(ColumnDefault::Expression(MARKER.into())),
        comment: Some(MARKER.into()),
        fields: Vec::new(),
    }
}

fn table(name: &str) -> Relation {
    Relation {
        rows: Some(8_600_000),
        comment: Some(MARKER.into()),
        columns: Some((1..=20).map(column).collect()),
        keys: vec![Key {
            name: format!("{name}_customer_fkey"),
            columns: vec!["column_2".into()],
            kind: KeyKind::Foreign {
                to: relation_ref("customers"),
                columns: vec!["id".into()],
            },
        }],
        indexes: vec![Index {
            name: format!("{name}_idx"),
            parts: vec![
                KeyPart::Column("column_1".into()),
                KeyPart::Expression(MARKER.into()),
            ],
            unique: false,
            method: "btree".into(),
            condition: Some(MARKER.into()),
            valid: true,
        }],
        ..Relation::new(relation_ref(name), RelationKind::Table)
    }
}

fn partitioned(name: &str, parts: usize) -> Relation {
    let part = |number| Partition {
        relation: relation_ref(&format!("{name}_{number}")),
        bound: MARKER.into(),
        rows: None,
        partitions: None,
    };
    Relation {
        partitions: Some(Partitions {
            by: vec![KeyPart::Column("column_1".into())],
            all: (0..parts).map(part).collect(),
        }),
        ..table(name)
    }
}

/// 5,000 tables with 20 columns each, and one of them with 400 partitions.
fn large() -> Schema {
    let tables = (1..5_000).map(|number| {
        let name = match number % 25 {
            0 => format!("payment_{number}"),
            _ => format!("order_archive_{number}"),
        };
        Arc::new(table(&name))
    });
    Schema {
        relations: tables
            .chain([partitioned("payment_attempts", 400).into()])
            .collect(),
        functions: Ok(vec![Function {
            name: "mark_payment_failed".into(),
            arguments: "int8".into(),
            returns: None,
            comment: Some(MARKER.into()),
            extension: None,
        }]),
        types: Ok(vec![UserType {
            name: "payment_status".into(),
            kind: TypeKind::Enum,
            comment: Some(MARKER.into()),
            extension: None,
        }]),
        ..Schema::new("public")
    }
}

fn view(schema: Schema) -> CatalogView {
    let cached = Cached {
        known: Some(Known {
            content: schema.into(),
            at: Timestamp::from_micros(0),
        }),
        reading: Reading::Idle,
    };
    CatalogView {
        contents: BTreeMap::from([("public".to_owned(), cached)]),
        ..CatalogView::default()
    }
}

/// The filter of the tree has 100 ms. This is the simplest way to do it, and a debug build of it.
#[test]
fn looking_at_every_name_of_5_000_tables_leaves_most_of_the_time() {
    let view = view(large());
    let watch = Watch::start();
    let schema = &view.contents["public"].known.as_ref().unwrap().content;
    let has = |name: &String| name.to_lowercase().contains("pay");
    let relations = schema.relations.iter().map(|one| &one.relation.name);
    let functions = schema.functions.iter().flatten().map(|one| &one.name);
    let types = schema.types.iter().flatten().map(|one| &one.name);
    let found = relations.chain(functions).chain(types);
    let found = found.filter(|name| has(name)).count();
    let took = watch.worked();
    assert_eq!(found, 199 + 1 + 1 + 1);
    assert!(took < Duration::from_millis(50), "{took:?}");
}

/// Otherwise reading 5,000 tables in a hundred pieces would copy each table fifty times.
#[test]
fn a_schema_that_grows_shares_what_it_has() {
    let before = Arc::new(large());
    let mut after = Schema::clone(&before);
    after.relations.push(table("refunds").into());
    for (old, new) in before.relations.iter().zip(&after.relations) {
        assert!(Arc::ptr_eq(old, new));
    }
}

#[test]
fn never_read_reading_failed_and_empty_are_four_different_things() {
    let never = Cached::<Schema>::default();
    let reading = Cached {
        known: None,
        reading: Reading::UnderWay {
            so_far: Some(Arc::new(Schema::new("public"))),
        },
    };
    let failed = Cached {
        known: None,
        reading: Reading::Failed(RunError::ConnectionLost),
    };
    let empty = view(Schema::new("public")).contents["public"].clone();
    let all = [never, reading, failed, empty];
    for (at, one) in all.iter().enumerate() {
        for other in &all[at + 1..] {
            assert_ne!(one, other);
        }
    }
}

#[test]
fn functions_that_could_not_be_read_are_not_a_schema_without_functions() {
    let mut schema = Schema::new("billing");
    assert_eq!(schema.functions, Ok(vec![]));
    schema.functions = Err(Box::new(database_error()));
    assert_ne!(schema, Schema::new("billing"));
}

fn database_error() -> DatabaseError {
    DatabaseError {
        code: "42501".into(),
        message: MARKER.into(),
        detail: None,
        hint: None,
        position: None,
        schema: None,
        table: None,
        column: None,
        constraint: None,
        cause: Some(DatabaseCause::MissingPrivilege),
        ran: false,
    }
}

/// The name of a table decides whether it is one of many, so nothing may pass for a day that is none.
#[test]
fn a_name_ends_in_a_day_only_if_the_calendar_has_it() {
    let day = |year, month, day| Day::new(year, month, day).unwrap();
    for (name, prefix, expected) in [
        ("events_20270101", "events_", day(2027, 1, 1)),
        ("events_20240229", "events_", day(2024, 2, 29)),
        ("20261231", "", day(2026, 12, 31)),
        ("đơn hàng 20261231", "đơn hàng ", day(2026, 12, 31)),
    ] {
        assert_eq!(Day::at_end_of(name), Some((prefix, expected)), "{name}");
        let days = Days {
            prefix: prefix.to_owned(),
            all: vec![expected],
        };
        assert_eq!(days.name_of(expected), name);
    }
    for name in [
        "",
        "events",
        "2027010",
        "events_20270229",
        "events_19000229",
        "events_20270431",
        "events_20271301",
        "events_20270100",
        "events_00000101",
        "order_120270101",
        "events_2027010１",
        "ế2027010",
        "events_+2027011",
    ] {
        assert_eq!(Day::at_end_of(name), None, "{name}");
    }
    assert!(day(2026, 12, 31) < day(2027, 1, 1));
}

/// Somebody who forgets to ask would otherwise say that a table has no columns.
#[test]
fn a_table_of_which_only_the_name_is_known_is_not_one_without_columns() {
    let listed = Relation::new(relation_ref("events"), RelationKind::Table);
    let empty = Relation {
        columns: Some(Vec::new()),
        ..listed.clone()
    };
    assert_ne!(listed, empty);
    assert_eq!(listed.columns, None);
}

/// Names of things may be logged. Comments, defaults, conditions, bounds and what the server said may not.
#[test]
fn nothing_that_can_hold_a_value_is_shown() {
    let list = SchemaList {
        schemas: vec![SchemaInfo {
            name: "audit".into(),
            is_system: false,
            tables: Some(3),
            comment: Some(MARKER.into()),
            no_access: Some(NoAccess {
                role: MARKER.into(),
                owner: MARKER.into(),
                remedy: MARKER.into(),
            }),
        }],
        path: vec!["public".into()],
    };
    let schema = Schema {
        types: Err(Box::new(database_error())),
        ..large()
    };
    let shown = [
        format!("{:?}", partitioned("orders", 2)),
        format!("{:?}", CatalogPart::Schemas(list)),
        format!("{:?}", CatalogPart::Functions(large().functions)),
        format!("{:?}", CatalogPart::Types(schema.types.clone())),
        format!("{:#?}", view(schema)),
    ];
    for one in &shown {
        assert!(!one.contains(MARKER), "{one}");
    }
}

/// A view in a log line would otherwise fill the disk.
#[test]
fn a_large_schema_is_logged_as_a_few_numbers() {
    let shown = format!("{:?}", view(large()));
    assert!(shown.contains("relations: 5000"), "{shown}");
    assert!(shown.len() < 1_000, "{} bytes", shown.len());
}
