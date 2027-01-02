//! Commands in any order, from anyone, sensible or not, and the app ends and starts again in between. After each one,
//! everything that must always hold is checked.

mod agents;
mod always;
mod disk;
mod keychain;
mod steps;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use tandem_core::*;

use self::agents::{Agents, is_from_google};
use self::always::{Done, groups, is_over, stage};
use self::disk::{Disk, Meant, Part, Slow};
use self::keychain::{Keychain, login_of};
use self::steps::{Kind, Pick, Step, What, steps};
use crate::desk::{
    CLIENT, FIRST_ID, add_source, agents as stored_agents, edit, edit_tab, run_tab, set_mode,
    source, tally,
};
use crate::senders::{self, Who, sender};
use crate::{big_query, instances};

struct World {
    workspace: Workspace,
    /// As if everything were done at once, and as it is when it takes its time.
    disk: Disk,
    slow: Slow,
    /// New ones that nobody has reported as saved.
    not_stored: BTreeSet<SourceId>,
    /// Of every source that there ever was.
    keychain: BTreeMap<SourceId, Keychain>,
    /// What the file says of these is from before the last end of the app, and the keychain knows better.
    older: BTreeSet<SourceId>,
    /// Those whose group the disk still spells in another way than the start did.
    respelled: BTreeSet<SourceId>,
    now: i64,
    next: u64,
    /// Ids that created something which is still there, and those of agents that were revoked.
    used: BTreeSet<u64>,
    /// Every tab that there ever was, open or closed. A text that is not here any more is lost. There are never more
    /// than a hundred closed ones in these tests.
    texts: BTreeMap<TabId, String>,
    /// Those of this session.
    runs: BTreeSet<RunId>,
    newest: BTreeMap<TabId, RunId>,
    /// Where the connections of a tab lead that are reported for it.
    leads_to: BTreeMap<TabId, Arc<Source>>,
    /// How often the runtime has still to say that it has forgotten a password.
    forgetting: BTreeMap<SourceId, u32>,
    /// Tabs that nobody has edited since the start.
    as_stored: BTreeSet<TabId>,
    /// Which agent has opened which tab.
    opened: BTreeMap<TabId, ClientId>,
    agents: Agents,
    /// What happened at least once, to prove that the steps get everywhere.
    seen: BTreeSet<String>,
}

impl World {
    fn new() -> Self {
        let unreadable = UnreadableSource {
            id: SourceId::new(2),
            name: "reports-archive".into(),
            environment: None,
            group: GroupName::new("prod").ok(),
            why: Unreadable::Config,
        };
        // Spelled in another way, so every play has to put that right.
        let first = Source {
            group: GroupName::new("Prod").ok(),
            password: PasswordState::InKeychain,
            ..source(1)
        };
        let keychain = [(first.id, Keychain::holding(&first))].into();
        let stored = Stored {
            sources: StoredSources {
                readable: vec![first],
                unreadable: vec![unreadable],
            },
            agents: Ok(stored_agents(AgentMode::Draft)),
            ..Stored::default()
        };
        let agents = Agents::with_a_draft(SourceId::new(1));
        let workspace = Workspace::new(stored.clone());
        let meant = Meant {
            said: agents.said_now(&workspace),
            texts: BTreeMap::new(),
        };
        let disk = Disk::new(stored, meant);
        Self {
            workspace,
            slow: Slow::new(disk.clone()),
            disk,
            not_stored: BTreeSet::new(),
            keychain,
            older: BTreeSet::new(),
            respelled: [SourceId::new(2)].into(),
            now: 0,
            next: FIRST_ID,
            used: [1, 2, CLIENT.number()].into(),
            texts: BTreeMap::new(),
            runs: BTreeSet::new(),
            newest: BTreeMap::new(),
            leads_to: BTreeMap::new(),
            forgetting: BTreeMap::new(),
            as_stored: BTreeSet::new(),
            opened: BTreeMap::new(),
            agents,
            seen: BTreeSet::new(),
        }
    }

    // ------------------------------------------------------------ from a step to a command

    fn source(&self, pick: &Pick) -> SourceId {
        let known: Vec<_> = groups(&self.workspace).into_keys().collect();
        one_of(pick, &known, &known).unwrap_or(SourceId::new(9_999))
    }

    /// One of those with something to do or to say, if there are any.
    fn busy(&self, pick: &Pick, is_busy: impl Fn(&Keychain) -> bool) -> SourceId {
        let known: Vec<_> = groups(&self.workspace).into_keys().collect();
        let busy = known.iter().copied();
        let busy = busy.filter(|source| self.keychain.get(source).is_some_and(&is_busy));
        let busy: Vec<_> = busy.collect();
        one_of(pick, &busy, &known).unwrap_or(SourceId::new(9_999))
    }

    fn tab(&self, pick: &Pick) -> TabId {
        let open: Vec<_> = self.workspace.tabs().iter().map(|tab| tab.id).collect();
        let all: Vec<_> = self.texts.keys().copied().collect();
        one_of(pick, &open, &all).unwrap_or(TabId::new(9_999))
    }

    fn closed_tab(&self, pick: &Pick) -> TabId {
        let closed = self.workspace.closed_tabs().iter();
        let closed: Vec<_> = closed.map(|closed| closed.tab.id).collect();
        let all: Vec<_> = self.texts.keys().copied().collect();
        one_of(pick, &closed, &all).unwrap_or(TabId::new(9_999))
    }

    fn client(&self, pick: &Pick) -> ClientId {
        let clients: Vec<_> = self.workspace.clients().map(|client| client.id).collect();
        one_of(pick, &clients, &clients).unwrap_or(ClientId::new(9_999))
    }

    fn run(&self, pick: &Pick) -> RunId {
        let newest: Vec<_> = self.newest.values().copied().collect();
        let all: Vec<_> = self.runs.iter().copied().collect();
        one_of(pick, &newest, &all).unwrap_or(RunId::new(9_999))
    }

    fn revision(&self, tab: TabId, old: bool) -> Revision {
        let now = self.workspace.tab(tab);
        let now = now.map_or(1, |tab| tab.revision.number());
        Revision::new(if old { now - 1 } else { now })
    }

    /// `None` if it is nothing that the workspace is told.
    fn command(&self, what: &What) -> Option<Command> {
        let change = |source: &Pick, change| Command::SourceChanged {
            source: self.source(source),
            change,
        };
        let title = |title: &Option<&str>| title.map(|title| title.to_owned().into());
        Some(match what {
            What::Restart { .. } | What::Keychain { .. } => return None,
            What::AddSource {
                kind,
                password,
                group,
            } => {
                let mut command = add_source(password.then_some("pass"));
                if let Command::AddSource {
                    group: into,
                    config,
                    ..
                } = &mut command
                {
                    *into = group.map(name);
                    match (kind, config) {
                        (Kind::Typed, _) => {}
                        (Kind::Found, SourceConfig::Postgres(config)) => {
                            config.instance = Some(instances::link().into());
                        }
                        (_, config) => *config = big_query::big_query(|_| {}),
                    }
                }
                command
            }
            What::ChangeSource {
                source,
                host,
                environment,
                password,
            } => {
                let source = self.source(source);
                let is = self.workspace.source(source).map(|source| &source.config);
                let config = match is {
                    Some(SourceConfig::BigQuery(_)) => {
                        big_query::big_query(|to| to.project = (*host).into())
                    }
                    // Whoever types says nothing of Google, and could not either.
                    Some(SourceConfig::Postgres(_)) | None => {
                        SourceConfig::Postgres(instances::postgres(host, None))
                    }
                };
                Command::ChangeSource {
                    source,
                    name: "test".into(),
                    environment: *environment,
                    config,
                    password: password.clone(),
                }
            }
            What::Follow { sources, host, way } => {
                let has_one = |source: &&Arc<Source>| match &source.config {
                    SourceConfig::Postgres(config) => config.instance.is_some(),
                    SourceConfig::BigQuery(_) => false,
                };
                let found = self.workspace.sources().filter(has_one);
                let found: Vec<_> = found.map(|source| source.id).collect();
                let known: Vec<_> = groups(&self.workspace).into_keys().collect();
                let to = |pick| InstanceAddress {
                    source: one_of(pick, &found, &known).unwrap_or(SourceId::new(9_999)),
                    host: (*host).into(),
                    port: 5432,
                    instance: InstanceLink {
                        way: *way,
                        ..instances::link()
                    },
                };
                Command::FollowInstances(sources.iter().map(to).collect())
            }
            What::SetPassword { source } => Command::SetPassword {
                source: self.source(source),
                password: Secret::new("pass"),
            },
            What::StorePassword { source } => Command::StorePassword {
                source: self.source(source),
            },
            What::Ask { source, run } => {
                let question = PasswordQuestion {
                    why: PasswordNeed::NotHandedOver,
                    run: run.as_ref().map(|run| self.run(run)),
                    answered: false,
                };
                change(source, SourceChange::Question(Some(question)))
            }
            What::NobodyAsks { source } => change(source, SourceChange::Question(None)),
            What::Answer { source, answer } => Command::AnswerPassword {
                source: self.source(source),
                answer: answer.clone(),
            },
            What::PasswordIs { source, now } => change(source, SourceChange::Password(*now)),
            What::Hear { source } => {
                let source = self.busy(source, |one| one.next_news().is_some());
                let news = self.keychain.get(&source).and_then(Keychain::next_news);
                Command::SourceChanged {
                    source,
                    // If there is none, one that says nothing new.
                    change: news.cloned().unwrap_or(SourceChange::Forgotten),
                }
            }
            What::LeftPassword { source } => change(source, SourceChange::PasswordLeftBehind),
            What::IsSaved => {
                let (source, saved) = self.slow.answers.front().copied()?;
                let change = SourceChange::Saved(saved);
                Command::SourceChanged { source, change }
            }
            What::SetGroup { sources, group } => Command::SetGroup {
                sources: sources.iter().map(|pick| self.source(pick)).collect(),
                group: group.map(name),
            },
            What::SaveAgain { sources } => Command::SaveSourcesAgain {
                sources: sources.iter().map(|pick| self.source(pick)).collect(),
            },
            What::RenameGroup { from, to } => Command::RenameGroup {
                from: name(from),
                to: name(to),
            },
            What::Remove {
                source,
                leave_password,
            } => Command::RemoveSource {
                source: self.source(source),
                leave_password: *leave_password,
            },
            What::CatalogChanged { source } => Command::CatalogChanged {
                source: self.source(source),
            },
            What::Storage(state) => Command::StorageChanged(*state),
            What::Open {
                source,
                title: called,
                text,
            } => Command::OpenTab {
                source: self.source(source),
                title: title(called),
                text: (*text).into(),
            },
            What::Rename { tab, title: called } => Command::RenameTab {
                tab: self.tab(tab),
                title: title(called),
            },
            What::Move { tab, side, index } => Command::MoveTab {
                tab: self.tab(tab),
                side: *side,
                index: *index,
            },
            What::Duplicate { tab } => Command::DuplicateTab { tab: self.tab(tab) },
            What::Close { tab } => Command::CloseTab { tab: self.tab(tab) },
            What::Reopen { tab } => Command::ReopenTab {
                tab: self.closed_tab(tab),
            },
            What::SetTabSource { tab, source } => Command::SetTabSource {
                tab: self.tab(tab),
                source: self.source(source),
            },
            What::EndSession { tab } => Command::EndSession { tab: self.tab(tab) },
            What::Session { tab, open } => Command::SessionChanged {
                tab: self.tab(tab),
                open: *open,
            },
            What::Layout {
                left,
                right,
                focused,
                folded,
            } => {
                let now = self.workspace.layout().clone();
                let put = |pick: &Option<Pick>| pick.as_ref().map(|pick| self.tab(pick));
                Command::SetLayout(Layout {
                    left: put(left).or(now.left),
                    right: put(right).or(now.right),
                    focused: *focused,
                    folded: folded.iter().map(|group| name(group)).collect(),
                    ..now
                })
            }
            What::Edit { tab, old, edits } => {
                let tab = self.tab(tab);
                let length = self.workspace.tab(tab).map_or(0, |tab| tab.text.len());
                let edits = edits
                    .iter()
                    .map(|(a, b, text)| edit(a.index(length + 1), b.index(length + 1), text))
                    .collect();
                edit_tab(tab, self.revision(tab, *old), edits)
            }
            What::Run { tab, old, target } => {
                let tab = self.tab(tab);
                run_tab(tab, self.revision(tab, *old), *target)
            }
            What::Cancel { run } => Command::CancelRun { run: self.run(run) },
            What::LoadMore { run } => Command::LoadMore { run: self.run(run) },
            What::Report { run, progress } => Command::RunProgress {
                run: self.run(run),
                progress: *progress,
            },
            What::Finish { run, end, rows } => Command::RunFinished {
                run: self.run(run),
                end: end.clone(),
                tally: tally(*rows),
            },
            What::Evict { run } => Command::ResultEvicted { run: self.run(run) },
            What::AddClient { token } => Command::AddClient {
                name: "an agent".into(),
                token: TokenHash::new([*token; 32]),
            },
            What::ChangeClient { client, token } => Command::ChangeClient {
                client: self.client(client),
                name: "another".into(),
                token: token.map(|token| TokenHash::new([token; 32])),
            },
            What::Revoke { client } => Command::ClientRevoked {
                client: self.client(client),
            },
            What::Seen { client, old } => {
                let at = Timestamp::from_micros(self.now * 1_000);
                let Some(client) = client else {
                    return Some(Command::ClientSeen(Caller::Strangers { times: 2, at }));
                };
                let id = self.client(client);
                let token = self.workspace.client(id).filter(|_| !old);
                let token = token.map_or(TokenHash::new([99; 32]), |client| client.token);
                Command::ClientSeen(Caller::Client { id, token, at })
            }
            What::AgentsSaved => Command::AgentsSaved(self.slow.saved.clone()),
            What::AgentsNotSaved => {
                let (tried, there) = self.slow.refused.clone().unwrap_or_default();
                Command::AgentsNotSaved { tried, there }
            }
            What::StartOver => Command::StartAgentsOver,
            What::Pause(pause) => Command::PauseAgents { pause: *pause },
            What::AgentStorage(state) => Command::AgentStorageChanged(*state),
            What::Mode {
                source,
                mode,
                asked,
            } => set_mode(self.source(source).number(), *mode, *asked),
            What::Share {
                source,
                shares_work,
            } => Command::SetSharing {
                source: self.source(source),
                shares_work: *shares_work,
            },
            What::Mask {
                source,
                columns,
                seen,
            } => Command::SetMasks {
                source: self.source(source),
                columns: columns.clone(),
                seen: seen.clone(),
            },
            What::FindMasked { source, .. } => Command::FindMasked {
                source: self.source(source),
            },
            What::Found {
                source,
                late,
                there,
            } => {
                let source = self.source(source);
                let order = self.agents.searches.get(&source);
                let order = order.copied().unwrap_or(0) - u64::from(*late && order.is_some());
                let found = there.as_ref().ok_or(RunError::ConnectionLost);
                let found = found.map(|there| {
                    let masks = self.workspace.policy(source).masks.clone();
                    let number = order;
                    let list = self.found(source, there);
                    FoundColumns::new(&CheckOrder { number, masks }, list)
                });
                let change = SourceChange::MaskedColumns { order, found };
                Command::SourceChanged { source, change }
            }
            What::CheckAgain { run } => Command::CheckResult { run: self.run(run) },
            What::Checked { run, late, found } => {
                let run = self.run(run);
                let order = self.agents.checks.get(&run);
                let facts = StatementFacts::not_known(UnknownPart::Tree);
                Command::ResultChecked {
                    run,
                    order: order.copied().unwrap_or(0) - u64::from(*late && order.is_some()),
                    facts: found.then(|| facts.into()),
                }
            }
            What::Select {
                tab,
                old,
                range: (start, end),
            } => {
                let tab = self.tab(tab);
                let selection = Selection::Text {
                    revision: self.revision(tab, *old),
                    range: Some(TextRange::new(*start, *end)),
                };
                Command::SelectionChanged { tab, selection }
            }
            What::Look { tab, run, rows } => {
                let tab = self.tab(tab);
                let shown = self.workspace.tab(tab).and_then(|tab| tab.run);
                let run = match run {
                    Some(run) => self.run(run),
                    None => shown.unwrap_or(RunId::new(9_999)),
                };
                let cells = Cells::new(0..2, 0..1, 2);
                if *rows {
                    let visible = Some(VisibleRows { run, cells });
                    Command::ViewportChanged { tab, visible }
                } else {
                    let cells = Some(cells);
                    let selection = Selection::Cells { run, cells };
                    Command::SelectionChanged { tab, selection }
                }
            }
        })
    }

    // ------------------------------------------------------------ one step

    fn play(&mut self, step: &Step) {
        for (part, does) in &step.disk {
            self.slow.works(*part, *does);
        }
        let Some(command) = self.command(&step.what) else {
            return self.without_a_command(&step.what);
        };
        self.now += step.wait;
        self.next += 1;
        let used_ids: Vec<_> = self.used.iter().copied().collect();
        let used = step.used_id.as_ref().filter(|_| !used_ids.is_empty());
        let used = used.map(|index| *index.get(&used_ids));
        let id = CommandId::new(used.unwrap_or(self.next));
        let (called, who) = sender(&command);
        let by_itself = matches!(
            &step.what,
            What::FindMasked {
                by_itself: true,
                ..
            }
        );
        let usual = if who == Who::System || by_itself {
            Actor::System
        } else {
            Actor::Human
        };
        let actor = step.actor.clone().unwrap_or(usual);
        let may = who.includes(&actor);
        let at = Timestamp::from_micros(self.now * 1_000);
        let envelope = Envelope::new(id, actor, at, command);

        if matches!(step.what, What::IsSaved) {
            self.slow.answers.pop_front();
        }
        let before = self.workspace.clone();
        let not_stored = self.not_stored.clone();
        let result = self.workspace.apply(envelope.clone(), &self.gate());
        assert_eq!(may, result != Err(Rejection::NotAllowed));
        if let (What::Hear { .. }, Command::SourceChanged { source, .. }) =
            (&step.what, &envelope.command)
            && may
            && let Some(keychain) = self.keychain.get_mut(source)
        {
            keychain.told();
        }
        match &result {
            Ok(applied) => {
                self.seen.insert(format!("{called} works"));
                if matches!(envelope.actor, Actor::Agent { .. }) {
                    self.seen.insert("an agent works".into());
                }
                self.remember(&envelope, applied);
                self.remember_places(&envelope.command, &before);
                self.agents
                    .remember(&envelope, applied, &before, &self.workspace);
                let runs: Vec<_> = self.runs.iter().copied().collect();
                Done {
                    before: &before,
                    after: &self.workspace,
                    runs: &runs,
                    not_stored: (&not_stored, &self.not_stored),
                    on_disk: self.disk.agents(),
                    respelled: &self.respelled,
                    envelope: &envelope,
                    applied,
                }
                .check();
                let after = &self.workspace;
                let waits = |id: &SourceId| after.removal(*id) == Some(Removal::UnderWay);
                self.respelled.retain(waits);
                self.save(&envelope, applied);
            }
            Err(rejection) => {
                let reason = first_word(rejection);
                assert!(self.workspace == before, "{reason} changed something");
                self.seen.insert(reason);
            }
        }
        self.check_state();
        self.check_snapshot();
        // That takes its time, and no other command can change a mask.
        if let Command::SetMasks { source, .. }
        | Command::SourceChanged { source, .. }
        | Command::ChangeSource { source, .. } = envelope.command
        {
            self.check_masks(source);
        }
        self.check_disk();
        self.check_what_comes_back();
        self.check_passwords();
        self.note_transitions(&before);
    }

    fn save(&mut self, envelope: &Envelope, applied: &Applied) {
        let meant = Meant {
            said: self.agents.said_now(&self.workspace),
            texts: self.texts.clone(),
        };
        self.disk.take(envelope, applied, &meant);
        self.slow.take(envelope, applied, &meant);
        self.passwords_go_on(&envelope.command, applied);
    }

    fn without_a_command(&mut self, what: &What) {
        if let What::Keychain {
            source,
            agrees,
            disk_works,
        } = what
        {
            let source = self.busy(source, Keychain::has_work);
            let sources = self.slow.disk.stored().sources.readable;
            let on_disk = sources.iter().find(|one| one.id == source).map(login_of);
            let here = self.workspace.source(source).map(|one| login_of(one));
            if let Some(keychain) = self.keychain.get_mut(&source) {
                keychain.work(*agrees, *disk_works, on_disk == here);
            }
            self.check_passwords();
        }
        // Otherwise there is no answer that could be heard.
        if let What::Restart { clean, readable } = *what {
            self.restart(clean, readable);
        }
    }

    fn remember_places(&mut self, command: &Command, before: &Workspace) {
        let by_google = matches!(command, Command::FollowInstances(_));
        for now in self.workspace.sources() {
            let Some(then) = before.source(now.id) else {
                continue;
            };
            if let Some(from) = login_of(then)
                && login_of(now).as_ref() != Some(&from)
            {
                let keychain = self.keychain.entry(now.id).or_default();
                keychain.leads_elsewhere(from, by_google && is_from_google(&then.config));
            }
        }
    }

    /// The runtime carries out what it was told, and has said before what it has said.
    fn passwords_go_on(&mut self, command: &Command, applied: &Applied) {
        for effect in &applied.effects {
            if let Effect::SaveSources(sources) = effect {
                for source in &sources.readable {
                    let keychain = self.keychain.entry(source.id).or_default();
                    keychain.source_is(source);
                }
            }
            let source = match effect {
                Effect::SaveSource(source) => source.id,
                Effect::SavePassword { source, .. }
                | Effect::StorePassword { source }
                | Effect::ForgetPassword { source, .. }
                | Effect::RemoveSource { source, .. } => *source,
                _ => continue,
            };
            let keychain = self.keychain.entry(source).or_default();
            keychain.take(effect);
            if let Effect::SavePassword { .. } | Effect::StorePassword { .. } = effect {
                keychain.save(login_of(self.workspace.source(source).unwrap()).unwrap());
            }
        }
        let Command::SourceChanged { source, change } = command else {
            return;
        };
        let keychain = self.keychain.entry(*source).or_default();
        match change {
            // The server has taken what was typed.
            SourceChange::Password(PasswordState::Saving) => {
                keychain.save(login_of(self.workspace.source(*source).unwrap()).unwrap());
            }
            SourceChange::Password(PasswordState::OnlyThisSessionByChoice) => keychain.take_out(),
            // Nobody works for it any more. An entry that was left stays.
            SourceChange::Removed(Ok(())) => keychain.restart(),
            _ => {}
        }
    }

    fn remember(&mut self, envelope: &Envelope, applied: &Applied) {
        let id = envelope.id.number();
        let works = applied.effects.iter().map(first_word);
        self.seen
            .extend(works.map(|effect| format!("{effect} for the runtime")));
        let text = |tab| self.workspace.tab(tab).unwrap().text.to_string();
        match &envelope.command {
            Command::AddSource { .. } => drop(self.not_stored.insert(SourceId::new(id))),
            Command::OpenTab { text, .. } => {
                if let Actor::Agent { client, .. } = &envelope.actor {
                    self.opened.insert(TabId::new(id), *client);
                }
                self.texts.insert(TabId::new(id), text.to_string());
            }
            Command::DuplicateTab { tab } => {
                let copy = self.texts[tab].clone();
                self.texts.insert(TabId::new(id), copy);
            }
            Command::EditTab {
                tab, base_revision, ..
            } => {
                let revision = self.workspace.tab(*tab).unwrap().revision;
                if revision != *base_revision {
                    let first = self.as_stored.remove(tab);
                    assert_eq!(revision == base_revision.next(), !first);
                    assert!(revision > *base_revision);
                }
                self.texts.insert(*tab, text(*tab));
            }
            Command::RunTab { tab, .. } => {
                let run = RunId::new(id);
                self.runs.insert(run);
                self.newest.insert(*tab, run);
                let source = self.workspace.run(run).unwrap().source;
                let source = self.workspace.source(source).unwrap().clone();
                self.leads_to.insert(*tab, source);
            }
            Command::SourceChanged { source, change } => {
                let left = self.forgetting.entry(*source).or_default();
                match change {
                    SourceChange::Forgotten => *left -= 1,
                    SourceChange::Saved(true) | SourceChange::Removed(Ok(())) => {
                        self.not_stored.remove(source);
                    }
                    SourceChange::Password(_)
                    | SourceChange::Question(_)
                    | SourceChange::PasswordLeftBehind => {
                        assert_eq!(*left, 0, "that was about the password before");
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        for effect in &applied.effects {
            if let Effect::ForgetPassword { source, .. } = effect {
                *self.forgetting.entry(*source).or_default() += 1;
            }
        }
        let created = match applied.reply {
            Reply::SourceAdded(source) => source.number(),
            Reply::TabOpened { tab, .. } => tab.number(),
            Reply::RunStarted(run) => run.number(),
            Reply::ClientAdded(client) => client.number(),
            Reply::Done | Reply::Edited { .. } => id,
        };
        let creates = matches!(
            envelope.command,
            Command::AddSource { .. }
                | Command::AddClient { .. }
                | Command::OpenTab { .. }
                | Command::DuplicateTab { .. }
                | Command::RunTab { .. }
        );
        if creates {
            assert_eq!(created, id);
            assert!(self.used.insert(id), "{id} created two things");
        }
        if let [Event::SourceRemoved(source)] = applied.events[..] {
            self.used.remove(&source.number());
        }
    }

    // ------------------------------------------------------------ what holds at any moment

    fn check_state(&self) {
        self.check_texts();
        self.check_layout();
        self.check_groups();
        let workspace = &self.workspace;
        for tab in workspace.tabs() {
            let newest = self.newest.get(&tab.id).copied();
            assert!(tab.run.is_none() || tab.run == newest);
            if workspace.session(tab.id) == Some(SessionState::Current) {
                self.check_connection(tab);
            }
        }
        for closed in workspace.closed_tabs() {
            assert_eq!(closed.tab.run, None);
            assert_eq!(workspace.session(closed.tab.id), None);
        }
        for &id in &self.runs {
            let run = workspace.run(id).unwrap();
            let shown = workspace
                .tab(run.tab)
                .is_some_and(|tab| tab.run == Some(id));
            let ends = matches!(run.state, RunState::Cancelling(_));
            let before = workspace.rows_before(run.tab);
            let stays = before.is_some_and(|before| before.id == id);
            assert!(
                shown || stays || ends || run.evicted,
                "{id} keeps rows for nobody"
            );
            assert!(shown || ends || is_over(run), "{id} goes on for nobody");
            assert_eq!(run.finished_at.is_some(), is_over(run));
            let started = matches!(
                run.state,
                RunState::Running | RunState::Streaming | RunState::Paused { .. }
            );
            assert!(!started || run.started_at.is_some());
        }
        self.check_rows_before();
    }

    /// Rows of an earlier run are only there while the newest one has neither rows nor an answer of the server.
    fn check_rows_before(&self) {
        let workspace = &self.workspace;
        for &id in &self.runs {
            let tab = workspace.run(id).unwrap().tab;
            let Some(before) = workspace.rows_before(tab) else {
                continue;
            };
            assert!(is_over(before) && !before.evicted && before.tally.rows > 0);
            let newest = workspace.tab(tab).and_then(|tab| tab.run);
            let newest = workspace.run(newest.unwrap()).unwrap();
            assert!(newest.id != before.id && newest.source == before.source);
            let answered = matches!(
                newest.state,
                RunState::Finished(RunEnd::Succeeded(_) | RunEnd::Failed(RunError::Database(_)))
            );
            assert!(!answered && (newest.tally.rows == 0 || newest.evicted));
        }
    }

    /// Every text that was ever typed is in an open tab or in a closed one, and in one alone.
    fn check_texts(&self) {
        let closed = self.workspace.closed_tabs().iter().map(|one| &one.tab);
        let all: Vec<_> = self.workspace.tabs().iter().chain(closed).collect();
        assert_eq!(all.len(), self.texts.len());
        for tab in all {
            assert_eq!(tab.text.to_string(), self.texts[&tab.id], "{}", tab.id);
        }
    }

    fn check_layout(&self) {
        let layout = self.workspace.layout();
        for side in [Side::Left, Side::Right] {
            let tabs = self.workspace.tabs().iter();
            let mut tabs = tabs.filter(|tab| tab.side == side).map(|tab| tab.id);
            match layout.on_top(side) {
                Some(top) => assert!(tabs.any(|tab| tab == top), "{top} is not {side:?}"),
                None => assert_eq!(tabs.next(), None, "{side:?} shows nothing"),
            }
        }
        assert!(layout.right.is_none() || layout.left.is_some());
        assert!(layout.right.is_some() || layout.focused == Side::Left);
    }

    /// Nobody can undo the change of a group that is written in two ways.
    fn check_groups(&self) {
        let mut spelled: BTreeMap<String, GroupName> = BTreeMap::new();
        for group in groups(&self.workspace).into_values().flatten() {
            let first = spelled.entry(group.key()).or_insert(group.clone());
            assert_eq!(first.as_str(), group.as_str());
        }
    }

    /// The human believes that a run would go there.
    fn check_connection(&self, tab: &Tab) {
        // Without a run, there is nobody who could have opened one.
        let Some(there) = self.leads_to.get(&tab.id) else {
            return;
        };
        let Some(here) = self.workspace.source(tab.source) else {
            return;
        };
        assert!(
            there.id == here.id && there.config == here.config,
            "{} is connected with something else",
            tab.id
        );
    }

    // ------------------------------------------------------------ the next start

    /// At any moment, the next start would bring back all there is.
    fn check_disk(&self) {
        let now = &self.workspace;
        let loaded = Workspace::new(self.disk.stored());
        // Nobody saves one that is being removed, so the spelling of its group stays as it was there.
        let spelled = |id: SourceId, group: &Option<GroupName>| match group {
            Some(group) if self.respelled.contains(&id) => {
                Some(name(&group.as_str().to_lowercase()))
            }
            group => group.clone(),
        };
        let after_a_start = |source: &Source| {
            let gone = self.disk.is_going(source.id);
            let state = now.source(source.id).map(|source| source.password);
            let password = match source.password {
                PasswordState::NotNeeded => PasswordState::NotNeeded,
                // Nobody saves that any more, or the keychain has not answered yet.
                _ if gone || state == Some(PasswordState::Saving) => PasswordState::NotGiven,
                PasswordState::InKeychain => PasswordState::InKeychain,
                // Also one that was on its way there. What the keychain has can be for another server.
                _ => PasswordState::NotGiven,
            };
            Source {
                password,
                group: spelled(source.id, &source.group),
                ..source.clone()
            }
        };
        let sources = |workspace: &Workspace| -> Vec<_> {
            workspace.sources().map(|one| after_a_start(one)).collect()
        };
        assert_eq!(sources(now), sources(&loaded));
        let unreadable = |workspace: &Workspace| -> Vec<_> {
            let all = workspace.unreadable_sources().iter();
            let all = all.map(|one| UnreadableSource {
                group: spelled(one.id, &one.group),
                ..one.clone()
            });
            all.collect()
        };
        assert_eq!(unreadable(now), unreadable(&loaded));
        let tabs = now.tabs().iter().map(|tab| Tab {
            run: None,
            no_run: match tab.run {
                _ if tab.text.to_string().trim().is_empty() => NoRun::Never,
                Some(_) => NoRun::Restarted,
                None => tab.no_run,
            },
            ..Tab::clone(tab)
        });
        assert!(tabs.eq(loaded.tabs().iter().map(|tab| Tab::clone(tab))));
        assert_eq!(now.closed_tabs(), loaded.closed_tabs());
        assert_eq!(now.layout(), loaded.layout());
        assert_eq!(now.id(), loaded.id());
        assert!(now.clients().eq(loaded.clients()));
        assert_eq!(now.are_agents_paused(), loaded.are_agents_paused());
        for source in now.sources().map(|source| source.id) {
            if self.not_stored.contains(&source) {
                // The next start could have the policy of a source that it does not know.
                assert_eq!(*loaded.policy(source), SourcePolicy::at_first());
                continue;
            }
            assert_eq!(now.policy(source), loaded.policy(source));
            assert_eq!(now.agent_mode(source), loaded.agent_mode(source));
        }
    }

    /// Who reads that there is a password must not be asked for it: now, and if the app ended in this moment. This also
    /// keeps a password from everybody else, before the keychain has to. An older copy of the file says more than is
    /// true, and then only the keychain does it: see `restarts.rs` of `runtime`.
    fn check_passwords(&self) {
        let after_a_start = Workspace::new(self.disk.stored());
        for source in self.workspace.sources().chain(after_a_start.sources()) {
            if self.older.contains(&source.id) {
                continue;
            }
            if source.password == PasswordState::InKeychain
                && let Some(keychain) = self.keychain.get(&source.id)
            {
                let (id, login) = (source.id, login_of(source).unwrap());
                let other = keychain.has_one_for_another(&login);
                assert!(!other, "{id} has the one of somebody else");
            }
        }
    }

    /// The app ends. Whatever was not written down at that moment is lost, unless somebody waits for it.
    fn restart(&mut self, clean: bool, readable: bool) {
        self.seen.insert("Restart".into());
        while clean && !(self.slow.is_ready() && self.slow.answers.is_empty()) {
            for part in [Part::Sources, Part::Tabs, Part::Agents] {
                self.slow.works(part, true);
            }
            // Nobody waits for an answer about one that was removed meanwhile.
            if let Some((source, saved)) = self.slow.answers.pop_front()
                && groups(&self.workspace).contains_key(&source)
            {
                let change = SourceChange::Saved(saved);
                self.send(Command::SourceChanged { source, change });
            }
        }
        if clean && self.slow.has_saved_agents {
            self.send(Command::AgentsSaved(self.slow.saved.clone()));
            assert_eq!(self.workspace.comes_back(), []);
            assert_eq!(self.workspace.is_forgotten(), []);
        }
        let Meant { mut said, texts } = self.slow.disk.meant();
        let mut stored = self.slow.disk.stored();
        let sources = stored.sources.readable.iter();
        let older = sources.filter(|source| self.disk.source(source.id) != Some(*source));
        self.older.extend(older.map(|source| source.id));
        self.keychain.values_mut().for_each(Keychain::restart);
        if !readable {
            // And it stays like that until the human starts over.
            stored.agents = Err(StoreError::NotReadable);
            said.clear();
        }
        self.disk = Disk::new(
            stored.clone(),
            Meant {
                said: said.clone(),
                texts: texts.clone(),
            },
        );
        self.slow = Slow::new(self.disk.clone());
        let readable = stored.sources.readable.iter();
        let unreadable = stored.sources.unreadable.iter();
        let spelled = readable.map(|one| (one.id, one.group.clone()));
        let spelled = spelled.chain(unreadable.map(|one| (one.id, one.group.clone())));
        let spelled: Vec<_> = spelled.collect();
        self.workspace = Workspace::new(stored);
        let workspace = &self.workspace;
        let now = groups(workspace);
        let other = spelled.iter().filter(|(id, group)| now[id] != *group);
        self.respelled = other.map(|(id, _)| *id).collect();
        self.used = groups(workspace)
            .into_keys()
            .map(SourceId::number)
            .collect();
        self.used.extend(texts.keys().map(|tab| tab.number()));
        self.used
            .extend(workspace.clients().map(|client| client.id.number()));
        let tabs = workspace.tabs().iter();
        let tabs = tabs.chain(workspace.closed_tabs().iter().map(|closed| &closed.tab));
        let opened_by = tabs.filter_map(|tab| tab.opened_by);
        self.used.extend(opened_by.map(ClientId::number));
        self.runs.clear();
        self.newest.clear();
        self.leads_to.clear();
        self.forgetting.clear();
        self.not_stored.clear();
        self.agents.restarted(workspace, said);
        self.as_stored = texts.keys().copied().collect();
        self.texts = texts;
        self.check_state();
        self.check_snapshot();
        for source in groups(&self.workspace).into_keys() {
            self.check_masks(source);
        }
        self.check_disk();
        self.check_passwords();
    }

    /// What the human has closed has to be named for as long as the next start would open it again, and everything else
    /// that they have decided for as long as it would not know it.
    fn check_what_comes_back(&mut self) {
        let now = &self.workspace;
        let (comes_back, forgotten) = (now.comes_back(), now.is_forgotten());
        let kinds = comes_back.iter().map(first_word);
        self.seen
            .extend(kinds.map(|kind| format!("{kind} comes back")));
        let kinds = forgotten.iter().map(first_word);
        self.seen
            .extend(kinds.map(|kind| format!("{kind} is forgotten")));
        if self.disk.agents().is_none() {
            let all = (comes_back, forgotten);
            assert_eq!(all, (&[][..], &[][..]), "the human could decide nothing");
            return;
        }
        if self.slow.disk.agents().is_none() {
            assert!(comes_back.contains(&ComesBack::WhatWasThere));
            return;
        }
        let next = Workspace::new(self.slow.disk.stored());
        for then in next.clients() {
            let named = match now.client(then.id) {
                None => ComesBack::Client(then.name.clone()),
                Some(client) if client.token != then.token => {
                    ComesBack::OldToken(client.name.clone())
                }
                Some(_) => continue,
            };
            assert!(comes_back.contains(&named), "{named:?} in {comes_back:?}");
        }
        if now.are_agents_paused() && !next.are_agents_paused() && next.clients().next().is_some() {
            assert!(comes_back.contains(&ComesBack::AllOfThem));
        }
        for source in now.sources().map(|source| source.id) {
            if next.agent_mode(source) > now.agent_mode(source) {
                let named = ComesBack::Source(source);
                assert!(comes_back.contains(&named), "{named:?} in {comes_back:?}");
            }
        }
        self.check_what_is_forgotten(&next);
        if self.slow.is_known() {
            self.check_that_it_is_true(&next);
            self.seen.insert("exactly what is not saved".into());
        }
    }

    /// Nobody is asked about something that the next start would know, or would do by itself.
    fn check_that_it_is_true(&self, next: &Workspace) {
        let now = &self.workspace;
        let differs = |id: SourceId| {
            let (next, now) = (next.policy(id), now.policy(id));
            !knows_all(&next, &now) || !knows_all(&now, &next)
        };
        let names = |one: &Workspace, name| one.clients().any(|client| client.name == name);
        for one in now.comes_back() {
            let is_true = match one {
                ComesBack::WhatWasThere => false,
                ComesBack::Client(name) => names(next, name.clone()),
                ComesBack::OldToken(name) => now.clients().any(|now| {
                    let then = next.client(now.id);
                    now.name == *name && then.is_some_and(|then| then.token != now.token)
                }),
                ComesBack::AllOfThem => !next.are_agents_paused(),
                ComesBack::Source(id) => differs(*id),
            };
            assert!(is_true, "{one:?} does not come back");
        }
        for one in now.is_forgotten() {
            let is_true = match one {
                Forgotten::Client(name) | Forgotten::Name(name) => now.clients().any(|now| {
                    let then = next.client(now.id);
                    now.name == *name && then.is_none_or(|then| then.name != now.name)
                }),
                Forgotten::Resume => next.are_agents_paused(),
                Forgotten::Source(id) => differs(*id),
            };
            assert!(is_true, "{one:?} is not forgotten");
        }
    }

    fn check_what_is_forgotten(&self, next: &Workspace) {
        let now = &self.workspace;
        let forgotten = now.is_forgotten();
        for client in now.clients() {
            let named = match next.client(client.id) {
                None => Forgotten::Client(client.name.clone()),
                Some(then) if then.name != client.name => Forgotten::Name(client.name.clone()),
                Some(_) => continue,
            };
            assert!(forgotten.contains(&named), "{named:?} in {forgotten:?}");
        }
        if !now.are_agents_paused() && next.are_agents_paused() {
            assert!(forgotten.contains(&Forgotten::Resume));
        }
        for source in now.sources() {
            let id = source.id;
            // If the disk does not have the source of now, or nobody has heard that it does, that is what the human is
            // asked about.
            let about = |one: &Source| (one.environment, one.config.clone());
            let is_known = next.source(id).map(|one| about(one)) == Some(about(source))
                && !self.not_stored.contains(&id);
            if is_known && !knows_all(&next.policy(id), &now.policy(id)) {
                let is_named = forgotten.contains(&Forgotten::Source(id))
                    || now.comes_back().contains(&ComesBack::Source(id));
                assert!(is_named, "{id} in {forgotten:?}");
            }
        }
    }

    // ------------------------------------------------------------ at the end

    fn note_transitions(&mut self, before: &Workspace) {
        for &id in &self.runs {
            let Some(old) = before.run(id) else { continue };
            let new = self.workspace.run(id).unwrap();
            if old.state != new.state {
                let (old, new) = (stage(&old.state), stage(&new.state));
                self.seen.insert(format!("{old} to {new}"));
            }
        }
        let split = self.workspace.layout().right.is_some();
        self.seen.extend(split.then(|| "a split".into()));
        for tab in self.workspace.tabs() {
            let session = self.workspace.session(tab.id);
            self.seen.extend(session.map(|state| format!("{state:?}")));
            self.seen.insert(format!("no run: {:?}", tab.no_run));
        }
    }

    /// Nothing may leave a tab stuck: once the runtime has reported the end, the tab runs again, here or on another
    /// source.
    fn check_every_tab_can_run_again(&mut self) {
        for closed in self.workspace.closed_tabs().to_vec() {
            self.send(Command::ReopenTab { tab: closed.tab.id });
        }
        self.send(add_source(None));
        let source = SourceId::new(self.next);
        for tab in self.workspace.tabs().to_vec() {
            if let Some(run) = self.workspace.tab(tab.id).unwrap().run
                && !is_over(self.workspace.run(run).unwrap())
            {
                let end = RunEnd::Succeeded(Extent::All);
                let tally = Tally::default();
                self.send(Command::RunFinished { run, end, tally });
            }
            let here = self.workspace.source(tab.source).is_some();
            if !here || self.workspace.removal(tab.source) == Some(Removal::UnderWay) {
                let tab = tab.id;
                self.send(Command::SetTabSource { tab, source });
            }
            let revision = self.revision(tab.id, false);
            self.send(run_tab(tab.id, revision, RunTarget::All));
        }
    }

    fn send(&mut self, command: Command) {
        self.next += 1;
        let id = CommandId::new(self.next);
        let at = Timestamp::from_micros(self.now * 1_000);
        let actor = if sender(&command).1 == Who::System {
            Actor::System
        } else {
            Actor::Human
        };
        let envelope = Envelope::new(id, actor, at, command);
        let result = self.workspace.apply(envelope.clone(), &self.gate());
        let applied = result.expect("nobody would refuse that");
        if let Command::SourceChanged {
            source,
            change: SourceChange::Saved(true),
        } = envelope.command
        {
            self.not_stored.remove(&source);
        }
        self.save(&envelope, &applied);
    }
}

fn name(group: &str) -> GroupName {
    GroupName::new(group).unwrap()
}

fn one_of<T: Copy>(pick: &Pick, newest: &[T], all: &[T]) -> Option<T> {
    match pick {
        Pick::Newest(index) if !newest.is_empty() => Some(*index.get(newest)),
        Pick::Any(index) if !all.is_empty() => Some(*index.get(all)),
        _ => None,
    }
}

fn first_word(of: &impl std::fmt::Debug) -> String {
    let all = format!("{of:?}");
    all.split(['(', ' ']).next().unwrap().to_owned()
}

/// Whether the next start knows what the human has said. What Tandem has found out is not their word.
fn knows_all(next: &SourcePolicy, now: &SourcePolicy) -> bool {
    let of = |one: &SourcePolicy| (one.mode, one.for_production, one.shares_work);
    let mut theirs = now.masks.columns();
    of(next) == of(now)
        && theirs.all(|one| {
            matches!(one.rule, MaskRule::HadName { .. })
                || next.masks.rule(&one.column) == Some(&one.rule)
        })
}

fn play(steps: &[Step]) -> World {
    let mut world = World::new();
    for step in steps {
        world.play(step);
    }
    world.check_every_tab_can_run_again();
    world
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    #[test]
    fn whatever_is_sent_in_whatever_order_the_rules_hold(steps in steps()) {
        play(&steps);
    }
}

/// Found by the test above, about once in twelve runs.
#[test]
fn a_source_can_be_gone_before_its_last_answer_from_the_disk_is_heard() {
    let mut world = World::new();
    world.send(add_source(None));
    let source = SourceId::new(world.next);
    world.slow.works(Part::Sources, false);
    world.send(Command::RemoveSource {
        source,
        leave_password: false,
    });
    world.send(Command::SourceChanged {
        source,
        change: SourceChange::Removed(Ok(())),
    });
    assert!(!world.slow.answers.is_empty(), "this is about nothing");
    world.restart(true, true);
}

/// [`whatever_is_sent_in_whatever_order_the_rules_hold`] proves nothing about places that its steps never reach.
#[test]
fn the_steps_get_everywhere() {
    let mut runner = TestRunner::deterministic();
    let mut seen = BTreeSet::new();
    for _ in 0..500 {
        let steps = steps().new_tree(&mut runner).unwrap().current();
        seen.append(&mut play(&steps).seen);
    }
    let expected = [
        "NotAllowed",
        "UnknownSource",
        "UnknownTab",
        "UnknownRun",
        "UnknownGroup",
        "IdTaken",
        "OldRevision",
        "OutsideText",
        "AlreadyRunning",
        "TooLate",
        "UnknownClient",
        "AgentsNotKnown",
        "NotOffered",
        "NeedsNoPassword",
        "OtherInstance",
        "AsksFirst",
        "Refused",
        "Queued to Running",
        "Queued to Streaming",
        "Queued to Paused",
        "Running to Streaming",
        "Running to Paused",
        "Streaming to Paused",
        "Paused to Paused",
        "Paused to Streaming",
        "Queued to Cancelling",
        "Running to Cancelling",
        "Streaming to Cancelling",
        "Paused to Cancelling",
        "Queued to Finished",
        "Running to Finished",
        "Streaming to Finished",
        "Paused to Finished",
        "Cancelling to Finished",
        "SaveSource for the runtime",
        "SaveSources for the runtime",
        "SavePassword for the runtime",
        "StorePassword for the runtime",
        "AnswerPassword for the runtime",
        "ForgetPassword for the runtime",
        "RemoveSource for the runtime",
        "StartRun for the runtime",
        "ContinueRun for the runtime",
        "EndPause for the runtime",
        "CancelRun for the runtime",
        "DropResult for the runtime",
        "EndSession for the runtime",
        "SaveWorkspace for the runtime",
        "SaveAgents for the runtime",
        "FindMasked for the runtime",
        "CheckResult for the runtime",
        "agents get rows",
        "agents get no rows: LoadedBefore",
        "agents get no rows: BeingChecked",
        "agents get no rows: CheckFailed",
        "agents get no rows: RowsGone",
        "agents get no tab: ColumnsNotKnown",
        "an agent works",
        "a split",
        "Current",
        "Outdated",
        "no run: Never",
        "no run: Restarted",
        "no run: Reopened",
        "no run: OtherSource",
        "Restart",
        "an agent sees its own tab",
        "WhatWasThere comes back",
        "Client comes back",
        "OldToken comes back",
        "AllOfThem comes back",
        "Source comes back",
        "Client is forgotten",
        "Name is forgotten",
        "Resume is forgotten",
        "Source is forgotten",
        "exactly what is not saved",
    ];
    let works = senders::ALL
        .iter()
        .map(|command| format!("{command} works"));
    let expected = expected.map(String::from).into_iter().chain(works);
    let expected: BTreeSet<_> = expected.collect();
    let differs: Vec<_> = seen.symmetric_difference(&expected).collect();
    assert!(differs.is_empty(), "{differs:?}");
}
