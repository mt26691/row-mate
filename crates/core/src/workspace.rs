use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::edits::edited;
use crate::senders::may_send;
use crate::{
    Applied, CancelReason, ClosedTab, Command, CommandId, Effect, Envelope, Event, Extent,
    GroupName, Layout, NoRun, PasswordQuestion, PasswordState, Progress, Rejection, Removal, Reply,
    Revision, Run, RunEnd, RunId, RunState, RunTarget, Secret, SessionState, SetAside, Side,
    Source, SourceChange, SourceId, StorageState, Stored, StoredSources, StoredWorkspace, Tab,
    TabId, Tally, TextEdit, TextRange, Timestamp, UnreadableSource, WorkspaceId,
};

/// All state that matters, in one plain value on the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    id: WorkspaceId,
    sources: BTreeMap<SourceId, Arc<Source>>,
    unreadable: Vec<UnreadableSource>,
    /// Those that the disk refused. They end with this session, or go back to what was stored before.
    unsaved: BTreeSet<SourceId>,
    /// In the order of the tab bar.
    tabs: Vec<Arc<Tab>>,
    /// The one that was closed last comes first.
    closed: Vec<ClosedTab>,
    layout: Layout,
    storage: StorageState,
    set_aside: Option<SetAside>,
    /// All of this session. A run that its tab no longer names is finished, and its rows are gone.
    runs: BTreeMap<RunId, Arc<Run>>,
}

impl Workspace {
    /// Starts with what was stored. A password that was held for a session ended with that. One whose saving was cut off
    /// by the end of the app can be there, so it is looked for when it is needed.
    pub fn new(stored: impl Into<Stored>) -> Self {
        let Stored {
            sources:
                StoredSources {
                    readable,
                    unreadable,
                },
            workspace:
                StoredWorkspace {
                    id,
                    tabs,
                    closed,
                    layout,
                },
            set_aside,
        } = stored.into();
        let sources = readable.into_iter().map(|mut source| {
            source.password = match source.password {
                PasswordState::InKeychain | PasswordState::Saving => PasswordState::InKeychain,
                PasswordState::NotGiven
                | PasswordState::OnlyThisSession
                | PasswordState::OnlyThisSessionByChoice => PasswordState::NotGiven,
            };
            (source.id, source.into())
        });
        Self {
            id,
            sources: sources.collect(),
            unreadable,
            unsaved: BTreeSet::new(),
            tabs,
            closed,
            layout,
            storage: StorageState::default(),
            set_aside,
            runs: BTreeMap::new(),
        }
    }

    /// The only way to change anything. A rejection changes nothing.
    ///
    /// T301 adds the `PolicyGate` of the architecture, together with its types.
    pub fn apply(&mut self, envelope: Envelope) -> Result<Applied, Rejection> {
        let Envelope {
            id,
            actor,
            at,
            command,
        } = envelope;
        if !may_send(&actor, &command) {
            return Err(Rejection::NotAllowed);
        }
        // Each of these checks everything first and changes something only afterwards.
        match command {
            Command::AddSource {
                name,
                environment,
                config,
                password,
                group,
            } => {
                // `store` has no place for it yet, and it would be lost without a word.
                if group.is_some() {
                    return Err(Rejection::NotBuilt);
                }
                let source = Source {
                    id: self.unused(id)?.into(),
                    name,
                    environment,
                    config,
                    password: match password {
                        Some(_) => PasswordState::Saving,
                        None => PasswordState::NotGiven,
                    },
                    group,
                };
                Ok(self.add_source(source, password))
            }
            Command::SetPassword { source, password } => self.set_password(source, password),
            Command::SourceChanged { source, change } => match change {
                SourceChange::Password(state) => self.password_is(source, state),
                SourceChange::Saved(saved) => self.source_is_saved(source, saved),
                SourceChange::Question(_) | SourceChange::Removed(_) => Err(Rejection::NotBuilt),
            },
            Command::OpenTab {
                source,
                title,
                text,
            } => {
                if !self.sources.contains_key(&source) {
                    return Err(Rejection::UnknownSource);
                }
                let tab = Tab {
                    id: self.unused(id)?.into(),
                    source,
                    title,
                    from_text: None,
                    side: Side::Left,
                    text,
                    revision: Revision::FIRST,
                    run: None,
                    no_run: NoRun::Never,
                };
                Ok(self.open_tab(tab))
            }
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
                same_revision(tab, revision)?;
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

            Command::StorePassword { .. }
            | Command::AnswerPassword { .. }
            | Command::ChangeSource { .. }
            | Command::SetGroup { .. }
            | Command::RenameGroup { .. }
            | Command::RemoveSource { .. }
            | Command::RenameTab { .. }
            | Command::MoveTab { .. }
            | Command::DuplicateTab { .. }
            | Command::CloseTab { .. }
            | Command::ReopenTab { .. }
            | Command::SetTabSource { .. }
            | Command::EndSession { .. }
            | Command::SetLayout(_)
            | Command::SessionChanged { .. }
            | Command::CatalogChanged { .. }
            | Command::StorageChanged(_) => Err(Rejection::NotBuilt),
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
    pub fn password_question(&self, _source: SourceId) -> Option<&PasswordQuestion> {
        // True as long as `SourceChange::Question` is rejected.
        None
    }

    /// The connection of a tab. `None` if none was reported, or if it is closed.
    pub fn session(&self, _tab: TabId) -> Option<SessionState> {
        // True as long as `SessionChanged` is rejected.
        None
    }

    /// `None` if nobody wants to remove this source.
    pub fn removal(&self, _source: SourceId) -> Option<Removal> {
        // True as long as `RemoveSource` is rejected.
        None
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

    /// For a command that creates something. One id names one thing, of whatever kind.
    fn unused(&self, id: CommandId) -> Result<CommandId, Rejection> {
        let used = self.sources.contains_key(&id.into())
            || self.unreadable.iter().any(|source| source.id == id.into())
            || self.tab(id.into()).is_some()
            || self.closed.iter().any(|closed| closed.tab.id == id.into())
            || self.runs.contains_key(&id.into());
        if used {
            Err(Rejection::IdTaken)
        } else {
            Ok(id)
        }
    }

    fn add_source(&mut self, source: Source, password: Option<Secret>) -> Applied {
        let id = source.id;
        let source = Arc::new(source);
        self.sources.insert(id, source.clone());
        let mut effects = vec![Effect::SaveSource(source)];
        effects.extend(password.map(|password| Effect::SavePassword {
            source: id,
            password,
        }));
        Applied {
            reply: Reply::SourceAdded(id),
            events: vec![Event::SourceAdded(id)],
            effects,
        }
    }

    fn set_password(&mut self, id: SourceId, password: Secret) -> Result<Applied, Rejection> {
        let event = self.set_password_state(id, PasswordState::Saving)?;
        let effect = Effect::SavePassword {
            source: id,
            password,
        };
        Ok(done(event, [effect]))
    }

    /// The source is stored again, or the next start would believe what was true before.
    fn password_is(&mut self, id: SourceId, state: PasswordState) -> Result<Applied, Rejection> {
        let event = self.set_password_state(id, state)?;
        let changed = event.and(self.source(id)).cloned();
        Ok(done(event, changed.map(Effect::SaveSource)))
    }

    fn source_is_saved(&mut self, id: SourceId, saved: bool) -> Result<Applied, Rejection> {
        if !self.sources.contains_key(&id) {
            return Err(Rejection::UnknownSource);
        }
        let news = if saved {
            self.unsaved.remove(&id)
        } else {
            self.unsaved.insert(id)
        };
        Ok(done(news.then_some(Event::SourceChanged(id)), None))
    }

    /// Returns the event if this is news.
    fn set_password_state(
        &mut self,
        id: SourceId,
        state: PasswordState,
    ) -> Result<Option<Event>, Rejection> {
        let source = self.sources.get_mut(&id).ok_or(Rejection::UnknownSource)?;
        if source.password == state {
            return Ok(None);
        }
        Arc::make_mut(source).password = state;
        Ok(Some(Event::SourceChanged(id)))
    }

    fn open_tab(&mut self, tab: Tab) -> Applied {
        let (id, revision) = (tab.id, tab.revision);
        self.tabs.push(tab.into());
        Applied {
            reply: Reply::TabOpened { tab: id, revision },
            events: vec![Event::TabOpened(id)],
            effects: Vec::new(),
        }
    }

    fn edit_tab(
        &mut self,
        id: TabId,
        base: Revision,
        edits: Vec<TextEdit>,
    ) -> Result<Applied, Rejection> {
        let tab = tab_mut(&mut self.tabs, id)?;
        same_revision(tab, base)?;
        let mut events = Vec::new();
        if let Some(text) = edited(&tab.text, edits)? {
            let tab = Arc::make_mut(tab);
            tab.text = text.into();
            tab.revision = tab.revision.next();
            events.push(Event::TabEdited {
                tab: id,
                revision: tab.revision,
            });
        }
        Ok(Applied {
            reply: Reply::Edited {
                revision: tab.revision,
            },
            events,
            effects: Vec::new(),
        })
    }

    /// A tab has one active run and shows the rows of its newest one. So this waits for nothing: it is refused while
    /// another run works, and it ends one that is only paused.
    fn run_tab(&mut self, run: Run) -> Result<Applied, Rejection> {
        let target = match run.target {
            RunTarget::AtCursor(at) => TextRange::new(at, at),
            RunTarget::Selection(range) => range,
            RunTarget::All => TextRange::new(0, run.text.len()),
        };
        if !target.fits(&run.text) {
            return Err(Rejection::OutsideText);
        }
        let source = self
            .source(run.source)
            .ok_or(Rejection::UnknownSource)?
            .clone();
        let tab = tab_mut(&mut self.tabs, run.tab)?;

        let (mut events, mut effects) = (Vec::new(), Vec::new());
        if let Some(before) = tab.run.and_then(|id| self.runs.get_mut(&id)) {
            match before.state {
                RunState::Finished(_) => {}
                RunState::Paused { .. } => {
                    effects.push(Effect::EndPause { run: before.id });
                    Arc::make_mut(before).finish(RunEnd::Succeeded(Extent::Limit), run.created_at);
                }
                RunState::Queued
                | RunState::Running
                | RunState::Streaming
                | RunState::Cancelling(_) => return Err(Rejection::AlreadyRunning(before.id)),
            }
            if !before.evicted {
                effects.push(Effect::DropResult { run: before.id });
                Arc::make_mut(before).evicted = true;
            }
            if !effects.is_empty() {
                events.push(changed(before));
            }
        }

        let run = Arc::new(run);
        Arc::make_mut(tab).run = Some(run.id);
        self.runs.insert(run.id, run.clone());
        events.push(changed(&run));
        let reply = Reply::RunStarted(run.id);
        effects.push(Effect::StartRun { run, source });
        Ok(Applied {
            reply,
            events,
            effects,
        })
    }

    fn cancel_run(&mut self, id: RunId) -> Result<Applied, Rejection> {
        let run = self.active_run_mut(id)?;
        if let RunState::Cancelling(_) = run.state {
            return Ok(done(None, None));
        }
        let reason = CancelReason::ByHuman;
        Arc::make_mut(run).state = RunState::Cancelling(reason);
        Ok(done(
            [changed(run)],
            [Effect::CancelRun { run: id, reason }],
        ))
    }

    fn load_more(&mut self, id: RunId, at: Timestamp) -> Result<Applied, Rejection> {
        let run = self.active_run_mut(id)?;
        match run.state {
            // Without the rows so far, the next ones would be a result with a hole at the top.
            RunState::Paused { until } if at < until && !run.evicted => {}
            _ => return Err(Rejection::TooLate),
        }
        Arc::make_mut(run).state = RunState::Streaming;
        Ok(done([changed(run)], [Effect::ContinueRun { run: id }]))
    }

    fn run_progress(
        &mut self,
        id: RunId,
        progress: Progress,
        at: Timestamp,
    ) -> Result<Applied, Rejection> {
        let run = self.active_run_mut(id)?;
        if let Progress::Found(statement) = progress
            && !statement.fits(&run.text)
        {
            return Err(Rejection::OutsideText);
        }
        let run = Arc::make_mut(run);
        // Without the text, which is long and never changes.
        let known = |run: &Run| (run.statement, run.started_at, run.tally, run.state.clone());
        let before = known(run);
        run.learn(progress, at);
        let event = (known(run) != before).then(|| changed(run));
        Ok(done(event, None))
    }

    fn run_finished(
        &mut self,
        id: RunId,
        end: RunEnd,
        tally: Tally,
        at: Timestamp,
    ) -> Result<Applied, Rejection> {
        let run = Arc::make_mut(self.active_run_mut(id)?);
        run.tally = run.tally.or_more(tally);
        run.finish(end, at);
        Ok(done([changed(run)], None))
    }

    fn result_evicted(&mut self, id: RunId) -> Result<Applied, Rejection> {
        let run = self.runs.get_mut(&id).ok_or(Rejection::UnknownRun)?;
        if run.evicted {
            return Ok(done(None, None));
        }
        Arc::make_mut(run).evicted = true;
        Ok(done([changed(run)], None))
    }

    fn active_run_mut(&mut self, id: RunId) -> Result<&mut Arc<Run>, Rejection> {
        let run = self.runs.get_mut(&id).ok_or(Rejection::UnknownRun)?;
        match run.state {
            RunState::Finished(_) => Err(Rejection::TooLate),
            _ => Ok(run),
        }
    }
}

/// Takes the tabs alone, so that the runs can change at the same time.
fn tab_mut(tabs: &mut [Arc<Tab>], id: TabId) -> Result<&mut Arc<Tab>, Rejection> {
    tabs.iter_mut()
        .find(|tab| tab.id == id)
        .ok_or(Rejection::UnknownTab)
}

fn same_revision(tab: &Tab, seen: Revision) -> Result<(), Rejection> {
    if tab.revision == seen {
        return Ok(());
    }
    Err(Rejection::OldRevision {
        current: tab.revision,
        text: tab.text.clone(),
    })
}

fn changed(run: &Run) -> Event {
    Event::RunChanged {
        run: run.id,
        tab: run.tab,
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
