//! With migrations of its own, because the real list only ever grows.

use std::path::Path;
use std::time::Duration;
use std::{fs, process, thread};

use tandem_core::SourceStore;

use super::{Place, READY, Running, folder, in_process, source};
use crate::OpenError;
use crate::database::Database;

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
        is_old(&place.data());
    }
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
    is_old(&place.data());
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
    for version in 0..=crate::migrations::ALL.len() {
        let place = Place::new();
        drop(Database::open(&place.data(), &crate::migrations::ALL[..version]).unwrap());
        let store = place.open().unwrap();
        store.save_source(&source(1)).unwrap();
        assert_eq!(store.sources().unwrap().readable.len(), 1);
    }
}
