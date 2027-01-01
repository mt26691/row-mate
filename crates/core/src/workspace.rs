use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::edits::edited;
use crate::senders::may_send;
use crate::{
    Applied, CancelReason, Command, CommandId, Effect, Envelope, Event, Extent, PasswordState,
    Progress, Rejection, Reply, Revision, Run, RunEnd, RunId, RunState, RunTarget, Secret, Source,
    SourceChange, SourceId, Tab, TabId, Tally, TextEdit, TextRange, Timestamp,
};

/// All state that matters, in one plain value on the UI thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Workspace {
    sources: BTreeMap<SourceId, Arc<Source>>,
    /// Those that the disk refused. They end with this session, or go back to what was stored before.
    unsaved: BTreeSet<SourceId>,
    /// In the order of the tab bar.
    tabs: Vec<Arc<Tab>>,
    /// All of this session. A run that its tab no longer names is finished, and its rows are gone.
    runs: BTreeMap<RunId, Arc<Run>>,
}

impl Workspace {
    /// Starts with the sources that were stored. A password that the keychain refused ended with the session that had
    /// it. One whose saving was cut off by the end of the app can be there, so it is looked for when it is needed.
    pub fn new(sources: Vec<Source>) -> Self {
        let sources = sources.into_iter().map(|mut source| {
            source.password = match source.password {
                PasswordState::InKeychain | PasswordState::Saving => PasswordState::InKeychain,
                PasswordState::NotGiven | PasswordState::OnlyThisSession => PasswordState::NotGiven,
            };
            (source.id, source.into())
        });
        Self {
            sources: sources.collect(),
            ..Self::default()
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
            } => {
                let source = Source {
                    id: self.unused(id)?.into(),
                    name,
                    environment,
                    config,
                    password: match password {
                        Some(_) => PasswordState::Saving,
                        None => PasswordState::NotGiven,
                    },
                };
                Ok(self.add_source(source, password))
            }
            Command::SetPassword { source, password } => self.set_password(source, password),
            Command::SourceChanged { source, change } => match change {
                SourceChange::Password(state) => self.password_is(source, state),
                SourceChange::Saved(saved) => self.source_is_saved(source, saved),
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
                    text,
                    revision: Revision::FIRST,
                    run: None,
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
        }
    }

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

    pub fn tabs(&self) -> &[Arc<Tab>] {
        &self.tabs
    }

    pub fn tab(&self, id: TabId) -> Option<&Arc<Tab>> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    pub fn run(&self, id: RunId) -> Option<&Arc<Run>> {
        self.runs.get(&id)
    }

    /// For a command that creates something. One id names one thing, of whatever kind.
    fn unused(&self, id: CommandId) -> Result<CommandId, Rejection> {
        let used = self.sources.contains_key(&id.into())
            || self.tab(id.into()).is_some()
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
