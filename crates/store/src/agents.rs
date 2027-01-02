//! Who is connected, and what agents may do with each source.
//!
//! Unlike everywhere else here, one thing that is not understood is an error for all of it. A mask that is missing looks
//! like a column that is free, and a client that is missing like one that was revoked.

use std::collections::BTreeMap;
use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension, Row};
use serde::Serialize;
use tandem_core::{
    AgentStore, Client, ClientId, ColumnRule, Masks, NameRule, SourceId, SourcePolicy, StoreError,
    StoredAgents, Timestamp, TokenHash,
};

use crate::Store;
use crate::rows::{self, Columns, from_word, not_json, word};

/// With an id above `i64::MAX`, a row has a negative one. Those are the largest.
type Found<T> = Vec<(i64, Option<T>)>;
type Policies = BTreeMap<SourceId, Arc<SourcePolicy>>;

impl AgentStore for Store {
    fn agents(&self) -> Result<StoredAgents, StoreError> {
        let (paused, clients, policies) = self
            .database
            .read(|data| Ok((is_paused(data)?, clients(data)?, policies(data)?)))?;
        let clients = clients.into_iter().map(|(id, found)| {
            let client = found.ok_or_else(|| not_understood("an agent", id))?;
            Ok((client.id, client.into()))
        });
        let policies = policies.into_iter().map(|(id, found)| {
            let policy = found.ok_or_else(|| not_understood("the rules for a source", id))?;
            Ok((SourceId::new(id.cast_unsigned()), policy.into()))
        });
        Ok(StoredAgents {
            paused: paused.ok_or_else(|| not_understood("the pause", 1))?,
            clients: clients.collect::<Result<_, StoreError>>()?,
            policies: policies.collect::<Result<_, StoreError>>()?,
        })
    }

    fn save_agents(
        &self,
        now: &StoredAgents,
        before: Option<&StoredAgents>,
    ) -> Result<(), StoreError> {
        // Not in one step with the policies: one of them that is refused would keep a revoked client alive.
        let (there, forgets) = self.database.write(|data| {
            // After an error nobody knows what was before. Then a token can be gone already and still stand in the
            // journal, which the same error has left as it was.
            let forgets = save_clients(data, now)? || before.is_none();
            let there = match before {
                Some(before) => before.policies.clone(),
                None => leave_equal(data, &now.policies)?,
            };
            Ok((there, forgets))
        })?;
        let mut saved = match forgets {
            true => self.database.empty_journal(),
            false => Ok(()),
        };
        let gone = there.keys().filter(|id| !now.policies.contains_key(id));
        let gone = gone.map(|id| (*id, None));
        let changed = now.policies.iter().filter(|(id, policy)| {
            let there = there.get(id);
            there.is_none_or(|there| !Arc::ptr_eq(there, policy))
        });
        let changed = changed.map(|(id, policy)| (*id, Some(&**policy)));
        // One that is refused is no reason to leave another source open.
        for (id, policy) in gone.chain(changed) {
            let this = self.database.write(|data| save_policy(data, id, policy));
            saved = saved.and(this);
        }
        saved
    }
}

fn not_understood(what: &str, id: i64) -> StoreError {
    let id = id.cast_unsigned();
    tracing::warn!(id, "this version cannot read {what}, so agents are stopped");
    StoreError::NotReadable
}

/// Makes the file say who is connected, whatever was there before. They are few, so nothing has to be known about it.
///
/// True if it had a token that nobody has now.
pub(crate) fn save_clients(data: &Connection, now: &StoredAgents) -> rusqlite::Result<bool> {
    if is_paused(data)? != Some(now.paused) {
        let paused = vec![("paused", now.paused.into())];
        rows::save(data, "agents", 1, paused, None)?;
    }
    let mut missing = now.clients.clone();
    let mut forgets = false;
    for (id, found) in clients(data)? {
        let id_now = ClientId::new(id.cast_unsigned());
        let pair = found.as_ref().zip(missing.get(&id_now));
        if pair.is_some_and(|(found, now)| *found == **now) {
            missing.remove(&id_now);
            continue;
        }
        forgets |= pair.is_none_or(|(found, now)| found.token != now.token);
        data.prepare_cached("DELETE FROM client WHERE id = ?1")?
            .execute([id])?;
    }
    for client in missing.values() {
        let Client {
            id,
            name,
            token,
            token_since,
        } = &**client;
        let client = vec![
            ("name", (**name).clone().into()),
            ("token", token.bytes().to_vec().into()),
            ("token_since", token_since.micros().into()),
        ];
        rows::save(data, "client", id.number().cast_signed(), client, None)?;
    }
    Ok(forgets)
}

/// Takes away every policy that is another one in `now`, or that cannot be read. Returns what is left.
fn leave_equal(data: &Connection, now: &Policies) -> rusqlite::Result<Policies> {
    let mut left = Policies::new();
    for (id, found) in policies(data)? {
        let source = SourceId::new(id.cast_unsigned());
        match now.get(&source) {
            Some(policy) if found.as_ref() == Some(policy) => {
                left.insert(source, policy.clone());
            }
            _ => save_policy(data, source, None)?,
        }
    }
    Ok(left)
}

fn save_policy(
    data: &Connection,
    source: SourceId,
    policy: Option<&SourcePolicy>,
) -> rusqlite::Result<()> {
    let id = source.number().cast_signed();
    let Some(policy) = policy else {
        return data
            .prepare_cached("DELETE FROM policy WHERE id = ?1")?
            .execute([id])
            .map(drop);
    };
    let is_stored = data
        .prepare_cached("SELECT 1 FROM source WHERE id = ?1")?
        .exists([id])?;
    if !is_stored {
        // The next start does not know this source, so there is nothing that the policy could open or close.
        return Ok(());
    }
    rows::save(data, "policy", id, columns(policy)?, None)
}

fn columns(policy: &SourcePolicy) -> rusqlite::Result<Columns> {
    // Each field has its column here. A new one does not compile before it has one too.
    let SourcePolicy {
        given_for,
        mode,
        for_production,
        shares_work,
        masks,
        tables,
    } = policy;
    if *masks.names() != NameRule::default() {
        // Without them, the next start would mask less.
        let missing = "there is no column for words of the human's own yet";
        return Err(rusqlite::Error::ToSqlConversionFailure(missing.into()));
    }
    let rules: Vec<_> = masks.columns().collect();
    Ok(vec![
        (
            "given_for",
            given_for.as_ref().map(json).transpose()?.into(),
        ),
        ("mode", word(mode).map_err(not_json)?.into()),
        ("for_production", (*for_production).into()),
        ("shares_work", (*shares_work).into()),
        ("masks", json(&rules)?.into()),
        ("tables", tables.as_ref().map(json).transpose()?.into()),
    ])
}

fn json(value: &impl Serialize) -> rusqlite::Result<String> {
    serde_json::to_string(value).map_err(not_json)
}

/// `None` if the file does not say it.
fn is_paused(data: &Connection) -> rusqlite::Result<Option<bool>> {
    data.query_row("SELECT paused FROM agents", [], |row| row.get(0))
        .optional()
}

fn clients(data: &Connection) -> rusqlite::Result<Found<Client>> {
    all(data, "SELECT * FROM client", client)
}

fn policies(data: &Connection) -> rusqlite::Result<Found<SourcePolicy>> {
    all(data, "SELECT * FROM policy", policy)
}

/// An error if the disk fails. `None` for a row that was read and not understood.
fn all<T>(
    data: &Connection,
    query: &str,
    read: fn(&Row<'_>) -> Option<T>,
) -> rusqlite::Result<Found<T>> {
    data.prepare(query)?
        .query_map([], |row| Ok((row.get("id")?, read(row))))?
        .collect()
}

fn client(row: &Row<'_>) -> Option<Client> {
    Some(Client {
        id: ClientId::new(row.get::<_, i64>("id").ok()?.cast_unsigned()),
        name: row.get::<_, String>("name").ok()?.into(),
        token: TokenHash::new(row.get("token").ok()?),
        token_since: Timestamp::from_micros(row.get("token_since").ok()?),
    })
}

fn policy(row: &Row<'_>) -> Option<SourcePolicy> {
    let text = |column| row.get::<_, Option<String>>(column).ok();
    let masks: Vec<ColumnRule> = serde_json::from_str(&text("masks")??).ok()?;
    let given_for = text("given_for")?.map(|given| serde_json::from_str(&given));
    let tables = text("tables")?.map(|tables| serde_json::from_str(&tables));
    Some(SourcePolicy {
        given_for: given_for.transpose().ok()?,
        mode: from_word(text("mode")??)?,
        for_production: row.get("for_production").ok()?,
        shares_work: row.get("shares_work").ok()?,
        masks: Arc::new(Masks::new(NameRule::default(), masks)),
        tables: tables.transpose().ok()?,
    })
}
