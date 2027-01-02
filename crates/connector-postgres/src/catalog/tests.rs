//! All of this is between us and the server, so it runs against real ones.

use tandem_connector_api::{
    CatalogPart, CatalogScope, CatalogSink, DatabaseCause, DatabaseError, Function, Listed,
    Relation, RunError, SchemaInfo, SchemaList, Session, UserType,
};
use tandem_testkit::contract::{self, GivenCatalog};
use tandem_testkit::{Database, DifficultServer, on_each_version};

use crate::read::tests::{connector, given, role_with, rows, session, still_works};
use crate::session::PostgresSession;

mod described;
mod many;
mod objects;
mod schemas;
mod system;
mod trouble;

/// What arrived, piece by piece.
#[derive(Default)]
struct Pieces(Vec<CatalogPart>);

impl CatalogSink for Pieces {
    fn take(&mut self, part: CatalogPart) {
        self.0.push(part);
    }
}

/// One schema, put together.
#[derive(Debug, PartialEq)]
struct Whole {
    relations: Vec<Relation>,
    functions: Listed<Function>,
    types: Listed<UserType>,
}

impl Whole {
    fn of(pieces: Pieces) -> Self {
        let (mut relations, mut functions, mut types) = (Vec::new(), None, None);
        for piece in pieces.0 {
            match piece {
                CatalogPart::Relations(more) => relations.extend(more),
                CatalogPart::Functions(all) => functions = Some(all),
                CatalogPart::Types(all) => types = Some(all),
                CatalogPart::Schemas(_) => panic!("nobody asked for the schemas"),
            }
        }
        Self {
            relations,
            functions: functions.expect("the functions never came"),
            types: types.expect("the types never came"),
        }
    }

    #[track_caller]
    fn relation(&self, name: &str) -> &Relation {
        let mut all = self.relations.iter();
        let found = all.find(|one| one.relation.name == name);
        found.unwrap_or_else(|| panic!("{name} is missing"))
    }

    fn names(&self) -> Vec<&str> {
        let all = self.relations.iter();
        all.map(|one| one.relation.name.as_str()).collect()
    }
}

async fn read_into(
    session: &PostgresSession,
    schema: &str,
    found: &mut dyn CatalogSink,
) -> Result<(), RunError> {
    let scope = CatalogScope::Schema(schema.to_owned());
    session.catalog(&scope, found).await
}

async fn read(session: &PostgresSession, schema: &str) -> Whole {
    let mut pieces = Pieces::default();
    let end = read_into(session, schema, &mut pieces).await;
    assert_eq!(end, Ok(()), "{schema}");
    Whole::of(pieces)
}

/// Of a schema that cannot be read. Nothing may come before it.
async fn refused(session: &PostgresSession, schema: &str) -> DatabaseError {
    let mut pieces = Pieces::default();
    let end = read_into(session, schema, &mut pieces).await;
    assert_eq!(pieces.0, [], "{schema}");
    said(end)
}

#[track_caller]
fn said(end: Result<(), RunError>) -> DatabaseError {
    match end {
        Err(RunError::Database(error)) => *error,
        other => panic!("expected what the server said, and got {other:?}"),
    }
}

async fn schemas(session: &PostgresSession) -> SchemaList {
    let mut pieces = Pieces::default();
    let end = session.catalog(&CatalogScope::Schemas, &mut pieces).await;
    assert_eq!(end, Ok(()));
    match (pieces.0.pop(), pieces.0.is_empty()) {
        (Some(CatalogPart::Schemas(list)), true) => list,
        other => panic!("expected one list of schemas, and got {other:?}"),
    }
}

fn info<'a>(list: &'a SchemaList, name: &str) -> Option<&'a SchemaInfo> {
    list.schemas.iter().find(|one| one.name == name)
}

/// What `GivenCatalog` wants, and a role that may read it and not more.
async fn shop(db: &Database, reader: &str) -> GivenCatalog {
    db.execute(&format!(
        r#"CREATE SCHEMA shop;
           CREATE SCHEMA "Kế toán";
           CREATE TABLE shop.customers (id bigint PRIMARY KEY, email text UNIQUE, "Tên đầy đủ" varchar(80));
           CREATE TABLE shop."Order Items" (
               order_id bigint, line int, customer bigint REFERENCES shop.customers,
               price numeric(12, 2)[] NOT NULL DEFAULT '{{}}', PRIMARY KEY (order_id, line));
           CREATE INDEX ON shop."Order Items" (customer, lower('x' || line)) WHERE line > 1;
           CREATE TABLE shop.payments (id bigint, at date) PARTITION BY RANGE (at);
           CREATE TABLE shop.payments_old PARTITION OF shop.payments FOR VALUES FROM (MINVALUE) TO ('2026-01-01');
           CREATE TABLE shop."user" (a int);
           CREATE VIEW shop.đơn_hàng AS SELECT id AS "ID" FROM shop.customers;
           CREATE TYPE shop.status AS ENUM ('new', 'paid');
           CREATE FUNCTION shop.total(bigint) RETURNS numeric LANGUAGE sql AS 'SELECT 1::numeric';
           GRANT USAGE ON SCHEMA shop TO {reader};
           GRANT SELECT ON ALL TABLES IN SCHEMA shop TO {reader}"#
    ))
    .await;
    GivenCatalog {
        open: "shop".into(),
        closed: "Kế toán".into(),
        missing: "nowhere".into(),
    }
}

/// A superuser has no closed schema, so the role that may do almost nothing is the one to ask.
#[tokio::test]
async fn the_contract_holds_on_every_version() {
    on_each_version(async |db| {
        let reader = db.role("reader").await;
        let catalog = shop(&db, &reader).await;
        let impatient = role_with(&db, "impatient", "statement_timeout = '2s'").await;
        let given = given(db.login_as(&reader), impatient, db.login_as("nobody"));
        contract::check_catalog(&connector(), &given, &catalog).await;
    })
    .await;
}

/// On a server that is not ours to fill, so this reads what every server has.
#[tokio::test]
async fn a_catalog_comes_through_tls() {
    let server = DifficultServer::take().await;
    let session = session(&server.login()).await;
    assert!(
        info(&schemas(&session).await, "pg_catalog")
            .unwrap()
            .is_system
    );
    let whole = read(&session, "pg_catalog").await;
    assert!(whole.relations.len() > 100 && whole.functions.unwrap().len() > 2_000);
    still_works(&session, "a catalog").await;
}
