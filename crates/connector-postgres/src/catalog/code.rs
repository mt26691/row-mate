//! Functions and types. Each of the two can fail alone, such as when somebody took away the right to read `pg_proc`.

use tandem_connector_api::{
    CatalogPart, CatalogSink, Function, Listed, RunError, TypeKind, UserType,
};

use super::ask::{Answers, Asker, Row};
use super::is_cancelled;
use super::schemas::{Extensions, Thing};

/// Aggregates, window functions and procedures too. The types that a function takes are written like the server writes
/// them in `DROP FUNCTION`, and with them it is the only one of its name.
pub(super) fn functions(schema: u32) -> String {
    format!(
        r#"
SELECT p.proname,
       pg_catalog.oidvectortypes(p.proargtypes),
       p.prokind OPERATOR(pg_catalog.=) 'p'::pg_catalog."char",
       pg_catalog.pg_get_function_result(p.oid),
       d.description,
       p.oid
FROM pg_catalog.pg_proc AS p
LEFT JOIN pg_catalog.pg_description AS d
       ON d.objoid OPERATOR(pg_catalog.=) p.oid
      AND d.classoid OPERATOR(pg_catalog.=) 'pg_catalog.pg_proc'::pg_catalog.regclass
WHERE p.pronamespace OPERATOR(pg_catalog.=) {schema}::pg_catalog.oid
"#
    )
}

/// Every table, view and sequence has a type of its name, and every type one for its arrays. Nobody created those, and
/// nobody has to look for them.
///
/// Those for arrays are found with a join, because the server would look at all types for each of them otherwise.
///
/// The number is the one by which an extension knows a type. 15 and 16 know nothing of the multirange that the server made
/// with a range, so that one goes by the number of its range.
pub(super) fn types(schema: u32) -> String {
    format!(
        r#"
SELECT t.typname, t.typtype, d.description, COALESCE(r.rngtypid, t.oid)
FROM pg_catalog.pg_type AS t
LEFT JOIN pg_catalog.pg_class AS c ON c.oid OPERATOR(pg_catalog.=) t.typrelid
LEFT JOIN pg_catalog.pg_type AS e
       ON e.oid OPERATOR(pg_catalog.=) t.typelem AND e.typarray OPERATOR(pg_catalog.=) t.oid
LEFT JOIN pg_catalog.pg_range AS r ON r.rngmultitypid OPERATOR(pg_catalog.=) t.oid
LEFT JOIN pg_catalog.pg_description AS d
       ON d.objoid OPERATOR(pg_catalog.=) t.oid
      AND d.classoid OPERATOR(pg_catalog.=) 'pg_catalog.pg_type'::pg_catalog.regclass
WHERE t.typnamespace OPERATOR(pg_catalog.=) {schema}::pg_catalog.oid
  AND (t.typtype OPERATOR(pg_catalog.=) ANY ('{{e,d,r,m}}'::pg_catalog."char"[])
       OR c.relkind OPERATOR(pg_catalog.=) 'c'::pg_catalog."char"
       OR (t.typtype OPERATOR(pg_catalog.=) 'b'::pg_catalog."char" AND e.oid IS NULL))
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
    pub async fn read(
        mut self,
        extensions: &Extensions,
        found: &mut dyn CatalogSink,
    ) -> Result<(), RunError> {
        let mut functions = listed(&mut self.functions, |row| function(row, extensions)).await?;
        if let Ok(all) = &mut functions {
            all.sort_unstable_by(|a, b| (&a.name, &a.arguments).cmp(&(&b.name, &b.arguments)));
        }
        drop(self.functions);
        self.back.finish().await?;

        let mut types = listed(&mut self.types, |row| user_type(row, extensions)).await?;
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
    row: impl Fn(&Row) -> Option<Option<T>> + Send,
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

fn function(row: &Row, extensions: &Extensions) -> Option<Option<Function>> {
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
        extension: extensions.of(Thing::Function, row.number(5)?),
    }))
}

fn user_type(row: &Row, extensions: &Extensions) -> Option<Option<UserType>> {
    Some(Some(UserType {
        name: row.owned(0)?,
        kind: match row.text(1)? {
            "e" => TypeKind::Enum,
            "d" => TypeKind::Domain,
            "r" => TypeKind::Range,
            "m" => TypeKind::Multirange,
            "b" => TypeKind::Base,
            _ => TypeKind::Composite,
        },
        comment: row.text(2).map(Into::into),
        extension: extensions.of(Thing::Type, row.number(3)?),
    }))
}
