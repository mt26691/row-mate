mod not_built;

use std::sync::Arc;

use tandem_connector_api::{Capabilities, Connector, Language};
use tandem_core::SourceConfig;

pub(crate) use self::not_built::NotBuilt;

/// One connector for each kind of source.
pub(crate) struct Connectors {
    pub postgres: Kind,
    pub big_query: Kind,
}

impl Connectors {
    pub fn of(&self, source: &SourceConfig) -> &Kind {
        match source {
            SourceConfig::Postgres(_) => &self.postgres,
            SourceConfig::BigQuery(_) => &self.big_query,
        }
    }
}

pub(crate) struct Kind {
    pub connector: Arc<dyn Connector>,
    /// Asked for once, so that the interface thread never calls a connector.
    pub capabilities: Capabilities,
    pub language: Arc<dyn Language>,
}

impl Kind {
    pub fn of(connector: Arc<dyn Connector>) -> Self {
        Self {
            capabilities: connector.capabilities(),
            language: connector.language(),
            connector,
        }
    }
}
