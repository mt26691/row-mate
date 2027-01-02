//! What is written at [`Session::catalog`], at the types it speaks of, and at [`Language::build`].

use std::collections::BTreeSet;
use std::time::Duration;

use tandem_connector_api::{
    CatalogPart, CatalogScope, CatalogSink, Connector, DatabaseCause, Function, KeyKind, KeyPart,
    Language, Listed, Partitions, Relation, RelationKind, RelationRef, RunError, SchemaInfo,
    SchemaList, Session, StatementClass, StatementWish, UserType,
};

use tokio::time::{sleep, timeout};

use super::{Given, rule, run, still_works};
use crate::{AtLimit, Collector};

/// What the checks have to know about the schemas that the role of [`Given::login`] finds.
pub struct GivenCatalog {
    /// A schema that the role may look into and whose tables it may all read. The checks want to see something, so it
    /// needs
    ///
    /// - more than one relation, and among them one whose name has to be quoted, such as `Order Items`,
    /// - a primary key, a foreign key, and an index that serves no key,
    /// - a table with partitions, and a function and a type that somebody created.
    pub open: String,
    /// A schema that exists and that the role may not look into.
    pub closed: String,
    /// A name that no schema has.
    pub missing: String,
}

/// Runs all checks, one after the other, and panics at the first rule that does not hold. Needs tokio with its clock.
pub async fn check_catalog(connector: &dyn Connector, given: &Given, catalog: &GivenCatalog) {
    let connect = || async {
        let login = &given.login;
        connector
            .connect(&login.config, login.password.as_ref())
            .await
            .expect("the login of the contract test must work")
    };
    let of = |name: &str| CatalogScope::Schema(name.to_owned());

    rule("the schemas come once, with those that are closed", async {
        let session = connect().await;
        let list = read_list(&*session).await;
        check_list(&list, catalog);
        still_works(&*session, given).await;
    })
    .await;

    rule("a schema is complete and agrees with itself", async {
        let session = connect().await;
        let list = read_list(&*session).await;
        let found = read_schema(&*session, &catalog.open).await;
        check_schema(&found, &catalog.open);
        let tables = found.relations.iter().filter(|one| {
            matches!(one.kind, RelationKind::Table | RelationKind::ForeignTable)
                && one.extension.is_none()
        });
        let listed = info(&list, &catalog.open).and_then(|info| info.tables);
        if let Some(listed) = listed {
            let tables = tables.count() as u64;
            assert_eq!(listed, tables, "the number of tables in the list");
        }
        still_works(&*session, given).await;
    })
    .await;

    rule("a schema that does not exist is an error", async {
        let session = connect().await;
        expect_cause(
            &*session,
            &of(&catalog.missing),
            DatabaseCause::DoesNotExist,
        )
        .await;
        still_works(&*session, given).await;
    })
    .await;

    rule("a closed schema is an error and not an empty one", async {
        let session = connect().await;
        expect_cause(
            &*session,
            &of(&catalog.closed),
            DatabaseCause::MissingPrivilege,
        )
        .await;
        still_works(&*session, given).await;
    })
    .await;

    rule("one relation is the same alone as in its schema", async {
        let session = connect().await;
        for known in read_listed(&*session, &catalog.open).await.relations {
            let name = &known.relation.name;
            let alone = read_relation(&*session, &catalog.open, name).await;
            assert_eq!(
                (&alone.relation, alone.kind),
                (&known.relation, known.kind),
                "another one came for {name}"
            );
            if known.columns.is_some() {
                assert_eq!(alone.columns, known.columns, "the columns of {name}");
                assert_eq!(alone.keys, known.keys, "the keys of {name}");
                assert_eq!(alone.indexes, known.indexes, "the indexes of {name}");
            } else {
                assert!(
                    known.keys.is_empty() && known.indexes.is_empty(),
                    "{name} has keys of columns that nobody knows"
                );
            }
        }
        still_works(&*session, given).await;
    })
    .await;

    rule("a relation that does not exist is an error", async {
        let session = connect().await;
        for (schema, cause) in [
            (&catalog.open, DatabaseCause::DoesNotExist),
            (&catalog.missing, DatabaseCause::DoesNotExist),
            (&catalog.closed, DatabaseCause::MissingPrivilege),
        ] {
            let scope = CatalogScope::Relation {
                schema: schema.clone(),
                name: "no such relation".into(),
            };
            expect_cause(&*session, &scope, cause).await;
            still_works(&*session, given).await;
        }
    })
    .await;

    rule("every table can be opened under its name", async {
        let session = connect().await;
        let language = connector.language();
        for relation in read_schema(&*session, &catalog.open).await.relations {
            let text = open(&*language, &relation.relation);
            let stop = Collector::new().at_limit([AtLimit::Stop]);
            let (end, rows) = run(&*session, &text, 1, stop).await;
            assert!(end.is_ok(), "{text} ended with {end:?}");
            let columns = rows.columns().unwrap_or_default();
            let columns: Vec<&str> = columns.iter().map(|one| one.name.as_str()).collect();
            let known = relation.known_columns();
            let known: Vec<&str> = known.iter().map(|one| one.name.as_str()).collect();
            assert_eq!(columns, known, "{text} has other columns");
            // A human and an agent see both next to each other.
            for (one, known) in rows
                .columns()
                .unwrap_or_default()
                .iter()
                .zip(relation.known_columns())
            {
                assert_eq!(
                    one.type_name, known.type_name,
                    "{text}: the type of {} is written in two ways",
                    known.name
                );
            }
        }
    })
    .await;

    if let Some(patience) = connector.capabilities().cancel {
        rule("a reading that was cancelled is never a whole one", async {
            let session = connect().await;
            let whole = read_schema(&*session, &catalog.open).await.names();
            // At many moments, because nobody knows from here what the connector is at.
            for moment in 0..30 {
                let scope = of(&catalog.open);
                let reading = read(&*session, &scope);
                let asked = async {
                    sleep(Duration::from_millis(moment)).await;
                    session.cancel().await;
                };
                let ends_soon = async { tokio::join!(reading, asked).0 };
                let (end, parts) = timeout(patience, ends_soon)
                    .await
                    .expect("it did not end after a cancel");
                match end {
                    Ok(()) => assert_eq!(put_together(parts).names(), whole, "it ended well"),
                    Err(RunError::Database(error))
                        if error.cause == Some(DatabaseCause::Cancelled) => {}
                    Err(other) => panic!("expected what the server said, and got {other:?}"),
                }
                still_works(&*session, given).await;
            }
        })
        .await;
    }
}

/// Everything in one schema, put together from its pieces.
struct Found {
    relations: Vec<Relation>,
    functions: Listed<Function>,
    types: Listed<UserType>,
}

impl Found {
    fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = self
            .relations
            .iter()
            .map(|one| one.relation.name.clone())
            .collect();
        names.extend(self.functions.iter().flatten().map(|one| one.name.clone()));
        names.extend(self.types.iter().flatten().map(|one| one.name.clone()));
        names
    }
}

#[derive(Default)]
struct Parts(Vec<CatalogPart>);

impl CatalogSink for Parts {
    fn take(&mut self, part: CatalogPart) {
        self.0.push(part);
    }
}

async fn read(
    session: &dyn Session,
    scope: &CatalogScope,
) -> (Result<(), RunError>, Vec<CatalogPart>) {
    let mut parts = Parts::default();
    let end = session.catalog(scope, &mut parts).await;
    (end, parts.0)
}

async fn read_list(session: &dyn Session) -> SchemaList {
    let (end, mut parts) = read(session, &CatalogScope::Schemas).await;
    assert_eq!(end, Ok(()));
    match (parts.pop(), parts.is_empty()) {
        (Some(CatalogPart::Schemas(list)), true) => list,
        _ => panic!("the list of schemas is one piece, and the only one"),
    }
}

/// As the server tells it at once.
async fn read_listed(session: &dyn Session, name: &str) -> Found {
    let (end, parts) = read(session, &CatalogScope::Schema(name.to_owned())).await;
    assert_eq!(end, Ok(()));
    put_together(parts)
}

/// With everything that has to be asked for table by table.
async fn read_schema(session: &dyn Session, name: &str) -> Found {
    let mut found = read_listed(session, name).await;
    for one in &mut found.relations {
        if one.columns.is_none() {
            *one = read_relation(session, name, &one.relation.name).await;
        }
    }
    found
}

async fn read_relation(session: &dyn Session, schema: &str, name: &str) -> Relation {
    let scope = CatalogScope::Relation {
        schema: schema.to_owned(),
        name: name.to_owned(),
    };
    let (end, mut parts) = read(session, &scope).await;
    assert_eq!(end, Ok(()), "{name} alone");
    let Some(CatalogPart::Relations(mut found)) = parts.pop() else {
        panic!("{name} alone is no relation");
    };
    let one = found.pop().filter(|_| found.is_empty() && parts.is_empty());
    let one = one.unwrap_or_else(|| panic!("{name} alone is one piece with one relation"));
    assert!(one.columns.is_some(), "{name} alone has no columns either");
    one
}

fn put_together(parts: Vec<CatalogPart>) -> Found {
    let (mut relations, mut functions, mut types) = (Vec::new(), None, None);
    for part in parts {
        let came_before = match part {
            CatalogPart::Relations(more) => {
                relations.extend(more);
                false
            }
            CatalogPart::Functions(all) => functions.replace(all).is_some(),
            CatalogPart::Types(all) => types.replace(all).is_some(),
            CatalogPart::Schemas(_) => panic!("nobody asked for the list of schemas"),
        };
        assert!(!came_before, "a list came twice");
    }
    Found {
        relations,
        functions: functions.expect("the functions never came"),
        types: types.expect("the types never came"),
    }
}

fn info<'a>(list: &'a SchemaList, name: &str) -> Option<&'a SchemaInfo> {
    list.schemas.iter().find(|schema| schema.name == name)
}

fn check_list(list: &SchemaList, given: &GivenCatalog) {
    assert_ordered(list.schemas.iter().map(|schema| &schema.name), "schemas");
    let open = info(list, &given.open).expect("the open schema is missing");
    assert_eq!(open.no_access, None, "the open schema is closed");
    let closed = info(list, &given.closed).expect("the closed schema is missing");
    let why = closed.no_access.as_ref();
    let why = why.expect("the closed schema does not say so");
    for (what, text) in [
        ("role", &why.role),
        ("owner", &why.owner),
        ("remedy", &why.remedy),
    ] {
        assert!(!text.is_empty(), "the closed schema has no {what}");
    }
    assert!(
        info(list, &given.missing).is_none(),
        "the missing schema is there"
    );
    for name in &list.path {
        let schema = info(list, name);
        assert!(
            schema.is_some_and(|schema| schema.no_access.is_none()),
            "the path leads to {name}, which is missing or closed"
        );
    }
}

fn check_schema(found: &Found, schema: &str) {
    let relations = &found.relations;
    assert_ordered(relations.iter().map(|one| &one.relation.name), "relations");
    let mut partitions = BTreeSet::new();
    for one in relations {
        let name = &one.relation.name;
        assert_eq!(
            one.relation.schema.as_deref(),
            Some(schema),
            "the schema of {name}"
        );
        check_keys(one);
        check_days(one);
        for column in &one.clustering {
            assert_column(name, column, one);
        }
        if let Some(below) = &one.partitions {
            check_parts(name, &below.by, one);
            assert_eq!(one.rows, rows_below(below), "the rows of {name}");
            collect(below, &mut partitions);
        }
    }
    for one in relations {
        assert!(
            !partitions.contains(&one.relation),
            "the partition {} stands beside its parent too",
            one.relation.name
        );
    }

    let functions = found.functions.as_ref().expect("the functions can be read");
    let types = found.types.as_ref().expect("the types can be read");
    // Two functions can share a name if they take something else.
    assert_ordered(
        functions.iter().map(|one| (&one.name, &one.arguments)),
        "functions",
    );
    assert_ordered(types.iter().map(|one| &one.name), "types");

    let has_key = |kind: fn(&KeyKind) -> bool| {
        let mut keys = relations.iter().flat_map(|one| &one.keys);
        keys.any(|key| kind(&key.kind))
    };
    for (is_there, what) in [
        (relations.len() > 1, "a second relation"),
        (
            has_key(|kind| matches!(kind, KeyKind::Primary)),
            "a primary key",
        ),
        (
            has_key(|kind| matches!(kind, KeyKind::Foreign { .. })),
            "a foreign key",
        ),
        (
            relations.iter().any(|one| !one.indexes.is_empty()),
            "an index",
        ),
        (!partitions.is_empty(), "a partition"),
        (!functions.is_empty(), "a function"),
        (!types.is_empty(), "a type"),
    ] {
        assert!(is_there, "{what} is missing, and `GivenCatalog` wants one");
    }
}

fn check_days(one: &Relation) {
    let Some(days) = &one.days else {
        return;
    };
    let name = &one.relation.name;
    assert_eq!(
        *name,
        format!("{}*", days.prefix),
        "the name of daily tables"
    );
    assert!(!days.all.is_empty(), "{name} has no day");
    for pair in days.all.windows(2) {
        assert!(pair[0] > pair[1], "{name}: days out of order: {pair:?}");
    }
}

fn check_keys(one: &Relation) {
    let name = &one.relation.name;
    for (at, key) in one.keys.iter().enumerate() {
        assert!(!key.columns.is_empty(), "{name}: a key without columns");
        for column in &key.columns {
            assert_column(name, column, one);
        }
        match &key.kind {
            KeyKind::Primary => assert_eq!(at, 0, "{name}: the primary key is not the first"),
            KeyKind::Unique => {}
            KeyKind::Foreign { to, columns } => {
                assert!(
                    to.schema.is_some(),
                    "{name}: a key to a table without schema"
                );
                assert_eq!(
                    columns.len(),
                    key.columns.len(),
                    "{name}: the two sides of a foreign key"
                );
            }
        }
    }
    for index in &one.indexes {
        assert!(!index.parts.is_empty(), "{name}: an index of nothing");
        check_parts(name, &index.parts, one);
        assert!(
            one.keys.iter().all(|key| key.name != index.name),
            "{name}: an index of a key is listed twice"
        );
    }
}

fn check_parts(name: &str, parts: &[KeyPart], one: &Relation) {
    for part in parts {
        if let KeyPart::Column(column) = part {
            assert_column(name, column, one);
        }
    }
}

fn assert_column(name: &str, column: &str, one: &Relation) {
    assert!(
        one.known_columns().iter().any(|known| known.name == column),
        "{name} has no column {column}"
    );
}

/// `None` if one of them is not known.
fn rows_below(partitions: &Partitions) -> Option<u64> {
    partitions.all.iter().map(|one| one.rows).sum()
}

fn collect(partitions: &Partitions, all: &mut BTreeSet<RelationRef>) {
    for one in &partitions.all {
        all.insert(one.relation.clone());
        if let Some(below) = &one.partitions {
            collect(below, all);
        }
    }
}

/// In the order in which Rust compares them, so that a view can be searched, and none twice.
fn assert_ordered<T: Ord + std::fmt::Debug>(names: impl Iterator<Item = T>, what: &str) {
    let names: Vec<_> = names.collect();
    for pair in names.windows(2) {
        assert!(pair[0] < pair[1], "{what} out of order: {pair:?}");
    }
}

async fn expect_cause(session: &dyn Session, scope: &CatalogScope, cause: DatabaseCause) {
    let (end, parts) = read(session, scope).await;
    match end {
        Err(RunError::Database(error)) => assert_eq!(error.cause, Some(cause)),
        other => panic!("expected an error of the server, and got {other:?}"),
    }
    assert_eq!(parts, [], "something came before the error");
}

/// The statement behind a click on a table: exactly one, and one that a click may run.
fn open(language: &dyn Language, relation: &RelationRef) -> String {
    let wish = StatementWish::OpenTable(relation.clone());
    let text = language.build(&wish);
    assert_eq!(text, language.build(&wish), "the same wish, another text");
    let statements = language.split(&text);
    assert_eq!(statements.len(), 1, "{text} is not one statement");
    let statement = &text[std::ops::Range::from(statements[0].range)];
    assert_eq!(
        language.quick_look(statement).class,
        StatementClass::Read,
        "{text} is not a read"
    );
    assert!(text.ends_with(';'), "{text} has no semicolon");
    let name = language.name(relation);
    assert!(text.contains(&name), "{text} writes {name} in another way");
    statement.to_owned()
}
