use rusqlite::{Connection, OptionalExtension, Row};
use tandem_core::{
    GroupName, Hidden, Secret, Source, SourceConfig, SourceId, SourceStore, StoreError,
    StoredSources, Unreadable, UnreadableSource,
};

use crate::Store;
use crate::entry;
use crate::keychain::Fault;
use crate::rows::{self, Columns, from_word, not_json, word};

const ALL: &str = "SELECT id, name, environment, config, password_state, group_name FROM source";

impl SourceStore for Store {
    fn sources(&self) -> Result<StoredSources, StoreError> {
        let stored = self.database.read(|data| {
            // A later source has the larger id. Negative ones are the largest, see `id`.
            data.prepare(&format!("{ALL} ORDER BY id < 0, id"))?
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
        self.database.write(|data| save(data, source))
    }

    fn save_sources(&self, sources: &StoredSources) -> Result<(), StoreError> {
        self.database.write(|data| {
            sources
                .readable
                .iter()
                .try_for_each(|source| save(data, source))?;
            sources.unreadable.iter().try_for_each(|source| {
                let now = group(&source.group);
                let before = stored(data, source.id)?.map(|found| match found {
                    Ok(found) => group(&found.group),
                    Err(found) => group(&found.group),
                });
                // Without the source there is nothing that could have a group.
                before.map_or(Ok(()), |before| {
                    rows::save(data, "source", number(source.id), now, Some(before))
                })
            })
        })
    }

    fn save_password(
        &self,
        source: SourceId,
        login: &SourceConfig,
        password: &Secret,
    ) -> Result<(), StoreError> {
        entry::of(login, password)
            .and_then(|entry| self.keychain.save(self.account(source), entry))
            .map_err(|fault| refused(source, fault))
    }

    fn password(
        &self,
        source: SourceId,
        login: &SourceConfig,
    ) -> Result<Option<Secret>, StoreError> {
        let found = self.keychain.find(self.account(source));
        let Some(entry) = found.map_err(|fault| refused(source, fault))? else {
            return Ok(None);
        };
        let password = entry::password_for(login, &entry);
        if password.is_none() {
            tracing::info!(%source, "the password in the keychain is not for the login of this source");
        }
        Ok(password)
    }

    fn remove_password(&self, source: SourceId) -> Result<(), StoreError> {
        self.keychain
            .remove(self.account(source))
            .map_err(|fault| refused(source, fault))
    }

    fn remove_source(&self, source: SourceId) -> Result<(), StoreError> {
        let remove = "DELETE FROM source WHERE id = ?1";
        self.database
            .write(|data| data.execute(remove, [number(source)]).map(drop))
    }
}

impl Store {
    /// Under which account the keychain has the password of a source. Only for a person who has to look for it there.
    ///
    /// The window keeps this until it goes, so it does not hold the store, whose file would stay locked.
    pub fn accounts(&self) -> impl Fn(SourceId) -> String + Send + use<> {
        let keychain_name = self.keychain_name.clone();
        move |source| format!("{keychain_name}/{source}")
    }

    pub(crate) fn account(&self, source: SourceId) -> String {
        self.accounts()(source)
    }
}

fn refused(source: SourceId, fault: Fault) -> StoreError {
    tracing::warn!(%source, ?fault, "the keychain refused");
    StoreError::KeychainRefused
}

fn save(data: &Connection, source: &Source) -> rusqlite::Result<()> {
    // One that cannot be read is replaced as a whole, because nobody knows what has changed in it.
    let before = stored(data, source.id)?.and_then(Result::ok);
    let before = before.map(|before| columns(&before)).transpose()?;
    rows::save(data, "source", number(source.id), columns(source)?, before)
}

fn columns(source: &Source) -> rusqlite::Result<Columns> {
    // Each field has its column here. A new one does not compile before it has one too.
    let Source {
        id: _,
        name,
        environment,
        config,
        password,
        group: its,
    } = source;
    let mut columns = vec![
        ("name", (**name).clone().into()),
        ("environment", word(environment).map_err(not_json)?.into()),
        // Fails for a path that is not UTF-8, because JSON has no place for it.
        (
            "config",
            serde_json::to_string(config).map_err(not_json)?.into(),
        ),
        ("password_state", word(password).map_err(not_json)?.into()),
    ];
    columns.extend(group(its));
    Ok(columns)
}

fn group(group: &Option<GroupName>) -> Columns {
    let name = group.as_ref().map(|group| group.as_str().to_owned());
    vec![("group_name", name.into())]
}

/// `None` if there is no such source.
fn stored(
    data: &Connection,
    id: SourceId,
) -> rusqlite::Result<Option<Result<Source, UnreadableSource>>> {
    data.prepare_cached(&format!("{ALL} WHERE id = ?1"))?
        .query_row([number(id)], source)
        .optional()
}

/// SQLite knows no unsigned numbers, so an id above `i64::MAX` is stored as a negative one.
fn number(id: SourceId) -> i64 {
    id.number().cast_signed()
}

/// A newer version has made the other ones. They are kept as they are and shown as what this version cannot use, until it
/// has a connector for them (T2112).
fn can_be_opened(config: &SourceConfig) -> bool {
    match config {
        SourceConfig::Postgres(_) => true,
        SourceConfig::BigQuery(_) => false,
    }
}

/// The other one if this version does not know what is written there. Nothing is guessed, because a source with less TLS
/// than it was stored with would be dangerous.
fn source(row: &Row<'_>) -> rusqlite::Result<Result<Source, UnreadableSource>> {
    let [name, environment, config, password] = ["name", "environment", "config", "password_state"]
        .map(|column| row.get::<_, String>(column));
    let id = SourceId::new(row.get::<_, i64>("id")?.cast_unsigned());
    let name = Hidden::from(name?);
    let environment = from_word(environment?);
    let config = serde_json::from_str(&config?).ok().filter(can_be_opened);
    let password = from_word(password?);
    // What cannot be a name is no group, and never a reason to lose the source.
    let group: Option<String> = row.get("group_name")?;
    let group = group.and_then(|name| GroupName::new(&name).ok());
    let why = match (environment, config, password) {
        (Some(environment), Some(config), Some(password)) => {
            return Ok(Ok(Source {
                id,
                name,
                environment,
                config,
                password,
                group,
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
        group,
        why,
    }))
}
