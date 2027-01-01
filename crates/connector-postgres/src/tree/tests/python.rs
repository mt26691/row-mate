//! The Python version in `knowledge/proof/` fetches and reads the same statements, in a session of its own.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde_json::{Value as Json, json};

use super::*;
use crate::proof::{Python, schema, statements};

/// For how many seconds random names are compared on each server. Without it only for a moment.
const SECONDS: &str = "TANDEM_TREE_SECONDS";

/// As the script writes it.
fn flat(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Node(node) => flat_node(node, out),
        Value::List(values) => {
            out.push("(".to_owned());
            values.iter().for_each(|value| flat(value, out));
            out.push(")".to_owned());
        }
        Value::Word(word) => out.push(format!("={word}")),
        Value::Bytes(bytes) => {
            let bytes: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            out.push(format!("#{bytes}"));
        }
    }
}

fn flat_node(node: &Node, out: &mut Vec<String>) {
    out.push(format!("{{{}", node.kind.name()));
    for (label, value) in node.fields() {
        out.push(format!(":{}", label.name()));
        flat(value, out);
    }
    out.push("}".to_owned());
}

/// What came out of a statement, so that it can be compared.
#[derive(Debug, PartialEq)]
enum Found {
    Tree(Vec<String>),
    NotKnown,
    Refused,
}

impl Found {
    fn read(text: &str) -> Self {
        let Ok(queries) = read(text) else {
            return Self::NotKnown;
        };
        let mut all = vec!["(".to_owned()];
        queries.iter().for_each(|query| flat_node(query, &mut all));
        all.push(")".to_owned());
        Self::Tree(all)
    }

    async fn ours(session: &PostgresSession, text: &str) -> Self {
        match look(session, text).await {
            Ok(tree) => Self::read(&tree.text),
            Err(NoTree::NotKnown(_)) => Self::NotKnown,
            Err(NoTree::Refused(_)) => Self::Refused,
            Err(other) => panic!("{other:?}: {text}"),
        }
    }

    fn of_python(answer: Json) -> Self {
        if answer.get("refused").is_some() {
            return Self::Refused;
        }
        if answer.get("not known").is_some() {
            return Self::NotKnown;
        }
        Self::Tree(serde_json::from_value(answer["tree"].clone()).unwrap())
    }
}

/// How many there were of each.
#[derive(Debug, Default)]
struct Count {
    trees: usize,
    not_known: usize,
    refused: usize,
}

impl Count {
    fn add(&mut self, ours: &Found, python: &Found, text: &str) {
        assert_eq!(ours, python, "{text}");
        match ours {
            Found::Tree(_) => self.trees += 1,
            Found::NotKnown => self.not_known += 1,
            Found::Refused => self.refused += 1,
        }
    }
}

struct Both {
    python: Python,
    session: PostgresSession,
    // Drops the schema, so it goes last.
    db: Database,
}

impl Both {
    async fn on(db: Database) -> Self {
        let login = schema(&db).await;
        let SourceConfig::Postgres(config) = &login.config;
        Self {
            python: Python::start(&db, &config.role),
            session: session(&login).await,
            db,
        }
    }
}

#[tokio::test]
async fn every_statement_of_the_proof_gives_the_same_tree() {
    on_each_version(async |db| {
        let Both {
            mut python,
            session,
            db,
        } = Both::on(db).await;
        let mut count = Count::default();
        for text in statements() {
            python.ask("sql", text.as_str()).await;
            let ours = Found::ours(&session, &text).await;
            count.add(&ours, &Found::of_python(python.answer().await), &text);
        }
        // Otherwise both could have failed for the same reason, such as a schema that is not there.
        assert!(
            count.trees > 580 && count.not_known > 20 && count.refused < 90,
            "{count:?}"
        );
        println!("PostgreSQL {}: the same for all, {count:?}", db.version());
    })
    .await;
}

/// With names that are made to look like a part of a tree, and then with trees that somebody has broken.
#[tokio::test]
async fn random_names_and_broken_trees_give_the_same() {
    let seconds = std::env::var(SECONDS).map_or(0, |seconds| seconds.parse().unwrap());
    on_each_version(async |db| {
        let Both {
            mut python,
            session,
            db,
        } = Both::on(db).await;
        let (mut names, mut broken) = (Count::default(), Count::default());
        let start = Instant::now();
        // Each server gets others, and the same in every run.
        for number in 0_u64.. {
            if number >= 100 && start.elapsed() > Duration::from_secs(seconds) {
                break;
            }
            let number = number * 10 + u64::from(db.version() % 10);
            python.ask("random", number).await;
            let text: String = serde_json::from_value(python.answer().await).unwrap();
            let ours = Found::ours(&session, &text).await;
            names.add(&ours, &Found::of_python(python.answer().await), &text);

            python.ask("broken", number).await;
            let text: String = serde_json::from_value(python.answer().await).unwrap();
            let ours = Found::read(&text);
            broken.add(&ours, &Found::of_python(python.answer().await), &text);
        }
        assert!(
            names.trees > 20 && names.not_known > 5 && broken.trees > 5 && broken.not_known > 20,
            "{names:?} {broken:?}"
        );
        println!(
            "PostgreSQL {}: the same for all, names {names:?}, broken {broken:?}",
            db.version()
        );
    })
    .await;
}

#[tokio::test]
async fn both_know_the_same_kinds_of_nodes() {
    let db = Database::on(18).await;
    let mut python = Python::start(&db, "postgres");
    python.ask("nodes", 1).await;
    let ours: BTreeMap<_, _> = Kind::ALL
        .iter()
        .map(|kind| {
            let mut labels: Vec<_> = kind.labels().iter().map(|label| label.name()).collect();
            labels.sort_unstable();
            (kind.name(), labels)
        })
        .collect();
    assert_eq!(json!(ours), python.answer().await);
}
