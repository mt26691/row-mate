//! Brings the data and the runtime together while the window opens.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::Instant,
};
use tandem_app::desk::{NoWiring, Trouble, Wiring};
use tandem_connector_postgres::{PostgresConnector, sources::Places};
use tandem_runtime::{Closer, Ids, Parts, Runtime};
use tandem_store::{OpenError, Store};
use tokio::runtime::Handle;

/// Empty until there is a runtime to close.
pub type LateCloser = Arc<OnceLock<Closer>>;

/// Begins at once, on a thread where the disk may take its time.
pub fn start(
    on: &Handle,
    folder: Option<PathBuf>,
) -> (
    impl Future<Output = Result<Wiring, NoWiring>> + use<>,
    LateCloser,
) {
    let closer = LateCloser::default();
    let opening = on.spawn_blocking({
        let (on, folder, closer) = (on.clone(), folder.clone(), closer.clone());
        move || open(&on, folder.as_deref(), &closer)
    });
    let wiring = async move {
        // The other error is a panic, and its place is in the log.
        let opened = opening.await.unwrap_or(Err(Trouble::Broken));
        opened.map_err(|trouble| {
            tracing::error!(?trouble, "the data cannot be used");
            NoWiring { trouble, folder }
        })
    };
    (wiring, closer)
}

fn open(on: &Handle, folder: Option<&Path>, closer: &LateCloser) -> Result<Wiring, Trouble> {
    let started = Instant::now();
    let folder = folder.ok_or(Trouble::NoFolder)?;
    // Before anything else in there, because it holds the lock that keeps a second Tandem out.
    let store = Store::open(folder).map_err(trouble)?;
    let stored = store.stored().map_err(|_| Trouble::NotReadable)?;
    let ids = Ids::open(folder, &stored).map_err(|error| {
        tracing::warn!(kind = ?error.kind(), "this start cannot be counted");
        Trouble::NotWritable
    })?;
    let parts = Parts {
        postgres: Arc::new(PostgresConnector::new(Places::of_this_machine())),
        store: Arc::new(store),
        ids: ids.clone(),
    };
    let (runtime, answers) = Runtime::start(on, parts);
    // Nobody else sets it.
    let _ = closer.set(runtime.closer());
    tracing::info!(
        sources = stored.sources.readable.len(),
        unreadable = stored.sources.unreadable.len(),
        tabs = stored.workspace.tabs.len(),
        took = ?started.elapsed(),
        "data open"
    );
    Ok(Wiring {
        stored,
        runtime,
        answers,
        ids,
    })
}

fn trouble(error: OpenError) -> Trouble {
    match error {
        OpenError::InUse => Trouble::InUse,
        OpenError::Newer { found, known } => {
            tracing::warn!(found, known, "the data is newer");
            Trouble::Newer
        }
        OpenError::Damaged => Trouble::Damaged,
        OpenError::NotUpgraded => Trouble::NotUpgraded,
        OpenError::NotPrivate => Trouble::NotPrivate,
        OpenError::NotReadable => Trouble::NotReadable,
        OpenError::NotWritable => Trouble::NotWritable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs, process};
    use tandem_runtime::Workers;

    /// A folder that is gone afterwards.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            Self(env::temp_dir().join(format!("tandem-{name}-{}", process::id())))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn open(folder: Option<&Path>) -> (Result<Wiring, NoWiring>, LateCloser, Workers) {
        let workers = Workers::start().unwrap();
        let (wiring, closer) = start(workers.handle(), folder.map(Path::to_owned));
        let wiring = workers.handle().block_on(wiring);
        (wiring, closer, workers)
    }

    fn refused(folder: Option<&Path>) -> Trouble {
        let (wiring, closer, _workers) = open(folder);
        let why = wiring.err().expect("this cannot be opened");
        assert!(closer.get().is_none(), "there is nothing to close");
        assert_eq!(why.folder.as_deref(), folder);
        why.trouble
    }

    #[test]
    fn without_the_data_there_is_no_empty_list_but_a_reason() {
        assert_eq!(refused(None), Trouble::NoFolder);

        let damaged = Folder::new("damaged");
        fs::create_dir(&damaged.0).unwrap();
        fs::write(damaged.0.join("tandem.db"), [b'x'; 8192]).unwrap();
        assert_eq!(refused(Some(&damaged.0)), Trouble::Damaged);
        let kept = fs::read(damaged.0.join("tandem.db")).unwrap();
        assert_eq!(kept, [b'x'; 8192], "the file is as it was");

        // The store is fine here, and the count of the starts is not.
        let uncounted = Folder::new("uncounted");
        fs::create_dir_all(uncounted.0.join("starts")).unwrap();
        assert_eq!(refused(Some(&uncounted.0)), Trouble::NotWritable);
    }

    #[test]
    fn a_second_one_is_refused_until_the_first_has_ended() {
        let folder = Folder::new("twice");
        let (first, closer, workers) = open(Some(&folder.0));
        let first = first.expect("a new folder can be opened");
        assert!(first.stored.sources.readable.is_empty());
        assert_eq!(refused(Some(&folder.0)), Trouble::InUse);

        drop(first);
        workers.finish(closer.get().unwrap());
        let (next, ..) = open(Some(&folder.0));
        assert!(next.is_ok(), "{:?}", next.err());
    }
}
