//! Who is connected, and what agents may do with each source.

use std::sync::Arc;

use super::{Workspace, done, note};
use crate::{
    Actor, AgentMode, AgentsState, Applied, Caller, Client, ClientId, ColumnRef, ComesBack,
    CommandId, Effect, Environment, Event, Forgotten, FoundColumns, GivenFor, Hidden, KnownTables,
    MaskWish, MaskedColumns, Reason, Rejection, Reply, RunError, Source, SourceConfig, SourceId,
    SourcePolicy, StorageState, StoredAgents, Strangers, Timestamp, TokenHash,
};

impl Workspace {
    /// In the order in which they were added. None if they could not be read, see [`Self::agents_state`].
    pub fn clients(&self) -> impl Iterator<Item = &Arc<Client>> {
        self.agents
            .iter()
            .flat_map(|agents| agents.clients.values())
    }

    pub fn client(&self, id: ClientId) -> Option<&Arc<Client>> {
        self.agents.as_ref().ok()?.clients.get(&id)
    }

    /// The last one that was reported, whichever token it came with.
    pub fn last_call(&self, client: ClientId) -> Option<Timestamp> {
        self.last_calls.get(&client).copied()
    }

    /// Whether the agent has called with the token that it has now.
    pub fn has_called(&self, client: ClientId) -> bool {
        self.connected.contains(&client)
    }

    /// Calls with a token that nobody has.
    pub fn strangers(&self) -> Option<&Strangers> {
        self.strangers.as_ref()
    }

    /// What the next start would open again if the app ended now, because nobody has said yet that it is saved. What opens
    /// most comes first.
    ///
    /// If saving works, it is on its way and usually gone from here in a moment. If it does not, agents are
    /// [stopped](AgentsState::Stopped). Whoever quits has to wait for it in the first case and has to be told in both.
    pub fn comes_back(&self) -> &[ComesBack] {
        &self.comes_back
    }

    /// What else the human has decided about agents and would have to decide again if the app ended now. A source that is
    /// in [`comes_back`](Self::comes_back) is not in here too.
    pub fn is_forgotten(&self) -> &[Forgotten] {
        &self.forgotten
    }

    /// What the next start would make of a stored policy if it finds the source of now.
    fn met(&self, id: SourceId, then: &Arc<SourcePolicy>) -> Arc<SourcePolicy> {
        // One that this version cannot read is not compared at the start either.
        let Some(source) = self.source(id) else {
            return then.clone();
        };
        met(then, &GivenFor::of(source))
    }

    /// What it could make of it, whichever of them the disk has of that source.
    fn could_be_met(&self, id: SourceId, then: &Arc<SourcePolicy>) -> Vec<Arc<SourcePolicy>> {
        if self.source(id).is_none() {
            return vec![then.clone()];
        }
        let newer = self.being_saved.get(&id).into_iter().flatten();
        let all = self.stored_as.get(&id).into_iter().chain(newer);
        all.map(|source| met(then, source)).collect()
    }

    /// To be called whenever `agents`, `on_disk` or what the disk has of a source has changed.
    pub(super) fn compare_with_disk(&mut self) {
        let Ok(now) = &self.agents else {
            // The human can close nothing then.
            return;
        };
        let mut all = Vec::new();
        for one in self.on_disk.iter().flat_map(|then| match then {
            Some(then) => now.what_comes_back(then, |id, then| self.could_be_met(id, then)),
            None => vec![ComesBack::WhatWasThere],
        }) {
            if !all.contains(&one) {
                all.push(one);
            }
        }
        all.sort_by_key(|one| match one {
            ComesBack::WhatWasThere => 0,
            ComesBack::Client(_) => 1,
            ComesBack::OldToken(_) => 2,
            ComesBack::AllOfThem => 3,
            ComesBack::Source(_) => 4,
        });
        let mut forgotten = Vec::new();
        let on_disk = self.on_disk.iter().flatten();
        let forgotten_in =
            |then: &Arc<StoredAgents>| now.what_is_forgotten(then, |id, then| self.met(id, then));
        for one in on_disk.flat_map(forgotten_in) {
            let waits = match &one {
                // It is saved after its source, and if that is refused, the source is named.
                Forgotten::Source(source) => {
                    self.not_stored.contains(source) || all.contains(&ComesBack::Source(*source))
                }
                _ => false,
            };
            if !waits && !forgotten.contains(&one) {
                forgotten.push(one);
            }
        }
        self.comes_back = all;
        self.forgotten = forgotten;
    }

    pub fn agents_state(&self) -> AgentsState {
        match (&self.agents, self.agent_storage) {
            (Err(error), _) => AgentsState::Stopped(*error),
            (Ok(_), StorageState::NotSaved(error)) => AgentsState::Stopped(error),
            (Ok(agents), StorageState::Works) if agents.paused => AgentsState::Paused,
            (Ok(_), StorageState::Works) => AgentsState::Allowed,
        }
    }

    /// Whether agents stay paused when nothing else stops them.
    pub fn are_agents_paused(&self) -> bool {
        self.agents.as_ref().is_ok_and(|agents| agents.paused)
    }

    /// What holds for a source now. Whatever is not certain is [`AgentMode::Off`]: a source that is not there or is being
    /// removed, one [that agents never see](SourceConfig::admits_agents), rules that could not be read, a mode that this
    /// version does not have, and production without the human's word.
    pub fn agent_mode(&self, source: SourceId) -> AgentMode {
        let Ok(known) = self.open_to_agents(source) else {
            return AgentMode::Off;
        };
        let policy = self.agents.as_ref().ok();
        let Some(policy) = policy.and_then(|agents| agents.policies.get(&source)) else {
            return AgentMode::Off;
        };
        let is_allowed = known.environment != Environment::Production || policy.for_production;
        if is_allowed && AgentMode::OFFERED.contains(&policy.mode) {
            policy.mode
        } else {
            AgentMode::Off
        }
    }

    /// What the human has decided, or [`SourcePolicy::at_first`].
    pub fn policy(&self, source: SourceId) -> Arc<SourcePolicy> {
        let agents = self.agents.as_ref().ok();
        let policy = agents.and_then(|agents| agents.policies.get(&source));
        policy.map_or_else(|| Arc::new(SourcePolicy::at_first()), Arc::clone)
    }

    /// `None` if nobody has looked for them since the app started.
    pub fn masked_columns(&self, source: SourceId) -> Option<&MaskedColumns> {
        self.masked.get(&source)
    }

    /// The first thing that a command of an agent passes. What it asks for does not matter yet.
    pub(super) fn admit(&self, actor: &Actor) -> Result<(), Rejection> {
        let Actor::Agent { client, .. } = actor else {
            return Ok(());
        };
        let reason = match self.agents_state() {
            AgentsState::Stopped(_) => Reason::Stopped,
            _ if self.client(*client).is_none() => Reason::UnknownClient,
            AgentsState::Paused => Reason::Paused,
            AgentsState::Allowed => return Ok(()),
        };
        Err(Rejection::Refused(reason))
    }

    /// An agent hears the same about a source that is off as about one that never was.
    pub(super) fn can_see(&self, actor: &Actor, source: SourceId) -> Result<(), Rejection> {
        let is_agent = matches!(actor, Actor::Agent { .. });
        if is_agent && self.agent_mode(source) == AgentMode::Off {
            return Err(Rejection::UnknownSource);
        }
        Ok(())
    }

    // ------------------------------------------------------------ clients

    pub(super) fn add_client(
        &mut self,
        id: CommandId,
        name: Hidden<String>,
        token: TokenHash,
        now: Timestamp,
    ) -> Result<Applied, Rejection> {
        let id = self.unused(id)?.into();
        self.unused_token(&token)?;
        let client = Client {
            id,
            name,
            token,
            token_since: now,
        };
        self.agents_mut()?.clients.insert(id, client.into());
        Ok(Applied {
            reply: Reply::ClientAdded(id),
            ..done([Event::AgentsChanged], None)
        })
    }

    pub(super) fn change_client(
        &mut self,
        id: ClientId,
        name: Hidden<String>,
        token: Option<TokenHash>,
        now: Timestamp,
    ) -> Result<Applied, Rejection> {
        let old = self.known_client(id)?;
        let mut client = Client::clone(old);
        client.name = name;
        if let Some(token) = token.filter(|token| *token != old.token) {
            self.unused_token(&token)?;
            client.token = token;
            client.token_since = now;
        }
        if client == **old {
            return Ok(done(None, None));
        }
        if client.token != old.token {
            self.connected.remove(&id);
        }
        self.agents_mut()?.clients.insert(id, client.into());
        Ok(done([Event::AgentsChanged], None))
    }

    pub(super) fn revoke(&mut self, id: ClientId) -> Result<Applied, Rejection> {
        self.known_client(id)?;
        self.agents_mut()?.clients.remove(&id);
        self.old_clients.insert(id);
        self.last_calls.remove(&id);
        self.connected.remove(&id);
        Ok(done([Event::AgentsChanged], None))
    }

    pub(super) fn client_seen(&mut self, caller: Caller) -> Result<Applied, Rejection> {
        match caller {
            Caller::Client { id, token, at } => {
                let is_of_now = self.known_client(id)?.token == token;
                let last = self.last_calls.entry(id).or_insert(at);
                *last = at.max(*last);
                if is_of_now {
                    self.connected.insert(id);
                }
            }
            Caller::Strangers { times, at } => {
                let before = self.strangers.take();
                self.strangers = Some(Strangers::with(before, times, at));
            }
        }
        Ok(done([Event::AgentsChanged], None))
    }

    pub(super) fn pause_agents(&mut self, pause: bool) -> Result<Applied, Rejection> {
        let agents = self.agents.as_ref();
        let agents = agents.map_err(|_| Rejection::AgentsNotKnown)?;
        if agents.paused == pause {
            return Ok(done(None, None));
        }
        self.agents_mut()?.paused = pause;
        Ok(done([Event::AgentsChanged], None))
    }

    pub(super) fn agent_storage_is(&mut self, state: StorageState) -> Applied {
        self.agent_storage = state;
        done(None, None)
    }

    pub(super) fn agents_are_saved(&mut self, stored: Arc<StoredAgents>) -> Applied {
        let is_it = |one: &Arc<StoredAgents>| Arc::ptr_eq(one, &stored);
        let mut on_disk = self.on_disk.iter();
        let at = on_disk.position(|one| one.as_ref().is_some_and(is_it));
        match at {
            Some(at) => drop(self.on_disk.drain(..at)),
            // Nobody was told to save that, so it says nothing about the others.
            None => self.on_disk.insert(0, Some(stored)),
        }
        self.compare_with_disk();
        done(None, None)
    }

    /// It will be tried again, so it stays in the list. What was to be saved before it will not.
    pub(super) fn agents_are_not_saved(
        &mut self,
        tried: &Arc<StoredAgents>,
        there: Arc<StoredAgents>,
    ) -> Applied {
        let is_it = |one: &Option<Arc<StoredAgents>>| {
            one.as_ref().is_some_and(|one| Arc::ptr_eq(one, tried))
        };
        // If it is not there, a later answer has come sooner.
        if let Some(at) = self.on_disk.iter().position(is_it) {
            self.on_disk.splice(..at, [Some(there)]);
            self.compare_with_disk();
        }
        done(None, None)
    }

    /// Only if nothing could be read. Otherwise the human would lose what they can see and change.
    pub(super) fn start_agents_over(&mut self) -> Result<Applied, Rejection> {
        if self.agents.is_ok() {
            return Err(Rejection::TooLate);
        }
        self.agents = Ok(Arc::default());
        Ok(done([Event::AgentsChanged], None))
    }

    /// Without the policies of sources that are not stored. The disk would refuse them.
    pub(super) fn agents_to_save(&self) -> Option<Arc<StoredAgents>> {
        let agents = self.agents.as_ref().ok()?;
        let can_wait = |source: &SourceId| self.not_stored.contains(source);
        if !agents.policies.keys().any(can_wait) {
            return Some(agents.clone());
        }
        let mut stored = StoredAgents::clone(agents);
        stored.policies.retain(|source, _| !can_wait(source));
        Some(stored.into())
    }

    fn known_client(&self, id: ClientId) -> Result<&Arc<Client>, Rejection> {
        let agents = self.agents.as_ref();
        let agents = agents.map_err(|_| Rejection::AgentsNotKnown)?;
        agents.clients.get(&id).ok_or(Rejection::UnknownClient)
    }

    fn unused_token(&self, token: &TokenHash) -> Result<(), Rejection> {
        if self.clients().any(|client| client.token == *token) {
            return Err(Rejection::IdTaken);
        }
        Ok(())
    }

    /// Only for a change, because whoever calls this causes a save. `apply` still holds the one from before, so this is
    /// always another one.
    fn agents_mut(&mut self) -> Result<&mut StoredAgents, Rejection> {
        match &mut self.agents {
            Ok(agents) => Ok(Arc::make_mut(agents)),
            Err(_) => Err(Rejection::AgentsNotKnown),
        }
    }

    // ------------------------------------------------------------ sources

    /// One for which the human can decide something about agents.
    fn open_to_agents(&self, id: SourceId) -> Result<&Arc<Source>, Rejection> {
        let source = self.usable(id)?;
        match source.config.admits_agents() {
            true => Ok(source),
            false => Err(Rejection::NotOffered),
        }
    }

    pub(super) fn set_agent_mode(
        &mut self,
        id: SourceId,
        mode: AgentMode,
        for_production: bool,
    ) -> Result<Applied, Rejection> {
        let is_production = self.open_to_agents(id)?.environment == Environment::Production;
        if !AgentMode::OFFERED.contains(&mode) {
            return Err(Rejection::NotOffered);
        }
        let before = self.agent_mode(id);
        if is_production && mode > before && !for_production {
            return Err(Rejection::AsksFirst);
        }
        let has_changed = self.change_policy(id, |policy| {
            policy.mode = mode;
            policy.for_production = is_production && mode > AgentMode::Off;
        })?;
        let mut applied = done(has_changed.then_some(Event::SourceChanged(id)), None);
        if mode == AgentMode::Off {
            self.nobody_checks(id, &mut applied);
        } else if before == AgentMode::Off {
            // Nobody has watched the schemas while it was off.
            self.find_masked(id, false, &mut applied);
        }
        Ok(applied)
    }

    pub(super) fn set_sharing(
        &mut self,
        id: SourceId,
        shares_work: bool,
    ) -> Result<Applied, Rejection> {
        self.open_to_agents(id)?;
        let has_changed = self.change_policy(id, |policy| policy.shares_work = shares_work)?;
        Ok(done(has_changed.then_some(Event::SourceChanged(id)), None))
    }

    pub(super) fn set_masks(
        &mut self,
        id: SourceId,
        columns: &[(ColumnRef, MaskWish)],
        seen: &[u32],
        now: Timestamp,
    ) -> Result<Applied, Rejection> {
        self.open_to_agents(id)?;
        let before = self.policy(id).masks.clone();
        let masks = before.wished(columns, now);
        let are_others = masks != *before;
        let has_changed = self.change_policy(id, |policy| {
            if are_others {
                policy.masks = masks.into();
            }
            if let Some(tables) = &mut policy.tables {
                tables.see(seen);
            }
        })?;
        let mut applied = done(has_changed.then_some(Event::SourceChanged(id)), None);
        if are_others {
            self.find_masked(id, false, &mut applied);
            self.check_all_again(id, &mut applied);
        }
        Ok(applied)
    }

    pub(super) fn look_for_masked(
        &mut self,
        id: SourceId,
        actor: &Actor,
    ) -> Result<Applied, Rejection> {
        let is_wanted = if *actor == Actor::Human {
            self.open_to_agents(id)?;
            true
        } else {
            self.usable(id)?;
            self.agent_mode(id) > AgentMode::Off
        };
        let mut applied = done(None, None);
        if is_wanted {
            self.find_masked(id, true, &mut applied);
        }
        Ok(applied)
    }

    /// `same_masks` says that the last list was made with the masks of now. Then it holds until the next one comes.
    pub(super) fn find_masked(&mut self, id: SourceId, same_masks: bool, applied: &mut Applied) {
        let Some(source) = self.source(id).cloned() else {
            return;
        };
        let order = self.next_order(id);
        let masked = self.masked.entry(id).or_default();
        masked.ordered(order.number, same_masks);
        note(applied, Event::SourceChanged(id));
        applied.effects.push(Effect::FindMasked { source, order });
    }

    pub(super) fn masked_are_found(
        &mut self,
        id: SourceId,
        order: u64,
        found: Result<FoundColumns, RunError>,
    ) -> Result<Applied, Rejection> {
        let masked = self.masked.get_mut(&id);
        let masked = masked.filter(|masked| masked.order() == Some(order));
        let masked = masked.ok_or(Rejection::TooLate)?;
        masked.answered(match &found {
            Ok(found) => Ok(found.list().clone()),
            Err(error) => Err(error.clone()),
        });
        if let (Ok(found), Ok(_)) = (found, &self.agents) {
            self.change_policy(id, |policy| {
                policy.masks = found.rules(&policy.masks);
                let tables =
                    KnownTables::with(policy.tables.as_ref(), found.tables(), found.list().at);
                policy.tables = Some(tables);
            })?;
        }
        Ok(done([Event::SourceChanged(id)], None))
    }

    /// After the form of a source was saved. What the human has allowed was about what it was before.
    pub(super) fn adjust_to(
        &mut self,
        id: SourceId,
        (environment, config): (Environment, &SourceConfig),
        applied: &mut Applied,
    ) {
        let Some(now) = self.source(id).cloned() else {
            return;
        };
        let is_production = now.environment == Environment::Production;
        let became_production = is_production && environment != Environment::Production;
        let is_other_database = !now.config.is_same_database(config);
        let before = self.agent_mode(id);
        let changed = self.change_policy(id, |policy| {
            if is_other_database {
                policy.close();
            }
            if became_production {
                policy.mode = AgentMode::Off;
            }
            policy.for_production &= is_production && policy.mode > AgentMode::Off;
        });
        // An error means that nothing is known, and then everything is off already.
        if changed == Ok(true) {
            note(applied, Event::SourceChanged(id));
        }
        if is_other_database {
            self.masked.remove(&id);
        }
        if self.agent_mode(id) == AgentMode::Off {
            self.nobody_checks(id, applied);
        } else if before > AgentMode::Off && now.config != *config {
            // Another role sees other tables.
            self.find_masked(id, false, applied);
        }
    }

    pub(super) fn forget_policy(&mut self, id: SourceId) {
        self.masked.remove(&id);
        let has_one = |agents: &Arc<StoredAgents>| agents.policies.contains_key(&id);
        if self.agents.as_ref().is_ok_and(has_one)
            && let Ok(agents) = self.agents_mut()
        {
            agents.policies.remove(&id);
        }
    }

    /// At the start. Sources and policies are saved in steps of their own, and the app can have ended between two of them.
    /// A policy then holds for something else, or for a source that is not there any more, and a new one must not get it
    /// with its number.
    pub(super) fn compare_policies(&mut self) {
        let Ok(agents) = &self.agents else {
            return;
        };
        let mut compared = StoredAgents::clone(agents);
        compared.policies.retain(|id, _| self.is_known(*id));
        for (id, policy) in &mut compared.policies {
            // One that this version cannot read is off anyway, and its policy waits for one that can.
            if let Some(source) = self.sources.get(id) {
                let mut met = SourcePolicy::clone(policy);
                met.meet(&GivenFor::of(source));
                if met != **policy {
                    *policy = met.into();
                }
            }
        }
        if compared != **agents {
            self.agents = Ok(compared.into());
        }
    }

    /// Says whether it is another one now. If not, nothing is saved.
    pub(super) fn change_policy(
        &mut self,
        id: SourceId,
        change: impl FnOnce(&mut SourcePolicy),
    ) -> Result<bool, Rejection> {
        let before = self.policy(id);
        let mut policy = SourcePolicy::clone(&before);
        change(&mut policy);
        if let Some(source) = self.source(id)
            && (before.given_for.is_some() || policy != *before)
        {
            policy.given_for = Some(GivenFor::of(source));
        }
        if policy == *before {
            return Ok(false);
        }
        self.agents_mut()?.policies.insert(id, policy.into());
        Ok(true)
    }
}

/// The same one if that changes nothing, so that nobody compares thousands of columns to find that out.
fn met(policy: &Arc<SourcePolicy>, source: &GivenFor) -> Arc<SourcePolicy> {
    let mut met = SourcePolicy::clone(policy);
    met.meet(source);
    match met == **policy {
        true => policy.clone(),
        false => met.into(),
    }
}
