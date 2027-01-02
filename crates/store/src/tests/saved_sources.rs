use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::thread;

use rusqlite::params;
use tandem_core::{
    Authority, Environment, GoogleCertificate, GroupName, InstanceLink, InstanceName,
    PasswordState, Source, SourceConfig, SourceId, SourceStore, StoreError, StoredSources, TlsMode,
    Unreadable, UnreadableSource, Way, Workspace,
};

use super::{Place, source};
use crate::Store;

fn insert(store: &Store, id: i64, environment: &str, config: &str) {
    let add = "INSERT INTO source (id, name, environment, config, password_state)
               VALUES (?1, 'kept', ?2, ?3, 'InKeychain')";
    store
        .database
        .write(|data| data.execute(add, params![id, environment, config]))
        .unwrap();
}

fn group(name: &str) -> Option<GroupName> {
    Some(GroupName::new(name).unwrap())
}

fn in_group(source: Source, name: &str) -> Source {
    let group = group(name);
    Source { group, ..source }
}

/// One column of one source, as it stands in the file.
fn column(store: &Store, name: &str, id: i64) -> Option<String> {
    let column = format!("SELECT {name} FROM source WHERE id = ?1");
    let read = store
        .database
        .read(|data| data.query_row(&column, [id], |row| row.get(0)));
    read.unwrap()
}

#[test]
fn a_new_folder_has_no_sources() {
    let place = Place::new();
    assert_eq!(place.open().unwrap().sources(), Ok(Vec::new().into()));
}

#[test]
fn a_source_returns_exactly_as_it_was_saved() {
    let place = Place::new();
    let mut expected = Vec::new();
    for (number, environment, tls, password) in [
        (1, Environment::Local, TlsMode::Off, PasswordState::NotGiven),
        (
            2,
            Environment::Development,
            TlsMode::Encrypt,
            PasswordState::Saving,
        ),
        (
            3,
            Environment::Staging,
            TlsMode::VerifyAuthority,
            PasswordState::InKeychain,
        ),
        (
            i64::MAX as u64 + 1,
            Environment::Production,
            TlsMode::VerifyFull,
            PasswordState::OnlyThisSession,
        ),
        (
            u64::MAX,
            Environment::Production,
            TlsMode::VerifyFull,
            PasswordState::InKeychain,
        ),
    ] {
        let SourceConfig::Postgres(mut config) = source(number).config else {
            panic!("not PostgreSQL")
        };
        config.tls = tls;
        expected.push(Source {
            environment,
            password,
            config: SourceConfig::Postgres(config),
            group: group(["prod", "Kiểm thử"][number as usize % 2]),
            ..source(number)
        });
    }
    // What the form leaves empty.
    let SourceConfig::Postgres(config) = &mut expected[0].config else {
        panic!("not PostgreSQL")
    };
    (config.host, config.role) = Default::default();
    (config.schema, config.authority) = Default::default();

    let store = place.open().unwrap();
    for source in &expected {
        store.save_source(source).unwrap();
    }
    drop(store);

    let found = place.open().unwrap().sources().unwrap().readable;
    assert_eq!(found, expected);
}

/// A later source has the larger id, so this is the order in which the human added them. SQLite takes the largest ids
/// for negative numbers.
#[test]
fn sources_come_in_the_order_of_their_ids() {
    let place = Place::new();
    let store = place.open().unwrap();
    let largest_positive = i64::MAX as u64;
    let in_order = [
        1,
        2,
        9 << 32,
        largest_positive,
        largest_positive + 1,
        u64::MAX,
    ];
    for number in [3, 5, 1, 4, 0, 2].map(|place| in_order[place]) {
        store.save_source(&source(number)).unwrap();
    }
    let changed = Source {
        name: "changed".into(),
        ..source(2)
    };
    store.save_source(&changed).unwrap();
    let ids = |store: &Store| {
        let found = store.sources().unwrap().readable;
        found
            .iter()
            .map(|source| source.id.number())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&store), in_order);
    drop(store);
    assert_eq!(ids(&place.open().unwrap()), in_order, "after a restart");
}

#[test]
fn saving_again_replaces_the_source_and_nothing_that_belongs_to_it() {
    let place = Place::new();
    let store = place.open().unwrap();
    store.save_source(&source(7)).unwrap();
    // As a later slice will have it.
    let note = "CREATE TABLE note (source INTEGER REFERENCES source ON DELETE CASCADE) STRICT;
               INSERT INTO note VALUES (7);";
    store
        .database
        .write(|data| data.execute_batch(note))
        .unwrap();

    let changed = Source {
        name: "renamed".into(),
        password: PasswordState::InKeychain,
        ..source(7)
    };
    store.save_source(&changed).unwrap();

    assert_eq!(store.sources(), Ok(vec![changed].into()));
    let count = "SELECT count(*) FROM note";
    let notes: i64 = store
        .database
        .read(|data| data.query_row(count, [], |row| row.get(0)))
        .unwrap();
    assert_eq!(notes, 1);
}

/// These rows are what the first version wrote. They stay as they are here, whatever becomes of the types. If this test
/// fails, real people lose their sources: give the new field a default.
#[test]
fn rows_of_the_first_version_stay_readable() {
    let place = Place::new();
    let store = place.open().unwrap();
    insert(
        &store,
        1,
        "Production",
        r#"{"Postgres":{"host":"db.example.com","port":5432,"database":"shop","role":"reader","schema":"sales","tls":"VerifyFull","authority":"/etc/ssl/shop.pem"}}"#,
    );
    insert(
        &store,
        2,
        "Local",
        r#"{"Postgres":{"host":"","port":5433,"database":"","role":"","schema":null,"tls":"Off","authority":null}}"#,
    );
    let found = store.sources().unwrap().readable;
    assert_eq!(found.len(), 2);
    let SourceConfig::Postgres(config) = &found[0].config else {
        panic!("not PostgreSQL")
    };
    assert_eq!(config.host, "db.example.com");
    assert_eq!(config.tls, TlsMode::VerifyFull);
    assert_eq!(found[1].environment, Environment::Local);
}

#[test]
fn what_this_version_writes_is_what_the_first_version_wrote() {
    let place = Place::new();
    let store = place.open().unwrap();
    store.save_source(&source(1)).unwrap();
    let columns =
        "SELECT name || '|' || environment || '|' || config || '|' || password_state FROM source";
    let row: String = store
        .database
        .read(|data| data.query_row(columns, [], |row| row.get(0)))
        .unwrap();
    assert_eq!(
        row,
        r#"Đơn hàng|Production|{"Postgres":{"host":"db.example.com","port":5432,"database":"shop","role":"reader","schema":"sales","tls":"VerifyFull","authority":"/etc/ssl/shop.pem"}}|Saving"#
    );
}

#[test]
fn what_this_version_does_not_know_hides_only_itself() {
    let place = Place::new();
    let store = place.open().unwrap();
    store.save_source(&source(1)).unwrap();
    let SourceConfig::Postgres(known) = source(1).config else {
        panic!("not PostgreSQL")
    };
    let known = serde_json::to_string(&known).unwrap();
    insert(&store, 2, "Local", r#"{"Oracle":{"host":"x"}}"#);
    insert(&store, 3, "Moon", &format!(r#"{{"Postgres":{known}}}"#));
    insert(
        &store,
        4,
        "Local",
        &format!(
            r#"{{"Postgres":{}}}"#,
            known.replace("VerifyFull", "VerifyMore")
        ),
    );
    insert(&store, 5, "Local", "not JSON");
    insert(
        &store,
        6,
        "Local",
        &format!(
            r#"{{"Postgres":{}}}"#,
            known.replace('{', r#"{"added_later":1,"#)
        ),
    );

    insert(
        &store,
        7,
        "Production",
        &format!(r#"{{"Postgres":{known}}}"#),
    );
    let safe = "UPDATE source SET password_state = 'InASafe' WHERE id = 7";
    store.database.write(|data| data.execute(safe, [])).unwrap();

    let ids = |store: &Store| {
        let sources = store.sources().unwrap().readable;
        sources
            .iter()
            .map(|one| one.id.number())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&store), [1, 6]);
    let unreadable = |id, environment, why| UnreadableSource {
        id: SourceId::new(id),
        name: "kept".into(),
        environment,
        group: None,
        why,
    };
    let local = Some(Environment::Local);
    assert_eq!(
        store.sources().unwrap().unreadable,
        [
            unreadable(2, local, Unreadable::Config),
            unreadable(3, None, Unreadable::Environment),
            unreadable(4, local, Unreadable::Config),
            unreadable(5, local, Unreadable::Config),
            unreadable(7, Some(Environment::Production), Unreadable::PasswordState),
        ],
        "each is named, with what is known about it"
    );

    store.save_source(&source(1)).unwrap();
    let count = "SELECT count(*) FROM source";
    let stored: i64 = store
        .database
        .read(|data| data.query_row(count, [], |row| row.get(0)))
        .unwrap();
    assert_eq!(stored, 7, "the others are still there");
}

/// A newer version has made it. Its name and its group are for the human as ever, and everything else waits for it.
#[test]
fn a_source_of_big_query_is_named_and_left_as_it_is() {
    let place = Place::new();
    let store = place.open().unwrap();
    let of_a_newer_version = r#"{"BigQuery":{"account":"linh@example.com","project":"shop-events","shown":["shop-public"],"dataset":"web_events","limits":{"ask_above":21474836480,"refuse_above":1099511627776,"cents_per_tib":625}}}"#;
    assert!(serde_json::from_str::<SourceConfig>(of_a_newer_version).is_ok());
    insert(&store, 1, "Production", of_a_newer_version);
    let mut found = store.sources().unwrap();
    assert_eq!(found.readable, []);
    assert_eq!(found.unreadable.len(), 1);
    assert_eq!(found.unreadable[0].why, Unreadable::Config);

    found.unreadable[0].group = group("prod");
    store.save_sources(&found).unwrap();
    assert_eq!(store.sources(), Ok(found));
    assert_eq!(column(&store, "config", 1).unwrap(), of_a_newer_version);
}

#[test]
fn a_source_keeps_the_instance_that_it_was_found_by() {
    let place = Place::new();
    let store = place.open().unwrap();
    let mut found = source(1);
    let SourceConfig::Postgres(config) = &mut found.config else {
        panic!("not PostgreSQL")
    };
    config.instance = Some(Box::new(InstanceLink {
        name: InstanceName::AlloyDb {
            project: "shop-dev".into(),
            region: "asia-southeast1".into(),
            cluster: "orders".into(),
            instance: "orders-primary".into(),
        },
        id: Some("7c3e1a52-90f4-4d1b-8a6e-2b5d9c07f318".into()),
        way: Way::Private,
        certificate: Some(GoogleCertificate::Own {
            authority: Authority {
                certificate: "-----BEGIN CERTIFICATE-----".into(),
                fingerprint: None,
            },
        }),
    }));
    store.save_source(&found).unwrap();
    assert_eq!(store.sources(), Ok(vec![found].into()));
}

#[test]
fn a_path_that_json_cannot_hold_is_an_error_and_changes_nothing() {
    let place = Place::new();
    let store = place.open().unwrap();
    store.save_source(&source(1)).unwrap();
    let mut odd = source(1);
    let SourceConfig::Postgres(config) = &mut odd.config else {
        panic!("not PostgreSQL")
    };
    config.authority = Some(OsString::from_vec(vec![b'/', 0xff]).into());
    assert_eq!(store.save_source(&odd), Err(StoreError::NotWritable));
    assert_eq!(store.sources(), Ok(vec![source(1)].into()));
}

#[test]
fn many_threads_share_one_store() {
    let place = Place::new();
    let store = place.open().unwrap();
    thread::scope(|scope| {
        for thread in 0..8 {
            let store = &store;
            scope.spawn(move || {
                for number in 0..25 {
                    store.save_source(&source(thread * 100 + number)).unwrap();
                    store.sources().unwrap();
                }
            });
        }
    });
    assert_eq!(store.sources().unwrap().readable.len(), 200);
}

#[test]
fn a_panic_during_a_write_takes_it_back_and_the_store_goes_on() {
    let place = Place::new();
    let store = place.open().unwrap();
    store.save_source(&source(1)).unwrap();
    thread::scope(|scope| {
        let broken = scope.spawn(|| {
            store.database.write(|data| -> rusqlite::Result<()> {
                data.execute("DELETE FROM source", [])?;
                panic!("on purpose")
            })
        });
        assert!(broken.join().is_err());
    });
    assert_eq!(store.sources(), Ok(vec![source(1)].into()));
    store.save_source(&source(2)).unwrap();
}

/// The two calls the runtime makes, and a start of the app after them.
#[test]
fn the_workspace_starts_with_what_was_stored() {
    let place = Place::new();
    let store = place.open().unwrap();
    let mut refused = source(1);
    refused.password = PasswordState::OnlyThisSession;
    store.save_source(&refused).unwrap();
    let mut kept = source(2);
    kept.password = PasswordState::InKeychain;
    store.save_source(&kept).unwrap();
    let workspace = Workspace::new(store.stored().unwrap());
    let state = |number| {
        let source = workspace.source(SourceId::new(number)).unwrap();
        source.password
    };
    assert_eq!(state(1), PasswordState::NotGiven);
    assert_eq!(state(2), PasswordState::InKeychain);
}

/// With groups, as "Ungroup", renaming and joining need it.
#[test]
fn several_sources_change_in_one_step_or_not_at_all() {
    let place = Place::new();
    let store = place.open().unwrap();
    for number in [1, 2, 3] {
        store
            .save_source(&in_group(source(number), "test"))
            .unwrap();
    }
    insert(&store, 9, "Moon", "of a newer kind");
    let unreadable = |name: Option<&str>| UnreadableSource {
        id: SourceId::new(9),
        name: "not written".into(),
        environment: None,
        group: name.and_then(group),
        why: Unreadable::Environment,
    };
    let renamed = StoredSources {
        readable: vec![in_group(source(1), "prod"), in_group(source(2), "prod")],
        unreadable: vec![unreadable(Some("prod"))],
    };
    store.save_sources(&renamed).unwrap();
    let groups = |store: &Store| {
        let StoredSources {
            readable,
            unreadable,
        } = store.sources().unwrap();
        let readable = readable.into_iter().map(|source| source.group);
        let unreadable = unreadable.into_iter().map(|source| source.group);
        readable.chain(unreadable).collect::<Vec<_>>()
    };
    let expected = ["prod", "prod", "test", "prod"].map(group);
    assert_eq!(groups(&store), expected);
    assert_eq!(column(&store, "config", 9).unwrap(), "of a newer kind");
    assert_eq!(column(&store, "name", 9).unwrap(), "kept");

    // The last one cannot be written, so the others stay as well.
    let mut odd = source(3);
    let SourceConfig::Postgres(config) = &mut odd.config else {
        panic!("not PostgreSQL")
    };
    config.authority = Some(OsString::from_vec(vec![b'/', 0xff]).into());
    let broken = StoredSources {
        readable: vec![source(1), source(2), odd],
        unreadable: vec![unreadable(None)],
    };
    assert_eq!(store.save_sources(&broken), Err(StoreError::NotWritable));
    assert_eq!(groups(&store), expected);

    let none = StoredSources {
        readable: vec![source(1), source(2), source(3)],
        unreadable: vec![unreadable(None)],
    };
    store.save_sources(&none).unwrap();
    drop(store);
    let store = place.open().unwrap();
    assert_eq!(groups(&store), [None, None, None, None]);
}

#[test]
fn a_removed_source_is_gone_and_the_others_stay() {
    let place = Place::new();
    let store = place.open().unwrap();
    for number in [1, 2, u64::MAX] {
        store.save_source(&source(number)).unwrap();
    }
    insert(&store, 9, "Moon", "of a newer kind");
    for number in [1, 9, u64::MAX, 77] {
        store.remove_source(SourceId::new(number)).unwrap();
    }
    drop(store);
    let left = place.open().unwrap().sources();
    assert_eq!(left, Ok(vec![source(2)].into()));
}

/// The password state changes by itself, and a group changes for many at once. Neither may cost what this version does
/// not understand.
#[test]
fn what_a_newer_version_has_written_stays_until_the_human_changes_it() {
    let place = Place::new();
    let store = place.open().unwrap();
    store.save_source(&source(1)).unwrap();
    let newer = column(&store, "config", 1)
        .unwrap()
        .replace("{\"host\"", "{\"tunnel\":{\"to\":\"x\"},\"host\"");
    let long = "a name that is much longer than what this version takes for a group";
    let write = "UPDATE source SET config = ?1, group_name = ?2";
    store
        .database
        .write(|data| data.execute(write, [&newer, long]))
        .unwrap();

    let mut found = store.sources().unwrap().readable.remove(0);
    assert_eq!(found.group, None, "it is no reason to lose the source");
    found.password = PasswordState::InKeychain;
    store.save_source(&found).unwrap();
    store.save_sources(&vec![found.clone()].into()).unwrap();
    assert_eq!(column(&store, "password_state", 1).unwrap(), "InKeychain");
    assert_eq!(column(&store, "config", 1).unwrap(), newer);
    assert_eq!(column(&store, "group_name", 1).unwrap(), long);

    found = in_group(found, "prod");
    let SourceConfig::Postgres(config) = &mut found.config else {
        panic!("not PostgreSQL")
    };
    config.port = 6432;
    store.save_source(&found).unwrap();
    assert_eq!(store.sources(), Ok(vec![found].into()));
}
