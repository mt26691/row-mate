//! Sources, passwords, tabs and what holds for agents in memory. `examples/look.rs` uses it too.

use std::{
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
use tandem_core::{
    AgentStore, AuditEntry, AuditLog, CallId, ClientId, Conclusion, GroupName, Secret, Source,
    SourceConfig, SourceId, SourceStore, StoreError, StoredAgents, StoredSources, StoredWorkspace,
    Timestamp, WorkspaceId, WorkspaceStore,
};

/// Keeps what it gets as long as the test runs. Clones are the same store.
#[derive(Clone, Default)]
pub struct MemoryStore {
    kept: Arc<Mutex<Kept>>,
    disk_is_full: Arc<AtomicBool>,
    /// How often it still works before it is full.
    room_for: Arc<Mutex<Option<usize>>>,
    keychain_is_locked: Arc<AtomicBool>,
    /// Until something else is saved.
    agents_are_damaged: Arc<AtomicBool>,
    takes: Arc<Mutex<Duration>>,
    pub sources_gate: Gate,
    pub tabs_gate: Gate,
    pub keychain_gate: Gate,
    tab_saves: Arc<AtomicUsize>,
    /// Each password that the keychain ever took, one after the other.
    stored: Arc<Mutex<Vec<(SourceId, Secret)>>>,
    pub agents_gate: Gate,
}

/// Before a part of the store that can hang.
#[derive(Clone, Default)]
pub struct Gate(Arc<(Mutex<Option<usize>>, Condvar)>);

#[allow(dead_code, reason = "only the tests about quitting need it")]
impl Gate {
    /// So many more saves come through, also one that hangs already, and then one takes until [`Self::open`].
    pub fn close_after(&self, saves: usize) {
        *self.0.0.lock().expect("nobody panics with it") = Some(saves);
        self.0.1.notify_all();
    }

    pub fn open(&self) {
        *self.0.0.lock().expect("nobody panics with it") = None;
        self.0.1.notify_all();
    }

    fn pass(&self) {
        let (left, opened) = &*self.0;
        let left = left.lock().expect("nobody panics with it");
        // Not for ever: the runtime waits for its threads, and a test that has failed has to end.
        let most = Duration::from_secs(20);
        let passed = opened.wait_timeout_while(left, most, |left| *left == Some(0));
        let (mut left, _) = passed.expect("nobody panics with it");
        if let Some(left) = &mut *left {
            *left = left.saturating_sub(1);
        }
    }
}

#[derive(Default)]
struct Kept {
    sources: Vec<Source>,
    /// Of sources that this version cannot read.
    groups: Vec<(SourceId, Option<GroupName>)>,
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

    pub fn damage_agents(&self) {
        self.agents_are_damaged.store(true, Ordering::Relaxed);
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

    /// Whether the keychain would hand one out for this login.
    #[allow(dead_code, reason = "only the tests about passwords need it")]
    pub fn has_password_for(&self, source: SourceId, login: &SourceConfig) -> bool {
        self.find_password(source, login).is_some()
    }

    fn find_password(&self, source: SourceId, login: &SourceConfig) -> Option<Secret> {
        let kept = self.kept();
        let found = kept.passwords.iter().find(|(other, given_for, _)| {
            let given_for = given_for.as_ref();
            *other == source
                && given_for.is_none_or(|one| one.password_login() == login.password_login())
        });
        found.map(|(.., password)| password.clone())
    }

    pub fn has_any_password(&self, source: SourceId) -> bool {
        self.kept()
            .passwords
            .iter()
            .any(|(other, ..)| *other == source)
    }

    /// The passwords that the keychain took after the first so many.
    #[allow(dead_code, reason = "only the tests about passwords need it")]
    pub fn stored_after(&self, count: usize) -> Vec<(SourceId, Secret)> {
        let stored = self.stored.lock().expect("nobody panics with it");
        stored[count..].to_vec()
    }

    /// A source as it is on the disk now.
    pub fn saved_source(&self, source: SourceId) -> Option<Source> {
        let kept = self.kept();
        let mut sources = kept.sources.iter();
        sources.find(|kept| kept.id == source).cloned()
    }

    /// The group of any source, as it is on the disk now.
    #[allow(dead_code, reason = "only the tests about quitting need it")]
    pub fn saved_group(&self, source: SourceId) -> Option<GroupName> {
        let kept = self.kept();
        let mut groups = kept.groups.iter();
        let group = groups.find(|(other, _)| *other == source);
        let group = group.and_then(|(_, group)| group.clone());
        drop(kept);
        group.or_else(|| self.saved_source(source)?.group)
    }

    /// How often somebody wanted to save the tabs.
    #[allow(dead_code, reason = "only the tests about quitting need it")]
    pub fn tab_saves(&self) -> usize {
        self.tab_saves.load(Ordering::Relaxed)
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
        self.sources_gate.pass();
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
            .try_for_each(|source| self.save_source(source))?;
        if sources.unreadable.is_empty() {
            return Ok(());
        }
        self.sources_gate.pass();
        if !self.has_room() {
            return Err(StoreError::NotWritable);
        }
        let mut kept = self.kept();
        for source in &sources.unreadable {
            kept.groups.retain(|(other, _)| *other != source.id);
            kept.groups.push((source.id, source.group.clone()));
        }
        Ok(())
    }

    fn save_password(
        &self,
        source: SourceId,
        login: &SourceConfig,
        password: &Secret,
    ) -> Result<(), StoreError> {
        self.keychain_gate.pass();
        if self.keychain_is_locked.load(Ordering::Relaxed) {
            return Err(StoreError::KeychainRefused);
        }
        let mut kept = self.kept();
        kept.passwords.retain(|(other, ..)| *other != source);
        let entry = (source, Some(login.clone()), password.clone());
        kept.passwords.push(entry);
        let mut stored = self.stored.lock().expect("nobody panics with it");
        stored.push((source, password.clone()));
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
        Ok(self.find_password(source, login))
    }

    fn remove_password(&self, source: SourceId) -> Result<(), StoreError> {
        self.keychain_gate.pass();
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
        if !self.has_room() {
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
        self.tab_saves.fetch_add(1, Ordering::Relaxed);
        self.tabs_gate.pass();
        if !self.has_room() {
            return Err(StoreError::DiskFull);
        }
        self.kept().workspace = Some(now.clone());
        Ok(())
    }
}

impl AgentStore for MemoryStore {
    fn agents(&self) -> Result<StoredAgents, StoreError> {
        if self.agents_are_damaged.load(Ordering::Relaxed) {
            return Err(StoreError::NotReadable);
        }
        Ok(self.kept().agents.clone())
    }

    fn save_agents(
        &self,
        now: &StoredAgents,
        _before: Option<&StoredAgents>,
    ) -> Result<(), StoreError> {
        self.agents_gate.pass();
        if self.disk_is_full.load(Ordering::Relaxed) {
            return Err(StoreError::DiskFull);
        }
        self.kept().agents = now.clone();
        self.agents_are_damaged.store(false, Ordering::Relaxed);
        Ok(())
    }
}

impl AuditLog for MemoryStore {
    fn record(&self, entry: &AuditEntry) -> Result<CallId, StoreError> {
        if self.disk_is_full.load(Ordering::Relaxed) {
            return Err(StoreError::DiskFull);
        }
        let calls = &mut self.kept().calls;
        calls.push(entry.clone());
        Ok(CallId::new(calls.len() as u64 - 1))
    }

    fn conclude(&self, call: CallId, conclusion: &Conclusion) -> Result<(), StoreError> {
        if self.disk_is_full.load(Ordering::Relaxed) {
            return Err(StoreError::DiskFull);
        }
        let call = &mut self.kept().calls[call.number() as usize];
        call.class = conclusion.class;
        call.decision = conclusion.decision.clone();
        call.took = conclusion.took;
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
