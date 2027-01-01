use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tandem_core::SourceStore;

use super::{Place, as_nobody, folder, in_process, source};
use crate::{OpenError, Store};

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
}

/// The modes of the folder and of every file in it.
fn modes(place: &Place) -> Vec<(String, u32)> {
    let files = place.files().into_keys();
    let mut modes: Vec<_> = files
        .map(|name| (name.clone(), mode(&place.data().join(name))))
        .collect();
    modes.push(("the folder".to_owned(), mode(&place.data())));
    modes
}

#[test]
fn a_new_folder_and_its_files_are_readable_only_by_the_user() {
    let place = Place::new();
    let store = place.open().unwrap();
    store.save_source(&source(1)).unwrap();
    assert_eq!(
        modes(&place),
        [
            ("tandem.db".to_owned(), 0o600),
            ("tandem.db-wal".to_owned(), 0o600),
            ("the folder".to_owned(), 0o700),
        ]
    );
}

#[test]
fn a_folder_that_was_open_to_others_is_closed_with_all_its_files() {
    let place = Place::new();
    let crash = in_process("trouble::saves_and_crashes", &place.data()).output();
    assert!(!crash.unwrap().status.success());
    for name in place.files().keys() {
        set_mode(&place.data().join(name), 0o666);
    }
    set_mode(&place.data(), 0o777);

    let store = place.open().unwrap();
    for (name, mode) in modes(&place) {
        assert_eq!(mode & 0o077, 0, "{name}");
    }
    assert_eq!(store.sources().unwrap().readable.len(), 1);
}

/// Otherwise a wrong `TANDEM_DATA_DIR` closes `/tmp` for the whole machine, if an administrator starts the app.
#[test]
fn a_folder_for_everybody_is_refused_and_stays_open() {
    let place = Place::new();
    fs::create_dir(place.data()).unwrap();
    set_mode(&place.data(), 0o1777);
    assert_eq!(place.open().err(), Some(OpenError::NotPrivate));
    assert_eq!(mode(&place.data()), 0o1777);
    assert!(place.files().is_empty());
}

#[test]
fn a_folder_of_somebody_else_is_refused() {
    let place = Place::new();
    let child = in_process(
        "data_folder::opens_a_folder_of_the_system",
        Path::new("/usr"),
    );
    assert!(as_nobody(child, &place.0).status().unwrap().success());
}

#[test]
#[ignore = "started by another test, as somebody who may not change the folder"]
fn opens_a_folder_of_the_system() {
    assert_eq!(Store::open(&folder()).err(), Some(OpenError::NotPrivate));
}

#[test]
fn a_file_in_the_place_of_the_folder_is_an_error() {
    let place = Place::new();
    fs::write(place.data(), "mine").unwrap();
    assert_eq!(place.open().err(), Some(OpenError::NotWritable));
    assert_eq!(fs::read(place.data()).unwrap(), b"mine");
}

#[test]
fn a_folder_in_the_place_of_the_file_is_an_error() {
    let place = Place::new();
    fs::create_dir_all(place.data().join("tandem.db")).unwrap();
    assert_eq!(place.open().err(), Some(OpenError::NotReadable));
}
