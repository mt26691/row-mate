//! Brings the data and the runtime together while the window opens.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::Instant,
};
use tandem_app::desk::{NoWiring, Trouble, Wiring};
use tandem_connector_postgres::{PostgresConnector, sources::Places};
use tandem_policy::Gate;
use tandem_runtime::{Closer, Ids, Parts, Runtime};
use tandem_store::{OpenError, Store};
use tokio::runtime::Handle;

/// Empty until there is a runtime to close.
pub type LateCloser = Arc<OnceLock<Closer>>;

/// Begins at once, on a thread where the disk may take its time. If `taken`, another Tandem is known to have the data,
/// and there is no wait for it.
pub fn start(
    on: &Handle,
    folder: Option<PathBuf>,
    taken: bool,
) -> (
    impl Future<Output = Result<Wiring, NoWiring>> + use<>,
    LateCloser,
) {
    let closer = LateCloser::default();
    let opening = on.spawn_blocking({
        let (on, folder, closer) = (on.clone(), folder.clone(), closer.clone());
        move || match taken {
            true => Err(Trouble::InUse),
            false => open(&on, folder.as_deref(), &closer),
        }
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
    // Before anything else in there, because its lock keeps a second Tandem out also where `single` cannot tell.
    let store = Store::open_leniently(folder).map_err(trouble)?;
    let stored = store.stored().map_err(|_| Trouble::NotReadable)?;
    // The window says by itself that nothing is saved, as soon as the runtime has tried it.
    let ids = Ids::open(folder, &stored).unwrap_or_else(|error| {
        tracing::warn!(kind = ?error.kind(), "this start cannot be counted");
        Ids::unsaved()
    });
    let account = store.accounts();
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
        set_aside = stored.set_aside.is_some(),
        took = ?started.elapsed(),
        "data open"
    );
    Ok(Wiring {
        stored,
        runtime,
        answers,
        ids,
        gate: Box::new(Gate),
        account: Box::new(account),
        for_agents: None,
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
    use crate::scratch::Folder;
    use std::fs;
    use tandem_runtime::Workers;
    use tandem_testkit::core::{
        AgentMode, AgentsState, Environment, NoRun, PasswordState, PostgresConfig, Revision, Side,
        Source, SourceConfig, SourceId, SourceStore, StoredWorkspace, Tab, TabId, TlsMode,
        Workspace, WorkspaceStore,
    };

    const DAMAGED: [u8; 8192] = [b'x'; 8192];

    fn open(folder: Option<&Path>) -> (Result<Wiring, NoWiring>, LateCloser, Workers) {
        let workers = Workers::start().unwrap();
        let (wiring, closer) = start(workers.handle(), folder.map(Path::to_owned), false);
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

        // Nothing is there yet, and nothing would be kept.
        let first = Folder::new("first");
        fs::write(&*first, "a file in the place of the folder").unwrap();
        assert_eq!(refused(Some(&first)), Trouble::NotWritable);
        fs::remove_file(&*first).unwrap();

        // It cannot be moved away, because nobody can count further than this.
        let damaged = Folder::new("damaged");
        fs::create_dir(&*damaged).unwrap();
        fs::write(damaged.join("tandem.db"), DAMAGED).unwrap();
        let last = damaged.join(format!("tandem-damaged-{}.db", u32::MAX));
        fs::write(last, DAMAGED).unwrap();
        assert_eq!(refused(Some(&damaged)), Trouble::Damaged);
        let kept = fs::read(damaged.join("tandem.db")).unwrap();
        assert_eq!(kept, DAMAGED, "the file is as it was");
    }

    #[test]
    fn a_damaged_file_is_set_aside_and_named() {
        let folder = Folder::new("set-aside");
        fs::create_dir(&*folder).unwrap();
        fs::write(folder.join("tandem.db"), DAMAGED).unwrap();
        let (wiring, closer, workers) = open(Some(&folder));
        let wiring = wiring.expect("it goes on with an empty one");
        assert!(wiring.stored.sources.readable.is_empty());
        let set_aside = wiring.stored.set_aside.clone().unwrap();
        assert_eq!(fs::read(set_aside.path).unwrap(), DAMAGED);
        drop(wiring);
        workers.finish(closer.get().unwrap());
    }

    /// Nobody has decided anything about agents there, and that must not count as allowed.
    #[test]
    fn a_source_that_nobody_has_opened_to_agents_is_closed_to_them() {
        let folder = Folder::new("closed");
        let source = Source {
            id: SourceId::new(1),
            name: "orders-replica".into(),
            environment: Environment::Local,
            config: SourceConfig::Postgres(PostgresConfig {
                host: "localhost".into(),
                port: 5432,
                database: "shop".into(),
                role: "tester".into(),
                schema: None,
                tls: TlsMode::Off,
                authority: None,
                instance: None,
            }),
            password: PasswordState::NotGiven,
            group: None,
        };
        let tab = Tab {
            id: TabId::new(2),
            source: source.id,
            title: None,
            from_text: None,
            side: Side::Left,
            text: "SELECT 1".into(),
            revision: Revision::FIRST,
            run: None,
            no_run: NoRun::Never,
            opened_by: None,
        };
        let workspace = StoredWorkspace {
            tabs: vec![tab.into()],
            ..StoredWorkspace::default()
        };
        let store = Store::open(&folder).unwrap();
        store.save_source(&source).unwrap();
        store.save_workspace(&workspace, None).unwrap();
        drop(store);

        let (wiring, closer, workers) = open(Some(&folder));
        let wiring = wiring.expect("agents are no reason not to start");
        let stored = wiring.stored.clone();
        drop(wiring);
        workers.finish(closer.get().unwrap());

        let workspace = Workspace::new(stored);
        assert_eq!(
            workspace.source(source.id).map(|known| &**known),
            Some(&source)
        );
        assert_eq!(workspace.tabs()[0].text.to_string(), "SELECT 1");
        assert_eq!(workspace.agent_mode(source.id), AgentMode::Off);
        assert_eq!(workspace.agents_state(), AgentsState::Allowed);
        assert_eq!(workspace.clients().count(), 0);
        assert!(workspace.snapshot().sources().is_empty());
    }

    /// The store is fine here, and the count of the starts is not.
    #[test]
    fn a_start_that_cannot_be_counted_is_still_one() {
        let folder = Folder::new("uncounted");
        fs::create_dir_all(folder.join("starts")).unwrap();
        let (wiring, closer, workers) = open(Some(&folder));
        let wiring = wiring.expect("only the count is missing");
        assert!(wiring.stored.set_aside.is_none());
        drop(wiring);
        workers.finish(closer.get().unwrap());
    }

    #[test]
    fn a_second_one_is_refused_until_the_first_has_ended() {
        let folder = Folder::new("twice");
        let (first, closer, workers) = open(Some(&folder));
        let first = first.expect("a new folder can be opened");
        assert!(first.stored.sources.readable.is_empty());
        assert_eq!(refused(Some(&folder)), Trouble::InUse);

        drop(first);
        workers.finish(closer.get().unwrap());
        let (next, ..) = open(Some(&folder));
        assert!(next.is_ok(), "{:?}", next.err());
    }

    /// Whatever of the window is still there then must not hold the store.
    #[test]
    fn when_the_runtime_has_ended_the_next_one_can_open_the_folder() {
        let folder = Folder::new("window-left");
        let (first, closer, workers) = open(Some(&folder));
        let first = first.expect("a new folder can be opened");
        workers.finish(closer.get().unwrap());
        let (next, ..) = open(Some(&folder));
        assert!(next.is_ok(), "{:?}", next.err());
        let account = (first.account)(SourceId::new(7));
        assert!(account.ends_with("/source_7"), "{account}");
    }
}
