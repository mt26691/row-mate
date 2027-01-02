//! What agents did. Entries are added and read, and nothing here changes one or takes one away.

use std::collections::BTreeMap;
use std::time::Duration;

use rusqlite::{Connection, Row, params};
use tandem_core::{
    AuditEntry, AuditLog, CallId, ClientId, Conclusion, SourceId, StoreError, Timestamp,
};

use crate::Store;
use crate::rows::not_json;

impl AuditLog for Store {
    fn record(&self, entry: &AuditEntry) -> Result<CallId, StoreError> {
        // Each field has its column here. A new one does not compile before it has one too.
        let AuditEntry {
            at,
            client,
            name,
            asked,
            source,
            statement,
            class,
            decision,
            took,
        } = entry;
        if statement.is_some() {
            // It can have values of rows in it. What of it may be written is decided with the first agent that runs one.
            tracing::error!("there is no place for a statement in the log of agents yet");
            return Err(StoreError::NotBuilt);
        }
        self.database.write(|data| {
            let class = class.as_ref().map(serde_json::to_string).transpose();
            data.prepare_cached(
                "INSERT INTO agent_call (at, client, name, asked, source, class, decision, took)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?
            .execute(params![
                at.micros(),
                client.number().cast_signed(),
                **name,
                serde_json::to_string(asked).map_err(not_json)?,
                source.map(|source| source.number().cast_signed()),
                class.map_err(not_json)?,
                serde_json::to_string(decision).map_err(not_json)?,
                micros(*took),
            ])?;
            Ok(CallId::new(data.last_insert_rowid().cast_unsigned()))
        })
    }

    fn conclude(&self, call: CallId, conclusion: &Conclusion) -> Result<(), StoreError> {
        let Conclusion {
            class,
            decision,
            took,
        } = conclusion;
        self.database.write(|data| {
            let class = class.as_ref().map(serde_json::to_string).transpose();
            data.prepare_cached(
                "INSERT INTO agent_answer (call, class, decision, took) VALUES (?1, ?2, ?3, ?4)",
            )?
            .execute(params![
                call.number().cast_signed(),
                class.map_err(not_json)?,
                serde_json::to_string(decision).map_err(not_json)?,
                micros(*took),
            ])
            .map(drop)
        })
    }

    fn last_calls(&self, client: ClientId, most: usize) -> Result<Vec<AuditEntry>, StoreError> {
        let most = i64::try_from(most).unwrap_or(i64::MAX);
        let found = self.database.read(|data| {
            data.prepare_cached(
                "SELECT at, client, name, asked, source,
                    iif(answer.id IS NULL, agent_call.class, answer.class) AS class,
                    iif(answer.id IS NULL, agent_call.decision, answer.decision) AS decision,
                    iif(answer.id IS NULL, agent_call.took, answer.took) AS took
                FROM agent_call LEFT JOIN agent_answer AS answer ON answer.id =
                    (SELECT max(id) FROM agent_answer WHERE call = agent_call.id)
                WHERE client = ?1 ORDER BY at DESC, agent_call.id DESC LIMIT ?2",
            )?
            .query_map([client.number().cast_signed(), most], |row| Ok(entry(row)))?
            .collect::<rusqlite::Result<Option<Vec<_>>>>()
        })?;
        // Without a word about it, the human would take the others for all there is.
        found.ok_or_else(|| {
            tracing::warn!(%client, "this version cannot read a call of an agent");
            StoreError::NotReadable
        })
    }

    fn calls_since(&self, client: ClientId, since: Timestamp) -> Result<u64, StoreError> {
        self.database.read(|data| {
            data.prepare_cached("SELECT count(*) FROM agent_call WHERE client = ?1 AND at >= ?2")?
                .query_row([client.number().cast_signed(), since.micros()], |row| {
                    Ok(row.get::<_, i64>(0)?.unsigned_abs())
                })
        })
    }
}

fn micros(took: Duration) -> i64 {
    i64::try_from(took.as_micros()).unwrap_or(i64::MAX)
}

/// `None` if this version does not understand it.
fn entry(row: &Row<'_>) -> Option<AuditEntry> {
    let number = |column| row.get::<_, Option<i64>>(column).ok();
    let text = |column| row.get::<_, Option<String>>(column).ok();
    let class = text("class")?.map(|class| serde_json::from_str(&class));
    Some(AuditEntry {
        at: Timestamp::from_micros(number("at")??),
        client: ClientId::new(number("client")??.cast_unsigned()),
        name: text("name")??.into(),
        asked: serde_json::from_str(&text("asked")??).ok()?,
        source: number("source")?.map(|source| SourceId::new(source.cast_unsigned())),
        statement: None,
        class: class.transpose().ok()?,
        decision: serde_json::from_str(&text("decision")??).ok()?,
        took: Duration::from_micros(number("took")??.try_into().ok()?),
    })
}

/// When each agent has called last, also one that was revoked.
pub fn last_call_of_each(data: &Connection) -> rusqlite::Result<BTreeMap<ClientId, Timestamp>> {
    // An error if it is not there. Then no answer could be recorded, and agents must not start.
    data.prepare("SELECT 1 FROM agent_answer")?;
    // From one client to the next in the index. `GROUP BY` would read every call there ever was.
    data.prepare(
        "WITH RECURSIVE each(client) AS (
            SELECT min(client) FROM agent_call
            UNION ALL
            SELECT (SELECT min(client) FROM agent_call WHERE client > each.client)
            FROM each WHERE each.client IS NOT NULL
        )
        SELECT client, (SELECT max(at) FROM agent_call WHERE client = each.client)
        FROM each WHERE client IS NOT NULL",
    )?
    .query_map([], |row| {
        let client = ClientId::new(row.get::<_, i64>(0)?.cast_unsigned());
        Ok((client, Timestamp::from_micros(row.get(1)?)))
    })?
    .collect()
}
