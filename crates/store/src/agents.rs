//! Clients, rules for agents, and what agents did. T305 stores them. Until then there is nothing to read, which is not the
//! same as nobody being connected: everything that depends on it stays closed.

use tandem_core::{
    AgentStore, AuditEntry, AuditLog, ClientId, StoreError, StoredAgents, Timestamp,
};

use crate::Store;

impl AgentStore for Store {
    fn agents(&self) -> Result<StoredAgents, StoreError> {
        Err(StoreError::NotBuilt)
    }

    fn save_agents(&self, _: &StoredAgents, _: Option<&StoredAgents>) -> Result<(), StoreError> {
        Err(StoreError::NotBuilt)
    }
}

impl AuditLog for Store {
    fn record(&self, _: &AuditEntry) -> Result<(), StoreError> {
        Err(StoreError::NotBuilt)
    }

    fn last_calls(&self, _: ClientId, _: usize) -> Result<Vec<AuditEntry>, StoreError> {
        Err(StoreError::NotBuilt)
    }

    fn calls_since(&self, _: ClientId, _: Timestamp) -> Result<u64, StoreError> {
        Err(StoreError::NotBuilt)
    }
}
