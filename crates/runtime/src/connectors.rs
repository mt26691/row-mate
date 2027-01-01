use std::sync::Arc;

use tandem_connector_api::{Capabilities, Connector, Language};
use tandem_core::SourceConfig;

/// One connector for each kind of source.
pub(crate) struct Connectors {
    pub postgres: Kind,
}

impl Connectors {
    pub fn of(&self, source: &SourceConfig) -> &Kind {
        match source {
            SourceConfig::Postgres(_) => &self.postgres,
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
