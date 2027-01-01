use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use tandem_connector_api::{
    AddressError, Answer, Capabilities, ConnectError, Connector, FoundSources, Language,
    PostgresConfig, QuickLook, Secret, Session, SourceConfig, SourceDraft, SourceReport,
    StatementClass, StatementSpan,
};

use crate::connect::{Deadline, LIMIT, look_around, open};
use crate::session::PostgresSession;
use crate::sources::{self, Places};

/// PostgreSQL, for all sources of the app.
pub struct PostgresConnector {
    places: Places,
}

impl PostgresConnector {
    /// `places` is where the files of PostgreSQL's own tools are, [`Places::of_this_machine`] in the app.
    pub fn new(places: Places) -> Self {
        Self { places }
    }

    async fn open(
        &self,
        to: &PostgresConfig,
        password: Option<&Secret>,
    ) -> Result<(PostgresSession, Duration), ConnectError> {
        let start = Instant::now();
        let opened = open(to, password, &self.places, LIMIT).await;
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
            cancel: true,
            explain: false,
            time_range: false,
            follow: false,
            editable_rows: false,
        }
    }

    fn language(&self) -> Arc<dyn Language> {
        Arc::new(NoLanguage)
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
        let SourceConfig::Postgres(to) = to;
        let (mut session, took) = self.open(to, password).await?;
        let report = Deadline::after(LIMIT)
            .keep(
                "The login worked, but the server did not say what is there",
                look_around(&session.client),
            )
            .await?;
        let tls = session.tls.take();
        session.leave().await;
        Ok(SourceReport {
            took,
            server: report.server,
            tls,
            role: report.role,
            readable_tables: report.readable_tables,
            writable_tables: report.writable_tables,
        })
    }

    async fn connect(
        &self,
        to: &SourceConfig,
        password: Option<&Secret>,
    ) -> Result<Arc<dyn Session>, ConnectError> {
        let SourceConfig::Postgres(to) = to;
        let (session, _) = self.open(to, password).await?;
        Ok(Arc::new(session))
    }
}

/// Finds no statement and knows nothing about any. Stands here until `language::PostgresLanguage` is merged.
struct NoLanguage;

impl Language for NoLanguage {
    fn split(&self, _: &str) -> Vec<StatementSpan> {
        Vec::new()
    }

    fn quick_look(&self, _: &str) -> QuickLook {
        QuickLook {
            class: StatementClass::Unknown,
            missing_where: Answer::CannotTell,
        }
    }
}
