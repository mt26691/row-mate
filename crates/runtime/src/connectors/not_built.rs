//! Stands where a kind of source has no connector yet.

use std::sync::Arc;

use async_trait::async_trait;
use tandem_connector_api::{
    AddressError, Answer, Capabilities, Connector, FoundSources, Language, LineState, QuickLook,
    RelationRef, Session, SourceDraft, SourceReport, StatementClass, StatementSpan, StatementWish,
    Syntax, TextRange,
};
use tandem_core::{ConnectError, Secret, SourceConfig};

use crate::runtime::no_answer;

/// Says so, whatever it is asked for. Goes with B1, which brings the one for BigQuery (T2112). Until then nobody can add
/// such a source, and `store` does not hand over one that a newer version has made.
pub(crate) struct NotBuilt;

fn cannot_open() -> ConnectError {
    no_answer("This version of Tandem cannot open a source of this kind.")
}

#[async_trait]
impl Connector for NotBuilt {
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            transactions: false,
            cancel: None,
            explain: false,
            time_range: false,
            follow: false,
            editable_rows: false,
            password: false,
            estimate: false,
            rows_later: false,
        }
    }

    fn language(&self) -> Arc<dyn Language> {
        Arc::new(NoLanguage)
    }

    fn read_address(&self, _: &str) -> Result<SourceDraft, AddressError> {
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
        _: &SourceConfig,
        _: Option<&Secret>,
    ) -> Result<SourceReport, ConnectError> {
        Err(cannot_open())
    }

    async fn connect(
        &self,
        _: &SourceConfig,
        _: Option<&Secret>,
    ) -> Result<Arc<dyn Session>, ConnectError> {
        Err(cannot_open())
    }
}

/// Text in a language that nobody here can read.
struct NoLanguage;

impl Language for NoLanguage {
    /// The whole text, so that a run gets as far as the connector and hears the reason. Without any, it would say that
    /// there is no statement.
    fn split(&self, text: &str) -> Vec<StatementSpan> {
        let all = TextRange::new(0, text.len());
        vec![StatementSpan {
            range: all,
            reach: all,
        }]
    }

    fn quick_look(&self, _: &str) -> QuickLook {
        QuickLook {
            class: StatementClass::Unknown,
            missing_where: Answer::CannotTell,
        }
    }

    fn build(&self, wish: &StatementWish) -> String {
        match wish {
            StatementWish::OpenTable(table) => self.name(table),
        }
    }

    fn name(&self, name: &RelationRef) -> String {
        match &name.schema {
            Some(schema) => format!("{schema}.{}", name.name),
            None => name.name.clone(),
        }
    }

    fn color(&self, _: &str, _: &LineState, _: &mut Vec<(TextRange, Syntax)>) -> LineState {
        LineState::default()
    }
}
