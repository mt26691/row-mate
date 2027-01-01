//! The disk is full, read-only, damaged, or somebody else has it.

use std::fs::{self, OpenOptions, Permissions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::PermissionsExt;
use std::process::Stdio;
use std::time::{Duration, Instant};
use std::{process, thread};

use rusqlite::Connection;
use tandem_core::{SourceStore, StoreError};

use super::{
    LONG, Place, READY, Running, StandIn, as_nobody, folder, in_process, source, with, with_mounts,
};
use crate::{OpenError, Store};

#[test]
#[ignore = "started by other tests"]
fn saves_and_crashes() {
    let store = with(&folder(), StandIn::default(), LONG).unwrap();
    store.save_source(&source(1)).unwrap();
    process::abort();
}

#[test]
#[ignore = "started by other tests"]
fn saves_and_stays() {
    let store = with(&folder(), StandIn::default(), LONG).unwrap();
    store.save_source(&source(1)).unwrap();
    println!("{READY}");
    thread::park();
}

#[test]
fn a_second_process_gets_an_error_and_after_a_crash_everything_is_there() {
    let place = Place::new();
    let first = Running::start(in_process("trouble::saves_and_stays", &place.data()));
    let asked = Instant::now();
    assert_eq!(place.open().err(), Some(OpenError::InUse));
    assert!(asked.elapsed() < Duration::from_secs(4));

    drop(first);
    assert_eq!(place.open().unwrap().sources(), Ok(vec![source(1)].into()));
}

#[test]
fn a_second_store_in_the_same_process_gets_an_error_too() {
    let place = Place::new();
    let _first = place.open().unwrap();
    assert_eq!(place.open().err(), Some(OpenError::InUse));
}

#[test]
fn a_process_that_is_just_ending_is_waited_for() {
    let place = Place::new();
    let first = place.open().unwrap();
    thread::scope(|scope| {
        scope.spawn(move || {
            thread::sleep(Duration::from_millis(500));
            drop(first);
        });
        assert!(place.open().is_ok());
    });
}

/// Limits the file instead of the disk. SQLite answers with the same code, and `on_a_small_disk` has a real one.
#[test]
fn a_full_disk_is_an_error_and_it_goes_on_once_there_is_room() {
    let place = Place::new();
    let store = place.open().unwrap();
    store.save_source(&source(1)).unwrap();
    let limit = |pages: u32| {
        let set = |data: &Connection| data.pragma_update(None, "max_page_count", pages);
        store.database.read(set).unwrap();
    };
    limit(1);
    let mut large = source(2);
    large.name = "x".repeat(100_000).into();
    assert_eq!(store.save_source(&large), Err(StoreError::DiskFull));
    assert_eq!(store.sources(), Ok(vec![source(1)].into()));
    limit(1_000_000);
    store.save_source(&large).unwrap();
    assert_eq!(store.sources().unwrap().readable.len(), 2);
}

/// A real one, which only this process sees.
#[test]
#[cfg(target_os = "linux")]
fn a_disk_that_is_full_takes_nothing_away() {
    let place = Place::new();
    let small = "mount -t tmpfs -o size=256k tmpfs \"$TANDEM_STORE_TEST\"";
    let mut child = with_mounts(small, "trouble::on_a_small_disk", &place.0);
    assert!(child.status().unwrap().success());
}

#[test]
#[ignore = "started by another test, with a disk of 256 KB"]
fn on_a_small_disk() {
    let folder = folder().join("data");
    let filler = folder.with_extension("filler");
    let fill = || {
        let mut file = OpenOptions::new().append(true).create(true).open(&filler);
        let full = file.as_mut().unwrap().write_all(&[1; 300_000]).unwrap_err();
        assert_eq!(full.kind(), std::io::ErrorKind::StorageFull);
    };
    let open = || with(&folder, StandIn::default(), LONG);

    fill();
    assert_eq!(open().err(), Some(OpenError::NotWritable));
    fs::remove_file(&filler).unwrap();
    let store = open().unwrap();
    store.save_source(&source(1)).unwrap();
    fill();
    let mut failed = 0;
    for number in 2..200 {
        match store.save_source(&source(number)) {
            Ok(()) => {}
            Err(error) => {
                assert_eq!(error, StoreError::DiskFull);
                failed += 1;
            }
        }
    }
    assert!(failed > 0);
    let kept = store.sources().unwrap().readable;
    drop(store);
    // Nothing has to be created for that.
    assert_eq!(open().unwrap().sources().unwrap().readable, kept);
    fs::remove_file(&filler).unwrap();
    let store = open().unwrap();
    assert_eq!(store.sources().unwrap().readable, kept);
    store.save_source(&source(900)).unwrap();
}

#[test]
fn a_read_only_folder_is_an_error() {
    let place = Place::new();
    drop(place.open().unwrap());
    let child = in_process("trouble::opens_a_read_only_folder", &place.data());
    let child = as_nobody(child, &place.data());
    fs::set_permissions(place.data(), Permissions::from_mode(0o500)).unwrap();
    // The one around it belongs to us, and is not what this is about.
    let mut child = as_nobody(child, &place.0);
    assert!(child.status().unwrap().success());
}

#[test]
#[ignore = "started by another test, as somebody who may not write everywhere"]
fn opens_a_read_only_folder() {
    let asked = Instant::now();
    assert_eq!(Store::open(&folder()).err(), Some(OpenError::NotWritable));
    assert!(asked.elapsed() < Duration::from_secs(4));
}

type Damage = fn(&Place);

/// Each way to be damaged, for a folder with 50 sources that was closed well.
pub fn damages() -> [(&'static str, Damage); 7] {
    let overwrite = |place: &Place| {
        let mut file = OpenOptions::new()
            .write(true)
            .open(place.data().join("tandem.db"))
            .unwrap();
        // The last page holds sources. Nothing but the check at the start looks there.
        file.seek(SeekFrom::End(-4096)).unwrap();
        file.write_all(&[0xa5; 4096]).unwrap();
    };
    [
        ("not a database", |place| {
            fs::write(place.data().join("tandem.db"), "x".repeat(9000)).unwrap();
        }),
        ("empty", |place| {
            fs::write(place.data().join("tandem.db"), "").unwrap();
        }),
        ("gone, and its journal is there", |place| {
            fs::remove_file(place.data().join("tandem.db")).unwrap();
            fs::write(place.data().join("tandem.db-wal"), "something").unwrap();
        }),
        ("empty, and its journal is there", |place| {
            fs::write(place.data().join("tandem.db"), "").unwrap();
            fs::write(place.data().join("tandem.db-wal"), "something").unwrap();
        }),
        ("cut off", |place| {
            let file = OpenOptions::new()
                .write(true)
                .open(place.data().join("tandem.db"));
            file.unwrap().set_len(5000).unwrap();
        }),
        ("a page overwritten", overwrite),
        ("somebody else's", |place| {
            fs::remove_file(place.data().join("tandem.db")).unwrap();
            let other = Connection::open(place.data().join("tandem.db")).unwrap();
            other.execute_batch("CREATE TABLE recipe (name)").unwrap();
        }),
    ]
}

pub fn damaged(damage: Damage) -> Place {
    let place = Place::new();
    let store = place.open().unwrap();
    for number in 0..50 {
        store.save_source(&source(number)).unwrap();
    }
    drop(store);
    damage(&place);
    place
}

/// Not one byte of any file changes, journals included.
#[test]
fn a_damaged_file_is_refused_and_kept() {
    for (name, damage) in damages() {
        let place = damaged(damage);
        let before = place.files();
        for _ in 0..2 {
            assert_eq!(place.open().err(), Some(OpenError::Damaged), "{name}");
            assert!(place.files() == before, "{name}: a file has changed");
        }
    }
}

/// The damage happens after the check at the start, so it is found by the calls themselves.
#[test]
fn damage_that_appears_later_is_an_error_and_not_an_empty_list() {
    let place = Place::new();
    let store = place.open().unwrap();
    for number in 0..500 {
        store.save_source(&source(number)).unwrap();
    }
    drop(store);
    let store = place.open().unwrap();
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(place.data().join("tandem.db"))
        .unwrap();
    let mut first = vec![0; 2 * 4096];
    file.read_exact(&mut first).unwrap();
    let size = file.metadata().unwrap().len();
    file.write_all(&vec![0xa5; size as usize - first.len()])
        .unwrap();
    store
        .database
        .read(|data| data.execute_batch("PRAGMA shrink_memory"))
        .unwrap();
    assert_eq!(store.sources(), Err(StoreError::NotReadable));
}

/// Whatever is there when the process is killed, the next start must not take it for data that was lost.
#[test]
fn a_first_start_that_was_cut_off_is_no_damage() {
    for left in ["", "SQLite format 3\0 and no more"] {
        let place = Place::new();
        fs::create_dir(place.data()).unwrap();
        fs::write(place.data().join("tandem.db.new"), left).unwrap();
        let store = place.open().unwrap();
        store.save_source(&source(1)).unwrap();
        drop(store);
        assert_eq!(place.open().unwrap().sources().unwrap().readable.len(), 1);
        assert!(!place.data().join("tandem.db.new").exists());
    }
}

/// Each of them finds the folder in another moment of its creation.
#[test]
fn of_several_first_starts_one_works_and_the_others_say_why_not() {
    let places: Vec<_> = (0..5).map(|_| Place::new()).collect();
    let starts: Vec<_> = places
        .iter()
        .flat_map(|place| (0..4).map(|_| in_process("trouble::opens_and_stays", &place.data())))
        .map(|mut start| start.stdout(Stdio::null()).spawn().unwrap())
        .collect();
    for mut start in starts {
        assert!(start.wait().unwrap().success());
    }
    for place in places {
        let opened = fs::read_dir(place.0.join("opened")).unwrap().count();
        assert_eq!(opened, 1);
    }
}

#[test]
#[ignore = "started by another test, several times at once"]
fn opens_and_stays() {
    match Store::open(&folder()) {
        Ok(_store) => {
            let opened = folder().parent().unwrap().join("opened");
            fs::create_dir_all(&opened).unwrap();
            fs::write(opened.join(process::id().to_string()), "").unwrap();
            // Longer than the others wait, once for the folder and once for the file.
            thread::sleep(Duration::from_secs(5));
        }
        Err(error) => assert_eq!(error, OpenError::InUse),
    }
}
