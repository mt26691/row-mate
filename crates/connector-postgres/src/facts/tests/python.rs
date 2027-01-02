//! The Python version in `knowledge/proof/` judges the same trees, with a catalog of its own.

use std::time::Instant;

use serde_json::{Value as Json, json};
use tandem_connector_api::{ColumnRef, Origin};

use super::*;
use crate::facts::allowed::FUNCTIONS;
use crate::proof::Python;

fn relation(number: Option<u32>) -> String {
    format!("#{}", number.unwrap())
}

fn column(column: &ColumnRef) -> String {
    format!(
        "{}.{}",
        relation(column.relation.number),
        column.number.unwrap()
    )
}

fn origin(origin: &Origin) -> String {
    match origin {
        Origin::Column(of) => column(of),
        Origin::JsonKey { column: of, key } => {
            let of = of.as_ref().map_or("JSON".to_owned(), column);
            format!("{of}.{}", key.as_deref().unwrap_or("*"))
        }
    }
}

fn output(output: &Output) -> Json {
    let (kind, origins) = match output {
        Output::Clean => ("clean", None),
        Output::Unknown => ("odd", None),
        Output::Plain(origins) => ("plain", Some(origins)),
        Output::Made(origins) => ("made", Some(origins)),
        Output::Json(origins) => ("json", Some(origins)),
    };
    let origins: BTreeSet<_> = origins.into_iter().flatten().map(origin).collect();
    json!([kind, origins])
}

impl Desk {
    /// The facts as the script writes them.
    fn comparable(&self, facts: &StatementFacts) -> Json {
        let function = |number: u32| match self.objects.functions.get(&number) {
            Some(known) if number < 16384 => format!("function {}", known.name),
            _ => format!("function #{number}"),
        };
        let unknown = facts.unknown.iter().map(|part| match part {
            UnknownPart::Tree => "tree".to_owned(),
            UnknownPart::Syntax(_) => "syntax".to_owned(),
            UnknownPart::Function(code) => function(code.number),
            UnknownPart::Operator(code) => function(self.objects.operators[&code.number].function),
            UnknownPart::Type(_) => "a type".to_owned(),
            UnknownPart::Relation(_) => "relation".to_owned(),
            UnknownPart::Setting(_) => "a setting".to_owned(),
            UnknownPart::Column => "a column we could not follow".to_owned(),
        });
        let unknown: BTreeSet<_> = unknown.collect();
        let relations: BTreeSet<_> = facts.relations.iter().map(|one| one.number).collect();
        let uses: BTreeSet<_> = facts
            .other_uses
            .iter()
            .map(|used| origin(&used.of))
            .collect();
        let outputs = match &facts.outputs {
            Outputs::NotKnown => Json::Null,
            Outputs::Columns(columns) => columns.iter().map(output).collect(),
        };
        let fills = facts.fills.iter().map(|(to, what)| {
            // In the column that is filled, the script does not tell a copy from something computed.
            let what = match what {
                Output::Made(origins) => &Output::Plain(origins.clone()),
                what => what,
            };
            (column(to), output(what))
        });
        let fills: serde_json::Map<_, _> = fills.collect();
        let parameters = facts.parameters.iter().map(|(number, used)| {
            let columns = match used {
                ParameterUse::Compared(columns) => {
                    json!(columns.iter().map(column).collect::<BTreeSet<_>>())
                }
                ParameterUse::Other => Json::Null,
            };
            (number.to_string(), columns)
        });
        let parameters: serde_json::Map<_, _> = parameters.collect();
        json!({
            "unknown": unknown,
            "writes": facts.class == StatementClass::Write,
            "relations": relations,
            "uses": uses,
            "outputs": outputs,
            "fills": fills,
            "parameters": parameters,
        })
    }

    /// Both, as far as they have to be the same.
    fn both(&self, ours: &StatementFacts, mut python: Json) -> (Json, Json) {
        let mut ours = self.comparable(ours);
        let has = |facts: &Json, part: &str| {
            let unknown = facts["unknown"].as_array();
            unknown.is_some_and(|unknown| unknown.contains(&json!(part)))
        };
        if has(&ours, "tree") && has(&python, "tree") {
            // What was found before somebody gave up means nothing.
            return (Json::Null, Json::Null);
        }
        if has(&ours, "syntax") {
            // For us, a statement that is no query is no write either, and the columns of its result are not in the tree.
            for facts in [&mut ours, &mut python] {
                facts["writes"] = Json::Null;
                facts["outputs"] = Json::Null;
            }
        }
        (ours, python)
    }
}

/// Each with nothing known before, so that nothing depends on what came earlier.
#[tokio::test]
async fn python_finds_the_same_in_every_statement() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        let mut python = Python::start(
            &desk.db,
            &ask(&desk.session, "SELECT current_user").await[0],
        );
        python.ask("known", FUNCTIONS.to_vec()).await;
        let mut wrong = Vec::new();
        for text in proof::statements() {
            python.ask("facts", text.as_str()).await;
            desk.objects = Objects::new(desk.masks.clone());
            let ours = desk.look(&text).await;
            let python = python.answer().await;
            let Some(ours) = ours else {
                assert!(python.get("refused").is_some(), "{text}: {python}");
                continue;
            };
            let (ours, python) = desk.both(&ours, python);
            if ours != python {
                wrong.push(format!("{text}\n  {ours}\n  {python}"));
            }
        }
        for (case, values) in proof::with_values() {
            python.ask("values", json!([case.text, values])).await;
            let ours = desk.look_with(&case.text, &values).await.unwrap();
            let (ours, python) = desk.both(&ours, python.answer().await);
            if ours != python {
                wrong.push(format!("{} {values:?}\n  {ours}\n  {python}", case.text));
            }
        }
        assert!(
            wrong.is_empty(),
            "{}: {}\n{}",
            desk.db.version(),
            wrong.len(),
            wrong.join("\n")
        );
    })
    .await;
}

/// A function, a type or an operator that nobody knows, in every label of every kind of node that the cases have. Whoever
/// adds a label and forgets to look at it, or to say why nobody has to, hears it from here.
#[tokio::test]
async fn nothing_is_passed_over_in_silence() {
    let mut desk = Desk::on(Database::on(19).await).await;
    let role = ask(&desk.session, "SELECT current_user").await;
    let mut python = Python::start(&desk.db, &role[0]);
    python.ask("known", FUNCTIONS.to_vec()).await;
    for text in proof::statements() {
        desk.look(&text).await;
        python.ask("facts", text).await;
        python.answer().await;
    }
    python.ask("planted", 1).await;
    let (mut all, mut wrong) = (0, Vec::new());
    loop {
        let planted = python.answer().await;
        let Some(text) = planted[1].as_str() else {
            break;
        };
        all += 1;
        let is_known = look_at(text, &[], &desk.objects)
            .is_ok_and(|(seen, missing)| seen.unknown.is_empty() && missing.is_empty());
        if is_known {
            wrong.push(planted[0].to_string());
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {all}:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert!(all > 1_000, "{all}");
}

/// Trees that no server has written, with parts of others in them. Most are still trees, and mean something odd.
#[tokio::test]
async fn python_finds_the_same_in_mixed_trees() {
    on_each_version(async |db| {
        let mut desk = Desk::on(db).await;
        let mut python = Python::start(
            &desk.db,
            &ask(&desk.session, "SELECT current_user").await[0],
        );
        python.ask("known", FUNCTIONS.to_vec()).await;
        for text in proof::statements() {
            python.ask("facts", text).await;
            python.answer().await;
        }
        let start = Instant::now();
        let (mut all, mut followed, mut wrong) = (0, 0, Vec::new());
        while all < 500 || start.elapsed() < proof::patience() {
            python.ask("graft", all).await;
            let text = python.answer().await.as_str().unwrap().to_owned();
            let python = python.answer().await;
            let columns = python["outputs"].as_array().map_or(0, Vec::len);
            let ours = desk.look_at_tree(text.clone(), columns).await;
            let (ours, python) = desk.both(&ours, python);
            if ours != python {
                wrong.push(format!("{text}\n  {ours}\n  {python}"));
            }
            all += 1;
            followed += usize::from(ours != Json::Null);
        }
        assert!(
            wrong.is_empty(),
            "{}: {} of {all}\n{}",
            desk.db.version(),
            wrong.len(),
            wrong.join("\n")
        );
        println!(
            "{}: {all} trees, {followed} followed to the end",
            desk.db.version()
        );
        assert!(followed > all / 3, "{followed} of {all}");
    })
    .await;
}
