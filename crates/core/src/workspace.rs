mod agents;
mod checks;
mod groups;
mod looks;
mod runs;
mod sources;
mod tabs;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use crate::naming::named_by;
use crate::senders::may_send;
use crate::{
    Actor, Applied, ClientId, ClosedTab, ComesBack, Command, CommandId, Effect, Envelope, Event,
    Forgotten, GivenFor, GroupName, Layout, Look, MaskedColumns, NoRun, PasswordQuestion,
    PasswordState, PolicyGate, Rejection, Removal, Reply, ResultCheck, Revision, Run, RunId,
    RunState, SessionState, SetAside, Source, SourceId, StorageState, StoreError, Stored,
    StoredAgents, StoredSources, StoredWorkspace, Strangers, Tab, TabId, Tally, Timestamp,
    UnreadableSource, WorkspaceId,
};

/// All state that matters, in one plain value on the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    id: WorkspaceId,
    sources: BTreeMap<SourceId, Arc<Source>>,
    unreadable: Vec<UnreadableSource>,
    /// Those whose group the disk still spells in another way, and nobody has been asked yet to save that.
    respelled: BTreeSet<SourceId>,
    /// Those that the disk refused. They end with this session, or go back to what was stored before.
    unsaved: BTreeSet<SourceId>,
    /// New ones that the disk has not taken yet, so nothing about them can be stored either.
    not_stored: BTreeSet<SourceId>,
    questions: BTreeMap<SourceId, PasswordQuestion>,
    removals: BTreeMap<SourceId, Removal>,
    /// How many times the runtime has still to say that it has forgotten a password. What it tells until then about a
    /// password or a question is about the old one.
    forgetting: BTreeMap<SourceId, usize>,
    /// The keychain still has a password of these that nobody uses any more.
    left_passwords: BTreeSet<SourceId>,
    /// Those of them whose password the keychain has refused to delete since somebody wants to remove the source.
    going_without: BTreeSet<SourceId>,
    /// In the order of the tab bar.
    tabs: Vec<Arc<Tab>>,
    /// The one that was closed last comes first.
    closed: Vec<ClosedTab>,
    layout: Layout,
    /// Of open tabs.
    sessions: BTreeMap<TabId, SessionState>,
    /// Tabs, open or closed, that have not run since they or their source went elsewhere. A connection that is reported
    /// for one of them was on its way before and leads to the old place.
    behind: BTreeSet<TabId>,
    /// Tabs, open or closed, whose text is still the one that was stored.
    as_stored: BTreeSet<TabId>,
    storage: StorageState,
    set_aside: Option<SetAside>,
    /// All of this session. One that its tab no longer names is over or about to be, and then its rows are gone, unless
    /// they are in `before`.
    runs: BTreeMap<RunId, Arc<Run>>,
    /// The run whose rows a tab still shows, because its newest one has brought nothing that could take their place.
    before: BTreeMap<TabId, RunId>,
    /// What the runtime was told to save last, or what it has read.
    saved: Arc<StoredWorkspace>,
    /// An error if it could not be read. Then it stays one until the next start, or what is stored would be overwritten.
    agents: Result<Arc<StoredAgents>, StoreError>,
    /// Everything of it that may be on the disk, the newest at the end: what was read or saved last, and all that somebody
    /// was told to save since and may still try. `None` is what could not be read.
    on_disk: Vec<Option<Arc<StoredAgents>>>,
    /// What the disk has of each source, as far as it matters to a policy.
    stored_as: BTreeMap<SourceId, GivenFor>,
    /// The same of what somebody was told to save since, in the order of the answers. Each can be there already.
    being_saved: BTreeMap<SourceId, VecDeque<GivenFor>>,
    /// What is open in one of those and closed now. Kept, because finding it takes long if thousands of columns are masked,
    /// and each key that is pressed meanwhile would wait for it.
    comes_back: Vec<ComesBack>,
    /// The same for what was opened or named.
    forgotten: Vec<Forgotten>,
    agent_storage: StorageState,
    /// No client any more, and still named by a tab or a call. Nobody else may get these ids.
    old_clients: BTreeSet<ClientId>,
    last_calls: BTreeMap<ClientId, Timestamp>,
    /// Those that have called with the token that they have now.
    connected: BTreeSet<ClientId>,
    strangers: Option<Strangers>,
    masked: BTreeMap<SourceId, MaskedColumns>,
    /// Of open tabs, and only about their text and their run of now.
    looks: BTreeMap<TabId, Arc<Look>>,
    /// The number of the last [`CheckOrder`](crate::CheckOrder).
    orders: u64,
}

impl Workspace {
    /// Starts with what was stored. A password that was held for a session ended with that. So did one that was still on
    /// its way to the keychain: what is there can be the one before it, for another server or role. So it is not read, and
    /// the human is asked once more.
    ///
    /// Nothing that a damaged file can say is refused: a layout that does not fit the tabs is made to fit.
    pub fn new(stored: impl Into<Stored>) -> Self {
        let Stored {
            mut sources,
            workspace:
                StoredWorkspace {
                    id,
                    mut tabs,
                    mut closed,
                    layout,
                },
            agents,
            last_calls,
            set_aside,
        } = stored.into();
        let respelled = groups::with_one_spelling(&mut sources);
        let StoredSources {
            readable,
            unreadable,
        } = sources;
        let sources = readable.into_iter().map(|mut source| {
            source.password = match (PasswordState::without(&source.config), source.password) {
                (PasswordState::NotGiven, PasswordState::InKeychain) => PasswordState::InKeychain,
                (without, _) => without,
            };
            (source.id, source.into())
        });
        closed.truncate(ClosedTab::MOST);
        let closed_ones = closed.iter_mut().map(|closed| &mut closed.tab);
        let all: Vec<_> = tabs.iter_mut().chain(closed_ones).collect();
        let as_stored = all.iter().map(|tab| tab.id).collect();
        all.into_iter().for_each(restored);
        let sources: BTreeMap<SourceId, Arc<Source>> = sources.collect();
        let stored_as = sources.iter().map(|(id, one)| (*id, GivenFor::of(one)));
        let stored_as = stored_as.collect();
        let agents = agents.map(Arc::new);
        let clients = agents.iter().flat_map(|agents| agents.clients.values());
        let connected = clients.filter(|client| {
            let last = last_calls.get(&client.id);
            last.is_some_and(|last| *last >= client.token_since)
        });
        let connected = connected.map(|client| client.id).collect();
        let on_disk = vec![agents.as_ref().ok().cloned()];
        let tabs_open_and_closed = tabs.iter().chain(closed.iter().map(|closed| &closed.tab));
        let old_clients = tabs_open_and_closed
            .filter_map(|tab| tab.opened_by)
            .chain(last_calls.keys().copied())
            .filter(|client| {
                let agents = agents.as_ref();
                !agents.is_ok_and(|agents| agents.clients.contains_key(client))
            })
            .collect();
        let mut workspace = Self {
            id,
            sources,
            unreadable,
            respelled,
            unsaved: BTreeSet::new(),
            not_stored: BTreeSet::new(),
            questions: BTreeMap::new(),
            removals: BTreeMap::new(),
            forgetting: BTreeMap::new(),
            left_passwords: BTreeSet::new(),
            going_without: BTreeSet::new(),
            tabs,
            closed,
            layout,
            sessions: BTreeMap::new(),
            behind: BTreeSet::new(),
            as_stored,
            storage: StorageState::default(),
            set_aside,
            runs: BTreeMap::new(),
            before: BTreeMap::new(),
            saved: Arc::default(),
            agents,
            on_disk,
            stored_as,
            being_saved: BTreeMap::new(),
            comes_back: Vec::new(),
            forgotten: Vec::new(),
            agent_storage: StorageState::default(),
            old_clients,
            last_calls,
            connected,
            strangers: None,
            masked: BTreeMap::new(),
            looks: BTreeMap::new(),
            orders: 0,
        };
        workspace.compare_policies();
        let layout = workspace.layout.clone();
        workspace.settle(&layout, &mut done(None, None));
        workspace.saved = workspace.to_save().into();
        workspace
    }

    /// The only way to change anything. A rejection changes nothing.
    ///
    /// `gate` judges statements. It is asked and not told: whatever it says, nothing that an agent may not do gets past
    /// the sender, the pause and the mode.
    pub fn apply(
        &mut self,
        envelope: Envelope,
        gate: &dyn PolicyGate,
    ) -> Result<Applied, Rejection> {
        let Envelope {
            id,
            actor,
            at,
            command,
        } = envelope;
        if !may_send(&actor, &command) {
            return Err(Rejection::NotAllowed);
        }
        self.admit(&actor)?;
        let for_all = (
            self.agents_state(),
            self.comes_back.clone(),
            self.forgotten.clone(),
        );
        let mut applied = self.carry_out(id, actor, at, command, gate)?;
        applied.effects.extend(self.spellings_to_save());
        self.let_go_of_old_looks();
        if self.are_sources_saved(&applied.effects) {
            self.compare_with_disk();
        }
        if let Some(agents) = self.agents_to_save()
            && self.on_disk.last().and_then(Option::as_ref) != Some(&agents)
        {
            self.on_disk.push(Some(agents.clone()));
            self.compare_with_disk();
            applied.effects.push(Effect::SaveAgents(agents));
        }
        if self.agents_state() != for_all.0
            || self.comes_back != for_all.1
            || self.forgotten != for_all.2
        {
            note(&mut applied, Event::AgentsChanged);
        }
        if !self.is_as_saved() {
            self.saved = self.to_save().into();
            let save = Effect::SaveWorkspace(self.saved.clone());
            applied.effects.push(save);
        }
        Ok(applied)
    }

    /// Each of these checks everything first and changes something only afterwards.
    fn carry_out(
        &mut self,
        id: CommandId,
        actor: Actor,
        at: Timestamp,
        command: Command,
        gate: &dyn PolicyGate,
    ) -> Result<Applied, Rejection> {
        match command {
            Command::AddSource {
                name,
                environment,
                config,
                password,
                group,
            } => {
                let without = PasswordState::without(&config);
                // Nobody would ever use it, so nobody keeps it.
                let password = password.filter(|_| without != PasswordState::NotNeeded);
                let source = Source {
                    id: self.unused(id)?.into(),
                    name,
                    environment,
                    config,
                    password: match password {
                        Some(_) => PasswordState::Saving,
                        None => without,
                    },
                    group: group.map(|group| self.as_spelled(group, &[])),
                };
                Ok(self.add_source(source, password))
            }
            Command::SetPassword { source, password } => self.set_password(source, password),
            Command::StorePassword { source } => self.store_password(source),
            Command::AnswerPassword { source, answer } => self.answer_password(source, answer),
            Command::ChangeSource {
                source,
                name,
                environment,
                config,
                password,
            } => self.change_source(source, name, environment, config, password),
            Command::FollowInstances(to) => self.follow_instances(&to),
            Command::SaveSourcesAgain { sources } => Ok(self.save_sources_again(&sources)),
            Command::SetGroup { sources, group } => self.set_group(&sources, group),
            Command::RenameGroup { from, to } => self.rename_group(&from, to),
            Command::RemoveSource {
                source,
                leave_password,
            } => self.remove_source(source, leave_password, at),
            Command::SourceChanged { source, change } => self.source_changed(source, change),
            Command::CatalogChanged { source } => {
                self.source(source).ok_or(Rejection::UnknownSource)?;
                Ok(done([Event::CatalogChanged(source)], None))
            }

            Command::OpenTab {
                source,
                title,
                text,
            } => {
                self.can_see(&actor, source)?;
                self.usable(source)?;
                let tab = Tab {
                    id: self.unused(id)?.into(),
                    source,
                    title: tabs::given_name(title),
                    from_text: named_by(&text),
                    side: self.layout.focused,
                    text,
                    revision: Revision::FIRST,
                    run: None,
                    no_run: NoRun::Never,
                    opened_by: match &actor {
                        Actor::Agent { client, .. } => Some(*client),
                        Actor::Human | Actor::System => None,
                    },
                };
                Ok(self.open_tab(tab, actor == Actor::Human))
            }
            Command::RenameTab { tab, title } => self.rename_tab(tab, title),
            Command::MoveTab { tab, side, index } => self.move_tab(tab, side, index),
            Command::DuplicateTab { tab } => self.duplicate_tab(tab, id),
            Command::CloseTab { tab } => self.close_tab(tab, at),
            Command::ReopenTab { tab } => self.reopen_tab(tab),
            Command::SetTabSource { tab, source } => self.set_tab_source(tab, source, at),
            Command::EndSession { tab } => self.end_session(tab),
            Command::SessionChanged { tab, open } => self.session_changed(tab, open),
            Command::SetLayout(layout) => self.set_layout(layout),
            Command::EditTab {
                tab,
                base_revision,
                edits,
            } => self.edit_tab(tab, base_revision, edits),
            Command::RunTab {
                tab,
                revision,
                target,
                limits,
                reason,
            } => {
                let id = self.unused(id)?.into();
                let tab = self.tab(tab).ok_or(Rejection::UnknownTab)?;
                tabs::same_revision(tab, revision)?;
                self.run_tab(Run {
                    id,
                    tab: tab.id,
                    source: tab.source,
                    actor,
                    revision,
                    text: tab.text.clone(),
                    target,
                    statement: None,
                    limits,
                    reason,
                    state: RunState::Queued,
                    tally: Tally::default(),
                    evicted: false,
                    check: ResultCheck::NotWanted,
                    created_at: at,
                    started_at: None,
                    finished_at: None,
                })
            }
            Command::CancelRun { run } => self.cancel_run(run),
            Command::LoadMore { run } => self.load_more(run, at),
            Command::RunProgress { run, progress } => self.run_progress(run, progress, at),
            Command::RunFinished { run, end, tally } => self.run_finished(run, end, tally, at),
            Command::ResultEvicted { run } => self.result_evicted(run),

            Command::AddClient { name, token } => self.add_client(id, name, token, at),
            Command::ChangeClient {
                client,
                name,
                token,
            } => self.change_client(client, name, token, at),
            Command::ClientRevoked { client } => self.revoke(client),
            Command::ClientSeen(caller) => self.client_seen(caller),
            Command::AgentsSaved(agents) => Ok(self.agents_are_saved(agents)),
            Command::AgentsNotSaved { tried, there } => {
                Ok(self.agents_are_not_saved(&tried, there))
            }
            Command::PauseAgents { pause } => self.pause_agents(pause),
            Command::AgentStorageChanged(state) => Ok(self.agent_storage_is(state)),
            Command::StartAgentsOver => self.start_agents_over(),
            Command::SetAgentMode {
                source,
                mode,
                for_production,
            } => self.set_agent_mode(source, mode, for_production),
            Command::SetSharing {
                source,
                shares_work,
            } => self.set_sharing(source, shares_work),
            Command::SetMasks {
                source,
                columns,
                seen,
            } => self.set_masks(source, &columns, &seen, at),
            Command::FindMasked { source } => self.look_for_masked(source, &actor),
            Command::CheckResult { run } => self.check_result(run),
            Command::ResultChecked { run, order, facts } => {
                self.result_checked(run, order, facts, gate)
            }
            Command::SelectionChanged { tab, selection } => self.selection_changed(tab, selection),
            Command::ViewportChanged { tab, visible } => self.viewport_changed(tab, visible),

            Command::StorageChanged(state) => {
                let event = (self.storage != state).then_some(Event::StorageChanged);
                self.storage = state;
                Ok(done(event, None))
            }
        }
    }

    pub fn id(&self) -> WorkspaceId {
        self.id
    }

    /// In the order in which they were added.
    pub fn sources(&self) -> impl Iterator<Item = &Arc<Source>> {
        self.sources.values()
    }

    pub fn source(&self, id: SourceId) -> Option<&Arc<Source>> {
        self.sources.get(&id)
    }

    /// `false` if the disk refused the source as it is now, so that the next start will not know it like this.
    pub fn is_saved(&self, id: SourceId) -> bool {
        !self.unsaved.contains(&id)
    }

    /// Stored sources that this version does not understand. Only [`Self::in_group`] also has them.
    pub fn unreadable_sources(&self) -> &[UnreadableSource] {
        &self.unreadable
    }

    /// All that a change of this group is about, with those that this version cannot read.
    pub fn in_group(&self, group: &GroupName) -> Vec<SourceId> {
        let readable = self.sources().map(|one| (one.id, &one.group));
        let unreadable = self.unreadable.iter().map(|one| (one.id, &one.group));
        readable
            .chain(unreadable)
            .filter(|(_, its)| its.as_ref().is_some_and(|its| its.is_same(group)))
            .map(|(id, _)| id)
            .collect()
    }

    /// What has to be asked before anything can connect to this source.
    pub fn password_question(&self, source: SourceId) -> Option<&PasswordQuestion> {
        self.questions.get(&source)
    }

    /// The keychain did not let go of a password that this source had before. Tandem never reads it again, but it is still
    /// there. Also true of a source that was removed without its password, because nobody else knows of it then.
    pub fn has_left_password(&self, source: SourceId) -> bool {
        self.left_passwords.contains(&source)
    }

    /// The connection of a tab. `None` if none was reported, or if it is closed.
    pub fn session(&self, tab: TabId) -> Option<SessionState> {
        self.sessions.get(&tab).copied()
    }

    /// `None` if nobody wants to remove this source.
    pub fn removal(&self, source: SourceId) -> Option<Removal> {
        self.removals.get(&source).copied()
    }

    /// In the order of the tab bar, those of both sides together. Each side shows its own in this order.
    pub fn tabs(&self) -> &[Arc<Tab>] {
        &self.tabs
    }

    /// Only among those that are open.
    pub fn tab(&self, id: TabId) -> Option<&Arc<Tab>> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    /// Those that can be reopened. The one that was closed last comes first.
    pub fn closed_tabs(&self) -> &[ClosedTab] {
        &self.closed
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Whether tabs, layout and history are being saved.
    pub fn storage(&self) -> StorageState {
        self.storage
    }

    /// The file of an earlier session that was damaged, if this one started without it.
    pub fn set_aside(&self) -> Option<&SetAside> {
        self.set_aside.as_ref()
    }

    pub fn run(&self, id: RunId) -> Option<&Arc<Run>> {
        self.runs.get(&id)
    }

    /// An earlier run of this tab whose rows are still there to be seen, because the newest one has had no answer from
    /// the server: it waits for it, could not connect, or was not sent. Nobody loses rows to a run that brings none.
    pub fn rows_before(&self, tab: TabId) -> Option<&Arc<Run>> {
        self.run(*self.before.get(&tab)?)
    }

    fn to_save(&self) -> StoredWorkspace {
        StoredWorkspace {
            id: self.id,
            tabs: self.tabs.clone(),
            closed: self.closed.clone(),
            layout: self.layout.clone(),
        }
    }

    /// Looks at no text: this is asked after every command, and a text can be long.
    fn is_as_saved(&self) -> bool {
        let saved = &self.saved;
        let closed = self.closed.iter().map(|closed| &closed.tab);
        same(self.tabs.iter(), saved.tabs.iter())
            && same(closed, saved.closed.iter().map(|closed| &closed.tab))
            && self.layout == saved.layout
    }

    /// For a command that creates something. One id names one thing, of whatever kind.
    fn unused(&self, id: CommandId) -> Result<CommandId, Rejection> {
        let used = self.is_known(id.into())
            || self.tab(id.into()).is_some()
            || self.closed.iter().any(|closed| closed.tab.id == id.into())
            || self.runs.contains_key(&id.into())
            || self.client(id.into()).is_some()
            || self.old_clients.contains(&id.into());
        if used {
            Err(Rejection::IdTaken)
        } else {
            Ok(id)
        }
    }
}

/// A tab from an earlier session. It names itself again, because another version may have read its text in another way.
fn restored(tab: &mut Arc<Tab>) {
    let from_text = named_by(&tab.text);
    let no_run = tab.no_run_after(NoRun::Restarted);
    if tab.run.is_some() || tab.no_run != no_run || tab.from_text != from_text {
        let tab = Arc::make_mut(tab);
        tab.run = None;
        tab.no_run = no_run;
        tab.from_text = from_text;
    }
}

/// The same ones in the same order. One that has changed is another one.
fn same<'a>(
    ours: impl ExactSizeIterator<Item = &'a Arc<Tab>>,
    theirs: impl ExactSizeIterator<Item = &'a Arc<Tab>>,
) -> bool {
    ours.len() == theirs.len() && ours.zip(theirs).all(|(one, other)| Arc::ptr_eq(one, other))
}

/// Takes the tabs alone, so that the rest can change at the same time.
fn tab_mut(tabs: &mut [Arc<Tab>], id: TabId) -> Result<&mut Arc<Tab>, Rejection> {
    tabs.iter_mut()
        .find(|tab| tab.id == id)
        .ok_or(Rejection::UnknownTab)
}

/// Says it once, whatever else has said it already.
fn note(applied: &mut Applied, event: Event) {
    if !applied.events.contains(&event) {
        applied.events.push(event);
    }
}

fn done(
    events: impl IntoIterator<Item = Event>,
    effects: impl IntoIterator<Item = Effect>,
) -> Applied {
    Applied {
        reply: Reply::Done,
        events: events.into_iter().collect(),
        effects: effects.into_iter().collect(),
    }
}
