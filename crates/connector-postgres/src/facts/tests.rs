mod cases;
mod catalog;
mod python;
mod twins;

use std::collections::BTreeSet;

use tandem_connector_api::{Output, SourceConfig};
use tandem_testkit::{Database, Login, on_each_version};
use tokio_postgres::SimpleQueryMessage;

use super::objects::Masks;
use super::*;
use crate::connect::{LIMIT, open};
use crate::proof;
use crate::sources::Places;

async fn session(login: &Login) -> PostgresSession {
    let SourceConfig::Postgres(config) = &login.config else {
        panic!("not PostgreSQL")
    };
    let nowhere = Places::new(None, |_| None);
    open(config, login.password.as_ref(), &nowhere, LIMIT)
        .await
        .unwrap()
}

/// Every value of the answer, and nothing for NULL.
async fn ask(session: &PostgresSession, sql: &str) -> Vec<String> {
    let answer = session.client.simple_query(sql).await;
    let answer = answer.unwrap_or_else(|error| panic!("{sql}: {error:?}"));
    let rows = answer.iter().filter_map(|message| match message {
        SimpleQueryMessage::Row(row) => Some(row),
        _ => None,
    });
    rows.flat_map(|row| (0..row.len()).map(|at| row.get(at).unwrap_or_default().to_owned()))
        .collect()
}

/// The schema of the proof, and an ordinary role that looks at it.
struct Desk {
    session: PostgresSession,
    masks: Masks,
    objects: Objects,
    // Drops the schema, so it goes last.
    db: Database,
}

impl Desk {
    async fn on(db: Database) -> Self {
        let login = proof::schema(&db).await;
        let session = session(&login).await;
        let (names, by_hand) = proof::masked();
        let mut numbers = Vec::new();
        for (table, column) in by_hand {
            let number = format!(
                "SELECT attrelid, attnum FROM pg_attribute WHERE attrelid = '{table}'::regclass AND attname = '{column}'"
            );
            let number = ask(&session, &number).await;
            numbers.push((number[0].parse().unwrap(), number[1].parse().unwrap()));
        }
        let masks = Masks::new(names, numbers);
        Self {
            session,
            objects: Objects::new(masks.clone()),
            masks,
            db,
        }
    }

    /// The same for a tree, whoever wrote it. `columns` is how many the result has.
    async fn look_at_tree(&mut self, text: String, columns: usize) -> StatementFacts {
        ask(&self.session, "BEGIN READ ONLY").await;
        let mut look = Look {
            session: &self.session,
            values: Arc::from([]),
            whose: Whose::Agent,
            objects: self.objects.take(),
        };
        let types = vec![0; columns];
        let tree = Arc::new(Tree { text, types });
        let facts = look.judge(&tree).await.unwrap();
        self.objects = look.objects;
        ask(&self.session, "ROLLBACK").await;
        facts
    }

    /// In a transaction of its own. `None` if the server does not accept the statement.
    async fn look(&mut self, text: &str) -> Option<StatementFacts> {
        self.look_with(text, &[]).await
    }

    /// The same with what is known of its parameters.
    async fn look_with(&mut self, text: &str, values: &[Option<String>]) -> Option<StatementFacts> {
        ask(&self.session, "BEGIN READ ONLY").await;
        let objects = &mut self.objects;
        let facts = follow(&self.session, text, values, Whose::Agent, objects).await;
        ask(&self.session, "ROLLBACK").await;
        match facts {
            Ok(judged) => Some(judged.facts),
            Err(NoTree::Refused(_)) => None,
            Err(other) => panic!("{other:?}: {text}"),
        }
    }
}

fn outputs(facts: &StatementFacts) -> &[Output] {
    match &facts.outputs {
        Outputs::Columns(columns) => columns,
        Outputs::NotKnown => panic!("the outputs are not known: {:?}", facts.unknown),
    }
}
