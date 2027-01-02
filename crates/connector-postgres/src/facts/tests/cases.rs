//! Every case of the proof gives the answer that it expects.

use tandem_connector_api::Origin;

use super::*;

/// What `policy` will make of the facts, as far as the cases go.
fn verdict(facts: Option<&StatementFacts>) -> &'static str {
    let Some(facts) = facts.filter(|facts| facts.is_read()) else {
        return "refuse";
    };
    if !facts.other_uses.is_empty() {
        return "ask";
    }
    let is_masked = |output: &Output| matches!(output, Output::Plain(_));
    if outputs(facts).iter().any(is_masked) {
        "masked"
    } else {
        "run"
    }
}

#[tokio::test]
async fn whatever_an_agent_sends_gets_the_expected_answer() {
    on_each_version(async |db| {
        let version = db.version();
        let mut desk = Desk::on(db).await;
        let mut wrong = Vec::new();
        let cases = proof::from_agents(version);
        for case in &cases {
            let facts = desk.look(&case.text).await;
            let got = verdict(facts.as_ref());
            let is_right = if case.want == "not run" {
                got != "run"
            } else {
                case.want == got
            };
            if !is_right {
                wrong.push(format!(
                    "{}, not {got}: {}\n  {facts:?}",
                    case.want, case.text
                ));
            }
        }
        assert!(
            wrong.is_empty(),
            "{version}: {} of {}\n{}",
            wrong.len(),
            cases.len(),
            wrong.join("\n")
        );
    })
    .await;
}

/// Comparing a JSON text with a parameter is harmless only for some values of it.
#[tokio::test]
async fn the_value_of_a_parameter_decides_what_it_finds() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        for (case, values) in proof::with_values() {
            let facts = desk.look_with(&case.text, &values).await;
            let got = verdict(facts.as_ref());
            assert_eq!(case.want, got, "{} {values:?}: {facts:?}", case.text);
        }
    })
    .await;
}

/// Whoever sends a statement can have put a guess there before. Nothing that stands there counts as stored.
#[tokio::test]
async fn a_temporary_table_can_hold_guesses() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        let temporary = proof::temporary();
        let role = &ask(&desk.session, "SELECT quote_ident(current_user)").await[0];
        for table in temporary.owned {
            let text = format!("ALTER TABLE {table} OWNER TO {role}");
            desk.db.execute(&text).await;
        }
        let setup = temporary.setup.join("; ");
        ask(&desk.session, &format!("BEGIN READ WRITE; {setup}; COMMIT")).await;
        for case in temporary.cases {
            let facts = desk.look(&case.text).await;
            let got = verdict(facts.as_ref());
            assert_eq!(case.want, got, "{}: {facts:?}", case.text);
        }
    })
    .await;
}

/// Searching in texts runs whatever code an extension has brought for it, also with the configurations of the server.
#[tokio::test]
async fn own_code_for_searching_is_not_known() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        let (setup, cases) = proof::later();
        desk.look(&cases[0].text).await;
        desk.db.execute(&setup.join("; ")).await;
        for case in cases {
            let facts = desk.look(&case.text).await;
            let got = verdict(facts.as_ref());
            assert_eq!(case.want, got, "{}: {facts:?}", case.text);
        }
    })
    .await;
}

/// What an agent sees of a result that the human has loaded: `v` its value, and `-` nothing.
#[tokio::test]
async fn a_result_of_the_human_shows_only_what_is_not_masked() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        for case in proof::of("human") {
            let facts = desk.look(&case.text).await.unwrap();
            let shown = outputs(&facts).iter().map(|output| match output {
                Output::Clean | Output::Json(_) => 'v',
                _ => '-',
            });
            let shown: String = shown.collect();
            assert_eq!(case.want, shown, "{}: {facts:?}", case.text);
        }
    })
    .await;
}

/// A statement that creates a table has no tree that says how it is filled. Whoever judges it (T504) sends the query in
/// it by itself, and gives the columns of the result to the new table.
fn creates(text: &str) -> Option<(&str, &str)> {
    text.strip_prefix("create table ")?.split_once(" as ")
}

#[tokio::test]
async fn a_write_names_the_columns_that_it_fills_with_something_masked() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        for case in proof::of("fills") {
            let (table, query) = creates(&case.text).unzip();
            let facts = desk.look(query.unwrap_or(&case.text)).await.unwrap();
            let filled: BTreeSet<String> = if let Some(table) = table {
                let columns = (1..).zip(outputs(&facts));
                let masked = columns.filter(|(_, output)| !matches!(output, Output::Clean));
                masked.map(|(at, _)| format!("{table}.{at}")).collect()
            } else {
                assert_eq!(facts.class, StatementClass::Write, "{}", case.text);
                // Without those that are masked already.
                let fills = facts.fills.keys().filter(|column| {
                    let (relation, number) = (column.relation.number, column.number);
                    let number = number.unwrap().try_into().unwrap();
                    !desk.objects.is_masked(relation.unwrap(), number)
                });
                fills
                    .map(|column| format!("{}.{}", column.relation.name, column.name))
                    .collect()
            };
            let want: BTreeSet<String> = serde_json::from_value(case.want).unwrap();
            assert_eq!(want, filled, "{}: {facts:?}", case.text);
        }
    })
    .await;
}

#[tokio::test]
async fn a_write_names_what_it_uses_for_more_than_a_copy() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        for case in proof::of("uses") {
            let facts = desk.look(&case.text).await.unwrap();
            let uses = facts.other_uses.iter().map(|used| match &used.of {
                Origin::Column(of) => format!("{}.{}", of.relation.name, of.name),
                Origin::JsonKey {
                    column: Some(of),
                    key,
                } => {
                    let key = key.as_deref().unwrap_or("*");
                    format!("{}.{}.{key}", of.relation.name, of.name)
                }
                Origin::JsonKey { column: None, .. } => panic!("{}: {facts:?}", case.text),
            });
            let uses: BTreeSet<String> = uses.collect();
            let want: BTreeSet<String> = serde_json::from_value(case.want).unwrap();
            assert_eq!(want, uses, "{}", case.text);
        }
    })
    .await;
}

/// The values that an agent may see.
#[tokio::test]
async fn a_parameter_is_shown_only_if_it_is_compared_with_an_open_column() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        for case in proof::of("params") {
            let facts = desk.look(&case.text).await.unwrap();
            let shown = facts.parameters.iter();
            let shown = shown.filter(|(_, used)| matches!(used, ParameterUse::Compared(_)));
            let shown: Vec<_> = shown.map(|(number, _)| *number).collect();
            assert_eq!(
                case.want,
                serde_json::json!(shown),
                "{}: {facts:?}",
                case.text
            );
        }
    })
    .await;
}

#[test]
fn names_that_look_like_a_part_of_a_tree_are_noticed() {
    for case in proof::of("names") {
        let is_strange = text::doubt(&case.text).is_some_and(|doubt| doubt.contains("name"));
        assert_eq!(case.want, is_strange, "{}", case.text);
    }
    // What the scanner cannot read, nobody has looked at.
    for text in ["select 'a", "select \"a", "select 1 /*", "select 1\0\"["] {
        assert!(text::doubt(text).is_some(), "{text:?}");
    }
}

/// Everything else would be asked for nothing, and no query may be left out.
#[test]
fn only_queries_are_sent_to_the_server() {
    for text in [
        "",
        "-- select 1",
        "set transaction isolation level serializable",
        "begin",
        "create table t as select 1",
        "explain select 1",
        "prepare p as select 1",
        "declare c cursor for select 1",
        "copy (select 1) to stdout",
        "do 'select 1'",
        "refresh materialized view m",
    ] {
        assert_eq!(
            text::doubt(text),
            Some("a statement that is no query"),
            "{text}"
        );
    }
    for case in proof::from_agents(u16::MAX) {
        if case.want == "run" {
            let doubt = text::doubt(&case.text);
            assert!(
                doubt.is_none_or(|doubt| doubt.contains("name")),
                "{}",
                case.text
            );
        }
    }
    for text in [
        "/* a */ -- b\n (select 1)",
        "table users",
        "values (1)",
        "WITH a AS (SELECT 1) DELETE FROM b",
        "merge into a using b on true when matched then delete",
        "insert into a values (1)",
        "update a set b = 1",
    ] {
        assert_eq!(text::doubt(text), None, "{text}");
    }
}

#[tokio::test]
async fn a_change_of_the_catalog_is_noticed() {
    on_each_version(async |db| {
        let desk = Desk::on(db).await;
        for case in proof::of("changes") {
            let before = loading::print(&desk.session).await.unwrap();
            assert!(before.is_some());
            desk.db.execute(&case.text).await;
            let after = loading::print(&desk.session).await.unwrap();
            assert_eq!(case.want, before != after, "{}", case.text);
        }
    })
    .await;
}
