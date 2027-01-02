//! Everything about some tables of one schema.

use std::collections::{BTreeMap, HashMap, HashSet};

use tandem_connector_api::{
    Column, ColumnDefault, Index, Key, KeyKind, KeyPart, Relation, RelationRef, RunError,
};

use super::ask::{Answers, Asker};
use super::{Entry, NOT_READ, partitions};

/// Asked only for what needs the table for a moment. See "No table of the human is locked" in `catalog.rs`. It should
/// never come to that, because those that somebody else has to himself are left out. He could take it in between.
const PATIENCE: &str = "SET LOCAL lock_timeout = '500ms'";

/// Tables that somebody has to himself, or waits for to have so. He stands in front of us in the queue then.
const TAKEN: &str = r#"(
    SELECT l.relation FROM pg_catalog.pg_locks AS l
    WHERE l.locktype OPERATOR(pg_catalog.=) 'relation'::pg_catalog.text
      AND l.mode OPERATOR(pg_catalog.=) 'AccessExclusiveLock'::pg_catalog.text
      AND l.database OPERATOR(pg_catalog.=) (
              SELECT d.oid FROM pg_catalog.pg_database AS d
              WHERE d.datname OPERATOR(pg_catalog.=) pg_catalog.current_database()
          )
)"#;

/// How to write out an expression with columns of `table` in it. NULL if somebody has the table to himself.
pub(super) fn with_columns(expression: &str, table: &str) -> String {
    format!(
        "CASE WHEN NOT {table} OPERATOR(pg_catalog.=) ANY {TAKEN} \
         THEN pg_catalog.pg_get_expr({expression}, {table}, true) END"
    )
}

/// The questions. `has_expressions` is whether to write out any expression at all, because nothing else can fail for
/// one table alone. The server drops a branch that can never be reached before it looks at the first row.
fn questions(tables: &[Entry], has_expressions: bool) -> String {
    let numbers: Vec<String> = tables.iter().map(|one| one.number.to_string()).collect();
    let these = format!("ANY ('{{{}}}'::pg_catalog.oid[])", numbers.join(","));
    let patience = if has_expressions {
        PATIENCE
    } else {
        "SET LOCAL lock_timeout = 0"
    };
    let generated = with_columns("d.adbin", "a.attrelid");
    let condition = with_columns("i.indpred", "i.indrelid");
    let partitions = partitions::question(&these, has_expressions);
    format!(
        r#"
{patience};

SELECT a.attrelid, a.attnum, a.attname, pg_catalog.format_type(a.atttypid, a.atttypmod), a.atttypid, a.attnotnull,
       CASE WHEN a.attidentity OPERATOR(pg_catalog.<>) ''::pg_catalog."char" THEN 'counter'
            WHEN a.attgenerated OPERATOR(pg_catalog.<>) ''::pg_catalog."char" THEN 'generated'
            WHEN a.atthasdef THEN 'expression' END,
       CASE WHEN {has_expressions} AND a.atthasdef THEN (
           SELECT CASE WHEN a.attgenerated OPERATOR(pg_catalog.=) ''::pg_catalog."char"
                       THEN pg_catalog.pg_get_expr(d.adbin, 0::pg_catalog.oid, true)
                       ELSE {generated} END
           FROM pg_catalog.pg_attrdef AS d
           WHERE d.adrelid OPERATOR(pg_catalog.=) a.attrelid AND d.adnum OPERATOR(pg_catalog.=) a.attnum
       ) END
FROM pg_catalog.pg_attribute AS a
WHERE a.attrelid OPERATOR(pg_catalog.=) {these} AND a.attnum OPERATOR(pg_catalog.>) 0 AND NOT a.attisdropped;

SELECT d.objoid, d.objsubid, d.description
FROM pg_catalog.pg_description AS d
WHERE d.objoid OPERATOR(pg_catalog.=) {these}
  AND d.classoid OPERATOR(pg_catalog.=) 'pg_catalog.pg_class'::pg_catalog.regclass;

SELECT k.conrelid, k.conname, k.contype, p.at, p.own, k.confrelid, n.nspname, c.relname, a.attname
FROM pg_catalog.pg_constraint AS k
CROSS JOIN LATERAL ROWS FROM (pg_catalog.unnest(k.conkey), pg_catalog.unnest(k.confkey)) WITH ORDINALITY
           AS p (own, other, at)
LEFT JOIN pg_catalog.pg_class AS c ON c.oid OPERATOR(pg_catalog.=) k.confrelid
LEFT JOIN pg_catalog.pg_namespace AS n ON n.oid OPERATOR(pg_catalog.=) c.relnamespace
LEFT JOIN pg_catalog.pg_attribute AS a
       ON a.attrelid OPERATOR(pg_catalog.=) k.confrelid AND a.attnum OPERATOR(pg_catalog.=) p.other
WHERE k.conrelid OPERATOR(pg_catalog.=) {these}
  AND k.conparentid OPERATOR(pg_catalog.=) 0::pg_catalog.oid
  AND (k.contype OPERATOR(pg_catalog.=) ANY ('{{p,u,f}}'::pg_catalog."char"[])
       OR (k.contype OPERATOR(pg_catalog.=) 'n'::pg_catalog."char" AND NOT k.convalidated));

SELECT i.indrelid, c.relname, m.amname, i.indisunique, i.indisvalid, i.indpred IS NOT NULL,
       CASE WHEN {has_expressions} AND p.at OPERATOR(pg_catalog.=) 1 AND i.indpred IS NOT NULL THEN {condition} END,
       p.at, p.number,
       CASE WHEN {has_expressions} AND p.number OPERATOR(pg_catalog.=) 0
                 AND NOT i.indrelid OPERATOR(pg_catalog.=) ANY {TAKEN}
            THEN pg_catalog.pg_get_indexdef(i.indexrelid, p.at::pg_catalog.int4, true) END
FROM pg_catalog.pg_index AS i
JOIN pg_catalog.pg_class AS c ON c.oid OPERATOR(pg_catalog.=) i.indexrelid
JOIN pg_catalog.pg_am AS m ON m.oid OPERATOR(pg_catalog.=) c.relam
CROSS JOIN LATERAL pg_catalog.unnest(i.indkey::pg_catalog.int2[]) WITH ORDINALITY AS p (number, at)
WHERE i.indrelid OPERATOR(pg_catalog.=) {these}
  AND i.indislive
  AND p.at OPERATOR(pg_catalog.<=) i.indnkeyatts
  AND NOT EXISTS (
      SELECT FROM pg_catalog.pg_constraint AS k
      WHERE k.conrelid OPERATOR(pg_catalog.=) i.indrelid
        AND k.conindid OPERATOR(pg_catalog.=) i.indexrelid
        AND k.contype OPERATOR(pg_catalog.=) ANY ('{{p,u}}'::pg_catalog."char"[])
  );

{partitions}
"#
    )
}

/// Questions about some tables that are on their way.
pub(super) struct Page<'a> {
    answers: Answers<'a>,
    relations: Vec<Relation>,
}

impl<'a> Page<'a> {
    pub async fn ask(
        asker: &'a Asker<'a>,
        schema: &str,
        tables: &[Entry],
        has_expressions: bool,
    ) -> Result<Self, RunError> {
        let answers = asker.ask(&questions(tables, has_expressions)).await?;
        let relations = tables.iter().map(|one| {
            let relation = RelationRef {
                number: Some(one.number),
                schema: Some(schema.to_owned()),
                name: one.name.clone(),
            };
            Relation {
                rows: one.rows,
                columns: Some(Vec::new()),
                extension: one.extension.clone(),
                ..Relation::new(relation, one.kind)
            }
        });
        Ok(Self {
            answers,
            relations: relations.collect(),
        })
    }

    /// In the order in which they were asked for. `strict` are the domains that take no NULL.
    pub async fn read(self, strict: &HashSet<u32>) -> Result<Vec<Relation>, RunError> {
        let Self {
            mut answers,
            mut relations,
        } = self;
        let numbers = relations.iter().map(|one| one.relation.number);
        let places: HashMap<u32, usize> = numbers.flatten().zip(0..).collect();

        answers
            .each(|row| {
                let text = row.text(7);
                let expression = || text.unwrap_or(NOT_READ).into();
                let columns = relations[*places.get(&row.number(0)?)?].columns.as_mut()?;
                columns.push(Column {
                    number: Some(row.number(1)?),
                    name: row.owned(2)?,
                    type_name: row.owned(3)?,
                    nullable: !(row.is(5)? || strict.contains(&row.number(4)?)),
                    default: match row.text(6) {
                        None => None,
                        Some("counter") => Some(ColumnDefault::Counter),
                        Some("generated") => Some(ColumnDefault::Generated(expression())),
                        Some(_) => Some(ColumnDefault::Expression(expression())),
                    },
                    comment: None,
                    fields: Vec::new(),
                });
                Some(())
            })
            .await?;
        for columns in relations.iter_mut().filter_map(|one| one.columns.as_mut()) {
            columns.sort_unstable_by_key(|column| column.number);
        }

        answers
            .each(|row| {
                let relation = &mut relations[*places.get(&row.number(0)?)?];
                let comment = Some(row.text(2)?.into());
                match row.number::<i32>(1)? {
                    0 => relation.comment = comment,
                    // Below 0 are columns such as `ctid`, which every table has and nobody sees.
                    number => {
                        let number = u32::try_from(number).ok();
                        if let Some(column) = number.and_then(|number| column(relation, number)) {
                            column.comment = comment;
                        }
                    }
                }
                Some(())
            })
            .await?;

        read_keys(&mut answers, &mut relations, &places).await?;
        read_indexes(&mut answers, &mut relations, &places).await?;
        partitions::read(&mut answers, &mut relations, &places).await?;
        Ok(relations)
    }
}

/// The columns are in the order of their numbers.
fn column(relation: &mut Relation, number: u32) -> Option<&mut Column> {
    let columns = relation.columns.as_mut()?;
    let at = columns.binary_search_by_key(&Some(number), |column| column.number);
    columns.get_mut(at.ok()?)
}

/// Where a relation stands on the page, whether something else than the primary key comes, and its name.
type Place = (usize, bool, String);

async fn read_keys(
    answers: &mut Answers<'_>,
    relations: &mut [Relation],
    places: &HashMap<u32, usize>,
) -> Result<(), RunError> {
    struct Half {
        kind: KeyKind,
        columns: BTreeMap<u32, (String, Option<String>)>,
    }
    let mut keys: BTreeMap<Place, Half> = BTreeMap::new();
    answers
        .each(|row| {
            let place = *places.get(&row.number(0)?)?;
            let column = column(&mut relations[place], row.number(4)?)?;
            let kind = match row.text(2)? {
                // `NOT NULL … NOT VALID`, from 18 on. The server takes no new NULL, but old ones may still be there.
                "n" => {
                    column.nullable = true;
                    return Some(());
                }
                "p" => KeyKind::Primary,
                "u" => KeyKind::Unique,
                _ => KeyKind::Foreign {
                    to: RelationRef {
                        number: row.number(5),
                        schema: Some(row.owned(6)?),
                        name: row.owned(7)?,
                    },
                    columns: Vec::new(),
                },
            };
            let place = (place, kind != KeyKind::Primary, row.owned(1)?);
            let names = (column.name.clone(), row.owned(8));
            let columns = BTreeMap::new();
            let half = keys.entry(place).or_insert(Half { kind, columns });
            half.columns.insert(row.number(3)?, names);
            Some(())
        })
        .await?;
    for ((place, _, name), half) in keys {
        let (own, others): (Vec<_>, Vec<_>) = half.columns.into_values().unzip();
        let mut kind = half.kind;
        if let KeyKind::Foreign { columns, .. } = &mut kind {
            columns.extend(others.into_iter().flatten());
        }
        relations[place].keys.push(Key {
            name,
            columns: own,
            kind,
        });
    }
    Ok(())
}

async fn read_indexes(
    answers: &mut Answers<'_>,
    relations: &mut [Relation],
    places: &HashMap<u32, usize>,
) -> Result<(), RunError> {
    struct Half {
        index: Index,
        parts: BTreeMap<u32, KeyPart>,
    }
    let mut indexes: BTreeMap<(usize, String), Half> = BTreeMap::new();
    answers
        .each(|row| {
            let place = *places.get(&row.number(0)?)?;
            let name = row.owned(1)?;
            let index = Index {
                name: name.clone(),
                parts: Vec::new(),
                unique: row.is(3)?,
                method: row.owned(2)?,
                condition: row.is(5)?.then(|| NOT_READ.into()),
                valid: row.is(4)?,
            };
            let part = match row.number(8)? {
                0 => KeyPart::Expression(row.text(9).unwrap_or(NOT_READ).into()),
                number => KeyPart::Column(column(&mut relations[place], number)?.name.clone()),
            };
            let parts = BTreeMap::new();
            let half = indexes
                .entry((place, name))
                .or_insert(Half { index, parts });
            half.parts.insert(row.number(7)?, part);
            // Only the first row has it.
            if let Some(condition) = row.text(6) {
                half.index.condition = Some(condition.into());
            }
            Some(())
        })
        .await?;
    for ((place, _), half) in indexes {
        relations[place].indexes.push(Index {
            parts: half.parts.into_values().collect(),
            ..half.index
        });
    }
    Ok(())
}
