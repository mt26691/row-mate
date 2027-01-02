//! Sources, passwords, tabs and what holds for agents in memory. `examples/look.rs` uses it too.

use std::{
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tandem_core::{
    AgentStore, AuditEntry, AuditLog, ClientId, Secret, Source, SourceConfig, SourceId,
    SourceStore, StoreError, StoredAgents, StoredSources, StoredWorkspace, Timestamp, WorkspaceId,
    WorkspaceStore,
};

/// Keeps what it gets as long as the test runs. Clones are the same store.
#[derive(Clone, Default)]
pub struct MemoryStore {
    kept: Arc<Mutex<Kept>>,
    disk_is_full: Arc<AtomicBool>,
    /// How often it still works before it is full.
    room_for: Arc<Mutex<Option<usize>>>,
    keychain_is_locked: Arc<AtomicBool>,
    takes: Arc<Mutex<Duration>>,
    source_takes: Arc<Mutex<Duration>>,
}

#[derive(Default)]
struct Kept {
    sources: Vec<Source>,
    /// With the login that each was given for. One that was there before the test is for whoever asks.
    passwords: Vec<(SourceId, Option<SourceConfig>, Secret)>,
    workspace: Option<StoredWorkspace>,
    agents: StoredAgents,
    calls: Vec<AuditEntry>,
}

impl MemoryStore {
    /// Whether it refuses everything but passwords from now on.
    pub fn fill_disk(&self, full: bool) {
        self.disk_is_full.store(full, Ordering::Relaxed);
        *self.room_for.lock().expect("nobody panics with it") = None;
    }

    /// It takes what comes so many times, and then it is full.
    #[allow(dead_code, reason = "only the tests about quitting need it")]
    pub fn leave_room_for(&self, saves: usize) {
        self.fill_disk(false);
        *self.room_for.lock().expect("nobody panics with it") = Some(saves);
    }

    fn has_room(&self) -> bool {
        match &mut *self.room_for.lock().expect("nobody panics with it") {
            _ if self.disk_is_full.load(Ordering::Relaxed) => false,
            Some(0) => false,
            Some(saves) => {
                *saves -= 1;
                true
            }
            None => true,
        }
    }

    /// Whether it takes, gives and deletes no password from now on.
    pub fn lock_keychain(&self, locked: bool) {
        self.keychain_is_locked.store(locked, Ordering::Relaxed);
    }

    /// How long it takes to delete a password.
    #[allow(dead_code, reason = "only `examples/look.rs` has time for it")]
    pub fn take_time(&self, takes: Duration) {
        *self.takes.lock().expect("nobody panics with it") = takes;
    }

    /// How long it takes to save a source. The tabs are saved as fast as before.
    #[allow(dead_code, reason = "only the tests about quitting need it")]
    pub fn take_time_for_sources(&self, takes: Duration) {
        *self.source_takes.lock().expect("nobody panics with it") = takes;
    }

    /// As if it had been stored before.
    pub fn keep_password(&self, source: SourceId, password: &str) {
        let entry = (source, None, Secret::new(password));
        self.kept().passwords.push(entry);
    }

    /// Whether it has exactly this one. It does not say which one it has.
    pub fn has_password(&self, source: SourceId, password: &str) -> bool {
        let kept = self.kept();
        let mut passwords = kept.passwords.iter();
        passwords.any(|(other, _, kept)| *other == source && kept.expose() == password)
    }

    pub fn has_any_password(&self, source: SourceId) -> bool {
        self.kept()
            .passwords
            .iter()
            .any(|(other, ..)| *other == source)
    }

    /// A source as it is on the disk now.
    pub fn saved_source(&self, source: SourceId) -> Option<Source> {
        let kept = self.kept();
        let mut sources = kept.sources.iter();
        sources.find(|kept| kept.id == source).cloned()
    }

    /// The tabs and the layout as they are on the disk now.
    pub fn saved(&self) -> Option<StoredWorkspace> {
        self.kept().workspace.clone()
    }

    /// What holds for agents as it is on the disk now.
    pub fn agents_saved(&self) -> StoredAgents {
        self.kept().agents.clone()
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
        std::thread::sleep(*self.source_takes.lock().expect("nobody panics with it"));
        if !self.has_room() {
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

    fn save_password(
        &self,
        source: SourceId,
        login: &SourceConfig,
        password: &Secret,
    ) -> Result<(), StoreError> {
        if self.keychain_is_locked.load(Ordering::Relaxed) {
            return Err(StoreError::KeychainRefused);
        }
        let mut kept = self.kept();
        kept.passwords.retain(|(other, ..)| *other != source);
        let entry = (source, Some(login.clone()), password.clone());
        kept.passwords.push(entry);
        Ok(())
    }

    fn password(
        &self,
        source: SourceId,
        login: &SourceConfig,
    ) -> Result<Option<Secret>, StoreError> {
        if self.keychain_is_locked.load(Ordering::Relaxed) {
            return Err(StoreError::KeychainRefused);
        }
        let kept = self.kept();
        let found = kept.passwords.iter().find(|(other, given_for, _)| {
            let given_for = given_for.as_ref();
            *other == source && given_for.is_none_or(|one| one.is_same_login(login))
        });
        Ok(found.map(|(.., password)| password.clone()))
    }

    fn remove_password(&self, source: SourceId) -> Result<(), StoreError> {
        let takes = *self.takes.lock().expect("nobody panics with it");
        if !takes.is_zero() {
            std::thread::sleep(takes);
        }
        if self.keychain_is_locked.load(Ordering::Relaxed) {
            return Err(StoreError::KeychainRefused);
        }
        self.kept().passwords.retain(|(other, ..)| *other != source);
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
        if !self.has_room() {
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
