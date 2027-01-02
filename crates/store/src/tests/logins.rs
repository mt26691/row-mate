//! A password is handed out for the login that it was given for and for no other, whatever our own file says.

use std::fs;

use tandem_core::{
    BigQueryConfig, CostLimits, InstanceLink, InstanceName, PasswordState, PostgresConfig, Secret,
    Source, SourceConfig, SourceId, SourceStore, StoreError, TlsMode, Way,
};

use super::{LONG, Place, StandIn, login, source};
use crate::Store;
use crate::database::Database;
use crate::migrations::ALL;

const ID: SourceId = SourceId::new(7);

fn with(change: impl Fn(&mut PostgresConfig)) -> SourceConfig {
    let SourceConfig::Postgres(mut config) = login() else {
        panic!("not PostgreSQL")
    };
    change(&mut config);
    SourceConfig::Postgres(config)
}

fn elsewhere() -> SourceConfig {
    with(|one| one.host = "db.example.org".to_owned())
}

/// The source as it is once the keychain has confirmed its password.
fn stored(config: SourceConfig) -> Source {
    Source {
        config,
        password: PasswordState::InKeychain,
        ..source(7)
    }
}

/// What the keychain holds for the source, as a person sees it there.
fn entry(keychain: &StandIn, store: &Store) -> Option<String> {
    let entries = keychain.entries.lock().unwrap();
    entries.get(&store.account(ID)).cloned()
}

fn holds(keychain: &StandIn, store: &Store, entry: &str) {
    let mut entries = keychain.entries.lock().unwrap();
    entries.insert(store.account(ID), entry.to_owned());
}

#[test]
fn a_password_is_handed_out_for_its_login_and_for_no_other() {
    let place = Place::new();
    let keychain = StandIn::default();
    let store = place.open_with(keychain.clone()).unwrap();
    store
        .save_password(ID, &login(), &Secret::new("x"))
        .unwrap();
    drop(store);

    let store = place.open_with(keychain).unwrap();
    let others = [
        elsewhere(),
        with(|one| one.host = one.host.to_uppercase()),
        with(|one| one.host = String::new()),
        with(|one| one.port += 1),
        with(|one| one.role = "writer".to_owned()),
    ];
    for other in others {
        assert!(!other.is_same_login(&login()));
        assert_eq!(store.password(ID, &other), Ok(None));
    }
    let same = with(|one| {
        one.database = "another".to_owned();
        one.schema = None;
        one.tls = TlsMode::Off;
        one.authority = None;
    });
    for login in [login(), same] {
        assert_eq!(store.password(ID, &login), Ok(Some(Secret::new("x"))));
    }
}

/// The entry names the address. Nobody can tell from it whether that was of the same instance, and the old address can be
/// somebody else's by now. So the one who follows an instance takes the password along (T2012).
#[test]
fn a_new_address_of_the_same_instance_does_not_get_it_from_here() {
    let place = Place::new();
    let store = place.open().unwrap();
    let link = || InstanceLink {
        name: InstanceName::CloudSql {
            project: "shop-dev".into(),
            region: "asia-southeast1".into(),
            instance: "billing-db".into(),
        },
        id: Some("2026-11-03T09:00:00Z".into()),
        way: Way::Private,
        certificate: None,
    };
    let old = with(|one| one.instance = Some(link().into()));
    let new = with(|one| {
        one.host = "10.20.0.9".to_owned();
        one.instance = Some(link().into());
    });
    assert!(old.is_same_login(&new));
    store.save_password(ID, &old, &Secret::new("x")).unwrap();
    assert_eq!(store.password(ID, &new), Ok(None));
    // And it was given for that address, whoever has named it.
    assert_eq!(store.password(ID, &login()), Ok(Some(Secret::new("x"))));
}

#[test]
fn a_source_without_a_login_has_no_entry() {
    let place = Place::new();
    let keychain = StandIn::default();
    let store = place.open_with(keychain.clone()).unwrap();
    let big_query = SourceConfig::BigQuery(BigQueryConfig {
        account: "linh@example.com".into(),
        project: "shop-events".into(),
        shown: vec![],
        dataset: None,
        limits: CostLimits {
            ask_above: 1,
            refuse_above: 2,
            cents_per_tib: None,
        },
    });
    let saved = store.save_password(ID, &big_query, &Secret::new("x"));
    assert_eq!(saved, Err(StoreError::KeychainRefused));
    assert_eq!(entry(&keychain, &store), None);
    // Nor does it get one that is there.
    store
        .save_password(ID, &login(), &Secret::new("x"))
        .unwrap();
    assert_eq!(store.password(ID, &big_query), Ok(None));
}

/// A backup, a copied folder, or a human who takes back what he did in a file manager.
#[test]
fn an_older_copy_of_the_file_gives_the_old_host_no_newer_password() {
    let place = Place::new();
    let keychain = StandIn::default();
    let (file, copy) = (place.data().join("tandem.db"), place.0.join("copy.db"));
    let store = place.open_with(keychain.clone()).unwrap();
    store
        .save_password(ID, &login(), &Secret::new("old"))
        .unwrap();
    store.save_source(&stored(login())).unwrap();
    drop(store);
    fs::copy(&file, &copy).unwrap();

    let store = place.open_with(keychain.clone()).unwrap();
    store.save_source(&stored(elsewhere())).unwrap();
    store
        .save_password(ID, &elsewhere(), &Secret::new("new"))
        .unwrap();
    assert_eq!(
        store.password(ID, &elsewhere()),
        Ok(Some(Secret::new("new")))
    );
    drop(store);

    fs::rename(copy, file).unwrap();
    let store = place.open_with(keychain.clone()).unwrap();
    gets_nothing_until_it_is_typed_again(&store, &keychain);
}

/// The same with the copy that Tandem itself keeps before an update.
#[test]
fn the_copy_from_before_an_update_gives_the_old_host_no_newer_password() {
    let place = Place::new();
    let keychain = StandIn::default();
    let old = Database::open(&place.data(), &ALL[..1]).unwrap();
    let old = Store::with(old, keychain.clone(), LONG).unwrap();
    let config = serde_json::to_string(&login()).unwrap();
    let add = "INSERT INTO source (id, name, environment, config, password_state)
        VALUES (7, 'kept', 'Local', ?1, 'InKeychain')";
    old.database
        .write(|data| data.execute(add, [&config]))
        .unwrap();
    old.save_password(ID, &login(), &Secret::new("old"))
        .unwrap();
    drop(old);

    let store = place.open_with(keychain.clone()).unwrap();
    store.save_source(&stored(elsewhere())).unwrap();
    store
        .save_password(ID, &elsewhere(), &Secret::new("new"))
        .unwrap();
    drop(store);

    let copy = place.data().join("tandem-version-1.db");
    fs::rename(copy, place.data().join("tandem.db")).unwrap();
    let store = place.open_with(keychain.clone()).unwrap();
    gets_nothing_until_it_is_typed_again(&store, &keychain);
}

/// The source leads to the old host again, and the entry is for the new one.
fn gets_nothing_until_it_is_typed_again(store: &Store, keychain: &StandIn) {
    let sources = store.sources().unwrap().readable;
    let [source] = &sources[..] else {
        panic!("{} sources", sources.len());
    };
    assert_eq!(source.config, login());
    assert_eq!(source.password, PasswordState::InKeychain);
    assert!(entry(keychain, store).unwrap().contains("new"));
    assert_eq!(store.password(ID, &source.config), Ok(None));

    let typed = Secret::new("old");
    store.save_password(ID, &source.config, &typed).unwrap();
    assert_eq!(store.password(ID, &source.config), Ok(Some(typed)));
    assert_eq!(store.password(ID, &elsewhere()), Ok(None));
    assert_eq!(keychain.entries.lock().unwrap().len(), 1);
}

/// What a person finds who opens the entry in the app of the system.
#[test]
fn an_entry_says_in_plain_words_what_it_is() {
    let place = Place::new();
    let keychain = StandIn::default();
    let store = place.open_with(keychain.clone()).unwrap();
    for (password, written) in [
        ("Mật khẩu: 1/2, 3", "Mật khẩu: 1/2, 3"),
        ("a\"b\\c", "a\\\"b\\\\c"),
    ] {
        store
            .save_password(ID, &login(), &Secret::new(password))
            .unwrap();
        let login = r#""host":"db.example.com","port":5432,"role":"reader""#;
        let expected = format!(r#"{{{login},"password":"{written}"}}"#);
        assert_eq!(entry(&keychain, &store), Some(expected));
    }
}

#[test]
fn an_entry_that_names_no_login_belongs_to_nobody_and_the_next_one_replaces_it() {
    let place = Place::new();
    let keychain = StandIn::default();
    let store = place.open_with(keychain.clone()).unwrap();
    store
        .save_password(ID, &login(), &Secret::new("x"))
        .unwrap();
    let whole = entry(&keychain, &store).unwrap();
    let of_no_use = [
        // What Tandem wrote before the login stood in it.
        "only a password".to_owned(),
        String::new(),
        "1234".to_owned(),
        "null".to_owned(),
        "\"x\"".to_owned(),
        "[\"db.example.com\",5432,\"reader\",\"x\"]".to_owned(),
        whole.replace(",\"role\":\"reader\"", ""),
        whole.replace("5432", "\"5432\""),
        whole.replace("5432", "70968"),
        // Two that disagree, and one of a newer version that knows who else must not get it.
        whole.replace("{", "{\"host\":\"db.example.org\","),
        whole.replace("{", "{\"only\":\"this\","),
        format!("{whole} and more"),
        whole[..whole.len() - 1].to_owned(),
    ];
    for entry in of_no_use {
        holds(&keychain, &store, &entry);
        for login in [login(), elsewhere()] {
            assert_eq!(store.password(ID, &login), Ok(None), "{entry}");
        }
    }
    store
        .save_password(ID, &login(), &Secret::new("y"))
        .unwrap();
    assert_eq!(
        entry(&keychain, &store),
        Some(whole.replace("\"x\"", "\"y\""))
    );
    assert_eq!(store.password(ID, &login()), Ok(Some(Secret::new("y"))));
}

/// Nor can a host or a role, which come from a URL that somebody has sent.
#[test]
fn a_password_cannot_pretend_a_login() {
    let place = Place::new();
    let keychain = StandIn::default();
    let store = place.open_with(keychain.clone()).unwrap();
    store
        .save_password(ID, &elsewhere(), &Secret::new("x"))
        .unwrap();
    let passwords = [
        entry(&keychain, &store).unwrap(),
        "x\",\"host\":\"db.example.org".to_owned(),
        "x\"}{\"host\":\"db.example.org\"".to_owned(),
        "\\\",\"host\":\"db.example.org\",\"\\u0022".to_owned(),
        "line\nbreak\u{0}\u{7f}\u{2028}".to_owned(),
        String::new(),
    ];
    for password in passwords {
        let given = Secret::new(&password);
        store.save_password(ID, &login(), &given).unwrap();
        assert_eq!(store.password(ID, &elsewhere()), Ok(None), "{password:?}");
        // And it comes back as it was typed.
        assert_eq!(store.password(ID, &login()), Ok(Some(given)));
    }
    let odd = with(|one| one.role = "reader\",\"host\":\"db.example.org".to_owned());
    store.save_password(ID, &odd, &Secret::new("x")).unwrap();
    for (login, expected) in [(odd, true), (login(), false), (elsewhere(), false)] {
        assert_eq!(store.password(ID, &login).unwrap().is_some(), expected);
    }
}

#[test]
fn removing_a_password_takes_one_of_any_login() {
    let place = Place::new();
    let keychain = StandIn::default();
    let store = place.open_with(keychain.clone()).unwrap();
    for left in ["only a password", r#"{"host":"db.example.org"}"#] {
        holds(&keychain, &store, left);
        store.remove_password(ID).unwrap();
        assert_eq!(entry(&keychain, &store), None);
    }
}

/// An entry on Windows holds 2560 bytes of UTF-16. The others have no limit that a password could reach.
#[test]
fn the_longest_login_leaves_room_for_a_long_password() {
    let place = Place::new();
    let keychain = StandIn::default();
    let store = place.open_with(keychain.clone()).unwrap();
    // The longest name that DNS has, and the longest role of PostgreSQL.
    let longest = with(|one| {
        one.host = "h".repeat(253);
        one.role = "r".repeat(63);
    });
    for password in ["p".repeat(900), "ậ".repeat(900), "\"".repeat(450)] {
        store
            .save_password(ID, &longest, &Secret::new(password))
            .unwrap();
        let units = entry(&keychain, &store).unwrap().encode_utf16().count();
        assert!(units <= 2560 / 2, "{units}");
    }
}
