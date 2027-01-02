//! Which tables run code of somebody's own as soon as they are read, because of what is attached to them.
//!
//! While it plans, the server works out every call that needs no row, in all expressions of a table: of its indexes, its
//! extended statistics, its checks and its partition key. Before that it writes simple SQL functions into the expression,
//! so what stands inside them runs too. The condition of an index can also be tried on each row that the index has found,
//! although the statement does not name it.
//!
//! PostgreSQL wants only immutable functions in most of these places, but that is the word of whoever wrote the function.

use std::collections::{BTreeMap, BTreeSet};

use tokio_postgres::{Error, SimpleQueryRow};

use super::allowed::{BY_NUMBER, SEARCH};
use super::loading::{array, ask, is_of_extension, is_true, number, text};
use crate::session::PostgresSession;
use crate::tree::{Kind, Label, Node, Value, read_expression};

/// The expressions of the tables in `of_users`, of those below them, and of the keys by which those above them are
/// divided: a partition is checked against its bounds. Only the ones that name something a user can have made, or a
/// function of the server that leads to it.
///
/// A row without an expression names the types by which a table is divided, as far as somebody has made them.
pub(super) fn expressions(of_users: &str) -> String {
    let leading = leading();
    format!(
        "WITH RECURSIVE below(asked, member) AS (
  SELECT number, number FROM unnest({of_users}::oid[]) number
  UNION SELECT below.asked, i.inhrelid FROM below JOIN pg_inherits i ON i.inhparent = below.member
),
above(asked, member) AS (
  SELECT i.inhrelid, i.inhparent FROM pg_inherits i WHERE i.inhrelid = ANY ({of_users}::oid[])
  UNION SELECT above.asked, i.inhparent FROM above JOIN pg_inherits i ON i.inhrelid = above.member
),
attached(asked, member, on_rows, tree) AS (
  SELECT below.asked, below.member, one.on_rows, one.tree FROM below CROSS JOIN LATERAL (
      SELECT true, indpred::text FROM pg_index WHERE indrelid = below.member AND indpred IS NOT NULL
    UNION ALL SELECT false, indexprs::text FROM pg_index WHERE indrelid = below.member AND indexprs IS NOT NULL
    UNION ALL SELECT false, conbin::text FROM pg_constraint WHERE conrelid = below.member AND contype = 'c'
    UNION ALL SELECT false, stxexprs::text FROM pg_statistic_ext WHERE stxrelid = below.member AND stxexprs IS NOT NULL
  ) one(on_rows, tree)
  UNION ALL SELECT key.asked, key.member, false, p.partexprs::text
    FROM (SELECT * FROM below UNION SELECT * FROM above) key JOIN pg_partitioned_table p ON p.partrelid = key.member
    WHERE p.partexprs IS NOT NULL
)
SELECT DISTINCT asked, on_rows, tree,
  ARRAY(SELECT a.attnum FROM pg_attribute a WHERE a.attrelid = attached.member AND a.attgenerated = 'v' AND a.attnum > 0)
FROM attached
WHERE tree LIKE '%{{ROWCOMPAREEXPR %' OR EXISTS (
  SELECT FROM regexp_matches(tree, ':(funcid|opno|\\w*type|\\w*typeid) (\\d+)', 'g') named(found)
  WHERE found[2]::oid >= 16384 OR found[1] = 'funcid' AND found[2]::oid IN (SELECT oid FROM pg_proc p WHERE {leading}))
UNION ALL SELECT below.asked, false, NULL, array_agg(DISTINCT a.atttypid::int8)
FROM below JOIN pg_partitioned_table p ON p.partrelid = below.member
  JOIN pg_attribute a ON a.attrelid = below.member AND a.attnum = ANY (p.partattrs::int2[])
WHERE a.atttypid >= 16384 GROUP BY below.asked"
    )
}

/// Whether the function `p` of the server itself can run what somebody has put behind a number or a name.
fn leading() -> String {
    let quoted = |names: &[&str]| {
        let names = names.iter().map(|name| format!("'{name}'"));
        names.collect::<Vec<_>>().join(", ")
    };
    let (by_number, search) = (quoted(&BY_NUMBER), quoted(&SEARCH));
    format!(
        "p.oid < 16384 AND p.provolatile = 'i' AND CASE WHEN p.proname IN ({search})
    THEN EXISTS (SELECT FROM pg_ts_template WHERE oid >= 16384) OR EXISTS (SELECT FROM pg_ts_parser WHERE oid >= 16384)
    ELSE p.proargtypes::oid[] && ARRAY(SELECT oid FROM pg_type WHERE oid < 16384 AND typname ~ '^(oid|oidvector|reg.*)$')
      AND p.oid::regprocedure::text NOT IN ({by_number}) END"
    )
}

/// What is somebody's own among what the expressions name: neither of the server nor of an extension. We trust what an
/// administrator has installed.
///
/// An SQL function hides something if the name of a function or a type of somebody's own stands in it, or the sign of such
/// an operator, or a word that brings an operator along. Such a type runs code when two values of it are compared, or
/// when one is made from a text.
fn owners(functions: &str, operators: &str, types: &str) -> String {
    let leading = leading();
    let [function, class, type_, range] = [
        ("pg_proc", "p.oid"),
        ("pg_opclass", "o.oid"),
        ("pg_type", "t.oid"),
        ("pg_type", "r.rngtypid"),
    ]
    .map(|(catalog, object)| is_of_extension(catalog, object));
    format!(
        "WITH RECURSIVE own(number, name) AS MATERIALIZED (
  SELECT p.oid, lower(p.proname::text COLLATE \"C\") FROM pg_proc p WHERE p.oid >= 16384 AND NOT {function} OR {leading}
),
holds(number, part) AS MATERIALIZED (
  SELECT oid, typelem FROM pg_type WHERE typcategory = 'A' AND typelem >= 16384
  UNION ALL SELECT oid, typbasetype FROM pg_type WHERE typbasetype >= 16384
  UNION ALL SELECT rngtypid, rngsubtype FROM pg_range WHERE rngsubtype >= 16384
  UNION ALL SELECT rngmultitypid, rngtypid FROM pg_range WHERE rngtypid >= 16384
  UNION ALL SELECT c.reltype, a.atttypid FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid
    WHERE a.atttypid >= 16384 AND a.attnum > 0 AND NOT a.attisdropped AND c.reltype <> 0
),
own_type(number, by_order) AS (
  SELECT o.opcintype, true FROM pg_opclass o WHERE o.opcdefault AND o.opcmethod IN (403, 405) AND o.oid >= 16384 AND NOT {class}
  UNION SELECT r.rngtypid, true FROM pg_range r
    WHERE (r.rngcanonical::oid >= 16384 OR r.rngsubdiff::oid >= 16384 OR r.rngsubopc >= 16384) AND NOT {range}
  UNION SELECT t.oid, true FROM pg_type t WHERE t.typtype = 'b' AND t.oid >= 16384 AND NOT {type_}
    AND NOT EXISTS (SELECT FROM pg_type of_it WHERE of_it.typarray = t.oid)
  UNION SELECT contypid, false FROM pg_constraint WHERE contype = 'c' AND contypid >= 16384
  UNION SELECT holds.number, own_type.by_order FROM own_type JOIN holds ON holds.part = own_type.number
),
name(name) AS MATERIALIZED (
  SELECT name FROM own UNION SELECT lower(t.typname::text COLLATE \"C\") FROM own_type JOIN pg_type t ON t.oid = own_type.number
),
code(number, is_own, is_sql, hides) AS MATERIALIZED (
  SELECT p.oid, p.oid IN (SELECT number FROM own), l.lanname = 'sql', p.oid IN (SELECT number FROM own) AND l.lanname = 'sql' AND (
      strpos(inside.text, 'u&\"') > 0
      OR EXISTS (SELECT FROM name WHERE CASE WHEN name ~ '^[a-z0-9_$]+$' THEN name = ANY (inside.words)
                                        ELSE strpos(name, '\"') > 0 OR strpos(inside.text, name) > 0 END)
      OR EXISTS (SELECT FROM pg_operator o JOIN own ON own.number = o.oprcode WHERE strpos(inside.text, o.oprname::text) > 0
                 OR o.oprname IN ('=', '<>', '<', '>', '<=', '>=', '~', '!~', '~~', '!~~', '~~*', '!~~*')
                   AND inside.words && ARRAY['in', 'between', 'like', 'ilike', 'similar', 'case', 'nullif', 'distinct']))
  FROM pg_proc p JOIN pg_language l ON l.oid = p.prolang
    CROSS JOIN LATERAL (SELECT lower(coalesce(pg_get_function_sqlbody(p.oid), p.prosrc) COLLATE \"C\")) body(text)
    CROSS JOIN LATERAL (SELECT body.text, regexp_split_to_array(body.text, '[^a-z0-9_$]+')) inside(text, words)
  WHERE p.oid = ANY ({functions}::oid[]) OR p.oid IN (SELECT oprcode FROM pg_operator WHERE oid = ANY ({operators}::oid[]))
)
SELECT 'function', number, is_own, is_sql, hides FROM code WHERE number = ANY ({functions}::oid[])
UNION ALL SELECT 'operator', o.oid, is_own, is_sql, hides FROM pg_operator o JOIN code ON code.number = o.oprcode
  WHERE o.oid = ANY ({operators}::oid[])
UNION ALL SELECT 'type', number, bool_or(by_order), NULL, NULL FROM own_type WHERE number = ANY ({types}::oid[]) GROUP BY number"
    )
}

/// What is known of a function, also of the one behind an operator.
#[derive(Clone, Copy)]
struct Code {
    is_own: bool,
    is_sql: bool,
    hides: bool,
}

/// Nobody knows such a function.
const ABSENT: Code = Code {
    is_own: true,
    is_sql: true,
    hides: true,
};

#[derive(Default)]
struct Owners {
    functions: BTreeMap<u32, Code>,
    operators: BTreeMap<u32, Code>,
    /// With whether comparing two values runs such code.
    types: BTreeMap<u32, bool>,
}

/// What the trees name, by number.
#[derive(Default)]
struct Named {
    functions: BTreeSet<u32>,
    operators: BTreeSet<u32>,
    types: BTreeSet<u32>,
}

/// The tables among those asked for that run such code. `rows` is the answer to [`expressions`].
pub(super) async fn that_run(
    session: &PostgresSession,
    rows: &[SimpleQueryRow],
) -> Result<BTreeSet<u32>, Error> {
    let mut run = BTreeSet::new();
    let mut named = Named::default();
    let mut trees = Vec::new();
    for row in rows {
        let (table, on_rows) = (number(row, 0), is_true(row, 1));
        let numbers: BTreeSet<i64> = text(row, 3)
            .trim_matches(['{', '}'])
            .split(',')
            .filter_map(|number| number.parse().ok())
            .collect();
        match row.get(2).map(read_expression) {
            Some(Ok(nodes)) => {
                nodes.iter().for_each(|node| named.add(node));
                trees.push((table, on_rows, numbers, nodes));
            }
            // What we cannot read can name anything.
            Some(Err(_)) => drop(run.insert(table)),
            None => {
                let types = numbers
                    .iter()
                    .filter_map(|number| u32::try_from(*number).ok());
                named.types.extend(types);
                trees.push((table, on_rows, numbers, Vec::new()));
            }
        }
    }
    if trees.is_empty() {
        return Ok(run);
    }
    let owners = Owners::ask(session, &named).await?;
    for (table, on_rows, numbers, nodes) in trees {
        let runs = if nodes.is_empty() {
            let mut types = numbers
                .iter()
                .filter_map(|number| u32::try_from(*number).ok());
            types.any(|number| owners.types.get(&number) == Some(&true))
        } else {
            let expression = Expression {
                owners: &owners,
                virtual_columns: &numbers,
                on_rows,
            };
            nodes.iter().any(|node| expression.runs(node))
        };
        if runs {
            run.insert(table);
        }
    }
    Ok(run)
}

impl Named {
    fn add(&mut self, node: &Node<'_>) {
        for (label, _, value) in node.fields() {
            match (label, value) {
                (Label::funcid, _) => drop(self.functions.insert(node.number(*label))),
                (Label::opno, _) => drop(self.operators.insert(node.number(*label))),
                (Label::opnos, _) => self.operators.extend(node.numbers(*label)),
                _ if names_a_type(*label) => drop(self.types.insert(node.number(*label))),
                _ => {}
            }
            inside(value).for_each(|node| self.add(node));
        }
    }
}

fn names_a_type(label: Label) -> bool {
    label.name().ends_with("type") || label.name().ends_with("typeid")
}

fn inside<'n, 'a>(value: &'n Value<'a>) -> impl Iterator<Item = &'n Node<'a>> {
    let list = match value {
        Value::List(values) => &values[..],
        _ => &[],
    };
    let nodes = list.iter().filter_map(Value::as_node);
    value.as_node().into_iter().chain(nodes)
}

impl Owners {
    async fn ask(session: &PostgresSession, named: &Named) -> Result<Self, Error> {
        let [functions, operators, types] =
            [&named.functions, &named.operators, &named.types].map(array);
        let answers = ask(session, &owners(&functions, &operators, &types)).await?;
        let mut owners = Self::default();
        for row in answers.iter().flatten() {
            let this = number(row, 1);
            let code = Code {
                is_own: is_true(row, 2),
                is_sql: is_true(row, 3),
                hides: is_true(row, 4),
            };
            match row.get(0) {
                Some("function") => drop(owners.functions.insert(this, code)),
                Some("operator") => drop(owners.operators.insert(this, code)),
                _ => drop(owners.types.insert(this, is_true(row, 2))),
            }
        }
        Ok(owners)
    }
}

struct Expression<'o> {
    owners: &'o Owners,
    /// The server replaces these with what computes them, which can be a constant.
    virtual_columns: &'o BTreeSet<i64>,
    /// It can be tried on rows.
    on_rows: bool,
}

impl Expression<'_> {
    /// Whether the server runs code of somebody's own for this, or for something in it, before or while it reads.
    fn runs(&self, node: &Node<'_>) -> bool {
        let called = self.called(node).is_some_and(|code| {
            let waits = || node.nodes(Label::args).any(|argument| self.waits(argument));
            code.is_own && (self.on_rows || code.hides || !waits())
        });
        let is_own = |number| {
            let code = self.owners.operators.get(&number);
            code.is_none_or(|code| code.is_own)
        };
        let compares = node.kind == Kind::ROWCOMPAREEXPR && node.numbers(Label::opnos).any(is_own);
        let mut labels = node.fields().iter().map(|(label, ..)| *label);
        let makes = labels.any(|label| {
            names_a_type(label) && self.owners.types.contains_key(&node.number(label))
        });
        called
            || compares
            || makes && !self.waits(node)
            || (node.fields().iter()).any(|(.., value)| inside(value).any(|node| self.runs(node)))
    }

    /// The function that a node calls, if it calls one.
    fn called(&self, node: &Node<'_>) -> Option<Code> {
        let known = match node.kind {
            Kind::FUNCEXPR => self.owners.functions.get(&node.number(Label::funcid)),
            Kind::OPEXPR | Kind::DISTINCTEXPR | Kind::NULLIFEXPR | Kind::SCALARARRAYOPEXPR => {
                self.owners.operators.get(&node.number(Label::opno))
            }
            _ => return None,
        };
        Some(known.copied().unwrap_or(ABSENT))
    }

    /// Whether the server cannot work this out before it has a row. Everything that is not here counts as worked out.
    fn waits(&self, node: &Node<'_>) -> bool {
        let one = |label| node.node(label).is_some_and(|node| self.waits(node));
        let some = |label| node.nodes(label).any(|node| self.waits(node));
        match node.kind {
            Kind::VAR => {
                let column = node.number(Label::varattno);
                // Zero is the whole row.
                self.virtual_columns.is_empty()
                    || column != 0 && !self.virtual_columns.contains(&column)
            }
            Kind::RELABELTYPE
            | Kind::COLLATEEXPR
            | Kind::COERCEVIAIO
            | Kind::ARRAYCOERCEEXPR
            | Kind::COERCETODOMAIN => one(Label::arg),
            Kind::FIELDSELECT => {
                let arg = node.node(Label::arg);
                arg.is_some_and(|arg| arg.kind == Kind::VAR && self.waits(arg))
            }
            // The first that is not NULL ends it.
            Kind::COALESCEEXPR => {
                let first = node.nodes(Label::args).next();
                first.is_some_and(|first| self.waits(first))
            }
            Kind::ARRAYEXPR => some(Label::elements),
            Kind::ROWEXPR | Kind::MINMAXEXPR => some(Label::args),
            // With a NULL among its arguments most are NULL, and an SQL function can leave arguments out.
            _ => {
                let is_value = |node: &Node<'_>| {
                    node.kind == Kind::CONST && node.word(Label::constisnull) == Some("false")
                };
                let mut all = node.nodes(Label::args);
                self.called(node).is_some_and(|code| !code.is_sql)
                    && some(Label::args)
                    && all.all(|argument| is_value(argument) || self.waits(argument))
            }
        }
    }
}
