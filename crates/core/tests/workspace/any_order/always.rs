//! What must hold for each command that was not rejected, seen from the workspace before it and after it.

use std::collections::{BTreeMap, BTreeSet};

use tandem_core::*;

use super::agents::is_from_google;

pub struct Done<'a> {
    pub before: &'a Workspace,
    pub after: &'a Workspace,
    /// All of this session, in the order of their ids.
    pub runs: &'a [RunId],
    /// Sources whose policy has to wait, before and after.
    pub not_stored: (&'a BTreeSet<SourceId>, &'a BTreeSet<SourceId>),
    pub on_disk: Option<&'a StoredAgents>,
    /// Sources whose group the disk spells in another way.
    pub respelled: &'a BTreeSet<SourceId>,
    pub envelope: &'a Envelope,
    pub applied: &'a Applied,
}

impl Done<'_> {
    pub fn check(&self) {
        self.nobody_acts_on_what_they_did_not_see();
        for &id in self.runs {
            if let (Some(old), Some(new)) = (self.before.run(id), self.after.run(id)) {
                self.the_run_goes_on(old, new);
            }
        }
        self.the_screen_hears_of_what_changed();
        self.the_runtime_gets_its_work();
        self.a_group_changes_only_by_its_commands();
        self.nothing_survives_another_host();
        self.a_check_starts_over_or_ends();
    }

    fn nobody_acts_on_what_they_did_not_see(&self) {
        let before = self.before;
        match &self.envelope.command {
            Command::EditTab {
                tab,
                base_revision: seen,
                ..
            }
            | Command::RunTab {
                tab,
                revision: seen,
                ..
            } => assert_eq!(before.tab(*tab).unwrap().revision, *seen),
            Command::LoadMore { run } => {
                let run = before.run(*run).unwrap();
                let now = self.envelope.at;
                let in_time = matches!(run.state, RunState::Paused { until } if now < until);
                assert!(in_time && !run.evicted);
            }
            _ => {}
        }
    }

    fn the_run_goes_on(&self, old: &Run, new: &Run) {
        let id = new.id;
        // All that was fixed when it was created. The text of the run is that of its revision, whatever the tab says.
        let as_created = |run: &Run| Run {
            statement: None,
            state: RunState::Queued,
            tally: Tally::default(),
            evicted: false,
            check: ResultCheck::NotWanted,
            started_at: None,
            finished_at: None,
            ..run.clone()
        };
        assert!(
            as_created(old) == as_created(new),
            "{id} is another run now"
        );

        let resumed = matches!(self.envelope.command, Command::LoadMore { run } if run == id);
        if resumed {
            let stages = (stage(&old.state), stage(&new.state));
            assert_eq!(stages, ("Paused", "Streaming"));
        } else {
            assert!(place(new) >= place(old), "{id} went backwards");
        }
        assert!(new.tally.rows >= old.tally.rows, "{id} lost rows");
        assert!(new.tally.took >= old.tally.took, "{id} got faster");
        assert!(new.evicted || !old.evicted, "{id} has its rows again");
        assert!(old.statement.is_none() || old.statement == new.statement);
        assert!(old.started_at.is_none() || old.started_at == new.started_at);
        if is_over(old) {
            let evicted = new.evicted;
            let same = Run {
                evicted,
                check: new.check.clone(),
                ..old.clone()
            };
            assert!(*new == same, "{id} left its end");
        }
        if let RunState::Cancelling(reason) = old.state {
            assert!(is_over(new) || new.state == RunState::Cancelling(reason));
        }
    }

    /// Of everything that changed, and of nothing else.
    fn the_screen_hears_of_what_changed(&self) {
        let (before, after) = (self.before, self.after);
        let mut changes = Vec::new();

        let (old, new) = (sources(before), sources(after));
        for (id, now) in &new {
            match old.get(id) {
                None => changes.push(Event::SourceAdded(*id)),
                Some(then) if then != now => changes.push(Event::SourceChanged(*id)),
                Some(_) => {}
            }
        }
        let removed = old.keys().filter(|id| !new.contains_key(id));
        changes.extend(removed.copied().map(Event::SourceRemoved));

        let moved = match self.envelope.command {
            Command::MoveTab { tab, .. } => Some(tab),
            _ => None,
        };
        for tab in after.tabs() {
            let (id, revision) = (tab.id, tab.revision);
            let Some(old) = before.tab(id) else {
                changes.push(Event::TabOpened(id));
                continue;
            };
            let shown = |workspace: &Workspace, tab: &Tab| {
                let (title, no_run) = (tab.title.clone(), tab.no_run);
                let here = workspace.session(tab.id);
                (title, no_run, tab.source, tab.side, here)
            };
            let went = order(before, None) != order(after, None)
                || before.layout().right != after.layout().right;
            if (went && moved == Some(id)) || shown(before, old) != shown(after, tab) {
                changes.push(Event::TabChanged(id));
            }
            if old.revision != revision {
                changes.push(Event::TabEdited { tab: id, revision });
            } else {
                assert!(old.text == tab.text, "{id} changed in secret");
                assert_eq!(old.from_text, tab.from_text);
            }
        }
        let closed = before.tabs().iter().map(|tab| tab.id);
        let closed = closed.filter(|id| after.tab(*id).is_none());
        changes.extend(closed.map(Event::TabClosed));
        // The others close up or make room, and nothing else happens to their places.
        let others = |one: &Workspace, other: &Workspace| {
            let ids = order(one, moved).into_iter();
            ids.filter(|id| other.tab(*id).is_some())
                .collect::<Vec<_>>()
        };
        assert_eq!(others(before, after), others(after, before));

        for &run in self.runs {
            let now = after.run(run).unwrap();
            if before.run(run) != Some(now) {
                changes.push(Event::RunChanged { run, tab: now.tab });
            }
        }
        if before.layout() != after.layout() {
            changes.push(Event::LayoutChanged);
        }
        if before.storage() != after.storage() {
            changes.push(Event::StorageChanged);
        }
        let called = matches!(self.envelope.command, Command::ClientSeen(_));
        if called || agents(before) != agents(after) {
            changes.push(Event::AgentsChanged);
        }
        if let Command::CatalogChanged { source } = self.envelope.command {
            changes.push(Event::CatalogChanged(source));
        }

        let events = &self.applied.events;
        let same = changes.len() == events.len() && changes.iter().all(|one| events.contains(one));
        assert!(same, "{changes:?} {events:?}");
    }

    /// Exactly what follows from the change, in an order in which it can be done.
    fn the_runtime_gets_its_work(&self) {
        let mut work = self.work_before_runs();
        work.extend(self.search());
        let mut starts = Vec::new();
        for &id in self.runs {
            let new = self.after.run(id).unwrap();
            match self.before.run(id) {
                Some(old) => work.extend(self.work_for_a_run(old, new)),
                None => {
                    let source = self.after.source(new.source).unwrap().clone();
                    let run = new.clone();
                    let tab = run.tab;
                    let outdated = self.before.session(tab) == Some(SessionState::Outdated);
                    starts.extend(outdated.then_some(Effect::EndSession { tab }));
                    starts.push(Effect::StartRun { run, source });
                }
            }
        }
        work.extend(starts);
        work.extend(self.work_behind_runs());
        work.extend(self.spellings());
        let stored = |workspace: &Workspace| StoredWorkspace {
            id: workspace.id(),
            tabs: workspace.tabs().to_vec(),
            closed: workspace.closed_tabs().to_vec(),
            layout: workspace.layout().clone(),
        };
        let policies = |workspace: &Workspace, not_stored: &BTreeSet<SourceId>| {
            let known = workspace.sources().map(|source| source.id);
            let known = known.filter(|id| !not_stored.contains(id));
            let policies = known.map(|id| (id, workspace.policy(id)));
            policies
                .filter(|(_, policy)| **policy != SourcePolicy::at_first())
                .collect::<Vec<_>>()
        };
        let decided = |workspace: &Workspace, not_stored| {
            let paused = workspace.are_agents_paused();
            (clients(workspace), paused, policies(workspace, not_stored))
        };
        let saves = |effect: &&Effect| matches!(effect, Effect::SaveAgents(_));
        let saved = self.applied.effects.iter().filter(saves);
        let saved: Vec<_> = saved.cloned().collect();
        assert!(saved.len() < 2);
        let now = decided(self.after, self.not_stored.1);
        if saved.is_empty() && now != decided(self.before, self.not_stored.0) {
            // A start can have closed something, and now it is again what the disk has.
            let stored = self.on_disk.map(|stored| {
                let clients = stored.clients.values();
                let policies = stored.policies.iter();
                let policies = policies.map(|(id, policy)| (*id, policy.clone()));
                (
                    clients.map(|client| Client::clone(client)).collect(),
                    stored.paused,
                    policies
                        .filter(|(_, policy)| **policy != SourcePolicy::at_first())
                        .collect(),
                )
            });
            assert_eq!(stored, Some(now), "what the human decided is not saved");
        }
        if let [Effect::SaveAgents(now)] = &saved[..] {
            assert!(
                self.on_disk != Some(&**now),
                "nothing has changed, and it is saved"
            );
        }
        // What is in it is compared with the next start.
        work.extend(saved);
        let now = stored(self.after);
        if now != stored(self.before) {
            work.push(Effect::SaveWorkspace(now.into()));
        }
        assert_eq!(self.applied.effects, work);
    }

    /// What was typed for the one may be used for the other.
    fn is_same_login(&self, then: &Source, now: &Source) -> bool {
        let google_says_so = matches!(self.envelope.command, Command::FollowInstances(_))
            && is_from_google(&then.config);
        login(then) == login(now) || google_says_so
    }

    /// A new order for the masked columns comes with the masks of now, and before the results are checked with them.
    fn search(&self) -> Option<Effect> {
        let id = match self.envelope.command {
            Command::SetAgentMode { source, .. }
            | Command::SetMasks { source, .. }
            | Command::FindMasked { source }
            | Command::ChangeSource { source, .. }
            | Command::SourceChanged {
                source,
                change: SourceChange::Removed(_),
            } => source,
            _ => return None,
        };
        let sent = self.search_in(id);
        let was_on = |workspace: &Workspace| workspace.agent_mode(id) > AgentMode::Off;
        let other_masks = self.before.policy(id).masks != self.after.policy(id).masks;
        let is_due = match self.envelope.command {
            Command::FindMasked { .. } => {
                self.envelope.actor == Actor::Human || was_on(self.before)
            }
            Command::SetMasks { .. } => other_masks,
            _ => !was_on(self.before) && was_on(self.after),
        };
        assert_eq!(sent.is_some(), is_due);
        sent
    }

    fn search_in(&self, id: SourceId) -> Option<Effect> {
        let mut searches = self.applied.effects.iter().filter(|effect| match effect {
            Effect::FindMasked { source, .. } => source.id == id,
            _ => false,
        });
        let sent = searches.next().cloned();
        assert_eq!(searches.next(), None);
        if let Some(Effect::FindMasked { source, order }) = &sent {
            assert_eq!(Some(source), self.after.source(id));
            assert_eq!(order.masks, self.after.policy(id).masks);
            assert!(self.after.masked_columns(id).unwrap().is_being_read());
        }
        sent
    }

    fn work_before_runs(&self) -> Vec<Effect> {
        let (before, after) = (self.before, self.after);
        let save = |id| Effect::SaveSource(after.source(id).unwrap().clone());
        let differs = |id| before.source(id) != after.source(id);
        let asked = |id| before.password_question(id).is_some();
        let keep = |source, password: &Secret, may_be_stored| {
            let password = password.clone();
            let mut work = vec![Effect::SavePassword {
                source,
                password,
                may_be_stored,
            }];
            if after.password_question(source).is_some() {
                let answer = PasswordAnswer::AskKeychainAgain;
                work.push(Effect::AnswerPassword { source, answer });
            }
            work
        };
        let forget = |old: &Source, when| {
            let stored = [PasswordState::InKeychain, PasswordState::Saving];
            Effect::ForgetPassword {
                source: old.id,
                may_be_stored: stored.contains(&old.password) || before.has_left_password(old.id),
                when,
            }
        };
        let mut work = Vec::new();
        match &self.envelope.command {
            Command::AddSource { password, .. } => {
                let id = SourceId::from(self.envelope.id);
                work.push(save(id));
                let password = password.iter();
                let password = password.filter(|_| login(after.source(id).unwrap()).is_some());
                work.extend(password.flat_map(|password| keep(id, password, false)));
            }
            Command::ChangeSource {
                source, password, ..
            } => {
                let again = differs(*source) || !before.is_saved(*source);
                work.extend(again.then(|| save(*source)));
                work.extend(self.ended_question(*source));
                let old = before.source(*source).unwrap();
                let new = after.source(*source).unwrap();
                let is_over = !self.is_same_login(old, new);
                let forgets =
                    login(old).is_some() && (*password == PasswordChange::Forget || is_over);
                if forgets {
                    let when = match password {
                        PasswordChange::Forget => Forget::Now,
                        PasswordChange::Keep | PasswordChange::New(_) => Forget::OnceSaved,
                    };
                    work.push(forget(old, when));
                }
                if let PasswordChange::New(password) = password {
                    let is_there = before.has_left_password(*source)
                        || old.password == PasswordState::InKeychain;
                    work.extend(keep(*source, password, is_there && !forgets));
                }
            }
            Command::FollowInstances(all) => {
                let is_meant = |id| all.iter().any(|to| to.source == id);
                let changed = after.sources().filter(|one| is_meant(one.id));
                let changed = changed.filter(|one| differs(one.id) || !before.is_saved(one.id));
                let changed: Vec<_> = changed.map(|one| Source::clone(one)).collect();
                if !changed.is_empty() {
                    work.push(Effect::SaveSources(changed.into()));
                }
                let mut told = BTreeSet::new();
                let each = all.iter().filter(|to| told.insert(to.source));
                for id in each.map(|to| to.source) {
                    work.extend(self.ended_question(id));
                    let old = before.source(id).unwrap();
                    if !self.is_same_login(old, after.source(id).unwrap()) {
                        work.push(forget(old, Forget::OnceSaved));
                    }
                    // Nobody has looked there.
                    let was_on = |workspace: &Workspace| workspace.agent_mode(id) > AgentMode::Off;
                    let search = self.search_in(id);
                    assert_eq!(search.is_some(), was_on(after) && differs(id));
                    work.extend(search);
                }
            }
            Command::SetPassword { source, password } => {
                let old = before.source(*source).unwrap();
                let is_there =
                    before.has_left_password(*source) || old.password == PasswordState::InKeychain;
                work.extend(keep(*source, password, is_there));
            }
            Command::StorePassword { source } if differs(*source) => {
                work.push(Effect::StorePassword { source: *source });
            }
            Command::AnswerPassword { source, answer } => {
                assert!(asked(*source));
                work.push(Effect::AnswerPassword {
                    source: *source,
                    answer: answer.clone(),
                });
            }
            Command::SetGroup { .. } | Command::RenameGroup { .. } => {
                let readable = after.sources().filter(|source| differs(source.id));
                let was = before.unreadable_sources();
                let unreadable = after.unreadable_sources().iter();
                let changed = StoredSources {
                    readable: readable.map(|source| Source::clone(source)).collect(),
                    unreadable: unreadable
                        .filter(|one| !was.contains(one))
                        .cloned()
                        .collect(),
                };
                if changed != StoredSources::default() {
                    work.push(Effect::SaveSources(changed));
                }
            }
            Command::SaveSourcesAgain { sources } => {
                let goes = |id| after.removal(id) == Some(Removal::UnderWay);
                let is_wanted = |id: SourceId| sources.contains(&id) && !goes(id);
                let readable = after.sources().filter(|one| is_wanted(one.id));
                work.extend(readable.cloned().map(Effect::SaveSource));
                let unreadable = after.unreadable_sources().iter();
                let unreadable = unreadable.filter(|one| is_wanted(one.id)).cloned();
                let unreadable: Vec<_> = unreadable.collect();
                work.extend((!unreadable.is_empty()).then_some(Effect::SaveSources(
                    StoredSources {
                        readable: vec![],
                        unreadable,
                    },
                )));
            }
            Command::RemoveSource { source, .. } => work.extend(self.ended_question(*source)),
            Command::SourceChanged { source, change } => {
                let save_now = match change {
                    SourceChange::Password(_) => {
                        differs(*source) && before.removal(*source) != Some(Removal::UnderWay)
                    }
                    // It stays, and what changed meanwhile was kept back.
                    SourceChange::Removed(Err(_)) => after.source(*source).is_some(),
                    _ => false,
                };
                work.extend(save_now.then(|| save(*source)));
            }
            _ => {}
        }
        work
    }

    fn ended_question(&self, source: SourceId) -> Option<Effect> {
        let ended = self.before.password_question(source).is_some()
            && self.after.password_question(source).is_none();
        let answer = PasswordAnswer::DoNotConnect;
        ended.then_some(Effect::AnswerPassword { source, answer })
    }

    fn work_for_a_run(&self, old: &Run, new: &Run) -> Vec<Effect> {
        let run = new.id;
        let mut work = Vec::new();
        let reported = self.envelope.actor == Actor::System;
        match (&old.state, &new.state) {
            _ if reported => {}
            (RunState::Paused { .. }, RunState::Streaming) => {
                work.push(Effect::ContinueRun { run });
            }
            (RunState::Paused { .. }, RunState::Finished(end)) => {
                assert_eq!(*end, RunEnd::Succeeded(Extent::Limit));
                work.push(Effect::EndPause { run });
            }
            (old, RunState::Cancelling(reason)) if *old != new.state => {
                let reason = *reason;
                work.push(Effect::CancelRun { run, reason });
            }
            (old, new) => assert_eq!(old, new, "the runtime was not told"),
        }
        if let (now, ResultCheck::UnderWay(_)) = (&old.check, &new.check)
            && *now != new.check
        {
            let source = self.after.source(new.source).unwrap().clone();
            let run = self.after.run(run).unwrap().clone();
            work.push(Effect::CheckResult { run, source });
        }
        let known = matches!(self.envelope.command, Command::ResultEvicted { .. });
        if new.evicted && !old.evicted && !known {
            work.push(Effect::DropResult { run });
        }
        work
    }

    fn work_behind_runs(&self) -> Vec<Effect> {
        let before = self.before;
        match self.envelope.command {
            Command::CloseTab { tab } | Command::EndSession { tab } => {
                vec![Effect::EndSession { tab }]
            }
            Command::SetTabSource { tab, source } if before.tab(tab).unwrap().source != source => {
                vec![Effect::EndSession { tab }]
            }
            Command::RemoveSource {
                source,
                leave_password,
            } if before.removal(source) != Some(Removal::UnderWay) => {
                let on_it = before.tabs().iter().filter(|tab| tab.source == source);
                let sessions = on_it.map(|tab| Effect::EndSession { tab: tab.id });
                let it = before.source(source);
                let has_login = it.is_none_or(|it| login(it).is_some());
                let remove = Effect::RemoveSource {
                    source,
                    leave_password: leave_password || !has_login,
                };
                sessions.chain([remove]).collect()
            }
            _ => vec![],
        }
    }

    /// With the first command that works after the start.
    fn spellings(&self) -> Option<Effect> {
        let is_meant = |id: SourceId| {
            self.respelled.contains(&id) && self.after.removal(id) != Some(Removal::UnderWay)
        };
        let readable = self.after.sources().filter(|one| is_meant(one.id));
        let unreadable = self.after.unreadable_sources().iter();
        let changed = StoredSources {
            readable: readable.map(|source| Source::clone(source)).collect(),
            unreadable: unreadable.filter(|one| is_meant(one.id)).cloned().collect(),
        };
        (changed != StoredSources::default()).then_some(Effect::SaveSources(changed))
    }

    fn a_group_changes_only_by_its_commands(&self) {
        let may = matches!(
            self.envelope.command,
            Command::SetGroup { .. } | Command::RenameGroup { .. }
        );
        let now = groups(self.after);
        for (id, group) in groups(self.before) {
            let same = now.get(&id).is_none_or(|now| *now == group);
            assert!(may || same, "{id} is in another group now");
        }
    }

    /// Nobody gets rows that were checked with other masks than those of now, or while the source was off.
    fn a_check_starts_over_or_ends(&self) {
        let (before, after) = (self.before, self.after);
        for &id in self.runs {
            let now = after.run(id).unwrap();
            let is_on = after.agent_mode(now.source) > AgentMode::Off;
            let is_gone = after.source(now.source).is_none();
            let is_closed = now.check == ResultCheck::NotWanted;
            assert!(is_on || is_gone || is_closed, "{id} is still checked");
            let Some(then) = before.run(id) else { continue };
            if then.check == ResultCheck::NotWanted {
                assert!(is_closed, "{id} was loaded before");
            }
            let by_hand = matches!(self.envelope.command, Command::SetMasks { source, .. }
                if source == now.source
                    && before.policy(source).masks != after.policy(source).masks);
            if by_hand && !now.evicted {
                let is_right = matches!(now.check, ResultCheck::UnderWay(_)) || is_closed;
                assert!(is_right, "{id} has the old masks");
            }
            if let ResultCheck::Done(_) = now.check
                && then.check != now.check
            {
                let ResultCheck::UnderWay(wanted) = &then.check else {
                    panic!("nobody has asked")
                };
                let Command::ResultChecked { order, .. } = self.envelope.command else {
                    panic!("nobody has answered")
                };
                assert_eq!(order, wanted.number);
            }
        }
    }

    /// The answer to a question would go to the old one, and the password that is there to the new one.
    fn nothing_survives_another_host(&self) {
        for now in self.after.sources() {
            let Some(then) = self.before.source(now.id) else {
                continue;
            };
            if then.config != now.config {
                assert_eq!(self.after.password_question(now.id), None);
            }
            if !self.is_same_login(then, now) {
                let typed = now.password == PasswordState::Saving;
                assert!(typed || now.password == PasswordState::NotGiven);
            }
            assert_eq!(
                login(now).is_none(),
                now.password == PasswordState::NotNeeded
            );
        }
    }
}

/// What a password is for. `None` if nobody has to log in.
pub fn login(source: &Source) -> Option<(&str, u16, &str)> {
    match &source.config {
        SourceConfig::Postgres(config) => Some((&config.host, config.port, &config.role)),
        SourceConfig::BigQuery(_) => None,
    }
}

fn clients(workspace: &Workspace) -> Vec<Client> {
    let clients = workspace.clients();
    clients.map(|client| Client::clone(client)).collect()
}

/// What the disk does not have.
type Missing = (Vec<ComesBack>, Vec<Forgotten>);

/// Everything about agents that is not about a source.
fn agents(workspace: &Workspace) -> (Vec<Client>, AgentsState, bool, Missing) {
    let paused = workspace.are_agents_paused();
    let state = workspace.agents_state();
    let comes_back = workspace.comes_back().to_vec();
    let forgotten = workspace.is_forgotten().to_vec();
    (clients(workspace), state, paused, (comes_back, forgotten))
}

/// What the human has decided about agents and a source, and what they get of it.
type ForAgents = (
    AgentMode,
    std::sync::Arc<SourcePolicy>,
    Option<MaskedColumns>,
);

/// Everything about a source that the interface shows.
type Shown = (
    Option<Source>,
    Option<UnreadableSource>,
    bool,
    Option<PasswordQuestion>,
    Option<Removal>,
    bool,
    ForAgents,
);

fn sources(workspace: &Workspace) -> BTreeMap<SourceId, Shown> {
    let about = |id, readable, unreadable| {
        let question = workspace.password_question(id).cloned();
        let (saved, removal) = (workspace.is_saved(id), workspace.removal(id));
        let left = workspace.has_left_password(id);
        let masked = workspace.masked_columns(id).cloned();
        let agents = (workspace.agent_mode(id), workspace.policy(id), masked);
        let shown = (readable, unreadable, saved, question, removal, left, agents);
        (id, shown)
    };
    let readable = workspace.sources();
    let readable = readable.map(|one| about(one.id, Some(Source::clone(one)), None));
    let unreadable = workspace.unreadable_sources().iter();
    let unreadable = unreadable.map(|one| about(one.id, None, Some(one.clone())));
    readable.chain(unreadable).collect()
}

pub fn groups(workspace: &Workspace) -> BTreeMap<SourceId, Option<GroupName>> {
    let readable = workspace.sources().map(|one| (one.id, one.group.clone()));
    let unreadable = workspace.unreadable_sources().iter();
    let unreadable = unreadable.map(|one| (one.id, one.group.clone()));
    readable.chain(unreadable).collect()
}

/// Left side first, as one sees it.
fn order(workspace: &Workspace, without: Option<TabId>) -> Vec<TabId> {
    let on = |side| workspace.tabs().iter().filter(move |tab| tab.side == side);
    let both = on(Side::Left).chain(on(Side::Right)).map(|tab| tab.id);
    both.filter(|id| Some(*id) != without).collect()
}

pub fn is_over(run: &Run) -> bool {
    matches!(run.state, RunState::Finished(_))
}

/// A run passes these from left to right. Only "Load more" goes back, from a pause to streaming.
const STAGES: [&str; 6] = [
    "Queued",
    "Running",
    "Streaming",
    "Paused",
    "Cancelling",
    "Finished",
];

pub fn stage(state: &RunState) -> &'static str {
    match state {
        RunState::Queued => "Queued",
        RunState::Running => "Running",
        RunState::Streaming => "Streaming",
        RunState::Paused { .. } => "Paused",
        RunState::Cancelling(_) => "Cancelling",
        RunState::Finished(_) => "Finished",
    }
}

fn place(run: &Run) -> usize {
    let stage = stage(&run.state);
    STAGES.iter().position(|one| *one == stage).unwrap()
}
