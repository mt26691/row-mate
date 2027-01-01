//! Sources, passwords and tabs in memory. `examples/look.rs` uses it too.

use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicBool, Ordering},
};
use tandem_core::{
    Secret, Source, SourceId, SourceStore, StoreError, StoredSources, StoredWorkspace, WorkspaceId,
    WorkspaceStore,
};

/// Keeps sources, passwords and tabs as long as the test runs. Clones are the same store.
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
}

impl MemoryStore {
    /// Whether it refuses every source and all tabs from now on.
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
