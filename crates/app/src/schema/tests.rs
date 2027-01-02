//! The list of rows, without a window.

use super::{
    key::{Folder, Key, Part, Thing, Turned},
    rows::{self, Branch, End, Mark, Row, What},
    says,
};
use crate::support::config;
use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
    time::SystemTime,
};
use tandem_core::{
    ConnectCause, Environment, GroupName, PasswordState, RelationRef, RunError, Source,
    SourceConfig, SourceId,
};
use tandem_runtime::{
    Cached, CatalogView, Function, Known, NoAccess, Partition, Partitions, Reading, Relation,
    RelationKind, Schema, TypeKind, UserType,
};
use tandem_testkit::{connect_error, database_error, schema_list, table};

fn schema(name: &str, relations: Vec<Relation>) -> Schema {
    Schema {
        name: name.into(),
        relations: relations.into_iter().map(Arc::new).collect(),
        functions: Ok(Vec::new()),
        types: Ok(Vec::new()),
    }
}

fn view(name: &str) -> Relation {
    Relation {
        kind: RelationKind::View,
        ..table("public", name, &[])
    }
}

fn function(name: &str, arguments: &str, extension: Option<&str>) -> Function {
    Function {
        name: name.into(),
        arguments: arguments.into(),
        returns: None,
        comment: None,
        extension: extension.map(Into::into),
    }
}

fn known<T>(content: T) -> Cached<T> {
    Cached {
        known: Some(Known {
            content: Arc::new(content),
            at: SystemTime::now().into(),
        }),
        reading: Reading::Idle,
    }
}

/// Everything that was read, and nothing else.
fn branch(schemas: Vec<Schema>) -> Branch {
    let list = schema_list(&schemas);
    let contents = schemas.into_iter();
    Branch {
        source: Arc::new(Source {
            id: SourceId::new(1),
            name: "orders-dev".into(),
            environment: Environment::Development,
            config: SourceConfig::Postgres(config("localhost")),
            password: PasswordState::NotGiven,
            group: None,
        }),
        view: Arc::new(CatalogView {
            schemas: known(list),
            contents: contents.map(|one| (one.name.clone(), known(one))).collect(),
            relations: BTreeMap::new(),
        }),
        up: None,
        is_seen: false,
    }
}

fn change(branch: &mut Branch, change: impl FnOnce(&mut CatalogView)) {
    change(Arc::make_mut(&mut branch.view));
}

fn within(thing: Thing) -> Key {
    Key::In(SourceId::new(1), "public".into(), thing)
}

/// The source and `public` are unfolded, and these too.
fn unfolded(things: &[Thing]) -> Turned {
    let mut turned = Turned::default();
    turned.turn(&Key::Source(SourceId::new(1)));
    turned.turn(&within(Thing::Schema));
    for thing in things {
        turned.turn(&within(thing.clone()));
    }
    turned
}

/// Each row as far in as its level, with what it can do.
fn drawn(rows: &[Row]) -> Vec<String> {
    let line = |row: &Row| {
        let arrow = match row.open {
            None => "",
            Some(true) => "v ",
            Some(false) => "> ",
        };
        format!("{}{arrow}{}", "  ".repeat(row.level - 1), row.name())
    };
    rows.iter().map(line).collect()
}

#[test]
fn nothing_is_shown_as_empty_that_was_only_not_read() {
    let mut orders = branch(vec![schema("public", vec![table("public", "orders", &[])])]);
    change(&mut orders, |view| view.contents.clear());
    assert_eq!(
        drawn(&rows::all(&[orders.clone()], 0, &unfolded(&[]))),
        ["v orders-dev", "  v public", "    public is not read yet"],
        "nobody asked for it, such as after the question for a password"
    );

    change(&mut orders, |view| *view = CatalogView::default());
    assert_eq!(
        drawn(&rows::all(&[orders], 0, &unfolded(&[]))),
        ["v orders-dev", "  Not connected"]
    );
}

/// BigQuery tells the names of all tables at once, and how many there are and what is in them only one by one.
#[test]
fn what_a_server_did_not_tell_is_not_shown_as_none() {
    let listed = Relation {
        columns: None,
        ..table("public", "events", &[])
    };
    let empty = table("public", "nothing", &[]);
    let mut orders = branch(vec![schema("public", vec![listed, empty])]);
    change(&mut orders, |view| {
        let list = &mut view.schemas.known.as_mut().unwrap().content;
        Arc::make_mut(list).schemas[0].tables = None;
    });
    let turned = unfolded(&["events", "nothing"].map(|name| Thing::Relation(name.into())));
    let rows = rows::all(&[orders.clone()], 0, &turned);
    assert_eq!(
        drawn(&rows),
        [
            "v orders-dev",
            "  v public",
            "    v events",
            "      The columns are not read yet.",
            "    v nothing",
        ]
    );
    assert_told_apart(&rows);
    for row in &rows {
        let end = format!("{:?}", says::at_end(row, false));
        let mut words = says::tip(row, None, &says::Seen::ALL, false);
        words.extend([says::read_out(row, false, false), end]);
        assert!(!words.concat().contains('0'), "{words:?}");
    }

    // And before anybody has opened the schema.
    change(&mut orders, |view| view.contents.clear());
    let rows = rows::all(&[orders], 0, &unfolded(&[]));
    let drawn = drawn(&rows);
    assert_eq!(
        drawn,
        ["v orders-dev", "  v public", "    public is not read yet"],
        "nobody knows that the database is empty"
    );
    let Some(What::Schema(public)) = rows.get(1).map(|row| &row.what) else {
        panic!("no schema");
    };
    assert_eq!(public.end, End::Nothing);
}

#[test]
fn what_was_read_stays_when_it_cannot_be_read_again() {
    let lost = || RunError::Connect(connect_error(ConnectCause::ClosedPort));
    let stopped = || RunError::from(database_error("57014", "canceling statement"));
    let mut orders = branch(vec![schema("public", vec![table("public", "orders", &[])])]);
    change(&mut orders, |view| {
        view.contents.get_mut("public").unwrap().reading = Reading::Failed(stopped());
    });
    let rows = rows::all(&[orders.clone()], 0, &unfolded(&[]));
    assert_eq!(
        drawn(&rows),
        [
            "v orders-dev",
            "  v public",
            "    public could not be read",
            "    > orders"
        ]
    );
    assert!(!orders.is_lost());

    change(&mut orders, |view| {
        view.contents.get_mut("public").unwrap().reading = Reading::Failed(lost());
    });
    let rows = rows::all(&[orders.clone()], 0, &unfolded(&[]));
    assert_eq!(
        drawn(&rows),
        ["v orders-dev", "  v public", "    > orders"],
        "the foot says that the connection is gone"
    );
    assert!(orders.is_lost());
    assert!(matches!(&rows[0].what, What::Source(_, Mark::Bad)));
}

#[test]
fn a_part_that_failed_is_seen_at_once_and_the_rest_can_be_used() {
    let mut public = schema("public", vec![table("public", "orders", &[]), view("open")]);
    public.functions = Err(Box::new(database_error("42501", "permission denied")));
    let branch = [branch(vec![public])];
    assert_eq!(
        drawn(&rows::all(&branch, 0, &unfolded(&[]))),
        [
            "v orders-dev",
            "  v public",
            "    > orders",
            "    > Views",
            "    v Functions",
            "      The functions could not be read"
        ]
    );
    let folded = unfolded(&[Thing::Folder(Folder::Functions)]);
    assert_eq!(rows::all(&branch, 0, &folded).len(), 5);
}

#[test]
fn a_schema_without_access_has_nothing_to_unfold() {
    let mut orders = branch(vec![schema("audit", vec![])]);
    change(&mut orders, |view| {
        let mut list = schema_list(&[schema("audit", vec![])]);
        list.schemas[0].no_access = Some(NoAccess {
            role: "tester".into(),
            owner: "owner".into(),
            remedy: "GRANT USAGE ON SCHEMA audit TO tester;".to_owned().into(),
        });
        view.schemas = known(list);
        view.contents.clear();
    });
    let rows = rows::all(&[orders], 0, &unfolded(&[]));
    assert_eq!(
        drawn(&rows)[..2],
        ["v orders-dev", "  audit"],
        "{:?}",
        drawn(&rows)
    );
    assert!(matches!(&rows[1].what, What::Schema(schema) if schema.end == End::NoAccess));
}

/// One of everything.
fn everything() -> Branch {
    let partition = |name: &str, partitions| Partition {
        relation: RelationRef {
            number: None,
            schema: Some("public".into()),
            name: name.into(),
        },
        bound: "FOR VALUES FROM (1) TO (2)".to_owned().into(),
        rows: Some(351_200),
        partitions,
    };
    let mut orders = table("public", "orders", &[("id", "int8")]);
    orders.partitions = Some(Partitions {
        by: Vec::new(),
        all: vec![
            partition(
                "orders_2026",
                Some(Partitions {
                    by: Vec::new(),
                    all: vec![partition("orders_2026_02", None)],
                }),
            ),
            partition("orders_rest", None),
        ],
    });
    let brought = Relation {
        extension: Some("postgis".into()),
        ..table("public", "spatial_ref_sys", &[])
    };
    let mut public = schema("public", vec![orders, view("open_orders"), brought]);
    public.functions = Ok(vec![
        function("box", "box3d", Some("postgis")),
        function("box", "geometry", Some("postgis")),
        function("box", "", None),
    ]);
    public.types = Ok(vec![UserType {
        name: "orders".into(),
        kind: TypeKind::Base,
        comment: None,
        extension: None,
    }]);
    branch(vec![public, schema("billing", vec![])])
}

fn all_unfolded() -> Turned {
    unfolded(&[
        Thing::Relation("orders".into()),
        Thing::Part("orders".into(), Part::Partitions),
        Thing::Partition("orders".into(), "public".into(), "orders_2026".into()),
        Thing::Folder(Folder::Views),
        Thing::Folder(Folder::Functions),
        Thing::Folder(Folder::Types),
        Thing::Extension("postgis".into()),
        Thing::Relation("spatial_ref_sys".into()),
    ])
}

#[test]
fn everything_stands_in_the_order_of_the_design() {
    assert_eq!(
        drawn(&rows::all(&[everything()], 0, &all_unfolded())),
        [
            "v orders-dev",
            "  v public",
            "    v orders",
            "      id",
            "      v Partitions",
            "        v orders_2026",
            "          orders_2026_02",
            "        orders_rest",
            "    v Views",
            "      > open_orders",
            "    v Functions",
            "      box",
            "    v Types",
            "      orders",
            "    v From postgis",
            "      v spatial_ref_sys",
            "      box",
            "      box",
            "  > billing",
        ]
    );
}

#[test]
fn every_row_is_told_apart_and_found_again() {
    let mut grouped = everything();
    let source = Arc::make_mut(&mut grouped.source);
    source.group = Some(GroupName::new("a/b % c").unwrap());
    for branch in [everything(), grouped] {
        assert_told_apart(&rows::all(&[branch], 1, &all_unfolded()));
    }
}

fn assert_told_apart(rows: &[Row]) {
    let keys: Vec<_> = rows.iter().map(Row::key).collect();
    assert_eq!(keys.iter().collect::<HashSet<_>>().len(), keys.len());
    for (at, row) in rows.iter().enumerate() {
        for (other, key) in keys.iter().enumerate() {
            assert_eq!(row.is(key), at == other, "{at} {key:?}");
        }
        let above = row.parent.map(|parent| rows[parent].level);
        assert_eq!(above.unwrap_or(0) + 1, row.level, "{at}");
    }
}

#[test]
fn a_row_knows_what_has_to_be_open_to_see_it() {
    let all = rows::all(&[everything()], 0, &all_unfolded());
    for at in 0..all.len() {
        let mut turned = Turned::default();
        for key in rows::way_to(&all, at) {
            turned.turn(&key);
        }
        let key = all[at].key();
        let seen = rows::all(&[everything()], 0, &turned);
        assert!(seen.iter().any(|row| row.is(&key)), "{key:?}");
    }
}

#[test]
fn places_are_counted_among_rows_of_one_kind() {
    let rows = rows::all(&[everything()], 0, &all_unfolded());
    let place = |name: &str| {
        let row = rows.iter().find(|row| row.name() == name).unwrap();
        (row.level, row.place)
    };
    assert_eq!(place("billing"), (2, (2, 2)));
    assert_eq!(place("orders"), (3, (1, 1)));
    assert_eq!(place("From postgis"), (3, (4, 4)));
    assert_eq!(place("spatial_ref_sys"), (4, (1, 3)));
    assert_eq!(place("orders_rest"), (5, (2, 2)));
}

pub(super) fn two_schemas() -> Branch {
    let tables = |schema: &str, names: &[&str]| {
        let tables = names.iter().map(|name| table(schema, name, &[]));
        tables.collect::<Vec<_>>()
    };
    branch(vec![
        schema("public", tables("public", &["a", "b", "c"])),
        schema("billing", tables("billing", &["d", "e"])),
    ])
}

#[test]
fn the_schemas_of_the_path_come_first_and_closed_ones_last() {
    let names = ["archive", "billing", "public", "zero"];
    let mut shop = branch(names.map(|name| schema(name, Vec::new())).into());
    let mut list = schema_list(&names.map(|name| schema(name, Vec::new())));
    list.path = vec!["public".into(), "billing".into(), "nowhere".into()];
    list.schemas[0].no_access = Some(NoAccess {
        role: "tester".into(),
        owner: "owner".into(),
        remedy: String::new().into(),
    });
    change(&mut shop, |view| view.schemas = known(list));
    let rows = rows::all(&[shop], 0, &unfolded(&[]));
    let schemas = rows.iter().filter_map(|row| match &row.what {
        What::Schema(schema) => Some(schema.name.as_str()),
        _ => None,
    });
    assert_eq!(
        schemas.collect::<Vec<_>>(),
        ["public", "billing", "zero", "archive"]
    );
}

// ------------------------------------------------------------ what PostgreSQL itself has

/// `public`, and the schemas of PostgreSQL as every server lists them.
pub(super) fn with_system() -> Branch {
    let mut activity = Relation {
        columns: table("pg_catalog", "", &[("pid", "int4")]).columns,
        ..view("pg_stat_activity")
    };
    activity.relation.schema = Some("pg_catalog".into());
    let mut class = table("pg_catalog", "pg_class", &[("relname", "name")]);
    class.keys = vec![tandem_runtime::Key {
        name: "pg_class_oid_index".into(),
        columns: vec!["oid".into()],
        kind: tandem_runtime::KeyKind::Primary,
    }];
    let mut branch = branch(vec![
        schema("information_schema", vec![]),
        schema("pg_catalog", vec![class, activity]),
        schema("pg_toast", vec![]),
        schema("public", vec![table("public", "orders", &[("id", "int8")])]),
    ]);
    change(&mut branch, |view| {
        let known = view.schemas.known.as_mut().unwrap();
        let list = Arc::make_mut(&mut known.content);
        list.path = vec!["pg_catalog".into(), "public".into()];
        for schema in &mut list.schemas {
            schema.is_system = schema.name != "public";
        }
    });
    branch
}

pub(super) fn system_unfolded(things: &[Thing]) -> Turned {
    let mut turned = unfolded(&[Thing::Relation("orders".into())]);
    turned.turn(&Key::System(SourceId::new(1)));
    for thing in [&[Thing::Schema], things].concat() {
        let key = Key::In(SourceId::new(1), "pg_catalog".into(), thing);
        turned.turn(&key);
    }
    turned
}

#[test]
fn the_system_schemas_are_as_any_other_and_one_step_further_in() {
    let turned = system_unfolded(&[
        Thing::Relation("pg_class".into()),
        Thing::Part("pg_class".into(), Part::KeysAndIndexes),
        Thing::Folder(Folder::Views),
        Thing::Relation("pg_stat_activity".into()),
    ]);
    let rows = rows::all(&[with_system()], 0, &turned);
    let steps = rows.iter().map(|row| (row.step, row.name().to_string()));
    let steps: Vec<_> = steps.collect();
    let steps: Vec<_> = steps.iter().map(|(at, name)| (*at, &**name)).collect();
    assert_eq!(
        steps,
        [
            (0, "orders-dev"),
            (1, "public"),
            (2, "orders"),
            (3, "id"),
            (1, "System schemas"),
            (2, "information_schema"),
            (2, "pg_catalog"),
            (3, "pg_class"),
            (4, "relname"),
            (4, "Keys and indexes"),
            (4, "pg_class_oid_index"),
            (3, "Views"),
            (4, "pg_stat_activity"),
            (4, "pid"),
        ],
        "from the columns of a view on nothing moves in any further"
    );
    let system = rows.iter().find(|row| row.name() == "System schemas");
    let system = system.unwrap();
    assert_eq!((system.level, system.place), (2, (2, 2)));
    assert_told_apart(&rows);
}

#[test]
fn a_database_without_tables_has_the_system_schemas_all_the_same() {
    let mut empty = with_system();
    change(&mut empty, |view| {
        let none = known(schema("public", vec![]));
        view.contents.insert("public".into(), none);
    });
    let mut turned = Turned::default();
    turned.turn(&Key::Source(SourceId::new(1)));
    assert_eq!(
        drawn(&rows::all(&[empty], 0, &turned)),
        [
            "v orders-dev",
            "  > public",
            "  This database has no tables yet",
            "  > System schemas",
        ]
    );
}

/// An owner can drop `information_schema`, and take away the right to look into the other one.
#[test]
fn a_system_schema_that_is_gone_or_closed_is_not_shown_as_open() {
    let mut bare = with_system();
    change(&mut bare, |view| {
        let known = view.schemas.known.as_mut().unwrap();
        let list = Arc::make_mut(&mut known.content);
        list.schemas.retain(|one| one.name != "information_schema");
        list.schemas[0].no_access = Some(NoAccess {
            role: "tester".into(),
            owner: "owner".into(),
            remedy: String::new().into(),
        });
    });
    let rows = rows::all(&[bare.clone()], 0, &system_unfolded(&[]));
    assert_eq!(
        drawn(&rows)[4..],
        ["  v System schemas", "    pg_catalog"],
        "{:?}",
        drawn(&rows)
    );
    change(&mut bare, |view| {
        let known = view.schemas.known.as_mut().unwrap();
        let list = Arc::make_mut(&mut known.content);
        list.schemas.retain(|one| !one.is_system);
    });
    let rows = rows::all(&[bare], 0, &system_unfolded(&[]));
    assert_eq!(rows.last().unwrap().name(), "id", "no row without anything");
}
