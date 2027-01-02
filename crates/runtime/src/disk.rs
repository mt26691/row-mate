//! Writes the sources, one after the other: the last state of a source has to win, and one that was removed must not
//! come back with a save that waited.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use tandem_core::{
    Command, Source, SourceChange, SourceConfig, SourceId, SourceStore, StoreError, StoredSources,
};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::answers::Reply;
use crate::guard::blocking;

#[derive(Clone)]
pub(crate) struct Disk(UnboundedSender<Ask>);

enum Ask {
    Save(Arc<Source>),
    /// All or none of them, and only their group has changed.
    SaveAll(StoredSources),
    IsAsSaved(SourceId, oneshot::Sender<bool>),
    UntilSaved(SourceId, oneshot::Sender<()>),
    LeadsTo(SourceId, oneshot::Sender<Option<SourceConfig>>),
    Remove(SourceId, oneshot::Sender<Result<(), StoreError>>),
}

impl Disk {
    /// The task ends when the last clone is gone and everything was done.
    pub fn new(store: Arc<dyn SourceStore>, reply: Reply) -> (Self, JoinHandle<()>) {
        let (ask, asked) = mpsc::unbounded_channel();
        (Self(ask), tokio::spawn(work(store, asked, reply)))
    }

    /// What comes of it is told as [`SourceChange::Saved`].
    pub fn save(&self, source: Arc<Source>) {
        self.ask(Ask::Save(source));
    }

    pub fn save_all(&self, sources: StoredSources) {
        self.ask(Ask::SaveAll(sources));
    }

    /// Returns when everything was done that was asked for before, and `false` if the disk did not take this source the
    /// last time. Then the next start may not know it.
    pub async fn is_as_saved(&self, source: SourceId) -> bool {
        let (answer, answered) = oneshot::channel();
        self.ask(Ask::IsAsSaved(source, answer));
        answered.await.unwrap_or(false)
    }

    /// Returns as soon as the disk has the source as it was wanted last. Of those who wait for the same source, only the
    /// newest one hears it.
    pub async fn until_saved(&self, source: SourceId) {
        let (answer, answered) = oneshot::channel();
        self.ask(Ask::UntilSaved(source, answer));
        if answered.await.is_err() {
            std::future::pending().await
        }
    }

    /// Where the stored source leads after everything that was asked for before, and not after what comes later. `None`
    /// if it cannot be read.
    pub fn leads_to(&self, source: SourceId) -> oneshot::Receiver<Option<SourceConfig>> {
        let (answer, answered) = oneshot::channel();
        self.ask(Ask::LeadsTo(source, answer));
        answered
    }

    /// After everything that was asked for before.
    pub async fn remove(&self, source: SourceId) -> Result<(), StoreError> {
        let (answer, answered) = oneshot::channel();
        self.ask(Ask::Remove(source, answer));
        answered.await.unwrap_or(Err(StoreError::NotWritable))
    }

    fn ask(&self, ask: Ask) {
        // The task listens for as long as this exists.
        let _ = self.0.send(ask);
    }
}

async fn work(store: Arc<dyn SourceStore>, mut asked: UnboundedReceiver<Ask>, reply: Reply) {
    let mut refused = BTreeSet::new();
    let mut waiting = BTreeMap::new();
    while let Some(ask) = asked.recv().await {
        let store = store.clone();
        let (ids, saved) = match ask {
            Ask::Save(source) => {
                let ids = vec![source.id];
                (ids, blocking(move || store.save_source(&source)).await)
            }
            Ask::SaveAll(sources) => {
                let ids = ids(&sources);
                (ids, blocking(move || store.save_sources(&sources)).await)
            }
            Ask::IsAsSaved(source, answer) => {
                let _ = answer.send(!refused.contains(&source));
                continue;
            }
            Ask::UntilSaved(source, answer) => {
                if refused.contains(&source) {
                    waiting.insert(source, answer);
                } else {
                    let _ = answer.send(());
                }
                continue;
            }
            Ask::LeadsTo(source, answer) => {
                let sources = blocking(move || store.sources()).await;
                let sources = sources.ok().and_then(Result::ok).unwrap_or_default();
                let mut readable = sources.readable.into_iter();
                let found = readable.find(|one| one.id == source);
                let _ = answer.send(found.map(|found| found.config));
                continue;
            }
            Ask::Remove(source, answer) => {
                let removed = blocking(move || store.remove_source(source)).await;
                let _ = answer.send(removed.unwrap_or(Err(StoreError::NotWritable)));
                continue;
            }
        };
        if let Ok(Err(error)) = &saved {
            tracing::warn!(sources = ids.len(), %error, "sources were not saved");
        }
        let saved = matches!(saved, Ok(Ok(())));
        for source in ids {
            if saved {
                refused.remove(&source);
            } else {
                refused.insert(source);
            }
            let change = SourceChange::Saved(saved);
            reply.send(Command::SourceChanged { source, change }).await;
            if saved && let Some(answer) = waiting.remove(&source) {
                let _ = answer.send(());
            }
        }
    }
}

fn ids(sources: &StoredSources) -> Vec<SourceId> {
    let readable = sources.readable.iter().map(|source| source.id);
    let unreadable = sources.unreadable.iter().map(|source| source.id);
    readable.chain(unreadable).collect()
}
