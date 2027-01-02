//! Sources, passwords, tabs and what holds for agents in memory. `examples/look.rs` uses it too.

use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicBool, Ordering},
};
use tandem_core::{
    AgentStore, AuditEntry, AuditLog, ClientId, Secret, Source, SourceId, SourceStore, StoreError,
    StoredAgents, StoredSources, StoredWorkspace, Timestamp, WorkspaceId, WorkspaceStore,
};

/// Keeps what it gets as long as the test runs. Clones are the same store.
#[derive(Clone, Default)]
pub struct MemoryStore {
    kept: Arc<Mutex<Kept>>,
    disk_is_full: Arc<AtomicBool>,
    keychain_is_locked: Arc<AtomicBool>,
}

#[derive(Default)]
struct Kept {
    sources: Vec<Source>,
    passwords: Vec<(SourceId, Secret)>,
    workspace: Option<StoredWorkspace>,
    agents: StoredAgents,
    calls: Vec<AuditEntry>,
}

impl MemoryStore {
    /// Whether it refuses everything but passwords from now on.
    pub fn fill_disk(&self, full: bool) {
        self.disk_is_full.store(full, Ordering::Relaxed);
    }

    /// Whether it refuses every password from now on.
    pub fn lock_keychain(&self, locked: bool) {
        self.keychain_is_locked.store(locked, Ordering::Relaxed);
    }

    /// The tabs and the layout as they are on the disk now.
    pub fn saved(&self) -> Option<StoredWorkspace> {
        self.kept().workspace.clone()
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept
            .lock()
            .expect("whoever held the store has panicked")
    }
}

impl SourceStore for MemoryStore {
    fn sources(&self) -> Result<StoredSources, StoreError> {
        Ok(self.kept().sources.clone().into())
    }

    fn save_source(&self, source: &Source) -> Result<(), StoreError> {
        if self.disk_is_full.load(Ordering::Relaxed) {
            return Err(StoreError::NotWritable);
        }
        let mut kept = self.kept();
        kept.sources.retain(|other| other.id != source.id);
        kept.sources.push(source.clone());
        kept.sources.sort_by_key(|source| source.id);
        Ok(())
    }

    fn save_sources(&self, sources: &StoredSources) -> Result<(), StoreError> {
        sources
            .readable
            .iter()
            .try_for_each(|source| self.save_source(source))
    }

    fn save_password(&self, source: SourceId, password: &Secret) -> Result<(), StoreError> {
        if self.keychain_is_locked.load(Ordering::Relaxed) {
            return Err(StoreError::KeychainRefused);
        }
        let mut kept = self.kept();
        kept.passwords.retain(|(other, _)| *other != source);
        kept.passwords.push((source, password.clone()));
        Ok(())
    }

    fn password(&self, source: SourceId) -> Result<Option<Secret>, StoreError> {
        let kept = self.kept();
        let found = kept.passwords.iter().find(|(other, _)| *other == source);
        Ok(found.map(|(_, password)| password.clone()))
    }

    fn remove_password(&self, source: SourceId) -> Result<(), StoreError> {
        if self.keychain_is_locked.load(Ordering::Relaxed) {
            return Err(StoreError::KeychainRefused);
        }
        self.kept().passwords.retain(|(other, _)| *other != source);
        Ok(())
    }

    fn remove_source(&self, source: SourceId) -> Result<(), StoreError> {
        if self.disk_is_full.load(Ordering::Relaxed) {
            return Err(StoreError::NotWritable);
        }
        self.kept().sources.retain(|other| other.id != source);
        Ok(())
    }
}

impl WorkspaceStore for MemoryStore {
    fn workspace(&self, _: WorkspaceId) -> Result<Option<StoredWorkspace>, StoreError> {
        Ok(self.kept().workspace.clone())
    }

    fn save_workspace(
        &self,
        now: &StoredWorkspace,
        _before: Option<&StoredWorkspace>,
    ) -> Result<(), StoreError> {
        if self.disk_is_full.load(Ordering::Relaxed) {
            return Err(StoreError::DiskFull);
        }
        self.kept().workspace = Some(now.clone());
        Ok(())
    }
}

impl AgentStore for MemoryStore {
    fn agents(&self) -> Result<StoredAgents, StoreError> {
        Ok(self.kept().agents.clone())
    }

    fn save_agents(
        &self,
        now: &StoredAgents,
        _before: Option<&StoredAgents>,
    ) -> Result<(), StoreError> {
        if self.disk_is_full.load(Ordering::Relaxed) {
            return Err(StoreError::DiskFull);
        }
        self.kept().agents = now.clone();
        Ok(())
    }
}

impl AuditLog for MemoryStore {
    fn record(&self, entry: &AuditEntry) -> Result<(), StoreError> {
        if self.disk_is_full.load(Ordering::Relaxed) {
            return Err(StoreError::DiskFull);
        }
        self.kept().calls.push(entry.clone());
        Ok(())
    }

    fn last_calls(&self, client: ClientId, most: usize) -> Result<Vec<AuditEntry>, StoreError> {
        let kept = self.kept();
        let calls = kept.calls.iter().rev().filter(|call| call.client == client);
        Ok(calls.take(most).cloned().collect())
    }

    fn calls_since(&self, client: ClientId, since: Timestamp) -> Result<u64, StoreError> {
        let kept = self.kept();
        let calls = kept.calls.iter().filter(|call| call.client == client);
        Ok(calls.filter(|call| call.at >= since).count() as u64)
    }
}
