//! Sources and passwords in memory. `examples/look.rs` uses it too.

use std::sync::{Arc, Mutex, MutexGuard};
use tandem_core::{Secret, Source, SourceId, SourceStore, StoreError};

/// Keeps sources and passwords as long as the test runs. Clones are the same store.
#[derive(Clone, Default)]
pub struct MemoryStore(Arc<Mutex<Kept>>);

#[derive(Default)]
struct Kept {
    sources: Vec<Source>,
    passwords: Vec<(SourceId, Secret)>,
}

impl MemoryStore {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.0.lock().expect("whoever held the store has panicked")
    }
}

impl SourceStore for MemoryStore {
    fn sources(&self) -> Result<Vec<Source>, StoreError> {
        Ok(self.kept().sources.clone())
    }

    fn save_source(&self, source: &Source) -> Result<(), StoreError> {
        let mut kept = self.kept();
        kept.sources.retain(|other| other.id != source.id);
        kept.sources.push(source.clone());
        Ok(())
    }

    fn save_password(&self, source: SourceId, password: &Secret) -> Result<(), StoreError> {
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
}
