//! **Stub.** Shows that a connector can be written against `connector-api`, and does nothing else. T108 makes it slow,
//! failing, panicking and generous with rows.

use std::sync::Arc;

use async_trait::async_trait;
use tandem_connector_api::{
    AddressError, Answer, Capabilities, ConnectCause, ConnectError, Connector, FoundSources,
    Language, QuickLook, RowSink, RunError, RunLimits, RunSummary, Secret, Session, SourceConfig,
    SourceDraft, SourceReport, Statement, StatementClass, StatementSpan,
};

pub struct FakeConnector;
pub struct FakeSession;
pub struct FakeLanguage;

fn not_built() -> ConnectError {
    ConnectError {
        cause: ConnectCause::Other,
        code: None,
        message: "the fake connector is not built yet".into(),
    }
}

#[async_trait]
impl Connector for FakeConnector {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            transactions: false,
            cancel: false,
            explain: false,
            time_range: false,
            follow: false,
            editable_rows: false,
        }
    }

    fn language(&self) -> Arc<dyn Language> {
        Arc::new(FakeLanguage)
    }

    fn read_address(&self, _address: &str) -> Result<SourceDraft, AddressError> {
        Err(AddressError::NotUnderstood)
    }

    async fn find_sources(&self) -> FoundSources {
        FoundSources {
            sources: Vec::new(),
            ignored: Vec::new(),
        }
    }

    async fn test(
        &self,
        _to: &SourceConfig,
        _password: Option<&Secret>,
    ) -> Result<SourceReport, ConnectError> {
        Err(not_built())
    }

    async fn connect(
        &self,
        _to: &SourceConfig,
        _password: Option<&Secret>,
    ) -> Result<Arc<dyn Session>, ConnectError> {
        Err(not_built())
    }
}

#[async_trait]
impl Session for FakeSession {
    async fn run(
        &self,
        _statement: &Statement,
        _limits: RunLimits,
        _rows: &mut dyn RowSink,
    ) -> Result<RunSummary, RunError> {
        Err(RunError::Broken)
    }

    async fn cancel(&self) {}
}

impl Language for FakeLanguage {
    fn split(&self, _text: &str) -> Vec<StatementSpan> {
        Vec::new()
    }

    fn quick_look(&self, _statement: &str) -> QuickLook {
        QuickLook {
            class: StatementClass::Unknown,
            missing_where: Answer::CannotTell,
        }
    }
}
