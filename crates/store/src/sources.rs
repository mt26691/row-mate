use rusqlite::{Row, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tandem_core::{Secret, Source, SourceId, SourceStore, StoreError};

use crate::Store;
use crate::keychain::Fault;

impl SourceStore for Store {
    /// Leaves out a source that this version cannot read, such as one of a newer kind, and logs its id. It stays stored.
    fn sources(&self) -> Result<Vec<Source>, StoreError> {
        let stored = self.database.read(|data| {
            data.prepare("SELECT id, name, environment, config, password_state FROM source")?
                .query_map([], |row| Ok((id(row)?, source(row)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()
        })?;
        let readable = stored.into_iter().filter_map(|(id, source)| {
            if source.is_none() {
                tracing::warn!(%id, "this version cannot read a source");
            }
            source
        });
        Ok(readable.collect())
    }

    fn save_source(&self, source: &Source) -> Result<(), StoreError> {
        let text = || {
            Ok::<_, serde_json::Error>((
                word(&source.environment)?,
                serde_json::to_string(&source.config)?,
                word(&source.password)?,
            ))
        };
        let (environment, config, password) = text().map_err(|_| {
            // The only way to get here: JSON has no place for a path that is not UTF-8.
            tracing::warn!(id = %source.id, "a source cannot be written as JSON");
            StoreError::NotWritable
        })?;
        self.database.write(|data| {
            // Not REPLACE: that deletes the row first, and everything that belongs to the source with it.
            data.execute(
                "INSERT INTO source (id, name, environment, config, password_state)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (id) DO UPDATE SET name = excluded.name, environment = excluded.environment,
                     config = excluded.config, password_state = excluded.password_state",
                params![
                    source.id.number().cast_signed(),
                    *source.name,
                    environment,
                    config,
                    password
                ],
            )
            .map(drop)
        })
    }

    fn save_password(&self, source: SourceId, password: &Secret) -> Result<(), StoreError> {
        self.keychain
            .save(self.account(source), password.clone())
            .map_err(|fault| refused(source, fault))
    }

    fn password(&self, source: SourceId) -> Result<Option<Secret>, StoreError> {
        self.keychain
            .find(self.account(source))
            .map_err(|fault| refused(source, fault))
    }
}

impl Store {
    fn account(&self, source: SourceId) -> String {
        format!("{}/{source}", self.keychain_name)
    }
}

fn refused(source: SourceId, fault: Fault) -> StoreError {
    tracing::warn!(%source, ?fault, "the keychain refused");
    StoreError::KeychainRefused
}

/// SQLite knows no unsigned numbers, so an id above `i64::MAX` is stored as a negative one.
fn id(row: &Row<'_>) -> rusqlite::Result<SourceId> {
    Ok(SourceId::new(row.get::<_, i64>("id")?.cast_unsigned()))
}

/// `None` if this version does not know what is written there. Nothing is guessed, because a source with less TLS than
/// it was stored with would be dangerous.
fn source(row: &Row<'_>) -> rusqlite::Result<Option<Source>> {
    let [environment, config, password] =
        ["environment", "config", "password_state"].map(|column| row.get::<_, String>(column));
    let (environment, config, password) = (environment?, config?, password?);
    let (id, name) = (id(row)?, row.get::<_, String>("name")?.into());
    Ok((|| {
        Some(Source {
            id,
            name,
            environment: from_word(environment)?,
            config: serde_json::from_str(&config).ok()?,
            password: from_word(password)?,
        })
    })())
}

/// The name that `serde` gives a variant without fields.
fn word(value: &impl Serialize) -> serde_json::Result<String> {
    serde_json::from_value(serde_json::to_value(value)?)
}

fn from_word<T: DeserializeOwned>(word: String) -> Option<T> {
    serde_json::from_value(word.into()).ok()
}
