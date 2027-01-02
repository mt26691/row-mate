#[cfg(test)]
mod tests;

use std::sync::Arc;

use tandem_connector_api::{
    CatalogScope, CatalogSink, Connector, RowSink, RunSummary, Session, Statement,
};
use tandem_core::{Command, RunError, RunLimits, SourceConfig, SourceId, TabId};
use tokio::sync::{Mutex, OwnedMutexGuard, watch};

use crate::guard::guarded;
use crate::news::News;
use crate::passwords::{NotConnected, Ticket};

/// The place for the one session of a tab. A run holds the lock for as long as it uses the session, so the next one
/// waits until the last has left.
///
/// Whatever happens to the session is told while the lock is held. So the last thing that is told about a tab is true.
pub(crate) struct Seat {
    tab: TabId,
    place: Arc<Mutex<Place>>,
    /// How often the session of this tab was not wanted any more. One that was opened for a run from before is closed.
    ends: watch::Sender<u64>,
    news: News,
}

#[derive(Default)]
struct Place {
    /// Empty until the tab runs something for the first time, and while a run uses the session.
    open: Option<Open>,
    /// The interface believes that there is one.
    is_told: bool,
}

struct Open {
    /// Where it leads.
    to: (SourceId, SourceConfig),
    since: u64,
    link: Link,
}

/// A session that several tasks use. When the last one drops it, the connection closes.
///
/// It is empty only while it is dropped.
#[derive(Clone)]
pub(crate) struct Link(Option<Arc<dyn Session>>);

impl Seat {
    pub fn new(tab: TabId, news: News) -> Self {
        Self {
            tab,
            place: Arc::default(),
            ends: watch::Sender::new(0),
            news,
        }
    }

    /// For a run that is ordered now: it does not use what was open when [`Self::end`] was called the last time.
    pub fn since(&self) -> u64 {
        *self.ends.borrow()
    }

    /// Nobody wants the session of this tab any more, and that counts at once. The rest closes it, as soon as the run
    /// has ended that may still use it, and tells that it is gone.
    pub fn end(self: &Arc<Self>) -> impl Future<Output = ()> + Send + use<> {
        self.ends.send_modify(|ends| *ends += 1);
        let seat = self.clone();
        async move { seat.take().await.close_unwanted() }
    }

    pub async fn take(self: &Arc<Self>) -> Taken {
        Taken {
            place: self.place.clone().lock_owned().await,
            seat: self.clone(),
        }
    }

    fn is_wanted(&self, open: &Open) -> bool {
        open.since >= *self.ends.borrow()
    }

    fn tell(&self, open: bool) {
        let tab = self.tab;
        self.news.tell(Command::SessionChanged { tab, open });
    }
}

/// The seat of a tab, for one alone.
pub(crate) struct Taken {
    seat: Arc<Seat>,
    place: OwnedMutexGuard<Place>,
}

impl Taken {
    /// Keeps the session of this tab, or opens one if there is none, if it leads somewhere else, or if it is older than
    /// this.
    pub async fn connect(
        mut self,
        since: u64,
        ticket: &Ticket,
        connector: &Arc<dyn Connector>,
    ) -> Result<InUse, NotConnected> {
        let source = ticket.source();
        let to = (source.id, source.config.clone());
        let leads_there = |open: &Open| open.to.0 == to.0 && open.to.1.is_same_place(&to.1);
        let fits = |open: &Open| leads_there(open) && open.since >= since;
        if !self.place.open.as_ref().is_some_and(fits) {
            self.close();
            let link = Link::open(ticket, connector).await?;
            self.place.open = Some(Open { to, since, link });
            self.place.is_told = true;
            self.seat.tell(true);
            // Nothing is said about the run before the interface knows of its connection.
            self.seat.news.passed_on().await;
        }
        self.start()
    }

    fn start(mut self) -> Result<InUse, NotConnected> {
        let open = self.place.open.take();
        let open = open.ok_or(NotConnected::Failed(RunError::Broken))?;
        Ok(InUse {
            open: Some(open),
            taken: self,
        })
    }

    fn close_unwanted(mut self) {
        // A later run can be faster, and has closed the old one itself.
        if let Some(open) = &self.place.open
            && self.seat.is_wanted(open)
        {
            return;
        }
        // Also if there was none: somebody asked for it.
        self.place.is_told = true;
        self.close();
    }

    fn close(&mut self) {
        self.place.open = None;
        if self.place.is_told {
            self.place.is_told = false;
            self.seat.tell(false);
        }
    }
}

/// The session of a tab while a run has it. Closes with this, unless the run brings it back with [`Self::leave`]: it
/// does so only if it knows what state the session is in. So one that was given up is never used again, however the run
/// ended.
pub(crate) struct InUse {
    open: Option<Open>,
    taken: Taken,
}

impl InUse {
    pub fn link(&self) -> Link {
        Link(self.open.as_ref().and_then(|open| open.link.0.clone()))
    }

    /// Returns when nobody wants the session any more.
    pub async fn is_unwanted(&self) {
        let Some(open) = &self.open else { return };
        let mut ends = self.taken.seat.ends.subscribe();
        // The only error is that the sender is gone, and we hold it.
        let _ = ends.wait_for(|ends| open.since < *ends).await;
    }

    pub fn leave(mut self) {
        let open = self.open.take();
        // Whoever ended it can have been here before it was opened, and does not come again.
        self.taken.place.open = open.filter(|open| self.taken.seat.is_wanted(open));
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        self.open = None;
        if self.taken.place.open.is_none() {
            self.taken.close();
        }
    }
}

impl Link {
    pub async fn open(
        ticket: &Ticket,
        connector: &Arc<dyn Connector>,
    ) -> Result<Self, NotConnected> {
        Ok(Self(Some(ticket.connect(connector).await?)))
    }

    pub async fn catalog(
        &self,
        scope: &CatalogScope,
        found: &mut dyn CatalogSink,
    ) -> Result<(), RunError> {
        match &self.0 {
            Some(session) => session.catalog(scope, found).await,
            None => Err(RunError::Broken),
        }
    }

    pub async fn run(
        &self,
        statement: &Statement,
        limits: RunLimits,
        rows: &mut dyn RowSink,
    ) -> Result<RunSummary, RunError> {
        match &self.0 {
            Some(session) => session.run(statement, limits, rows).await,
            None => Err(RunError::Broken),
        }
    }

    pub async fn cancel(&self) {
        if let Some(session) = &self.0 {
            session.cancel().await;
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let session = self.0.take();
        // This can run code of the connector.
        let _ = guarded(|| drop(session));
    }
}
