//! With migrations of its own, because the real list only ever grows.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};
use std::{fs, process, thread};

use tandem_core::{
    AgentStore, AuditLog, ClientId, Conclusion, Decision, Reason, SourceStore, StoredAgents,
    WorkspaceId, WorkspaceStore,
};

use super::audit::call;
use super::saved_agents::{agents, client, policy};
use super::saved_workspaces::{tab, workspace};
use super::{Place, READY, Running, folder, in_process, source};
use crate::OpenError;
use crate::database::Database;
use crate::migrations::ALL;

const FIRST: &str = "CREATE TABLE tab (id INTEGER PRIMARY KEY, text TEXT NOT NULL) STRICT;
    CREATE TABLE version (tab INTEGER NOT NULL REFERENCES tab ON DELETE CASCADE) STRICT;
    INSERT INTO tab VALUES (1, 'select 1');
    INSERT INTO version VALUES (1);";
const SECOND: &str = "ALTER TABLE tab ADD COLUMN title TEXT;";
/// Fills more than SQLite keeps in memory, so that unfinished pages are on the disk, and then never ends.
const ENDLESS: &str = "DELETE FROM tab;
    CREATE TABLE filler (data BLOB) STRICT;
    WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 5000)
        INSERT INTO filler SELECT randomblob(1000) FROM n;
    WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT count(*) FROM n;";

fn number(database: &Database, sql: &str) -> i64 {
    database
        .read(|data| data.query_row(sql, [], |row| row.get(0)))
        .unwrap()
}

/// What the migrations up to [`FIRST`] leave behind.
fn is_old(data: &Path) {
    let old = Database::open(data, &[FIRST]).unwrap();
    assert_eq!(
        number(&old, "SELECT user_version FROM pragma_user_version"),
        1
    );
    assert_eq!(number(&old, "SELECT count(*) FROM sqlite_schema"), 2);
    assert_eq!(
        number(&old, "SELECT count(*) FROM tab JOIN version ON tab = id"),
        1
    );
}

#[test]
fn an_older_database_gets_what_is_missing_and_keeps_its_rows() {
    let data = Place::new();
    drop(Database::open(&data.data(), &[FIRST]).unwrap());
    for _ in 0..2 {
        let new = Database::open(&data.data(), &[FIRST, SECOND]).unwrap();
        assert_eq!(
            number(&new, "SELECT user_version FROM pragma_user_version"),
            2
        );
        let untitled = "SELECT count(*) FROM tab WHERE title IS NULL AND text = 'select 1'";
        assert_eq!(number(&new, untitled), 1);
    }
}

#[test]
fn a_migration_that_fails_leaves_the_old_state() {
    let place = Place::new();
    drop(Database::open(&place.data(), &[FIRST]).unwrap());
    let broken = [
        "DELETE FROM tab; CREATE TABLE added (id INTEGER); CREATE TABLE tab (id INTEGER);",
        "DROP TABLE tab; nonsense;",
        // Foreign keys are off meanwhile, so nothing else would notice.
        "DELETE FROM tab;",
    ];
    for migration in broken {
        // The good one before it is taken back as well.
        let opened = Database::open(&place.data(), &[FIRST, SECOND, migration]);
        assert_eq!(opened.err(), Some(OpenError::NotUpgraded), "{migration}");
        // Nothing of ours can be set aside or read then either.
        let opened = Database::open_leniently(&place.data(), &[FIRST, SECOND, migration]);
        assert_eq!(opened.err(), Some(OpenError::NotUpgraded), "{migration}");
        is_old(&place.data());
        // However often it is tried, there is one copy.
        let files: Vec<_> = place.files().into_keys().collect();
        assert_eq!(files, ["tandem-version-1.db", "tandem.db"]);
        copy_is_old(&place);
    }
}

/// Uses the copy in the way that a human would who goes back to the version before.
fn copy_is_old(place: &Place) {
    let back = Place::new();
    fs::create_dir(back.data()).unwrap();
    fs::copy(
        place.data().join("tandem-version-1.db"),
        back.data().join("tandem.db"),
    )
    .unwrap();
    is_old(&back.data());
}

/// With the real formats: the first one, as the app of S1 left it, and all that came later.
#[test]
fn a_change_of_the_format_keeps_a_copy_that_only_the_owner_can_read() {
    let place = Place::new();
    let old = || Database::open(&place.data(), &ALL[..1]).unwrap();
    let add = "INSERT INTO source (id, name, environment, config, password_state)
        VALUES (1, 'kept', 'Local', '{}', 'NotGiven')";
    old().write(|data| data.execute(add, [])).unwrap();
    assert_eq!(place.files().len(), 1, "a new folder has nothing to copy");

    let copy = place.data().join("tandem-version-1.db");
    let mut times = Vec::new();
    for _ in 0..2 {
        let store = place.open().unwrap();
        assert_eq!(store.sources().unwrap().unreadable.len(), 1);
        assert_eq!(store.workspace(WorkspaceId::FIRST), Ok(None));
        let found = fs::metadata(&copy).unwrap();
        assert_eq!(found.permissions().mode() & 0o7777, 0o600);
        times.push(found.modified().unwrap());
    }
    assert_eq!(times[0], times[1], "the next start copies nothing");
    assert!(!place.files().contains_key("tandem-version-1.db.new"));

    fs::rename(copy, place.data().join("tandem.db")).unwrap();
    assert_eq!(number(&old(), "SELECT count(*) FROM source"), 1);
}

#[test]
fn without_a_copy_the_format_does_not_change() {
    let place = Place::new();
    drop(Database::open(&place.data(), &[FIRST]).unwrap());
    // Something is in the way.
    fs::create_dir_all(place.data().join("tandem-version-1.db/x")).unwrap();
    let opened = Database::open(&place.data(), &[FIRST, SECOND]);
    assert_eq!(opened.err(), Some(OpenError::NotWritable));
    is_old(&place.data());
    fs::remove_dir_all(place.data().join("tandem-version-1.db")).unwrap();
    Database::open(&place.data(), &[FIRST, SECOND]).unwrap();
}

/// The usual way to change a table in SQLite.
#[test]
fn a_table_can_be_rebuilt_without_losing_what_points_to_it() {
    let place = Place::new();
    drop(Database::open(&place.data(), &[FIRST]).unwrap());
    let rebuild = "CREATE TABLE new_tab (id INTEGER PRIMARY KEY, text BLOB NOT NULL) STRICT;
        INSERT INTO new_tab SELECT id, CAST(text AS BLOB) FROM tab;
        DROP TABLE tab;
        ALTER TABLE new_tab RENAME TO tab;";
    let new = Database::open(&place.data(), &[FIRST, rebuild]).unwrap();
    assert_eq!(
        number(&new, "SELECT count(*) FROM tab JOIN version ON tab = id"),
        1
    );
    // And afterwards they are on.
    assert!(
        new.write(|data| data.execute("INSERT INTO version VALUES (99)", []))
            .is_err()
    );
}

#[test]
#[ignore = "started by another test, which kills it"]
fn migrates_for_ever() {
    println!("{READY}");
    let _ = Database::open(&folder(), &[FIRST, ENDLESS]);
}

#[test]
fn a_migration_that_is_interrupted_leaves_the_old_state() {
    let place = Place::new();
    drop(Database::open(&place.data(), &[FIRST]).unwrap());
    let mut process = Running::start(in_process("migrating::migrates_for_ever", &place.data()));
    let journal = place.data().join("tandem.db-wal");
    // Only killed when it has written pages that it never committed.
    let begun = (0..200).any(|_| {
        thread::sleep(Duration::from_millis(50));
        fs::metadata(&journal).is_ok_and(|file| file.len() > 1_000_000)
    });
    assert!(begun);
    assert!(process.is_alive());
    drop(process);
    copy_is_old(&place);
    is_old(&place.data());
}

/// So much that each step takes a moment: the copy, the change and its way into the data file.
const LARGE: &str = "CREATE TABLE tab (id INTEGER PRIMARY KEY, text TEXT NOT NULL) STRICT;
    WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 8000)
        INSERT INTO tab SELECT i, hex(randomblob(500)) FROM n;";
const REBUILD: &str =
    "CREATE TABLE new_tab (id INTEGER PRIMARY KEY, text TEXT NOT NULL, title TEXT) STRICT;
    INSERT INTO new_tab SELECT id, text, 'none' FROM tab;
    DROP TABLE tab;
    ALTER TABLE new_tab RENAME TO tab;";

#[test]
#[ignore = "started by another test, which kills it"]
fn rebuilds_a_table() {
    println!("{READY}");
    let started = Instant::now();
    drop(Database::open(&folder(), &[LARGE, REBUILD]).unwrap());
    println!("took {}", started.elapsed().as_micros());
    thread::park();
}

#[test]
fn killed_at_any_moment_a_change_of_the_format_has_happened_or_it_has_not() {
    let original = Place::new();
    drop(Database::open(&original.data(), &[LARGE]).unwrap());
    let whole = |data: &Path, migrations: &[&'static str]| {
        let all = "SELECT count(*) FROM tab WHERE length(text) = 1000";
        let database = Database::open(data, migrations).unwrap();
        assert_eq!(number(&database, all), 8000);
    };
    let start = |place: &Place| {
        fs::create_dir(place.data()).unwrap();
        let data = place.data().join("tandem.db");
        fs::copy(original.data().join("tandem.db"), data).unwrap();
        Running::start(in_process("migrating::rebuilds_a_table", &place.data()))
    };
    // The same once without the kill, to know how long it takes here and now.
    let place = Place::new();
    let mut process = start(&place);
    let took = process.line_with("took ");
    let took = Duration::from_micros(took.parse().unwrap());
    drop(process);

    let (mut copied, mut old, mut new) = (0, 0, 0);
    for moment in 0..240 {
        // On a busy machine it can take much longer now than it did once.
        if moment >= 30 && old > 0 && new > 0 {
            break;
        }
        let place = Place::new();
        let process = start(&place);
        thread::sleep(took * moment / 24);
        // With `kill -9`.
        drop(process);
        let copy = place.data().join("tandem-version-1.db");
        if copy.exists() {
            copied += 1;
            let back = Place::new();
            fs::create_dir(back.data()).unwrap();
            fs::copy(copy, back.data().join("tandem.db")).unwrap();
            whole(&back.data(), &[LARGE]);
        }
        match Database::open(&place.data(), &[LARGE]) {
            Ok(database) => {
                old += 1;
                drop(database);
                whole(&place.data(), &[LARGE]);
            }
            Err(error) => {
                new += 1;
                assert_eq!(error, OpenError::Newer { found: 2, known: 1 });
                assert!(place.data().join("tandem-version-1.db").exists());
            }
        }
        whole(&place.data(), &[LARGE, REBUILD]);
        let left: Vec<_> = place.files().into_keys().collect();
        assert_eq!(left, ["tandem-version-1.db", "tandem.db"]);
    }
    println!("{took:?}: {copied} copied, {old} old, {new} new");
    assert!(old > 0 && new > 0, "the kill never came in time, or always");
}

#[test]
#[ignore = "started by another test"]
fn is_newer_and_crashes() {
    let database = Database::open(&folder(), &[FIRST, SECOND, SECOND_AGAIN]).unwrap();
    database
        .write(|data| data.execute("UPDATE tab SET text = 'newer'", []))
        .unwrap();
    process::abort();
}
const SECOND_AGAIN: &str = "ALTER TABLE tab ADD COLUMN colour TEXT;";

#[test]
fn a_newer_database_is_refused_and_not_touched() {
    let place = Place::new();
    let crash = in_process("migrating::is_newer_and_crashes", &place.data()).output();
    assert!(!crash.unwrap().status.success());
    let newer = OpenError::Newer { found: 3, known: 1 };
    let refuse = || {
        let before = place.files();
        for _ in 0..2 {
            assert_eq!(Database::open(&place.data(), &[FIRST]).err(), Some(newer));
            assert!(place.files() == before, "a file has changed");
        }
        before
    };

    let crashed = refuse();
    assert!(
        !crashed["tandem.db-wal"].is_empty(),
        "the crash left nothing"
    );
    let all = [FIRST, SECOND, SECOND_AGAIN];
    let again = Database::open(&place.data(), &all).unwrap();
    assert_eq!(
        number(&again, "SELECT count(*) FROM tab WHERE text = 'newer'"),
        1
    );
    drop(again);
    assert_eq!(refuse().len(), 1, "closed well, there is no journal");
}

#[test]
fn the_real_migrations_start_from_nothing_and_from_every_version() {
    for version in 0..=ALL.len() {
        let place = Place::new();
        drop(Database::open(&place.data(), &ALL[..version]).unwrap());
        let store = place.open().unwrap();
        store.save_source(&source(1)).unwrap();
        assert_eq!(store.sources().unwrap().readable.len(), 1);
        assert_eq!(store.agents(), Ok(StoredAgents::default()));
    }
}

/// An update brings no agent in, and a version from before there were agents neither loses them nor lets one pass.
#[test]
fn a_file_from_before_there_were_agents_goes_on_and_does_not_go_back() {
    let before_agents = &ALL[..3];
    let place = Place::new();
    let old = place.open().unwrap();
    old.save_source(&source(1)).unwrap();
    let typed = workspace([tab(2, "typed")]);
    old.save_workspace(&typed, None).unwrap();
    // As the version before would have left it.
    let back = "DROP TABLE agents; DROP TABLE client; DROP TABLE policy;
        DROP TABLE agent_answer; DROP TABLE agent_call;
        PRAGMA user_version = 3;";
    let undone = old.database.write(|data| data.execute_batch(back));
    undone.unwrap();
    drop(old);
    drop(Database::open(&place.data(), before_agents).unwrap());

    let store = place.open().unwrap();
    let stored = store.stored().unwrap();
    assert_eq!(stored.workspace, typed);
    assert_eq!(stored.sources.readable, [source(1)]);
    assert_eq!(stored.agents, Ok(StoredAgents::default()));
    let connected = agents([client(5, "one")], [(1, policy(1))]);
    store.save_agents(&connected, None).unwrap();
    drop(store);

    let files = place.files();
    let opened = Database::open_leniently(&place.data(), before_agents);
    let (found, known) = (ALL.len() as i32, 3);
    assert_eq!(opened.err(), Some(OpenError::Newer { found, known }));
    assert!(place.files() == files, "a file has changed");
    assert!(files.contains_key("tandem-version-3.db"));
    assert_eq!(place.open().unwrap().agents(), Ok(connected));
}

/// That version had one row for a call, with its end. Such a row still says what was done. No agent could call then, so what
/// it asked and what was masked have the form of now.
#[test]
fn a_file_from_before_answers_had_a_place_of_their_own_keeps_its_calls() {
    let one = ClientId::new(5);
    let connected = agents([client(5, "one")], []);
    let place = Place::new();
    let old = place.open().unwrap();
    old.save_agents(&connected, None).unwrap();
    let back = r#"DROP TABLE agent_answer; PRAGMA user_version = 4;
        INSERT INTO agent_call (at, client, name, asked, source, decision, took) VALUES
        (1, 5, 'one', '"WorkspaceContext"', NULL, '{"Refused":"Paused"}', 90),
        (2, 5, 'one', '{"SchemaSearch":{"text":{"texts":["orders"],"all":1,"characters":6}}}', 1,
            '{"Allowed":{"by":"Rules","sent":{"rows_loaded":0,"rows":0,"things":3,
                "masked":{"texts":["email"],"all":1,"characters":5}}}}', 77);"#;
    let undone = old.database.write(|data| data.execute_batch(back));
    undone.unwrap();
    drop(old);
    drop(Database::open(&place.data(), &ALL[..4]).unwrap());

    let store = place.open().unwrap();
    assert_eq!(store.agents(), Ok(connected));
    let calls = store.last_calls(one, 9).unwrap();
    let [search, context] = &calls[..] else {
        panic!("{calls:?}");
    };
    assert_eq!(context.decision, Decision::Refused(Reason::Paused));
    let Decision::Allowed { sent, .. } = &search.decision else {
        panic!("{calls:?}");
    };
    assert_eq!((sent.things, sent.masked.all()), (3, 1));
    assert_eq!(search.took, Duration::from_micros(77));

    let number = store.record(&call(one, 3)).unwrap();
    let end = Conclusion {
        class: None,
        decision: Decision::Refused(Reason::UnknownClient),
        took: Duration::from_micros(5),
    };
    store.conclude(number, &end).unwrap();
    let now = store.last_calls(one, 9).unwrap();
    assert_eq!(now[0].decision, end.decision);
    assert_eq!(now[1..], calls);
    assert!(place.files().contains_key("tandem-version-4.db"));
}
