use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

use tandem_core::{
    PasswordState, Source, SourceId, Stored, StoredSources, Unreadable, UnreadableSource,
};
use tandem_runtime::Ids;

use crate::support::stored;

/// Gone when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("tandem-ids-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open(folder: &Path, sources: &[Source]) -> Ids {
    Ids::open(folder, &sources.to_vec().into()).unwrap()
}

/// As if this start had made it, and the next one finds it.
fn made_by(ids: &Ids) -> Source {
    let mut source = stored(0, PasswordState::NotGiven);
    source.id = ids.next().into();
    source
}

#[test]
fn no_number_comes_twice_whoever_asks_and_however_often_we_start() {
    let folder = Folder::new("twice");
    let mut seen = BTreeSet::new();
    for _ in 0..5 {
        let ids = open(&folder.0, &[]);
        let ask = |ids: Ids| move || (0..1_000).map(|_| ids.next()).collect::<Vec<_>>();
        let asking = [(); 4].map(|()| thread::spawn(ask(ids.clone())));
        for numbers in asking.map(|thread| thread.join().unwrap()) {
            for number in numbers {
                assert!(seen.insert(number), "{number} came twice");
            }
        }
    }
    assert_eq!(seen.len(), 20_000);
}

#[test]
fn a_folder_that_lost_its_count_still_gets_new_numbers() {
    for count in [None, Some(""), Some("many"), Some("-1"), Some("\u{0}\u{0}")] {
        let folder = Folder::new("lost");
        let old = made_by(&open(&folder.0, &[]));
        match count {
            None => fs::remove_file(folder.0.join("starts")).unwrap(),
            Some(text) => fs::write(folder.0.join("starts"), text).unwrap(),
        }
        let new = made_by(&open(&folder.0, std::slice::from_ref(&old)));
        assert!(new.id > old.id, "{count:?}");
        let newer = made_by(&open(&folder.0, &[old, new.clone()]));
        assert!(newer.id > new.id, "{count:?}, and it goes on counting");
    }
}

#[test]
fn a_count_that_is_behind_its_sources_catches_up() {
    let folder = Folder::new("behind");
    let old = made_by(&open(&folder.0, &[]));
    let mut far = old.clone();
    far.id = SourceId::new(old.id.number() + (9 << 32));
    let new = made_by(&open(&folder.0, &[old, far.clone()]));
    assert!(new.id > far.id);
}

/// Otherwise a new source would get the id of one that only a newer version can read, and replace it.
#[test]
fn a_source_that_this_version_cannot_read_has_its_number_too() {
    let folder = Folder::new("unreadable");
    let hidden = SourceId::new(9 << 32);
    let stored = Stored {
        sources: StoredSources {
            readable: Vec::new(),
            unreadable: vec![UnreadableSource {
                id: hidden,
                name: "reports-archive".into(),
                environment: None,
                group: None,
                why: Unreadable::Config,
            }],
        },
        ..Stored::default()
    };
    let new = made_by(&Ids::open(&folder.0, &stored).unwrap());
    assert!(new.id > hidden);
}

#[test]
fn a_folder_that_cannot_be_written_is_an_error() {
    let folder = Folder::new("gone");
    let missing = folder.0.join("missing");
    assert!(Ids::open(&missing, &Stored::default()).is_err());
    fs::create_dir_all(folder.0.join("starts")).unwrap();
    assert!(Ids::open(&folder.0, &Stored::default()).is_err());
}
