//! Reads from the catalog what a tree names by number.

use std::collections::{BTreeMap, BTreeSet};

use tandem_connector_api::RelationRef;
use tokio_postgres::{Error, SimpleQueryMessage, SimpleQueryRow};

use super::allowed::{
    EXTENSIONS, FIRST_OF_USERS, is_function_allowed, is_immutable_allowed, masked_in_catalog,
};
use super::attached;
use super::objects::{
    Check, Column, Defined, Family, Function, Missing, Objects, Operator, Print, Relation, Row,
    Type,
};
use crate::session::PostgresSession;

/// Everything that [`Objects`] are made of, as one number. What is not in here, and matters, is locked by the look at the
/// statement, or cannot change without one of these.
///
/// A row that is changed has a new `xmin` and a new place. Inside of one transaction only the place tells.
const PRINT: &str = "\
SELECT coalesce(sum(line), 0), current_setting('server_encoding') = 'UTF8' FROM (
  SELECT hashtextextended(concat('a', a.attrelid, ' ', a.attnum, ' ', a.xmin, a.ctid), 0)
    FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid
    WHERE a.attrelid >= 16384 AND a.attnum > 0 AND c.relkind IN ('r', 'p', 'v', 'm', 'f', 'c') AND c.relpersistence <> 't'
  UNION ALL SELECT hashtextextended(concat('n', c.oid, ' ', c.relname, ' ', n.nspname, ' ', c.relpersistence), 0)
    FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE c.oid >= 16384 AND c.relkind IN ('r', 'p', 'v', 'm', 'f', 'S') AND c.relpersistence <> 't'
  UNION ALL SELECT hashtextextended(concat('i', inhrelid, ' ', inhparent, ' ', xmin, ctid), 0)
    FROM pg_inherits WHERE inhrelid >= 16384
  UNION ALL SELECT hashtextextended(concat('t', oid, ' ', xmin, ctid), 0)
    FROM pg_type WHERE oid >= 16384 AND typtype IN ('b', 'd', 'r', 'm') AND typelem = 0
  UNION ALL SELECT hashtextextended(concat('k', oid, ' ', xmin, ctid), 0)
    FROM pg_constraint WHERE (contypid <> 0 OR contype = 'c') AND oid >= 16384
  UNION ALL SELECT hashtextextended(concat('c', oid, ' ', xmin, ctid), 0) FROM pg_cast WHERE oid >= 16384
  UNION ALL SELECT hashtextextended(concat('o', oid, ' ', xmin, ctid), 0) FROM pg_opclass WHERE oid >= 16384
  UNION ALL SELECT hashtextextended(concat('f', oid, ' ', xmin, ctid), 0) FROM pg_proc WHERE oid >= 16384
  UNION ALL SELECT hashtextextended(concat('d', oid, ' ', xmin, ctid), 0) FROM pg_attrdef WHERE oid >= 16384
  UNION ALL SELECT hashtextextended(concat('w', oid, ' ', xmin, ctid), 0) FROM pg_rewrite WHERE oid >= 16384
  UNION ALL SELECT hashtextextended(concat('x', indexrelid, ' ', xmin, ctid), 0) FROM pg_index
    WHERE indexrelid >= 16384 AND (16384 <= ANY (indclass::oid[]) OR indexprs IS NOT NULL OR indpred IS NOT NULL)
  UNION ALL SELECT hashtextextended(concat('b', oid, ' ', xmin, ctid), 0) FROM pg_statistic_ext WHERE stxexprs IS NOT NULL
  UNION ALL SELECT hashtextextended(concat('e', oid, ' ', xmin, ctid), 0) FROM pg_enum WHERE oid >= 16384 AND enumlabel ~ '[[{\\\\]'
  UNION ALL SELECT hashtextextended(concat('s', oid, ' ', xmin, ctid), 0) FROM pg_ts_template WHERE oid >= 16384
  UNION ALL SELECT hashtextextended(concat('q', oid, ' ', xmin, ctid), 0) FROM pg_ts_parser WHERE oid >= 16384
) lines(line)";

/// All of it goes into a savepoint that is always taken back, so the settings are again what they were. The locks that
/// the look at the statement took are older and stay.
///
/// With this path the server writes every name with its schema, unless it is its own, and no table or function of
/// anybody else can take the place of one that we name.
pub(super) const ENTER: &str = "\
SAVEPOINT tandem_objects;
SET LOCAL search_path = pg_catalog, pg_temp;
SET LOCAL transaction_read_only = on";
pub(super) const LEAVE: &str = "\
ROLLBACK TO SAVEPOINT tandem_objects;
RELEASE SAVEPOINT tandem_objects";

/// The same for one definition, which the server can refuse.
pub(super) const ENTER_DEFINITION: &str = "SAVEPOINT tandem_definition";
pub(super) const LEAVE_DEFINITION: &str = "\
ROLLBACK TO SAVEPOINT tandem_definition;
RELEASE SAVEPOINT tandem_definition";

/// The rows of each statement.
pub(super) async fn ask(
    session: &PostgresSession,
    text: &str,
) -> Result<Vec<Vec<SimpleQueryRow>>, Error> {
    let mut answers = vec![Vec::new()];
    for message in session.client.simple_query(text).await? {
        match message {
            SimpleQueryMessage::Row(row) => {
                if let Some(rows) = answers.last_mut() {
                    rows.push(row);
                }
            }
            SimpleQueryMessage::CommandComplete(_) => answers.push(Vec::new()),
            _ => {}
        }
    }
    Ok(answers)
}

pub(super) fn text(row: &SimpleQueryRow, at: usize) -> String {
    row.get(at).unwrap_or_default().to_owned()
}

pub(super) fn number<N: std::str::FromStr + Default>(row: &SimpleQueryRow, at: usize) -> N {
    let value = row.get(at).and_then(|value| value.parse().ok());
    value.unwrap_or_default()
}

pub(super) fn is_true(row: &SimpleQueryRow, at: usize) -> bool {
    row.get(at) == Some("t")
}

/// How the server writes an array of numbers.
pub(super) fn array<N: ToString>(numbers: impl IntoIterator<Item = N>) -> String {
    let numbers: Vec<_> = numbers
        .into_iter()
        .map(|number| number.to_string())
        .collect();
    format!("'{{{}}}'", numbers.join(","))
}

/// The single columns that somebody has masked, as two arrays that belong together.
struct ByHand {
    tables: String,
    columns: String,
}

/// Whether an object belongs to an extension, whichever it is.
pub(super) fn is_of_extension(catalog: &str, object: &str) -> String {
    format!(
        "EXISTS (SELECT FROM pg_depend d WHERE d.classid = '{catalog}'::regclass AND d.objid = {object}
           AND d.refclassid = 'pg_extension'::regclass AND d.deptype = 'e')"
    )
}

/// Whether an object belongs to an extension that we know. Good enough for what only a superuser can create.
fn is_reviewed(catalog: &str, object: &str) -> String {
    let names = EXTENSIONS.map(|(name, _)| format!("'{name}'")).join(", ");
    format!(
        "EXISTS (SELECT FROM pg_depend d JOIN pg_extension e ON e.oid = d.refobjid
           WHERE d.classid = '{catalog}'::regclass AND d.objid = {object}
             AND d.refclassid = 'pg_extension'::regclass AND d.deptype = 'e' AND e.extname IN ({names}))"
    )
}

/// Whether a function of an extension is on our list, and is what the extension brought along. An aggregate has no code
/// of its own, so the functions in it have to be.
fn is_function_reviewed(function: &str) -> String {
    let named = |(extension, functions): (&str, &[&str])| {
        let functions = functions.iter();
        functions
            .map(|function| format!("'{extension} {function}'"))
            .collect::<Vec<_>>()
    };
    let all = EXTENSIONS.into_iter().flat_map(named).collect::<Vec<_>>();
    let all = all.join(", ");
    let is_listed = |function: &str| {
        format!(
            "EXISTS (SELECT FROM pg_proc f
               JOIN pg_depend d ON d.classid = 'pg_proc'::regclass AND d.objid = f.oid AND d.deptype = 'e'
               JOIN pg_extension e ON d.refclassid = 'pg_extension'::regclass AND e.oid = d.refobjid
               WHERE f.oid = {function} AND (f.prokind = 'a' OR f.prolang IN (SELECT oid FROM pg_language WHERE lanname IN ('c', 'internal')))
                 AND concat(e.extname, ' ', f.proname, '(', array_to_string(ARRAY(
                   SELECT t.typname FROM unnest(f.proargtypes) WITH ORDINALITY argument(number, at)
                     JOIN pg_type t ON t.oid = argument.number ORDER BY at), ','), ')') IN ({all}))"
        )
    };
    let (this, part) = (is_listed(function), is_listed("part.number"));
    format!(
        "({this} AND NOT EXISTS (SELECT FROM pg_aggregate a CROSS JOIN LATERAL unnest(ARRAY[a.aggtransfn, a.aggfinalfn, a.aggcombinefn,
             a.aggserialfn, a.aggdeserialfn, a.aggmtransfn, a.aggminvtransfn, a.aggmfinalfn]::oid[]) part(number)
           WHERE a.aggfnoid = {function} AND part.number <> 0 AND NOT {part}))"
    )
}

/// The state of the catalog, or `None` if this transaction does not see its changes.
pub(super) async fn print(session: &PostgresSession) -> Result<Option<Print>, Error> {
    // In any other transaction, our questions are answered as of its beginning, while the tree is always as of now.
    let isolation =
        "SELECT current_setting('transaction_isolation') IN ('read committed', 'read uncommitted')";
    let answers = ask(session, &format!("{isolation}; {PRINT}")).await?;
    let mut values = answers.iter().flatten();
    let sees_changes = values.next().is_some_and(|row| is_true(row, 0));
    let print = values.next().filter(|_| sees_changes);
    Ok(print.map(|row| Print {
        number: text(row, 0),
        is_utf8: is_true(row, 1),
    }))
}

/// A definition that the server still has to explain.
pub(super) struct Question {
    pub of: Defined,
    pub text: String,
}

impl Objects {
    /// Reads what is missing, and says which definitions come with it.
    pub(super) async fn load(
        &mut self,
        session: &PostgresSession,
        mut missing: Missing,
    ) -> Result<Vec<Question>, Error> {
        let mut questions = Vec::new();
        if !missing.relations.is_empty() {
            questions = self.load_relations(session, &missing.relations).await?;
            let relations = self.relations.values();
            let columns = relations.flat_map(|relation| relation.columns.values());
            let types = columns.map(|column| column.of_type);
            missing
                .types
                .extend(types.filter(|number| !self.types.contains_key(number)));
        }
        let functions = array(&missing.functions);
        let operators = array(&missing.operators);
        // The order matters: what comes later was asked for by what comes first.
        let code = format!(
            "{}; {}; {}",
            types(&missing.types, &self.by_hand()),
            operator_list(&operators),
            function_list(&functions, &operators),
        );
        let answers = ask(session, &code).await?;
        let [parts, types, checks, operators, functions, ..] = &answers[..] else {
            return Ok(questions);
        };
        let rows = self.add_types(&missing.types, parts, types);
        questions.extend(rows);
        questions.extend(self.add_checks(types, checks));
        self.work_out_traits();

        for row in operators {
            let operator = Operator {
                signature: text(row, 1),
                function: number(row, 2),
            };
            self.operators.insert(number(row, 0), operator);
        }
        for row in functions {
            self.functions.insert(number(row, 0), function(row));
        }
        self.add_absent(&missing);
        Ok(questions)
    }

    fn by_hand(&self) -> ByHand {
        let (tables, columns): (Vec<_>, Vec<_>) = self.masks.by_hand().unzip();
        ByHand {
            tables: array(tables),
            columns: array(columns),
        }
    }

    /// What the server does not have any more. Nobody may take that for known.
    fn add_absent(&mut self, missing: &Missing) {
        let absent = |number: &u32| number.to_string();
        for number in &missing.operators {
            let operator = || Operator {
                signature: absent(number),
                function: 0,
            };
            self.operators.entry(*number).or_insert_with(operator);
        }
        let behind: Vec<_> = self
            .operators
            .values()
            .map(|known| known.function)
            .collect();
        for number in missing.functions.iter().copied().chain(behind) {
            let function = || Function {
                name: String::new(),
                signature: absent(&number),
                is_known: false,
                is_steady: false,
            };
            self.functions.entry(number).or_insert_with(function);
        }
    }

    /// For the row type of a table or view, a query of all of it says what a column of that type shows: it can have more
    /// masked columns than their names tell.
    fn add_types(
        &mut self,
        asked: &BTreeSet<u32>,
        parts: &[SimpleQueryRow],
        types: &[SimpleQueryRow],
    ) -> Vec<Question> {
        let mut questions = Vec::new();
        let mut made_of: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
        let mut with_masked_field = BTreeSet::new();
        for row in parts {
            let of: u32 = number(row, 0);
            made_of.entry(of).or_default().insert(number(row, 1));
            if let Some(field) = row.get(2)
                && (is_true(row, 3) || self.masks.word_in(field).is_some())
            {
                with_masked_field.insert(of);
            }
        }
        for row in types {
            let of: u32 = number(row, 0);
            let has_checks = is_true(row, 6);
            let all_of = row.get(10);
            if let Some(relation) = all_of
                && !self.types.contains_key(&of)
            {
                questions.push(Question {
                    of: Defined::Row(of),
                    text: format!("SELECT * FROM {relation}"),
                });
            }
            let found = Type {
                signature: text(row, 1),
                parts: made_of.remove(&of).unwrap_or_default(),
                is_strange: is_true(row, 2),
                has_own_order: is_true(row, 3),
                has_own_cast: is_true(row, 4),
                has_masked_field: with_masked_field.contains(&of),
                base: number(row, 8),
                is_plain_enum: is_true(row, 11),
                is_row: row.get(9) == Some("c"),
                row: all_of.map(|_| Row::default()),
                check: if has_checks {
                    Check::Doubtful
                } else {
                    Check::None
                },
                is_temporary: is_true(row, 5),
            };
            // A domain that was judged before stays judged.
            self.types.entry(of).or_insert(found);
        }
        for number in asked {
            let absent = || Type {
                signature: number.to_string(),
                parts: BTreeSet::new(),
                is_strange: true,
                has_own_order: true,
                has_own_cast: true,
                has_masked_field: true,
                base: 0,
                is_plain_enum: false,
                is_row: false,
                row: None,
                check: Check::None,
                is_temporary: false,
            };
            self.types.entry(*number).or_insert_with(absent);
        }
        questions
    }

    /// The domains among the types whose checks nobody has judged yet.
    fn add_checks(&self, types: &[SimpleQueryRow], checks: &[SimpleQueryRow]) -> Vec<Question> {
        let mut questions = Vec::new();
        for row in types.iter().filter(|row| is_true(row, 6)) {
            let of: u32 = number(row, 0);
            let is_open = self
                .types
                .get(&of)
                .is_some_and(|domain| domain.check == Check::Doubtful);
            if !is_open {
                continue;
            }
            let checks = checks.iter().filter(|row| number::<u32>(row, 0) == of);
            let checks: Vec<_> = checks.map(|row| format!("({})", text(row, 1))).collect();
            questions.push(Question {
                of: Defined::Domain(of),
                text: format!(
                    "SELECT {} FROM (SELECT NULL::{}) AS d(value)",
                    checks.join(", "),
                    text(row, 7)
                ),
            });
        }
        questions
    }

    async fn load_relations(
        &mut self,
        session: &PostgresSession,
        numbers: &BTreeSet<u32>,
    ) -> Result<Vec<Question>, Error> {
        let of_users = numbers.iter().filter(|number| **number >= FIRST_OF_USERS);
        let answers = ask(
            session,
            &relations(&array(numbers), &array(of_users), &self.by_hand()),
        )
        .await?;
        let [
            named,
            columns,
            generated,
            families,
            below,
            by_hand,
            definitions,
            attached,
            ..,
        ] = &answers[..]
        else {
            return Ok(Vec::new());
        };
        let mut all_columns: BTreeMap<u32, BTreeMap<i32, Column>> = BTreeMap::new();
        for row in columns {
            let column = Column {
                name: text(row, 2),
                of_type: number(row, 3),
            };
            let of = all_columns.entry(number(row, 0)).or_default();
            of.insert(number(row, 1), column);
        }
        let family_of: BTreeMap<u32, u32> = families
            .iter()
            .map(|row| (number(row, 0), number(row, 1)))
            .collect();
        let has_below = |at| -> BTreeSet<u32> {
            let rows = below.iter().filter(|row| is_true(row, at));
            rows.map(|row| number(row, 0)).collect()
        };
        let (with_foreign, with_guesses, mut with_own_code) =
            (has_below(1), has_below(2), has_below(3));
        with_own_code.extend(attached::that_run(session, attached).await?);

        let mut questions = Vec::new();
        let mut new_families: BTreeMap<u32, Family> = BTreeMap::new();
        for row in named {
            let this: u32 = number(row, 0);
            let (schema, name, kind) = (text(row, 1), text(row, 2), text(row, 3));
            let is_read = ["r", "p", "m", "v", "S"].contains(&kind.as_str());
            let in_catalog = masked_in_catalog(&schema, &name);
            let family = family_of.get(&this).copied().unwrap_or(this);
            let columns = all_columns.remove(&this).unwrap_or_default();
            if !self.families.contains_key(&family) {
                let new = new_families.entry(family).or_default();
                if this < FIRST_OF_USERS {
                    let masked = in_catalog.unwrap_or_default();
                    new.masked.extend(masked.iter().map(ToString::to_string));
                }
                if let Some(definition) = row.get(5) {
                    questions.push(Question {
                        of: Defined::Columns {
                            family,
                            names: columns.values().map(|column| column.name.clone()).collect(),
                        },
                        text: definition.trim_end_matches(';').to_owned(),
                    });
                }
            }
            let relation = Relation {
                is_known: if this < FIRST_OF_USERS {
                    in_catalog.is_some()
                } else {
                    is_read && !with_foreign.contains(&this)
                },
                named: RelationRef {
                    number: Some(this),
                    schema: Some(schema),
                    name,
                },
                has_own_code: with_own_code.contains(&this),
                is_temporary: is_true(row, 4),
                can_hold_guesses: this < FIRST_OF_USERS || with_guesses.contains(&this),
                columns,
                generated: Vec::new(),
                family,
            };
            self.relations.insert(this, relation);
        }
        for row in generated {
            if let Some(relation) = self.relations.get_mut(&number(row, 0)) {
                relation.generated.push((number(row, 1), number(row, 2)));
            }
        }
        for row in by_hand {
            let family = family_of.get(&number(row, 0));
            if let Some(family) = family.and_then(|family| new_families.get_mut(family)) {
                family.masked.insert(text(row, 1));
            }
        }
        questions.extend(generated_columns(definitions, &family_of, &new_families));
        self.families.extend(new_families);
        for number in numbers {
            let absent = || Relation {
                named: RelationRef {
                    number: Some(*number),
                    schema: None,
                    name: number.to_string(),
                },
                is_known: false,
                has_own_code: false,
                is_temporary: false,
                can_hold_guesses: false,
                columns: BTreeMap::new(),
                generated: Vec::new(),
                family: *number,
            };
            self.relations.entry(*number).or_insert_with(absent);
        }
        Ok(questions)
    }
}

/// How one table generates columns.
#[derive(Default)]
struct Generates {
    table: String,
    names: Vec<String>,
    expressions: Vec<String>,
}

/// One question for each table that generates columns in its own way. Most partitions do it like their parent.
fn generated_columns(
    rows: &[SimpleQueryRow],
    family_of: &BTreeMap<u32, u32>,
    new: &BTreeMap<u32, Family>,
) -> Vec<Question> {
    let mut asked_by = BTreeMap::new();
    let mut tables: BTreeMap<(u32, u32), Generates> = BTreeMap::new();
    for row in rows {
        let asked: u32 = number(row, 0);
        let family = family_of.get(&asked).copied().unwrap_or_default();
        // Two tables of one family have the same answer.
        if !new.contains_key(&family) || *asked_by.entry(family).or_insert(asked) != asked {
            continue;
        }
        let of = tables.entry((family, number(row, 1))).or_default();
        of.table = text(row, 2);
        of.names.push(text(row, 3));
        of.expressions.push(format!("({})", text(row, 4)));
    }
    let questions = tables.into_iter().map(|((family, _), of)| Question {
        text: format!(
            "SELECT {} FROM ONLY {}",
            of.expressions.join(", "),
            of.table
        ),
        of: Defined::Columns {
            family,
            names: of.names,
        },
    });
    questions.collect()
}

fn function(row: &SimpleQueryRow) -> Function {
    let number: u32 = number(row, 0);
    let (signature, volatility) = (text(row, 2), text(row, 3));
    let (takes_inner_form, is_reviewed) = (is_true(row, 4), is_true(row, 5));
    let is_steady = volatility != "v";
    let is_known = if number >= FIRST_OF_USERS {
        is_reviewed
    } else {
        is_function_allowed(&signature)
            || volatility == "i"
                && !takes_inner_form
                && is_immutable_allowed(&signature, is_true(row, 6))
    };
    Function {
        name: text(row, 1),
        signature,
        is_known,
        is_steady,
    }
}

fn function_list(functions: &str, operators: &str) -> String {
    let is_reviewed = is_function_reviewed("p.oid");
    // The server leaves its own schema out, also for a function that somebody has put there.
    format!(
        "SELECT p.oid, p.proname,
                CASE WHEN p.oid >= 16384 AND p.pronamespace = 'pg_catalog'::regnamespace THEN 'pg_catalog.' ELSE '' END
                  || p.oid::regprocedure::text,
                p.provolatile,
                p.proargtypes::oid[] && ARRAY['cstring'::regtype, 'internal'::regtype]::oid[],
                {is_reviewed},
                EXISTS (SELECT FROM pg_ts_template WHERE oid >= 16384) OR EXISTS (SELECT FROM pg_ts_parser WHERE oid >= 16384)
         FROM pg_proc p
         WHERE p.oid = ANY ({functions}::oid[])
            OR p.oid IN (SELECT oprcode FROM pg_operator WHERE oid = ANY ({operators}::oid[]))"
    )
}

fn operator_list(operators: &str) -> String {
    format!(
        "SELECT oid, oid::regoperator, oprcode::oid FROM pg_operator WHERE oid = ANY ({operators}::oid[])"
    )
}

/// The tables that `member` inherits from, and those that inherit from it. A partition does the same.
fn related(member: &str) -> String {
    format!(
        "LATERAL (
    SELECT inhparent FROM pg_inherits WHERE inhrelid = {member}
    UNION ALL SELECT inhrelid FROM pg_inherits WHERE inhparent = {member}
  ) next(member)"
    )
}

/// First what each type is made of, then the types, then what the domains among them demand.
fn types(numbers: &BTreeSet<u32>, by_hand: &ByHand) -> String {
    let numbers = array(numbers);
    let parts = "\
LATERAL (
    SELECT t.typelem, NULL::name, 0::oid WHERE t.typcategory = 'A' AND t.typelem <> 0
  UNION ALL SELECT t.typbasetype, NULL, 0 WHERE t.typbasetype <> 0
  UNION ALL SELECT a.atttypid, CASE WHEN t.typtype = 'c' THEN a.attname END, a.attrelid
    FROM pg_attribute a WHERE a.attrelid = t.typrelid AND t.typrelid <> 0 AND a.attnum > 0 AND NOT a.attisdropped
  UNION ALL SELECT r.rngsubtype, NULL, 0 FROM pg_range r WHERE r.rngtypid = t.oid
  UNION ALL SELECT r.rngtypid, NULL, 0 FROM pg_range r WHERE r.rngmultitypid = t.oid
) part(number, field, relation)";
    let ByHand { tables, columns } = by_hand;
    let related_to_masked = related("masked.member");
    let all = format!(
        "WITH RECURSIVE every(number) AS (
  SELECT unnest({numbers}::oid[])
  UNION SELECT part.number FROM every JOIN pg_type t ON t.oid = every.number CROSS JOIN {parts}
)"
    );
    let type_is_reviewed = is_reviewed("pg_type", "t.oid");
    let order_is_reviewed = is_reviewed("pg_opclass", "o.oid");
    let order_of_range_is_reviewed = is_reviewed("pg_opclass", "r.rngsubopc");
    let cast_is_reviewed = is_function_reviewed("k.castfunc");
    format!(
        "{all},
masked(member, field) AS (
  SELECT a.attrelid, a.attname FROM unnest({tables}::oid[], {columns}::int[]) one(relation, number)
    JOIN pg_attribute a ON a.attrelid = one.relation AND a.attnum = one.number
  UNION SELECT next.member, masked.field FROM masked CROSS JOIN {related_to_masked}
)
SELECT t.oid, part.number, part.field, (part.relation, part.field) IN (SELECT member, field FROM masked)
FROM every JOIN pg_type t ON t.oid = every.number CROSS JOIN {parts};
{all}
SELECT t.oid, format_type(t.oid, NULL),
  t.typtype = 'b' AND t.oid >= 16384 AND NOT {type_is_reviewed}
    AND NOT EXISTS (SELECT FROM pg_type of_it WHERE of_it.oid = t.typelem AND of_it.typarray = t.oid),
  EXISTS (SELECT FROM pg_opclass o WHERE o.opcintype = t.oid AND o.opcdefault AND o.opcmethod IN (403, 405)
         AND o.oid >= 16384 AND NOT {order_is_reviewed})
    OR EXISTS (SELECT FROM pg_range r WHERE r.rngtypid = t.oid
         AND (r.rngcanonical::oid >= 16384 OR r.rngsubdiff::oid >= 16384 OR r.rngsubopc >= 16384 AND NOT {order_of_range_is_reviewed})),
  EXISTS (SELECT FROM pg_cast k WHERE k.castsource = t.oid AND k.casttarget IN ('json'::regtype, 'jsonb'::regtype)
         AND k.castfunc >= 16384 AND NOT {cast_is_reviewed}),
  t.typnamespace = pg_my_temp_schema(),
  t.oid >= 16384 AND EXISTS (SELECT FROM pg_constraint k WHERE k.contypid = t.oid AND k.contype = 'c'),
  format_type(t.typbasetype, t.typtypmod), t.typbasetype, t.typtype,
  (SELECT c.oid::regclass FROM pg_class c WHERE c.oid = t.typrelid AND c.relkind <> 'c'),
  t.typtype = 'e' AND NOT EXISTS (SELECT FROM pg_enum l WHERE l.enumtypid = t.oid AND l.enumlabel ~ '[[{{\\\\]')
FROM every JOIN pg_type t ON t.oid = every.number;
{all}
SELECT k.contypid, pg_get_expr(k.conbin, 0)
FROM every JOIN pg_constraint k ON k.contypid = every.number AND k.contype = 'c' AND every.number >= 16384"
    )
}

/// The relations, their columns, which are generated from which, and then for those that somebody created: which ones
/// share their columns; which have a part on another server, one that is no permanent table, or one with an index or a
/// partition key whose operator class runs a function of the user's own; what is masked by hand; how columns are
/// generated; and what else is attached to them.
fn relations(numbers: &str, of_users: &str, by_hand: &ByHand) -> String {
    let ByHand { tables, columns } = by_hand;
    let related_to_family = related("family.member");
    let is_of_extension = is_of_extension("pg_proc", "f.oid");
    let attached = attached::expressions(of_users);
    let family = format!(
        "WITH RECURSIVE family(asked, member) AS (
  SELECT number, number FROM unnest({of_users}::oid[]) number
  UNION SELECT family.asked, next.member FROM family CROSS JOIN {related_to_family}
)"
    );
    format!(
        "SELECT c.oid, n.nspname, c.relname, c.relkind, c.relpersistence = 't', CASE WHEN c.relkind = 'm' THEN pg_get_viewdef(c.oid) END
FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE c.oid = ANY ({numbers}::oid[]);
SELECT attrelid, attnum, attname, atttypid FROM pg_attribute
WHERE attrelid = ANY ({numbers}::oid[]) AND attnum > 0 AND NOT attisdropped;
SELECT d.adrelid, d.adnum, p.refobjsubid
FROM pg_attrdef d JOIN pg_attribute a ON a.attrelid = d.adrelid AND a.attnum = d.adnum AND a.attgenerated <> ''
  JOIN pg_depend p ON p.classid = 'pg_attrdef'::regclass AND p.objid = d.oid AND p.refclassid = 'pg_class'::regclass
    AND p.refobjid = d.adrelid AND p.refobjsubid <> d.adnum AND p.refobjsubid > 0
WHERE d.adrelid = ANY ({of_users}::oid[]);
{family}
SELECT asked, min(member) FROM family GROUP BY asked;
WITH RECURSIVE below(asked, member) AS (
  SELECT number, number FROM unnest({of_users}::oid[]) number
  UNION SELECT below.asked, i.inhrelid FROM below JOIN pg_inherits i ON i.inhparent = below.member
)
SELECT below.asked, bool_or(c.relkind = 'f'), bool_or(c.relkind = 'f' OR c.relpersistence <> 'p' AND c.relkind IN ('r', 'p')),
  bool_or(EXISTS (
    SELECT FROM (
        SELECT unnest(indclass::oid[]) FROM pg_index WHERE indrelid = c.oid
      UNION ALL SELECT unnest(partclass::oid[]) FROM pg_partitioned_table WHERE partrelid = c.oid
    ) used(class) JOIN pg_opclass o ON o.oid = used.class AND o.oid >= 16384 CROSS JOIN LATERAL (
        SELECT amproc::oid FROM pg_amproc WHERE amprocfamily = o.opcfamily
      UNION ALL SELECT r.oprcode FROM pg_amop JOIN pg_operator r ON r.oid = amopopr WHERE amopfamily = o.opcfamily
    ) code(function) JOIN pg_proc f ON f.oid = code.function AND f.oid >= 16384 AND NOT {is_of_extension}))
FROM below JOIN pg_class c ON c.oid = below.member GROUP BY below.asked;
{family}
SELECT DISTINCT family.asked, a.attname
FROM family JOIN unnest({tables}::oid[], {columns}::int[]) masked(relation, number) ON masked.relation = family.member
  JOIN pg_attribute a ON a.attrelid = masked.relation AND a.attnum = masked.number;
{family},
generates(asked, member, names, expressions) AS (
  SELECT family.asked, family.member, array_agg(a.attname ORDER BY a.attnum), array_agg(pg_get_expr(d.adbin, d.adrelid) ORDER BY a.attnum)
  FROM family JOIN pg_attrdef d ON d.adrelid = family.member
    JOIN pg_attribute a ON a.attrelid = d.adrelid AND a.attnum = d.adnum AND a.attgenerated <> ''
  GROUP BY family.asked, family.member
),
different AS (
  SELECT DISTINCT ON (asked, names, expressions) * FROM generates ORDER BY asked, names, expressions, member
)
SELECT d.asked, d.member, d.member::regclass, part.name, part.expression
FROM different d CROSS JOIN LATERAL unnest(d.names, d.expressions) WITH ORDINALITY part(name, expression, at)
ORDER BY d.asked, d.member, part.at;
{attached}"
    )
}
