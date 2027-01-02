//! Which schemas there are, and what stands in the list of one.

use std::collections::{HashMap, HashSet};

use tandem_connector_api::{
    DatabaseCause, DatabaseError, NoAccess, RelationKind, RunError, SchemaInfo, SchemaList,
};
use tokio_postgres::error::SqlState;

use super::Entry;
use super::ask::{Answers, Asker};
use crate::language::quote_name;

/// The schemas with the temporary tables of other sessions are not there for anybody else: the server refuses to read
/// them, also to a superuser.
const SCHEMAS: &str = r#"
SELECT n.nspname,
       n.oid OPERATOR(pg_catalog.=) pg_catalog.pg_my_temp_schema(),
       t.tables,
       d.description,
       pg_catalog.has_schema_privilege(n.oid, 'USAGE'),
       current_user,
       pg_catalog.pg_get_userbyid(n.nspowner),
       n.oid
FROM pg_catalog.pg_namespace AS n
LEFT JOIN (
    SELECT c.relnamespace AS schema, pg_catalog.count(*) AS tables
    FROM pg_catalog.pg_class AS c
    WHERE c.relkind OPERATOR(pg_catalog.=) ANY ('{r,p,f}'::pg_catalog."char"[]) AND NOT c.relispartition
    GROUP BY c.relnamespace
) AS t ON t.schema OPERATOR(pg_catalog.=) n.oid
LEFT JOIN pg_catalog.pg_description AS d
       ON d.objoid OPERATOR(pg_catalog.=) n.oid
      AND d.classoid OPERATOR(pg_catalog.=) 'pg_catalog.pg_namespace'::pg_catalog.regclass
WHERE NOT pg_catalog.pg_is_other_temp_schema(n.oid);

SELECT p.name
FROM pg_catalog.unnest(pg_catalog.current_schemas(false)) WITH ORDINALITY AS p (name, at)
ORDER BY p.at
"#;

/// For each schema. The last question, because a role that may not ask it ends the transaction with it.
const TABLES_OF_EXTENSIONS: &str = r#"
SELECT c.relnamespace, pg_catalog.count(*)
FROM pg_catalog.pg_extension AS e
JOIN pg_catalog.pg_depend AS d
  ON d.refclassid OPERATOR(pg_catalog.=) 'pg_catalog.pg_extension'::pg_catalog.regclass
 AND d.refobjid OPERATOR(pg_catalog.=) e.oid
JOIN pg_catalog.pg_class AS c ON c.oid OPERATOR(pg_catalog.=) d.objid
WHERE d.deptype OPERATOR(pg_catalog.=) 'e'::pg_catalog."char"
  AND d.classid OPERATOR(pg_catalog.=) 'pg_catalog.pg_class'::pg_catalog.regclass
  AND c.relkind OPERATOR(pg_catalog.=) ANY ('{r,p,f}'::pg_catalog."char"[]) AND NOT c.relispartition
GROUP BY c.relnamespace
"#;

pub(super) async fn read(asker: &Asker<'_>) -> Result<SchemaList, RunError> {
    let beginning = asker.begin().await?;
    let mut answers = asker.ask(SCHEMAS).await?;
    let extensions = asker.ask(TABLES_OF_EXTENSIONS).await?;
    let end = asker.ask("ROLLBACK").await?;
    beginning.read().await?;
    let mut schemas = Vec::new();
    answers
        .each(|row| {
            let name = row.owned(0)?;
            let has_access = row.is(4).unwrap_or(false);
            let (role, owner) = (row.text(5)?, row.text(6)?);
            let info = SchemaInfo {
                is_system: (name.starts_with("pg_") && !row.is(1)?) || name == "information_schema",
                tables: Some(row.number(2).unwrap_or(0)),
                comment: row.text(3).map(Into::into),
                no_access: (!has_access).then(|| NoAccess {
                    role: role.into(),
                    owner: owner.into(),
                    remedy: format!(
                        "GRANT USAGE ON SCHEMA {} TO {};",
                        quote_name(&name),
                        quote_name(role)
                    )
                    .into(),
                }),
                name,
            };
            schemas.push((row.number::<u32>(7)?, info));
            Some(())
        })
        .await?;

    let mut path = Vec::new();
    answers
        .each(|row| {
            path.push(row.owned(0)?);
            Some(())
        })
        .await?;
    answers.finish().await?;
    let theirs = count_tables(extensions).await?;
    end.finish().await?;
    asker.expect_no_cancel()?;

    let without_theirs = schemas.into_iter().map(|(number, mut info)| {
        let theirs = theirs.get(&number).copied().unwrap_or(0);
        info.tables = info.tables.map(|all| all.saturating_sub(theirs));
        info
    });
    let mut schemas: Vec<_> = without_theirs.collect();
    schemas.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    // It is from a moment later, when another schema may exist.
    path.retain(|name| {
        let found = schemas.binary_search_by(|schema| schema.name.cmp(name));
        found.is_ok_and(|at| schemas[at].no_access.is_none())
    });
    Ok(SchemaList { schemas, path })
}

async fn count_tables(mut answers: Answers<'_>) -> Result<HashMap<u32, u64>, RunError> {
    let mut counts = HashMap::new();
    let end = answers.each(|row| {
        counts.insert(row.number(0)?, row.number(1)?);
        Some(())
    });
    unless_forbidden(end.await)?;
    Ok(counts)
}

/// What a schema shows at first sight.
pub(super) struct Opened {
    pub number: u32,
    /// The types that take no NULL. A column of such a type takes none either, whatever is written at the column.
    pub strict_domains: HashSet<u32>,
    pub extensions: Extensions,
    /// In no order.
    pub tables: Vec<Entry>,
}

/// Begins the transaction in which everything else about the schema is read.
pub(super) async fn open(asker: &Asker<'_>, name: &str) -> Result<Opened, RunError> {
    // A zero byte would end the whole text. Nothing else in a name can end a string in which quotes are doubled, because
    // the transaction begins with the setting that decides about that.
    if name.contains('\0') {
        return Err(does_not_exist(name));
    }
    let literal = format!("'{}'", name.replace('\'', "''"));
    let beginning = asker.begin().await?;
    let schema = asker.ask(&find(&literal)).await?;
    let domains = asker.ask(STRICT_DOMAINS).await?;
    let members = asker.ask(MEMBERS).await?;
    let tables = asker.ask(&list(&literal)).await?;
    beginning.read().await?;
    let number = read_schema(schema, name).await?;
    let strict_domains = read_domains(domains).await?;
    let extensions = read_members(members).await?;
    let tables = read_list(tables, &extensions).await?;
    Ok(Opened {
        number,
        strict_domains,
        extensions,
        tables,
    })
}

fn find(literal: &str) -> String {
    format!(
        r#"
SELECT n.oid, pg_catalog.has_schema_privilege(n.oid, 'USAGE')
FROM pg_catalog.pg_namespace AS n
WHERE n.nspname OPERATOR(pg_catalog.=) {literal}::pg_catalog.text AND NOT pg_catalog.pg_is_other_temp_schema(n.oid)
"#
    )
}

/// Its number if it is open to the role, and otherwise why not.
async fn read_schema(mut answers: Answers<'_>, name: &str) -> Result<u32, RunError> {
    let mut schema = None;
    let end = answers.each(|row| {
        schema = Some((row.number(0)?, row.is(1).unwrap_or(false)));
        Some(())
    });
    match end.await {
        // The encoding of the database has no such letters, so nothing in there can have this name.
        Err(RunError::Database(said)) if said.code == SqlState::UNTRANSLATABLE_CHARACTER.code() => {
            return Err(does_not_exist(name));
        }
        end => end?,
    }
    match schema {
        None => Err(does_not_exist(name)),
        Some((_, false)) => Err(no_access(name)),
        Some((number, true)) => Ok(number),
    }
}

/// Also those that are made of such a domain. Behind a savepoint, because somebody can take away the right to read
/// types, and that is no reason to show no tables.
const STRICT_DOMAINS: &str = r#"
SAVEPOINT tables;

WITH RECURSIVE strict AS (
    SELECT t.oid FROM pg_catalog.pg_type AS t
    WHERE t.typtype OPERATOR(pg_catalog.=) 'd'::pg_catalog."char" AND t.typnotnull
    UNION
    SELECT t.oid FROM strict AS s JOIN pg_catalog.pg_type AS t ON t.typbasetype OPERATOR(pg_catalog.=) s.oid
    WHERE t.typtype OPERATOR(pg_catalog.=) 'd'::pg_catalog."char"
)
SELECT s.oid FROM strict AS s
"#;

async fn read_domains(mut answers: Answers<'_>) -> Result<HashSet<u32>, RunError> {
    let mut domains = HashSet::new();
    let end = answers.each(|row| {
        domains.insert(row.number(0)?);
        Some(())
    });
    unless_forbidden(end.await)?;
    Ok(domains)
}

/// For what is good to know and not needed.
fn unless_forbidden(end: Result<(), RunError>) -> Result<(), RunError> {
    match end {
        Err(RunError::Database(said)) if said.cause == Some(DatabaseCause::MissingPrivilege) => {
            Ok(())
        }
        end => end,
    }
}

/// Of the whole database, because that is one short question, and there are never many extensions. Behind the savepoint
/// for the same reason as the domains, and first back to it, because those could have failed.
const MEMBERS: &str = r#"
ROLLBACK TO tables;

SELECT CASE WHEN d.classid OPERATOR(pg_catalog.=) 'pg_catalog.pg_class'::pg_catalog.regclass THEN 'relation'
            WHEN d.classid OPERATOR(pg_catalog.=) 'pg_catalog.pg_proc'::pg_catalog.regclass THEN 'function'
            ELSE 'type' END,
       d.objid, e.extname
FROM pg_catalog.pg_extension AS e
JOIN pg_catalog.pg_depend AS d
  ON d.refclassid OPERATOR(pg_catalog.=) 'pg_catalog.pg_extension'::pg_catalog.regclass
 AND d.refobjid OPERATOR(pg_catalog.=) e.oid
WHERE d.deptype OPERATOR(pg_catalog.=) 'e'::pg_catalog."char"
  AND d.classid OPERATOR(pg_catalog.=)
      ANY ('{pg_catalog.pg_class,pg_catalog.pg_proc,pg_catalog.pg_type}'::pg_catalog.regclass[])
"#;

/// Which extension brought what.
#[derive(Default)]
pub(super) struct Extensions(HashMap<(Thing, u32), String>);

/// What has a number of its own. A table and a function can have the same one.
#[derive(PartialEq, Eq, Hash)]
pub(super) enum Thing {
    Relation,
    Function,
    Type,
}

impl Extensions {
    pub fn of(&self, thing: Thing, number: u32) -> Option<String> {
        self.0.get(&(thing, number)).cloned()
    }
}

async fn read_members(mut answers: Answers<'_>) -> Result<Extensions, RunError> {
    let mut members = Extensions::default();
    let end = answers.each(|row| {
        let thing = match row.text(0)? {
            "relation" => Thing::Relation,
            "function" => Thing::Function,
            _ => Thing::Type,
        };
        members.0.insert((thing, row.number(1)?), row.owned(2)?);
        Some(())
    });
    unless_forbidden(end.await)?;
    Ok(members)
}

/// A partition is only with its parent, also if that one is in another schema. Asked for by the name of the schema, so
/// that nobody has to wait for its number first.
fn list(literal: &str) -> String {
    format!(
        r#"
ROLLBACK TO tables;

SELECT c.oid, c.relname, c.relkind, {ROWS}
FROM pg_catalog.pg_class AS c
WHERE c.relnamespace OPERATOR(pg_catalog.=) (
          SELECT n.oid FROM pg_catalog.pg_namespace AS n
          WHERE n.nspname OPERATOR(pg_catalog.=) {literal}::pg_catalog.text
      )
  AND c.relkind OPERATOR(pg_catalog.=) ANY ('{{r,p,f,v,m}}'::pg_catalog."char"[])
  AND NOT c.relispartition
"#
    )
}

async fn read_list(
    mut answers: Answers<'_>,
    extensions: &Extensions,
) -> Result<Vec<Entry>, RunError> {
    let mut tables = Vec::new();
    answers
        .each(|row| {
            let number = row.number(0)?;
            tables.push(Entry {
                number,
                extension: extensions.of(Thing::Relation, number),
                name: row.owned(1)?,
                kind: match row.text(2)? {
                    "v" => RelationKind::View,
                    "m" => RelationKind::MaterializedView,
                    "f" => RelationKind::ForeignTable,
                    _ => RelationKind::Table,
                },
                rows: row.number(3),
            });
            Some(())
        })
        .await?;
    Ok(tables)
}

/// How many rows the server believes a relation `c` has. It writes -1 as long as it has never counted. Something that
/// is no number of rows is not known either, because the owner of a table can write anything there from 18 on.
pub(super) const ROWS: &str = "\
CASE WHEN c.relkind OPERATOR(pg_catalog.<>) 'v'::pg_catalog.\"char\"
      AND c.reltuples OPERATOR(pg_catalog.>=) 0::pg_catalog.float4
      AND c.reltuples OPERATOR(pg_catalog.<) 1e15::pg_catalog.float4
     THEN c.reltuples::pg_catalog.int8 END";

fn does_not_exist(name: &str) -> RunError {
    ours(
        SqlState::INVALID_SCHEMA_NAME,
        format!("schema \"{name}\" does not exist"),
        name,
        DatabaseCause::DoesNotExist,
    )
}

pub(super) fn no_such_relation(schema: &str, name: &str) -> RunError {
    ours(
        SqlState::UNDEFINED_TABLE,
        format!("relation \"{schema}.{name}\" does not exist"),
        schema,
        DatabaseCause::DoesNotExist,
    )
}

fn no_access(name: &str) -> RunError {
    ours(
        SqlState::INSUFFICIENT_PRIVILEGE,
        format!("permission denied for schema {name}"),
        name,
        DatabaseCause::MissingPrivilege,
    )
}

/// What the server says when a statement names such a thing.
fn ours(code: SqlState, message: String, schema: &str, cause: DatabaseCause) -> RunError {
    DatabaseError {
        code: code.code().to_owned(),
        message,
        detail: None,
        hint: None,
        position: None,
        schema: Some(schema.to_owned()),
        table: None,
        column: None,
        constraint: None,
        cause: Some(cause),
        ran: false,
    }
    .into()
}
