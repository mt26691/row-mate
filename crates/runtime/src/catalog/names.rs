//! Names in a statement, as SQL writes them. This only looks for hints about what to read again, so it takes what stands
//! in strings and comments for names too. That costs a reading and is never wrong about what a schema contains.

use tandem_connector_api::{Partitions, Schema, SchemaList};

/// Something that a statement named and the server did not find.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    /// If one is written in front of it.
    pub schema: Option<String>,
    pub name: String,
    /// Where the server looked, as far as we have read it: the schema that is written, or those of the path.
    pub not_in: Vec<String>,
    /// Every other schema that we have read and that has a table, view, partition, function or type of this name.
    pub is_in: Vec<String>,
}

/// The schemas that a statement is about, after the server did not find something in it. `at` is where the server says
/// that it is.
pub(super) fn schemas_of(statement: &str, at: Option<usize>, list: &SchemaList) -> Vec<String> {
    let is_open = |name: &String| {
        let found = list
            .schemas
            .binary_search_by(|schema| schema.name.cmp(name));
        found.is_ok_and(|at| list.schemas[at].no_access.is_none())
    };
    let here = at.and_then(|at| dotted(statement.get(at..)?));
    if let Some((mut words, _)) = here {
        words.pop();
        words.retain(is_open);
        if !words.is_empty() {
            return words;
        }
    }
    let mut schemas = before_dots(statement);
    schemas.retain(is_open);
    schemas.extend(list.path.iter().cloned());
    schemas.sort_unstable();
    schemas.dedup();
    schemas
}

pub(super) fn missing(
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
        if has(one, &name) {
            is_in.push(one.name.clone());
        } else if looked.contains(&one.name) {
            not_in.push(one.name.clone());
        }
    }
    Some(Missing {
        schema,
        name,
        not_in,
        is_in,
    })
}

fn has(schema: &Schema, name: &str) -> bool {
    let relations = &schema.relations;
    let functions = schema.functions.iter().flatten();
    let types = schema.types.iter().flatten();
    relations
        .binary_search_by(|one| one.relation.name.as_str().cmp(name))
        .is_ok()
        || functions
            .map(|one| &one.name)
            .chain(types.map(|one| &one.name))
            .any(|one| one == name)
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
    use tandem_connector_api::{Partition, RelationRef, TypeKind, UserType};
    use tandem_testkit::{schema_list, table};

    use super::*;

    fn list(path: &[&str]) -> SchemaList {
        let names = ["Sales", "a\"b", "app", "audit", "billing", "public", "đơn"];
        let mut list = schema_list(&names.map(Schema::new));
        list.path = path.iter().map(|one| (*one).to_owned()).collect();
        list
    }

    /// The place of the error is where `^` stands.
    fn about(statement: &str) -> Vec<String> {
        let at = statement.find('^');
        schemas_of(&statement.replace('^', ""), at, &list(&["public"]))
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
        let path = ["public".to_owned(), "gone".to_owned()];
        let look = |statement: &str| {
            let at = statement.find('^').unwrap();
            let found = missing(&statement.replace('^', ""), at, &path, &[&billing, &public]);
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
        for (statement, expected) in [
            (
                "FROM ^Settlements",
                (None, "settlements", &["public"][..], &["billing"][..]),
            ),
            ("FROM ^order_notes", (None, "order_notes", &["public"], &[])),
            (
                "FROM ^billing.orders",
                (some("billing"), "orders", &["billing"], &["public"]),
            ),
            (
                "FROM ^nowhere.orders",
                (some("nowhere"), "orders", &[], &["public"]),
            ),
            (
                "SELECT 1::^state",
                (None, "state", &["public"], &["billing"]),
            ),
            ("FROM ^new", (None, "new", &[], &["public"])),
            // In a schema that nobody has read.
            ("FROM ^old", (None, "old", &["public"], &[])),
        ] {
            let (schema, name, not_in, is_in) = expected;
            let expected = (schema, name.to_owned(), names(not_in), names(is_in));
            assert_eq!(look(statement), expected, "{statement}");
        }
        assert_eq!(missing("SELECT 1", 7, &path, &[&public]), None);
        assert_eq!(missing("SELECT 1", 70, &path, &[&public]), None);
    }
}
