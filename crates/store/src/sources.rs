use rusqlite::{Row, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tandem_core::{
    Hidden, Secret, Source, SourceId, SourceStore, StoreError, StoredSources, Unreadable,
    UnreadableSource,
};

use crate::Store;
use crate::keychain::Fault;

impl SourceStore for Store {
    fn sources(&self) -> Result<StoredSources, StoreError> {
        let stored = self.database.read(|data| {
            // A later source has the larger id. Negative ones are the largest, see `id`.
            let all = "SELECT id, name, environment, config, password_state FROM source ORDER BY id < 0, id";
            data.prepare(all)?
                .query_map([], source)?
                .collect::<rusqlite::Result<Vec<_>>>()
        })?;
        let mut sources = StoredSources::default();
        for source in stored {
            match source {
                Ok(source) => sources.readable.push(source),
                Err(source) => {
                    tracing::warn!(id = %source.id, why = ?source.why, "this version cannot read a source");
                    sources.unreadable.push(source);
                }
            }
        }
        Ok(sources)
    }

    fn save_source(&self, source: &Source) -> Result<(), StoreError> {
        // There is no column for it yet, and nobody would notice that it is gone.
        if source.group.is_some() {
            return Err(StoreError::NotBuilt);
        }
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

    fn save_sources(&self, _sources: &StoredSources) -> Result<(), StoreError> {
        Err(StoreError::NotBuilt)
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

    fn remove_password(&self, _source: SourceId) -> Result<(), StoreError> {
        Err(StoreError::NotBuilt)
    }

    fn remove_source(&self, _source: SourceId) -> Result<(), StoreError> {
        Err(StoreError::NotBuilt)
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

/// The other one if this version does not know what is written there. Nothing is guessed, because a source with less TLS
/// than it was stored with would be dangerous.
fn source(row: &Row<'_>) -> rusqlite::Result<Result<Source, UnreadableSource>> {
    let [name, environment, config, password] = ["name", "environment", "config", "password_state"]
        .map(|column| row.get::<_, String>(column));
    let (id, name) = (id(row)?, Hidden::from(name?));
    let environment = from_word(environment?);
    let config = serde_json::from_str(&config?).ok();
    let password = from_word(password?);
    let why = match (environment, config, password) {
        (Some(environment), Some(config), Some(password)) => {
            return Ok(Ok(Source {
                id,
                name,
                environment,
                config,
                password,
                group: None,
            }));
        }
        (None, _, _) => Unreadable::Environment,
        (_, None, _) => Unreadable::Config,
        (_, _, None) => Unreadable::PasswordState,
    };
    Ok(Err(UnreadableSource {
        id,
        name,
        environment,
        group: None,
        why,
    }))
}

/// The name that `serde` gives a variant without fields.
fn word(value: &impl Serialize) -> serde_json::Result<String> {
    serde_json::from_value(serde_json::to_value(value)?)
}

fn from_word<T: DeserializeOwned>(word: String) -> Option<T> {
    serde_json::from_value(word.into()).ok()
}
