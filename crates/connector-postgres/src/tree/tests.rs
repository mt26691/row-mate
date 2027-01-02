mod fetching;
mod python;
mod reading;

use tandem_connector_api::SourceConfig;
use tandem_testkit::{Database, Login, on_each_version};
use tokio_postgres::SimpleQueryMessage;

use super::*;
use crate::connect::{LIMIT, open};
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

/// In a transaction of its own, which changes nothing.
async fn look(session: &PostgresSession, text: &str) -> Result<Tree, NoTree> {
    ask(session, "BEGIN READ ONLY").await;
    let tree = fetch(session, text, Whose::Agent).await;
    if !session.client.is_closed() {
        ask(session, "ROLLBACK").await;
    }
    tree
}

fn doubt<T: fmt::Debug>(tree: Result<T, NoTree>) -> Doubt {
    match tree {
        Err(NoTree::NotKnown(doubt)) => doubt,
        other => panic!("expected a doubt and got {other:?}"),
    }
}
