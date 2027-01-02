//! What the app can rely on when it goes on in spite of trouble with the disk.

use std::collections::BTreeMap;
use std::fs::{self, File, FileTimes, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{self, Command};
use std::time::{Duration, SystemTime};

use tandem_core::{
    AgentStore, AuditEntry, AuditLog, ClientId, Conclusion, DecidedBy, Decision, GroupName, Reason,
    Request, Sent, Source, SourceStore, StoreError, Stored, StoredAgents, StoredWorkspace, Tab,
    UnknownPart, WorkspaceId, WorkspaceStore,
};

use super::audit::{call, noted};
use super::passwords::{has, log_everything};
use super::saved_agents::{agents, client, policy};
use super::saved_workspaces::{tab, workspace};
use super::speed::{text, written};
use super::trouble::{damaged, damages};
use super::{Place, as_nobody, folder, in_process, leniently, source};
use crate::database::Database;
use crate::migrations::ALL;
use crate::{OpenError, Store};

const ID: WorkspaceId = WorkspaceId::FIRST;

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_damaged_file_is_set_aside_and_the_app_starts_empty() {
    for (name, damage) in damages() {
        let place = damaged(damage);
        let written = SystemTime::now() - Duration::from_secs(86_400);
        for file in place.files().keys() {
            let path = place.data().join(file);
            // As left by a version that did not care.
            set_mode(&path, 0o644);
            let times = FileTimes::new().set_modified(written);
            File::open(path).unwrap().set_times(times).unwrap();
        }
        let before = place.files();

        // The second start says it again, because nobody has done anything yet.
        for _ in 0..2 {
            let store = place.open_leniently().unwrap();
            let Stored {
                sources,
                workspace,
                set_aside,
                ..
            } = store.stored().unwrap();
            assert_eq!(sources, Vec::new().into(), "{name}");
            assert_eq!(workspace, StoredWorkspace::empty(ID), "{name}");
            let set_aside = set_aside.expect(name);
            assert!(set_aside.path.is_file(), "{name}");
            assert_eq!(set_aside.last_written, Some(written.into()), "{name}");
        }
        let after = place.files();
        let kept: BTreeMap<_, _> = before
            .into_iter()
            .map(|(name, bytes)| (name.replace("tandem.db", "tandem-damaged-1.db"), bytes))
            .collect();
        for (file, bytes) in &kept {
            assert!(after.get(file) == Some(bytes), "{name}: {file}");
            let mode = fs::metadata(place.data().join(file)).unwrap().permissions();
            assert_eq!(mode.mode() & 0o7777, 0o600, "{name}: {file}");
        }
        assert_eq!(after.len(), kept.len() + 1, "{name}: {:?}", after.keys());

        let store = place.open_leniently().unwrap();
        store.save_source(&source(1)).unwrap();
        assert_eq!(store.stored().unwrap().set_aside, None, "{name}");
    }
}

/// Also with the tabs alone, and it never takes the place of an older one.
#[test]
fn the_next_damaged_file_gets_a_name_of_its_own() {
    let place = Place::new();
    for number in 1..=3 {
        fs::create_dir_all(place.data()).unwrap();
        let damaged = format!("damaged {number}");
        fs::write(place.data().join("tandem.db"), &damaged).unwrap();
        if number == 2 {
            fs::write(place.data().join("tandem.db-wal"), "its journal").unwrap();
        }
        let store = place.open_leniently().unwrap();
        let set_aside = store.stored().unwrap().set_aside.unwrap();
        assert_eq!(fs::read(&set_aside.path).unwrap(), damaged.as_bytes());
        store
            .save_workspace(&workspace([tab(number, "typed")]), None)
            .unwrap();
        assert_eq!(store.stored().unwrap().set_aside, None);
    }
    let files = place.files();
    assert_eq!(files["tandem-damaged-1.db"], b"damaged 1");
    assert_eq!(files["tandem-damaged-2.db-wal"], b"its journal");
}

/// The data was moved, and the process was killed before its journal was.
#[test]
fn setting_aside_that_was_cut_off_is_brought_to_its_end() {
    let place = Place::new();
    let data = |name: &str| place.data().join(name);
    fs::create_dir(place.data()).unwrap();
    fs::write(data("tandem.db"), "data").unwrap();
    fs::write(data("tandem.db-wal"), "journal").unwrap();
    fs::rename(data("tandem.db"), data("tandem-damaged-1.db")).unwrap();
    let store = place.open_leniently().unwrap();
    let set_aside = store.stored().unwrap().set_aside.unwrap();
    assert_eq!(set_aside.path, data("tandem-damaged-1.db"));
    assert_eq!(place.files()["tandem-damaged-1.db-wal"], b"journal");
    drop(store);

    // Or both were, and there is no new one yet.
    fs::remove_file(data("tandem.db")).unwrap();
    let store = place.open_leniently().unwrap();
    assert_eq!(store.stored().unwrap().set_aside, Some(set_aside));
}

/// Beside another file, SQLite would take it for that one's journal and destroy what is left of both.
#[test]
fn a_journal_never_gets_beside_a_file_that_it_does_not_belong_to() {
    let place = Place::new();
    let data = |name: &str| place.data().join(name);
    fs::create_dir(place.data()).unwrap();
    fs::write(data("tandem.db"), "damaged").unwrap();
    drop(place.open_leniently().unwrap());
    fs::remove_file(data("tandem.db")).unwrap();
    fs::write(data("tandem.db-wal"), "of the second one").unwrap();

    let store = place.open_leniently().unwrap();
    let set_aside = store.stored().unwrap().set_aside.unwrap();
    assert_eq!(set_aside.path, data("tandem-damaged-2.db-wal"));
    assert!(!data("tandem-damaged-1.db-wal").exists());
}

#[test]
fn the_last_one_set_aside_is_named_also_if_the_human_deleted_an_older_one() {
    let place = Place::new();
    for number in 1..=3 {
        fs::create_dir_all(place.data()).unwrap();
        fs::write(place.data().join("tandem.db"), format!("damaged {number}")).unwrap();
        let store = place.open_leniently().unwrap();
        let path = store.stored().unwrap().set_aside.unwrap().path;
        assert_eq!(
            fs::read(&path).unwrap(),
            format!("damaged {number}").as_bytes()
        );
        if number == 2 {
            fs::remove_file(place.data().join("tandem-damaged-1.db")).unwrap();
        }
    }
}

/// The file of somebody who has Tandem open is not damaged, however it looks from outside.
#[test]
fn what_another_process_uses_or_a_newer_version_wrote_is_left_alone() {
    let place = Place::new();
    let first = place.open().unwrap();
    first.save_source(&source(1)).unwrap();
    assert_eq!(place.open_leniently().err(), Some(OpenError::InUse));
    let newer = "PRAGMA user_version = 99";
    let write = |data: &rusqlite::Connection| data.execute_batch(newer);
    first.database.read(write).unwrap();
    drop(first);
    let before = place.files();
    let known = ALL.len() as i32;
    assert_eq!(
        place.open_leniently().err(),
        Some(OpenError::Newer { found: 99, known })
    );
    assert!(place.files() == before);
}

#[test]
#[ignore = "started by other tests"]
fn saves_tabs_and_ends() {
    let store = leniently(&folder()).unwrap();
    store.save_source(&source(1)).unwrap();
    store
        .save_workspace(&workspace([tab(2, "before")]), None)
        .unwrap();
    if std::env::var_os("TANDEM_STORE_CRASH").is_some() {
        process::abort();
    }
}

/// What is stored can be read, what is new is refused, and both change when `open_up` has run. For agents that is all
/// they need: they stop when their calls cannot be recorded, and go on without a restart.
fn goes_on_reading(data: &Path, open_up: impl FnOnce()) {
    let store = leniently(data).unwrap();
    let old = workspace([tab(2, "before")]);
    let check = || {
        let stored = store.stored().unwrap();
        assert_eq!(stored.workspace, old);
        assert_eq!(stored.sources, vec![source(1)].into());
        assert_eq!(stored.set_aside, None);
    };
    check();
    let typed = workspace([tab(2, "typed"), tab(3, "typed")]);
    let (one, nobody) = (ClientId::new(5), StoredAgents::default());
    let connected = agents([client(5, "one")], [(1, policy(1))]);
    for _ in 0..2 {
        assert_eq!(store.record(&call(one, 1)), Err(StoreError::NotWritable));
        assert_eq!(store.last_calls(one, 9), Ok(vec![]));
        // The first one asks only whether it would work.
        for now in [&nobody, &connected] {
            let saved = store.save_agents(now, Some(&nobody));
            assert_eq!(saved, Err(StoreError::NotWritable));
        }
        assert_eq!(store.agents(), Ok(nobody.clone()));
        // The first one is how the runtime asks at the start.
        for now in [&old, &typed] {
            let saved = store.save_workspace(now, Some(&old));
            assert_eq!(saved, Err(StoreError::NotWritable));
        }
        let saved = store.save_source(&source(9));
        assert_eq!(saved, Err(StoreError::NotWritable));
        check();
    }

    open_up();
    store.save_workspace(&typed, Some(&old)).unwrap();
    store.save_source(&source(9)).unwrap();
    store.record(&call(one, 1)).unwrap();
    store.save_agents(&connected, Some(&nobody)).unwrap();
    // Now it holds the lock like any other.
    assert_eq!(Store::open(data).err(), Some(OpenError::InUse));
    drop(store);
    let stored = Store::open(data).unwrap().stored().unwrap();
    assert_eq!(stored.workspace, typed);
    assert_eq!(stored.sources.readable.len(), 2);
    assert_eq!(stored.agents, Ok(connected));
    assert_eq!(stored.last_calls.len(), 1);
}

/// As somebody who may not write everywhere, because an administrator may.
#[test]
fn a_folder_that_may_not_be_written_can_be_read_until_it_may() {
    // With characters that SQLite would read as something else in the name of a file.
    let place = Place::new();
    let odd = place.0.join("a%20 b?c#d&é");
    let child = || in_process("going_on::saves_tabs_and_ends", &odd);
    assert!(child().status().unwrap().success());
    let child = in_process("going_on::opens_a_folder_of_its_own", &odd);
    let mut child = as_nobody(as_nobody(child, &odd), &place.0);
    assert!(child.status().unwrap().success());
}

#[test]
#[ignore = "started by another test, as somebody who may not write everywhere"]
fn opens_a_folder_of_its_own() {
    let data = folder();
    set_mode(&data, 0o500);
    goes_on_reading(&data, || set_mode(&data, 0o700));

    // While it is open, both files are, and nobody can take that away. So nothing is lost, and nothing to report.
    let store = leniently(&data).unwrap();
    set_mode(&data, 0o500);
    let last = workspace([tab(2, "typed while nothing could be created")]);
    store.save_workspace(&last, None).unwrap();
    drop(store);
    assert_eq!(leniently(&data).unwrap().stored().unwrap().workspace, last);
}

#[cfg(target_os = "linux")]
#[test]
fn a_disk_that_can_only_be_read_can_be_read_until_it_can_be_written() {
    use super::with_mounts;
    for crash in [false, true] {
        let place = Place::new();
        let mut child = in_process("going_on::saves_tabs_and_ends", &place.data());
        if crash {
            child.env("TANDEM_STORE_CRASH", "yes");
        }
        assert_eq!(child.output().unwrap().status.success(), !crash);
        // What was saved last is in the journal alone, and it must not be forgotten.
        assert_eq!(place.files().contains_key("tandem.db-wal"), crash);
        let only_read = r#"mount --bind "$TANDEM_STORE_TEST" "$TANDEM_STORE_TEST"
            mount -o remount,ro,bind "$TANDEM_STORE_TEST""#;
        let mut child = with_mounts(only_read, "going_on::opens_a_read_only_disk", &place.data());
        assert!(child.status().unwrap().success(), "after a crash: {crash}");
    }
}

#[test]
#[ignore = "started by another test, on a disk that can only be read"]
fn opens_a_read_only_disk() {
    let data = folder();
    assert!(fs::write(data.join("x"), "x").is_err(), "it can be written");
    goes_on_reading(&data, || {
        let mut mount = Command::new("mount");
        mount.args(["-o", "remount,rw,bind"]).arg(&data);
        assert!(mount.status().unwrap().success());
    });
}

/// A first start has nothing to read, and all work would be lost. So it stays an error.
#[test]
fn without_anything_to_read_it_is_an_error() {
    let place = Place::new();
    fs::write(place.data(), "a file in the place of the folder").unwrap();
    assert_eq!(place.open_leniently().err(), Some(OpenError::NotWritable));
}

/// The system refuses to let the files grow, also for an administrator and for a file that is open. SQLite reports it
/// like a disk that broke.
#[cfg(target_os = "linux")]
#[test]
fn a_disk_that_fails_in_the_middle_loses_nothing() {
    let place = Place::new();
    let inner = in_process("going_on::writes_on_a_failing_disk", &place.data());
    let mut child = Command::new("sh");
    // Otherwise the signal that comes with it ends the process.
    child
        .args(["-c", "trap '' XFSZ; exec \"$0\" \"$@\""])
        .arg(inner.get_program())
        .args(inner.get_args())
        .env("TANDEM_STORE_TEST", place.data());
    assert!(child.status().unwrap().success());
}

#[test]
#[ignore = "started by another test, which has silenced a signal"]
fn writes_on_a_failing_disk() {
    let limit = |bytes: &str| {
        let mut prlimit = Command::new("prlimit");
        prlimit.arg("--pid").arg(process::id().to_string());
        prlimit.arg(format!("--fsize={bytes}:unlimited"));
        assert!(prlimit.status().unwrap().success());
    };
    let store = leniently(&folder()).unwrap();
    let mut kept = workspace([tab(1, "first")]);
    store.save_workspace(&kept, None).unwrap();
    for round in 0..4 {
        let text = format!("round {round} {}", "x".repeat(40_000));
        let now = workspace([tab(1, &text), tab(2, &text)]);
        // In another place of the same transaction each time.
        limit(["0", "20000", "70000", "100000"][round]);
        assert_eq!(
            store.save_workspace(&now, Some(&kept)),
            Err(StoreError::NotWritable)
        );
        assert_eq!(store.workspace(ID), Ok(Some(kept)));
        limit("unlimited");
        store.save_workspace(&now, None).unwrap();
        kept = now;
    }
    drop(store);
    let store = Store::open(&folder()).unwrap();
    assert_eq!(store.workspace(ID), Ok(Some(kept)));
}

/// SQLite alone would go on writing into a file that nobody finds again.
#[test]
fn a_folder_that_was_moved_away_is_an_error_until_it_is_back() {
    let place = Place::new();
    let store = place.open_leniently().unwrap();
    let old = workspace([tab(1, "old")]);
    let now = workspace([tab(1, "now")]);
    store.save_workspace(&old, None).unwrap();

    let elsewhere = place.0.join("elsewhere");
    fs::rename(place.data(), &elsewhere).unwrap();
    for another in [false, true] {
        if another {
            fs::create_dir(place.data()).unwrap();
            fs::write(place.data().join("tandem.db"), "another one").unwrap();
        }
        let saved = store.save_workspace(&now, Some(&old));
        assert_eq!(saved, Err(StoreError::NotWritable));
    }
    fs::remove_dir_all(place.data()).unwrap();
    fs::rename(&elsewhere, place.data()).unwrap();
    store.save_workspace(&now, Some(&old)).unwrap();
    drop(store);
    assert_eq!(place.open().unwrap().workspace(ID), Ok(Some(now)));
}

/// Stands in everything that a human writes.
const MARKER: &str = "zq-marker";

#[test]
#[ignore = "started by another test"]
fn has_all_kinds_of_trouble() {
    let data = folder();
    drop(Database::open(&data, &ALL[..1]).unwrap());
    log_everything();
    let named = Tab {
        title: Some(MARKER.into()),
        from_text: Some(MARKER.into()),
        ..tab(1, MARKER)
    };
    let mut now = workspace([named, tab(2, MARKER)]);
    let group = GroupName::new(MARKER).unwrap();
    now.layout.folded = vec![group.clone()];
    let source = Source {
        name: MARKER.into(),
        group: Some(group),
        ..source(1)
    };
    let save = |store: &Store, before| {
        store.save_source(&source)?;
        store.save_sources(&vec![source.clone()].into())?;
        store.save_workspace(&now, before)
    };

    let store = leniently(&data).unwrap();
    save(&store, None).unwrap();
    has_trouble_with_agents(&store);
    let wrong = workspace([tab(1, MARKER), tab(2, "x"), tab(3, MARKER)]);
    let more = workspace([tab(1, "x"), tab(3, &MARKER.repeat(100_000))]);
    assert!(store.save_workspace(&more, Some(&wrong)).is_err());
    let limit = |data: &rusqlite::Connection| data.pragma_update(None, "max_page_count", 1);
    store.database.read(limit).unwrap();
    let full = store.save_workspace(&more, Some(&now));
    assert_eq!(full, Err(StoreError::DiskFull));
    let words = format!(
        "UPDATE source SET environment = '{MARKER}', group_name = '{}'",
        MARKER.repeat(9)
    );
    store
        .database
        .write(|data| data.execute(&words, []))
        .unwrap();
    assert_eq!(store.sources().unwrap().unreadable.len(), 1);
    drop(store);

    fs::write(data.join("tandem.db"), MARKER).unwrap();
    let store = leniently(&data).unwrap();
    let set_aside = store.stored().unwrap().set_aside;
    println!("{set_aside:?} {now:?} {source:?}");
    save(&store, None).unwrap();
}

fn has_trouble_with_agents(store: &Store) {
    let marked = || MARKER.into();
    let now = agents([client(5, MARKER)], [(1, policy(1))]);
    store.save_agents(&now, None).unwrap();
    let asked = [
        Request::SchemaSearch {
            text: noted(&[MARKER]),
        },
        Request::SchemaDescribe {
            names: noted(&[MARKER]),
        },
    ];
    let unknown = UnknownPart::Setting(Some(MARKER.to_owned()));
    let entry = |asked| AuditEntry {
        name: marked(),
        asked,
        decision: Decision::Refused(Reason::NotKnown([unknown.clone()].into())),
        ..call(ClientId::new(5), 1)
    };
    let [first, second] = asked.map(entry);
    let number = store.record(&first).unwrap();
    let end = |decision| Conclusion {
        class: None,
        decision,
        took: Duration::ZERO,
    };
    let masked = Decision::Allowed {
        by: DecidedBy::Rules,
        sent: Sent {
            masked: noted(&[MARKER]),
            ..Sent::default()
        },
    };
    store.conclude(number, &end(masked.clone())).unwrap();
    let write = |sql: &str| {
        let written = store.database.write(|data| data.execute_batch(sql));
        written.unwrap();
    };
    // The words of SQLite's own error, which could have been those of a value.
    let refuse = |table: &str| {
        let refuse = format!("BEFORE INSERT ON {table} BEGIN SELECT RAISE(ABORT, '{MARKER}'); END");
        write(&format!("CREATE TRIGGER no_{table} {refuse}"));
    };
    for table in ["agent_call", "agent_answer", "client", "policy"] {
        refuse(table);
    }
    assert!(store.record(&second).is_err());
    assert!(store.conclude(number, &end(masked)).is_err());
    let statement = AuditEntry {
        statement: Some(marked()),
        ..second
    };
    assert!(store.record(&statement).is_err());
    let another = agents([client(6, MARKER)], [(1, policy(2))]);
    assert!(store.save_agents(&another, Some(&now)).is_err());
    let another = agents([client(5, MARKER)], [(1, policy(2))]);
    assert!(store.save_agents(&another, Some(&now)).is_err());
    for table in ["agent_call", "agent_answer", "client", "policy"] {
        write(&format!("DROP TRIGGER no_{table}"));
    }

    write(&format!("UPDATE policy SET mode = '{MARKER}'"));
    assert_eq!(store.agents(), Err(StoreError::NotReadable));
    write(&format!(
        "INSERT INTO agent_call (at, client, name, asked, decision, took)
        VALUES (2, 5, '{MARKER}', '\"{MARKER}\"', '', 0)"
    ));
    let read = store.last_calls(ClientId::new(5), 9);
    assert_eq!(read, Err(StoreError::NotReadable));
    println!("{first:?} {now:?}");
}

#[test]
fn nothing_that_a_human_wrote_gets_into_the_log() {
    let place = Place::new();
    let child = in_process("going_on::has_all_kinds_of_trouble", &place.data()).output();
    let child = child.unwrap();
    assert!(child.status.success());
    let mut files = place.files();
    files.insert("stdout".to_owned(), child.stdout);
    files.insert("stderr".to_owned(), child.stderr);
    for expected in [
        "cannot write",
        "set aside",
        "kept a copy",
        "cannot read a source",
        "cannot read the rules for a source",
        "cannot read a call",
        "no place for a statement",
    ] {
        assert_eq!(has(&files, expected), ["tandem.log"], "{expected}");
    }
    // Where it belongs, so the search works.
    assert_eq!(has(&files, MARKER), ["tandem-damaged-1.db", "tandem.db"]);
    // The path has the name of the user in it.
    let path = place.data().to_str().unwrap().to_owned();
    assert_eq!(has(&files, &path), [""; 0]);
}

#[test]
#[ignore = "started by another test, because it counts what the process writes"]
fn reads_many_large_tabs() {
    let store = leniently(&folder()).unwrap();
    let tabs = (0..50).map(|number| tab(number, &text(200_000)));
    let now = workspace(tabs);
    store.save_workspace(&now, None).unwrap();
    let before = written();
    assert_eq!(store.workspace(ID), Ok(Some(now)));
    let written = written() - before;
    assert!(written < 1000, "{written} bytes for reading");
}

/// SQLite sorts what is large in a file of its own, in the folder for temporary files of the whole system.
#[cfg(target_os = "linux")]
#[test]
fn reading_writes_no_text_to_another_place() {
    let place = Place::new();
    let mut child = in_process("going_on::reads_many_large_tabs", &place.data());
    assert!(child.status().unwrap().success());
}
