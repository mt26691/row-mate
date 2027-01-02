use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use tandem_connector_api::{
    AddressError, Capabilities, ConnectCause, ConnectError, Connector, DatabaseReport, Findings,
    FoundSources, Language, PostgresConfig, Secret, Session, SourceConfig, SourceDraft,
    SourceReport,
};

use crate::connect::{Deadline, LIMIT, look_around, open};
use crate::language::PostgresLanguage;
use crate::session::PostgresSession;
use crate::sources::{self, Places};

/// RUN-1. A server that is well ends a statement within a second (RUN-2).
const CANCEL: Duration = Duration::from_secs(5);

/// PostgreSQL, for all sources of the app.
pub struct PostgresConnector {
    places: Places,
    /// For connecting, and once more for looking around.
    limit: Duration,
}

impl PostgresConnector {
    /// `places` is where the files of PostgreSQL's own tools are, [`Places::of_this_machine`] in the app.
    pub fn new(places: Places) -> Self {
        Self::with_limit(places, LIMIT)
    }

    pub(crate) fn with_limit(places: Places, limit: Duration) -> Self {
        Self { places, limit }
    }

    async fn open(
        &self,
        to: &PostgresConfig,
        password: Option<&Secret>,
    ) -> Result<(PostgresSession, Duration), ConnectError> {
        let start = Instant::now();
        let opened = open(to, password, &self.places, self.limit).await;
        let took = start.elapsed();
        match &opened {
            Ok(session) => tracing::info!(?took, tls = ?session.tls, "connected"),
            Err(error) => {
                tracing::warn!(?took, cause = ?error.cause, code = ?error.code, "not connected");
            }
        }
        opened.map(|session| (session, took))
    }
}

#[async_trait]
impl Connector for PostgresConnector {
    /// Only what works. The others follow with the features that build them.
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            transactions: false,
            cancel: Some(CANCEL),
            explain: false,
            time_range: false,
            follow: false,
            editable_rows: false,
            password: true,
            estimate: false,
            rows_later: false,
        }
    }

    fn language(&self) -> Arc<dyn Language> {
        Arc::new(PostgresLanguage)
    }

    fn read_address(&self, address: &str) -> Result<SourceDraft, AddressError> {
        sources::read_address(address, &self.places)
    }

    async fn find_sources(&self) -> FoundSources {
        sources::find_sources(self.places.clone()).await
    }

    async fn test(
        &self,
        to: &SourceConfig,
        password: Option<&Secret>,
    ) -> Result<SourceReport, ConnectError> {
        let to = postgres(to)?;
        let (mut session, took) = self.open(to, password).await?;
        let report = Deadline::after(self.limit)
            .keep(
                "The login worked, but the server did not say what is there",
                look_around(&session.client),
            )
            .await?;
        let tls = session.tls.take();
        session.leave().await;
        Ok(SourceReport {
            took,
            found: Findings::Database(DatabaseReport {
                server: report.server,
                tls,
                role: report.role,
                readable_tables: report.readable_tables,
                writable_tables: report.writable_tables,
            }),
        })
    }

    async fn connect(
        &self,
        to: &SourceConfig,
        password: Option<&Secret>,
    ) -> Result<Arc<dyn Session>, ConnectError> {
        let to = postgres(to)?;
        let (session, _) = self.open(to, password).await?;
        Ok(Arc::new(session))
    }
}

/// The runtime asks the connector of each kind, so the error is a fault of ours.
fn postgres(to: &SourceConfig) -> Result<&PostgresConfig, ConnectError> {
    match to {
        SourceConfig::Postgres(to) => Ok(to),
        SourceConfig::BigQuery(_) => Err(ConnectError {
            cause: ConnectCause::Other,
            code: None,
            message: "This source is not a PostgreSQL server.".to_owned(),
        }),
    }
}
