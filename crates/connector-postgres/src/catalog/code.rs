//! Functions and types. Each of the two can fail alone, such as when somebody took away the right to read `pg_proc`.

use tandem_connector_api::{
    CatalogPart, CatalogSink, Function, Listed, RunError, TypeKind, UserType,
};

use super::ask::{Answers, Asker, Row};
use super::is_cancelled;

/// Aggregates, window functions and procedures too. The types that a function takes are written like the server writes
/// them in `DROP FUNCTION`, and with them it is the only one of its name.
fn functions(schema: u32) -> String {
    format!(
        r#"
SELECT p.proname,
       pg_catalog.oidvectortypes(p.proargtypes),
       p.prokind OPERATOR(pg_catalog.=) 'p'::pg_catalog."char",
       pg_catalog.pg_get_function_result(p.oid),
       d.description
FROM pg_catalog.pg_proc AS p
LEFT JOIN pg_catalog.pg_description AS d
       ON d.objoid OPERATOR(pg_catalog.=) p.oid
      AND d.classoid OPERATOR(pg_catalog.=) 'pg_catalog.pg_proc'::pg_catalog.regclass
WHERE p.pronamespace OPERATOR(pg_catalog.=) {schema}::pg_catalog.oid
"#
    )
}

/// Every table, view and sequence has a type of its name, which nobody created. So does every type for its arrays, and
/// every range for several of them.
fn types(schema: u32) -> String {
    format!(
        r#"
SELECT t.typname, t.typtype, d.description
FROM pg_catalog.pg_type AS t
LEFT JOIN pg_catalog.pg_class AS c ON c.oid OPERATOR(pg_catalog.=) t.typrelid
LEFT JOIN pg_catalog.pg_description AS d
       ON d.objoid OPERATOR(pg_catalog.=) t.oid
      AND d.classoid OPERATOR(pg_catalog.=) 'pg_catalog.pg_type'::pg_catalog.regclass
WHERE t.typnamespace OPERATOR(pg_catalog.=) {schema}::pg_catalog.oid
  AND (t.typtype OPERATOR(pg_catalog.=) ANY ('{{e,d,r}}'::pg_catalog."char"[])
       OR c.relkind OPERATOR(pg_catalog.=) 'c'::pg_catalog."char")
"#
    )
}

/// The questions are on their way, and behind them the end of the transaction.
pub(super) struct Rest<'a> {
    asker: &'a Asker<'a>,
    functions: Answers<'a>,
    back: Answers<'a>,
    types: Answers<'a>,
    end: Answers<'a>,
}

pub(super) async fn ask<'a>(asker: &'a Asker<'a>, schema: u32) -> Result<Rest<'a>, RunError> {
    // The patience of a page is not for these. They need nobody's table.
    let functions = format!(
        "SET LOCAL lock_timeout = 0; SAVEPOINT functions; {}",
        functions(schema)
    );
    Ok(Rest {
        asker,
        functions: asker.ask(&functions).await?,
        // Also out of an error, so that the types can be read.
        back: asker.ask("ROLLBACK TO functions").await?,
        types: asker.ask(&types(schema)).await?,
        end: asker.ask("ROLLBACK").await?,
    })
}

impl Rest<'_> {
    pub async fn read(mut self, found: &mut dyn CatalogSink) -> Result<(), RunError> {
        let mut functions = listed(&mut self.functions, function).await?;
        if let Ok(all) = &mut functions {
            all.sort_unstable_by(|a, b| (&a.name, &a.arguments).cmp(&(&b.name, &b.arguments)));
        }
        drop(self.functions);
        self.back.finish().await?;

        let mut types = listed(&mut self.types, user_type).await?;
        if let Ok(all) = &mut types {
            all.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        }
        drop(self.types);
        self.end.finish().await?;
        self.asker.expect_no_cancel()?;
        found.take(CatalogPart::Functions(functions));
        found.take(CatalogPart::Types(types));
        Ok(())
    }
}

/// `row` makes `None` of a row that is not what we asked for, and `Some(None)` of one that tells of nothing.
async fn listed<T: Send>(
    answers: &mut Answers<'_>,
    row: fn(&Row) -> Option<Option<T>>,
) -> Result<Listed<T>, RunError> {
    let mut list = Vec::new();
    let end = answers
        .each(|next| {
            list.extend(row(next)?);
            Some(())
        })
        .await;
    match end {
        Ok(()) => Ok(Ok(list)),
        Err(RunError::Database(said)) if !is_cancelled(&said) => Ok(Err(said)),
        Err(error) => Err(error),
    }
}

fn function(row: &Row) -> Option<Option<Function>> {
    let is_procedure = row.is(2)?;
    let returns = row.owned(3);
    // Somebody dropped it just now.
    if !is_procedure && returns.is_none() {
        return Some(None);
    }
    Some(Some(Function {
        name: row.owned(0)?,
        arguments: row.owned(1)?,
        returns,
        comment: row.text(4).map(Into::into),
    }))
}

fn user_type(row: &Row) -> Option<Option<UserType>> {
    Some(Some(UserType {
        name: row.owned(0)?,
        kind: match row.text(1)? {
            "e" => TypeKind::Enum,
            "d" => TypeKind::Domain,
            "r" => TypeKind::Range,
            _ => TypeKind::Composite,
        },
        comment: row.text(2).map(Into::into),
    }))
}
