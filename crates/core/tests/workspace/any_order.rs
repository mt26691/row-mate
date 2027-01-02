//! Commands in any order, from anyone, sensible or not, and the app ends and starts again in between. After each one,
//! everything that must always hold is checked.

mod always;
mod keychain;
mod steps;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use tandem_core::*;

use self::always::{Done, groups, is_over, stage};
use self::keychain::{Keychain, login_of};
use self::steps::{Pick, Step, What, steps};
use crate::desk::{FIRST_ID, add_source, config, edit, edit_tab, run_tab, source, tally};
use crate::senders::{self, Who, sender};

/// What `store` would hold, if it does what the workspace tells it.
#[derive(Default)]
struct Disk {
    readable: BTreeMap<SourceId, Source>,
    unreadable: BTreeMap<SourceId, UnreadableSource>,
    /// Those that are just being removed.
    going: BTreeSet<SourceId>,
    workspace: StoredWorkspace,
}

impl Disk {
    fn new(stored: Stored) -> Self {
        let StoredSources {
            readable,
            unreadable,
        } = stored.sources;
        Self {
            readable: readable.into_iter().map(|one| (one.id, one)).collect(),
            unreadable: unreadable.into_iter().map(|one| (one.id, one)).collect(),
            going: BTreeSet::new(),
            workspace: stored.workspace,
        }
    }

    fn stored(&self) -> Stored {
        Stored {
            sources: StoredSources {
                readable: self.readable.values().cloned().collect(),
                unreadable: self.unreadable.values().cloned().collect(),
            },
            workspace: self.workspace.clone(),
            set_aside: None,
        }
    }

    fn take(&mut self, envelope: &Envelope, applied: &Applied) {
        if let Command::SourceChanged {
            source,
            change: SourceChange::Removed(removed),
        } = &envelope.command
        {
            self.going.remove(source);
            if removed.is_ok() {
                self.readable.remove(source);
                self.unreadable.remove(source);
            }
        }
        for effect in &applied.effects {
            match effect {
                Effect::SaveSource(source) => self.save(Source::clone(source)),
                Effect::SaveSources(changed) => {
                    changed
                        .readable
                        .iter()
                        .cloned()
                        .for_each(|one| self.save(one));
                    for one in &changed.unreadable {
                        self.stays(one.id);
                        self.unreadable.insert(one.id, one.clone());
                    }
                }
                Effect::RemoveSource { source, .. } => drop(self.going.insert(*source)),
                Effect::SaveWorkspace(workspace) => {
                    self.workspace = StoredWorkspace::clone(workspace);
                }
                _ => {}
            }
        }
    }

    fn save(&mut self, source: Source) {
        self.stays(source.id);
        self.readable.insert(source.id, source);
    }

    fn stays(&self, source: SourceId) {
        let going = self.going.contains(&source);
        assert!(!going, "{source} would be back after it was removed");
    }
}

struct World {
    workspace: Workspace,
    disk: Disk,
    /// Of every source that there ever was.
    keychain: BTreeMap<SourceId, Keychain>,
    now: i64,
    next: u64,
    /// Ids that created something which is still there.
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
        let first = Source {
            password: PasswordState::InKeychain,
            ..source(1)
        };
        let keychain = [(first.id, Keychain::holding(&first))].into();
        let stored = Stored {
            sources: StoredSources {
                readable: vec![first],
                unreadable: vec![unreadable],
            },
            ..Stored::default()
        };
        Self {
            workspace: Workspace::new(stored.clone()),
            disk: Disk::new(stored),
            keychain,
            now: 0,
            next: FIRST_ID,
            used: [1, 2].into(),
            texts: BTreeMap::new(),
            runs: BTreeSet::new(),
            newest: BTreeMap::new(),
            leads_to: BTreeMap::new(),
            forgetting: BTreeMap::new(),
            as_stored: BTreeSet::new(),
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
            What::Restart | What::Keychain { .. } => return None,
            What::AddSource { password, group } => {
                let mut command = add_source(password.then_some("pass"));
                if let Command::AddSource { group: into, .. } = &mut command {
                    *into = group.map(name);
                }
                command
            }
            What::ChangeSource {
                source,
                host,
                password,
            } => {
                let SourceConfig::Postgres(mut config) = config();
                config.host = (*host).into();
                Command::ChangeSource {
                    source: self.source(source),
                    name: "test".into(),
                    environment: Environment::Local,
                    config: SourceConfig::Postgres(config),
                    password: password.clone(),
                }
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
            What::IsSaved { source, saved } => change(source, SourceChange::Saved(*saved)),
            What::SetGroup { sources, group } => Command::SetGroup {
                sources: sources.iter().map(|pick| self.source(pick)).collect(),
                group: group.map(name),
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
        })
    }

    // ------------------------------------------------------------ one step

    fn play(&mut self, step: &Step) {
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
        let usual = if who == Who::System {
            Actor::System
        } else {
            Actor::Human
        };
        let actor = step.actor.clone().unwrap_or(usual);
        let may = who.includes(&actor);
        let at = Timestamp::from_micros(self.now * 1_000);
        let envelope = Envelope::new(id, actor, at, command);

        let before = self.workspace.clone();
        let result = self.workspace.apply(envelope.clone());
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
                self.remember(&envelope, applied);
                let runs: Vec<_> = self.runs.iter().copied().collect();
                Done {
                    before: &before,
                    after: &self.workspace,
                    runs: &runs,
                    envelope: &envelope,
                    applied,
                }
                .check();
                self.disk.take(&envelope, applied);
                self.passwords_go_on(&envelope.command, applied);
            }
            Err(rejection) => {
                let reason = first_word(rejection);
                assert!(self.workspace == before, "{reason} changed something");
                self.seen.insert(reason);
            }
        }
        self.check_state();
        self.check_disk();
        self.check_passwords();
        self.note_transitions(&before);
    }

    fn without_a_command(&mut self, what: &What) {
        if let What::Keychain {
            source,
            agrees,
            disk_works,
        } = what
        {
            let source = self.busy(source, Keychain::has_work);
            if let Some(keychain) = self.keychain.get_mut(&source) {
                keychain.work(*agrees, *disk_works);
            }
            self.check_passwords();
        } else {
            self.restart();
        }
    }

    /// The runtime carries out what it was told, and has said before what it has said.
    fn passwords_go_on(&mut self, command: &Command, applied: &Applied) {
        for effect in &applied.effects {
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
                keychain.save(login_of(self.workspace.source(source).unwrap()));
            }
        }
        let Command::SourceChanged { source, change } = command else {
            return;
        };
        let keychain = self.keychain.entry(*source).or_default();
        match change {
            // The server has taken what was typed.
            SourceChange::Password(PasswordState::Saving) => {
                keychain.save(login_of(self.workspace.source(*source).unwrap()));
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
            Command::OpenTab { text, .. } => {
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
            Reply::Done | Reply::Edited { .. } => id,
        };
        let creates = matches!(
            envelope.command,
            Command::AddSource { .. }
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
        let after_a_start = |source: &Source| {
            let gone = self.disk.going.contains(&source.id);
            let state = now.source(source.id).map(|source| source.password);
            let password = match source.password {
                // Nobody saves that any more, or the keychain has not answered yet.
                _ if gone || state == Some(PasswordState::Saving) => PasswordState::NotGiven,
                PasswordState::InKeychain => PasswordState::InKeychain,
                // Also one that was on its way there. What the keychain has can be for another server.
                _ => PasswordState::NotGiven,
            };
            Source {
                password,
                ..source.clone()
            }
        };
        let sources = |workspace: &Workspace| -> Vec<_> {
            workspace.sources().map(|one| after_a_start(one)).collect()
        };
        assert_eq!(sources(now), sources(&loaded));
        assert_eq!(now.unreadable_sources(), loaded.unreadable_sources());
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
    }

    /// Who reads that there is a password must not be asked for it: now, and if the app ended in this moment. This also
    /// keeps a password from everybody else, before the keychain has to. An older copy of the file says more than is
    /// true, and then only the keychain does it: see `restarts.rs` of `runtime`.
    fn check_passwords(&self) {
        let after_a_start = Workspace::new(self.disk.stored());
        for source in self.workspace.sources().chain(after_a_start.sources()) {
            let keychain = self.keychain.get(&source.id);
            let is_his = keychain.and_then(|one| one.hands_it_out_for(&login_of(source)));
            if source.password == PasswordState::InKeychain {
                let id = source.id;
                assert_ne!(is_his, Some(false), "{id} has the one of somebody else");
            }
        }
    }

    fn restart(&mut self) {
        self.seen.insert("Restart".into());
        self.disk.going.clear();
        self.keychain.values_mut().for_each(Keychain::restart);
        self.workspace = Workspace::new(self.disk.stored());
        for run in std::mem::take(&mut self.runs) {
            self.used.remove(&run.number());
        }
        self.newest.clear();
        self.leads_to.clear();
        self.forgetting.clear();
        self.as_stored = self.texts.keys().copied().collect();
        self.check_state();
        self.check_disk();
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
        let result = self.workspace.apply(Envelope::new(id, actor, at, command));
        assert!(result.is_ok(), "{result:?}");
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

/// The test above proves nothing about places that its steps never reach.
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
        "a split",
        "Current",
        "Outdated",
        "no run: Never",
        "no run: Restarted",
        "no run: Reopened",
        "no run: OtherSource",
        "Restart",
    ];
    let works = senders::ALL
        .iter()
        .map(|command| format!("{command} works"));
    let expected = expected.map(String::from).into_iter().chain(works);
    assert_eq!(seen, expected.collect());
}
