//! Names in a statement, as SQL writes them. This only looks for hints about what to read again, so it takes what stands
//! in strings and comments for names too. That costs a reading and is never wrong about what a schema contains.

use tandem_connector_api::{Partitions, Schema, SchemaInfo, SchemaList};

/// What kind of thing the server looked for when it did not find a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sought {
    Relation,
    Function,
    /// A table is one too, because each of its rows has a type of its name.
    Type,
}

/// Something that a statement named and the server did not find.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    /// If one is written in front of it.
    pub schema: Option<String>,
    pub name: String,
    /// Where the server looked, as far as we have read it: the schema that is written, or those of the path without the
    /// ones of the server itself.
    pub not_in: Vec<String>,
    /// Every other schema that we have read and that has one of this name. What is something else has no place in the
    /// statement there.
    pub is_in: Vec<String>,
}

/// The schemas that a statement is about, after the server did not find something in it. `at` is where the server says
/// that it is.
///
/// Those of the server itself only if the name can be written with one of them. To read them takes longer than all others
/// together, and nobody's table has gone there.
pub(super) fn schemas_of(statement: &str, at: Option<usize>, list: &SchemaList) -> Vec<String> {
    let is_open = |name: &String| info(list, name).is_some_and(|one| one.no_access.is_none());
    let here = at.and_then(|at| dotted(statement.get(at..)?));
    let is_known = here.is_some();
    if let Some((mut words, _)) = here {
        words.pop();
        words.retain(is_open);
        if !words.is_empty() {
            return words;
        }
    }
    let mut schemas = before_dots(statement);
    schemas.retain(|name| is_open(name) && !(is_known && is_system(list, name)));
    schemas.extend(path(list));
    schemas.sort_unstable();
    schemas.dedup();
    schemas
}

/// Where the server looks for a name that is written without a schema, and where a table of a person can be.
pub(super) fn path(list: &SchemaList) -> impl Iterator<Item = String> {
    let path = list.path.iter().filter(|name| !is_system(list, name));
    path.cloned()
}

fn is_system(list: &SchemaList, name: &str) -> bool {
    info(list, name).is_some_and(|one| one.is_system)
}

fn info<'a>(list: &'a SchemaList, name: &str) -> Option<&'a SchemaInfo> {
    let found = list
        .schemas
        .binary_search_by(|one| one.name.as_str().cmp(name));
    found.ok().map(|at| &list.schemas[at])
}

pub(super) fn missing(
    sought: Sought,
    statement: &str,
    at: usize,
    path: &[String],
    known: &[&Schema],
) -> Option<Missing> {
    let (mut words, _) = dotted(statement.get(at..)?)?;
    let name = words.pop()?;
    let schema = words.pop();
    let looked = schema.as_ref().map_or(path, std::slice::from_ref);
    let (mut not_in, mut is_in) = (Vec::new(), Vec::new());
    for one in known {
        match has(one, sought, &name) {
            Some(true) => is_in.push(one.name.clone()),
            Some(false) if looked.contains(&one.name) => not_in.push(one.name.clone()),
            _ => {}
        }
    }
    Some(Missing {
        schema,
        name,
        not_in,
        is_in,
    })
}

/// `None` if it has none that we know of, and a part of it could not be read.
fn has(schema: &Schema, sought: Sought, name: &str) -> Option<bool> {
    Some(match sought {
        Sought::Relation => has_relation(schema, name),
        Sought::Function => {
            let functions = schema.functions.as_ref().ok()?;
            functions.iter().any(|one| one.name == name)
        }
        Sought::Type => {
            has_relation(schema, name) || {
                let types = schema.types.as_ref().ok()?;
                types.iter().any(|one| one.name == name)
            }
        }
    })
}

fn has_relation(schema: &Schema, name: &str) -> bool {
    let relations = &schema.relations;
    relations
        .binary_search_by(|one| one.relation.name.as_str().cmp(name))
        .is_ok()
        || relations
            .iter()
            .any(|one| has_partition(one.partitions.as_ref(), &schema.name, name))
}

/// A partition can stand in another schema than its table.
fn has_partition(partitions: Option<&Partitions>, schema: &str, name: &str) -> bool {
    partitions.is_some_and(|partitions| {
        partitions.all.iter().any(|one| {
            (one.relation.name == name && one.relation.schema.as_deref() == Some(schema))
                || has_partition(one.partitions.as_ref(), schema, name)
        })
    })
}

/// Every word that stands in front of a dot.
fn before_dots(statement: &str) -> Vec<String> {
    let (mut found, mut rest) = (Vec::new(), statement);
    while let Some(next) = rest.chars().next() {
        match dotted(rest) {
            Some((mut words, after)) => {
                words.pop();
                found.append(&mut words);
                rest = after;
            }
            None => rest = &rest[next.len_utf8()..],
        }
    }
    found
}

/// The words at the beginning of a text that dots hold together, and what comes behind them.
fn dotted(text: &str) -> Option<(Vec<String>, &str)> {
    let (first, mut rest) = word(text)?;
    let mut words = vec![first];
    while let Some(behind) = rest.trim_start().strip_prefix('.')
        && let Some((next, after)) = word(behind.trim_start())
    {
        words.push(next);
        rest = after;
    }
    Some((words, rest))
}

/// One without quotes is meant in small letters.
fn word(text: &str) -> Option<(String, &str)> {
    if let Some(mut rest) = text.strip_prefix('"') {
        let mut name = String::new();
        loop {
            let (piece, after) = rest.split_once('"')?;
            name.push_str(piece);
            let Some(more) = after.strip_prefix('"') else {
                return Some((name, after));
            };
            name.push('"');
            rest = more;
        }
    }
    let begins = |letter: char| letter.is_ascii_alphabetic() || letter == '_' || !letter.is_ascii();
    if !text.starts_with(begins) {
        return None;
    }
    let goes_on = |letter: char| begins(letter) || letter.is_ascii_digit() || letter == '$';
    let end = text.find(|letter| !goes_on(letter)).unwrap_or(text.len());
    Some((text[..end].to_ascii_lowercase(), &text[end..]))
}

#[cfg(test)]
mod tests {
    use tandem_connector_api::{Function, Partition, RelationRef, TypeKind, UserType};
    use tandem_testkit::{database_error, schema_list, table};

    use super::*;

    fn list(path: &[&str]) -> SchemaList {
        let names = ["Sales", "a\"b", "app", "audit", "billing", "public", "đơn"];
        let mut list = schema_list(&names.map(Schema::new));
        list.path = path.iter().map(|one| (*one).to_owned()).collect();
        list
    }

    /// The place of the error is where `^` stands.
    fn about(statement: &str) -> Vec<String> {
        about_in(&list(&["public"]), statement)
    }

    fn about_in(list: &SchemaList, statement: &str) -> Vec<String> {
        let at = statement.find('^');
        schemas_of(&statement.replace('^', ""), at, list)
    }

    #[test]
    fn the_schema_at_the_error_is_the_one() {
        for (statement, schema) in [
            ("SELECT * FROM app.a JOIN ^billing.orders", "billing"),
            ("SELECT * FROM ^Billing . \"Orders\"", "billing"),
            ("SELECT * FROM ^\"Sales\".x, billing.y", "Sales"),
            ("SELECT ^\"a\"\"b\".f(app.x)", "a\"b"),
            ("SELECT 1 FROM ^shop.billing.orders", "billing"),
            ("SELECT ^đơn.hàng", "đơn"),
        ] {
            assert_eq!(about(statement), [schema], "{statement}");
        }
    }

    #[test]
    fn otherwise_it_is_every_schema_in_the_statement_and_the_path() {
        for (statement, schemas) in [
            ("SELECT * FROM ^orders", &["public"][..]),
            (
                "SELECT * FROM ^orders JOIN billing.x",
                &["billing", "public"],
            ),
            ("SELECT ^o.total FROM app.orders o", &["app", "public"]),
            // No place, and words that only look like a schema.
            ("SELECT app_id, billing FROM x", &["public"]),
            (
                "SELECT \"Sales\".f(), sales.g(), BILLING.h()",
                &["Sales", "billing", "public"],
            ),
            ("SELECT * FROM ^\"Billing\".x", &["public"]),
            (
                "SELECT billing.f(), public.g(), billing.h()",
                &["billing", "public"],
            ),
            // Not closed, and a place that is none.
            ("SELECT \"billing.x", &["billing", "public"]),
            ("SELECT 'đ", &["public"]),
            ("", &["public"]),
        ] {
            assert_eq!(about(statement), schemas, "{statement}");
        }
        assert_eq!(schemas_of("đ", Some(1), &list(&[])), [""; 0]);
        assert_eq!(schemas_of("x", Some(99), &list(&["app"])), ["app"]);
    }

    /// To read all of `pg_catalog` takes longer than everything else together.
    #[test]
    fn a_schema_of_the_server_is_read_only_if_the_name_is_written_with_it() {
        let names = ["app", "information_schema", "pg_catalog", "public"];
        let mut list = schema_list(&names.map(Schema::new));
        for one in &mut list.schemas[1..3] {
            one.is_system = true;
        }
        list.path = ["public", "pg_catalog"].map(Into::into).into();
        for (statement, schemas) in [
            ("SELECT * FROM ^orders", &["public"][..]),
            (
                "SELECT pg_catalog.lower(x) FROM app.a, ^orders",
                &["app", "public"],
            ),
            ("SELECT ^c.nam FROM pg_catalog.pg_class c", &["public"]),
            ("SELECT * FROM ^pg_catalog.pg_clas", &["pg_catalog"]),
            // Without a place it can be this one.
            (
                "SELECT * FROM information_schema.x, app.y",
                &["app", "information_schema", "public"],
            ),
        ] {
            assert_eq!(about_in(&list, statement), schemas, "{statement}");
        }
    }

    #[test]
    fn a_closed_schema_is_not_read() {
        let mut list = list(&["public"]);
        let closed = list.schemas.iter_mut().find(|one| one.name == "audit");
        closed.unwrap().no_access = Some(tandem_connector_api::NoAccess {
            role: "r".into(),
            owner: "o".into(),
            remedy: "GRANT".into(),
        });
        assert_eq!(
            schemas_of("SELECT * FROM audit.x", Some(14), &list),
            ["public"]
        );
    }

    #[test]
    fn what_is_missing_can_be_somewhere_else() {
        let (mut public, mut billing) = (Schema::new("public"), Schema::new("billing"));
        let mut attempts = table("public", "attempts", &[]);
        let inner = |schema: &str, name: &str, partitions| Partition {
            relation: RelationRef {
                number: None,
                schema: Some(schema.into()),
                name: name.into(),
            },
            bound: "DEFAULT".into(),
            rows: None,
            partitions,
        };
        let all = |all| Partitions {
            by: Vec::new(),
            all,
        };
        let deep = all(vec![
            inner("archive", "old", None),
            inner("public", "new", None),
        ]);
        attempts.partitions = Some(all(vec![inner("public", "both", Some(deep))]));
        public.relations = vec![attempts.into(), table("public", "orders", &[]).into()];
        billing.relations = vec![table("billing", "settlements", &[]).into()];
        billing.types = Ok(vec![UserType {
            name: "state".into(),
            kind: TypeKind::Enum,
            comment: None,
            extension: None,
        }]);
        let function = |name: &str| Function {
            name: name.into(),
            arguments: "int8".into(),
            returns: None,
            comment: None,
            extension: None,
        };
        public.functions = Ok(vec![function("refund")]);
        let path = ["public".to_owned(), "gone".to_owned()];
        let look = |sought: Sought, statement: &str| {
            let at = statement.find('^').unwrap();
            let statement = statement.replace('^', "");
            let found = missing(sought, &statement, at, &path, &[&billing, &public]);
            let found = found.unwrap();
            (found.schema, found.name, found.not_in, found.is_in)
        };
        let some = |name: &str| Some(name.to_owned());
        let names = |names: &[&str]| {
            names
                .iter()
                .map(|one| (*one).to_owned())
                .collect::<Vec<_>>()
        };
        use Sought::{Function as F, Relation as R, Type as T};
        for (sought, statement, expected) in [
            (
                R,
                "FROM ^Settlements",
                (None, "settlements", &["public"][..], &["billing"][..]),
            ),
            (
                R,
                "FROM ^order_notes",
                (None, "order_notes", &["public"], &[]),
            ),
            (
                R,
                "FROM ^billing.orders",
                (some("billing"), "orders", &["billing"], &["public"]),
            ),
            (
                R,
                "FROM ^nowhere.orders",
                (some("nowhere"), "orders", &[], &["public"]),
            ),
            (R, "FROM ^new", (None, "new", &[], &["public"])),
            // In a schema that nobody has read.
            (R, "FROM ^old", (None, "old", &["public"], &[])),
            // There is one of this name, but it is something else.
            (
                R,
                "FROM ^billing.refund",
                (some("billing"), "refund", &["billing"], &[]),
            ),
            (R, "FROM ^state", (None, "state", &["public"], &[])),
            (F, "SELECT ^orders(1)", (None, "orders", &["public"], &[])),
            (F, "SELECT ^state(1)", (None, "state", &["public"], &[])),
            (
                F,
                "SELECT ^billing.refund(1)",
                (some("billing"), "refund", &["billing"], &["public"]),
            ),
            (T, "SELECT 1::^refund", (None, "refund", &["public"], &[])),
            (
                T,
                "SELECT 1::^state",
                (None, "state", &["public"], &["billing"]),
            ),
            (
                T,
                "SELECT NULL::^settlements",
                (None, "settlements", &["public"], &["billing"]),
            ),
        ] {
            let (schema, name, not_in, is_in) = expected;
            let expected = (schema, name.to_owned(), names(not_in), names(is_in));
            assert_eq!(look(sought, statement), expected, "{statement}");
        }
        assert_eq!(missing(R, "SELECT 1", 7, &path, &[&public]), None);
        assert_eq!(missing(R, "SELECT 1", 70, &path, &[&public]), None);

        // What could not be read is not said to be without it.
        let broken = || Box::new(database_error("XX000", "broken"));
        public.functions = Err(broken());
        public.types = Err(broken());
        for (sought, statement) in [(F, "f()"), (T, "f")] {
            let found = missing(sought, statement, 0, &path, &[&public]).unwrap();
            assert!(found.not_in.is_empty() && found.is_in.is_empty());
        }
        let orders = missing(T, "orders", 0, &path, &[&public]).unwrap();
        assert_eq!(orders.is_in, ["public"], "what was read is known");
    }
}
