//! The partitions of partitioned tables, and theirs.

use std::collections::{BTreeMap, HashMap};

use tandem_connector_api::{KeyPart, Partition, Partitions, Relation, RelationRef, RunError};

use super::NOT_READ;
use super::ask::Answers;
use super::page::with_columns;
use super::schemas::ROWS;

/// One question for all levels. A partitioned table has a row for each column by which it is divided, and a partition
/// without partitions has one. `pg_partition_tree` would do the same, but it locks every partition.
pub(super) fn question(these: &str, has_expressions: bool) -> String {
    let by = with_columns("p.partexprs", "p.partrelid");
    format!(
        r#"
WITH RECURSIVE tree AS (
    SELECT p.partrelid AS number, 0::pg_catalog.oid AS parent, 0 AS level
    FROM pg_catalog.pg_partitioned_table AS p
    WHERE p.partrelid OPERATOR(pg_catalog.=) {these}
    UNION ALL
    SELECT i.inhrelid, i.inhparent, t.level OPERATOR(pg_catalog.+) 1
    FROM tree AS t
    JOIN pg_catalog.pg_inherits AS i ON i.inhparent OPERATOR(pg_catalog.=) t.number
)
SELECT t.number, t.parent, t.level, n.nspname, c.relname,
       CASE WHEN {has_expressions} THEN pg_catalog.pg_get_expr(c.relpartbound, 0::pg_catalog.oid, true) END,
       {ROWS}, k.at, a.attname,
       CASE WHEN {has_expressions} AND k.number OPERATOR(pg_catalog.=) 0 THEN {by} END
FROM tree AS t
JOIN pg_catalog.pg_class AS c ON c.oid OPERATOR(pg_catalog.=) t.number
JOIN pg_catalog.pg_namespace AS n ON n.oid OPERATOR(pg_catalog.=) c.relnamespace
LEFT JOIN pg_catalog.pg_partitioned_table AS p ON p.partrelid OPERATOR(pg_catalog.=) t.number
LEFT JOIN LATERAL pg_catalog.unnest(p.partattrs::pg_catalog.int2[]) WITH ORDINALITY AS k (number, at) ON true
LEFT JOIN pg_catalog.pg_attribute AS a
       ON a.attrelid OPERATOR(pg_catalog.=) t.number AND a.attnum OPERATOR(pg_catalog.=) k.number
"#
    )
}

/// A table of the tree before its partitions stand with it.
struct Half {
    parent: u32,
    partition: Partition,
    /// A name, or `None` for an expression.
    by: BTreeMap<u32, Option<String>>,
    /// The expressions of all those, with commas between them.
    expressions: Option<String>,
}

pub(super) async fn read(
    answers: &mut Answers<'_>,
    relations: &mut [Relation],
    places: &HashMap<u32, usize>,
) -> Result<(), RunError> {
    // The deepest last.
    let mut tree: BTreeMap<(u32, u32), Half> = BTreeMap::new();
    answers
        .each(|row| {
            let number = row.number(0)?;
            let partition = Partition {
                relation: RelationRef {
                    number: Some(number),
                    schema: Some(row.owned(3)?),
                    name: row.owned(4)?,
                },
                bound: row.text(5).map_or(NOT_READ, without_intro).into(),
                rows: row.number(6),
                partitions: None,
            };
            let half = tree.entry((row.number(2)?, number)).or_insert(Half {
                parent: row.number(1)?,
                partition,
                by: BTreeMap::new(),
                expressions: None,
            });
            if let Some(at) = row.number(7) {
                half.by.insert(at, row.owned(8));
                half.expressions = half.expressions.take().or(row.owned(9));
            }
            Some(())
        })
        .await?;

    // From the deepest up, so that everything below a table is complete when its turn comes.
    let mut below: HashMap<u32, Vec<Partition>> = HashMap::new();
    while let Some(((level, number), half)) = tree.pop_last() {
        let Half {
            parent,
            mut partition,
            by,
            expressions,
        } = half;
        if !by.is_empty() {
            let mut all = below.remove(&number).unwrap_or_default();
            all.sort_unstable_by(|a, b| names(a).cmp(&names(b)));
            partition.rows = sum(&all);
            let by = parts(by, expressions.as_deref());
            partition.partitions = Some(Partitions { by, all });
        }
        if level > 0 {
            below.entry(parent).or_default().push(partition);
        } else if let Some(place) = places.get(&number) {
            relations[*place].rows = partition.rows;
            relations[*place].partitions = partition.partitions;
        }
    }
    Ok(())
}

/// `FOR VALUES` stands in front of every bound but `DEFAULT`, and says nothing.
fn without_intro(bound: &str) -> &str {
    bound.strip_prefix("FOR VALUES ").unwrap_or(bound)
}

fn names(one: &Partition) -> (&str, &str) {
    let schema = one.relation.schema.as_deref();
    (&one.relation.name, schema.unwrap_or_default())
}

/// `None` if one of them is not known.
fn sum(all: &[Partition]) -> Option<u64> {
    let mut rows = all.iter().map(|one| one.rows);
    rows.try_fold(0_u64, |sum, rows| sum.checked_add(rows?))
}

fn parts(by: BTreeMap<u32, Option<String>>, expressions: Option<&str>) -> Vec<KeyPart> {
    let wanted = by.values().filter(|name| name.is_none()).count();
    let mut found = expressions.map(split).unwrap_or_default();
    // Not as we thought. All of them where the first one stands is still true, and the others say that they are missing.
    if found.len() != wanted {
        found = expressions.into_iter().collect();
    }
    let mut found = found.into_iter();
    by.into_values()
        .map(|name| match name {
            Some(name) => KeyPart::Column(name),
            None => KeyPart::Expression(found.next().unwrap_or(NOT_READ).into()),
        })
        .collect()
}

/// Cuts a list that the server wrote at the commas between its expressions. The server has no function for one of them.
/// It writes strings without `E`, and every quote inside of one twice.
fn split(list: &str) -> Vec<&str> {
    let (mut parts, mut start) = (Vec::new(), 0);
    let (mut depth, mut quote) = (0_usize, None);
    for (at, c) in list.char_indices() {
        match (quote, c) {
            (Some(open), _) if open == c => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth = depth.saturating_sub(1),
            (None, ',') if depth == 0 => {
                parts.push(list[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(list[start..].trim());
    parts
}
