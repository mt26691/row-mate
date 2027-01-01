use std::sync::Arc;

use tandem_connector_api::{
    CatalogScope, CatalogSink, Connector, RowSink, RunSummary, Session, Statement,
};
use tandem_core::{RunError, RunLimits, Secret, Source, SourceConfig, SourceId};
use tokio::runtime::Handle;
use tokio::sync::Mutex;

use crate::Pending;
use crate::guard::{Broke, guard, guarded};
use crate::passwords::Passwords;

/// The place for the one session of a tab. A run holds the lock for as long as it uses the session, so the next one
/// waits until the last has left.
pub(crate) type Seat = Arc<Mutex<Seated>>;

/// Empty until the tab runs something for the first time, and while a run has the session.
#[derive(Default)]
pub(crate) struct Seated(Option<Open>);

/// A session, and where it leads.
pub(crate) struct Open {
    to: (SourceId, SourceConfig),
    pub link: Link,
}

/// A session that several tasks use. When the last one drops it, the connection closes.
///
/// It is empty only while it is dropped.
#[derive(Clone)]
pub(crate) struct Link(Option<Arc<dyn Session>>);

impl Seated {
    /// Keeps the session of this tab, or opens one if there is none or it leads somewhere else.
    pub async fn connect(
        &mut self,
        source: &Source,
        connector: &Arc<dyn Connector>,
        passwords: &Passwords,
    ) -> Result<(), RunError> {
        let to = (source.id, source.config.clone());
        if self.0.as_ref().is_some_and(|open| open.to == to) {
            return Ok(());
        }
        self.0 = None;
        let link = Link::open(source, connector, passwords).await?;
        self.0 = Some(Open { to, link });
        Ok(())
    }

    /// For a run. It brings the session back with [`Self::put_back`], and only if it knows what state it is in. So
    /// one that was given up is never used again, however the run ended.
    pub fn take(&mut self) -> Option<Open> {
        self.0.take()
    }

    pub fn put_back(&mut self, open: Open) {
        self.0 = Some(open);
    }
}

impl Link {
    pub async fn open(
        source: &Source,
        connector: &Arc<dyn Connector>,
        passwords: &Passwords,
    ) -> Result<Self, RunError> {
        let password = passwords.find(source).await?;
        let session = connect(connector.clone(), source.config.clone(), password).await?;
        tracing::info!(source = %source.id, "connected");
        Ok(Self(Some(session)))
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

/// In a task of its own, so that the run can still be cancelled if the connector keeps its thread.
async fn connect(
    connector: Arc<dyn Connector>,
    to: SourceConfig,
    password: Option<Secret>,
) -> Result<Arc<dyn Session>, RunError> {
    let work = guard(async move { connector.connect(&to, password.as_ref()).await });
    let connected = Pending::start(&Handle::current(), || Err(Broke), work).await;
    Ok(connected.map_err(|Broke| RunError::Broken)??)
}
