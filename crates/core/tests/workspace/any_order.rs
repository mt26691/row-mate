//! Commands in any order, from anyone, sensible or not. After each one, everything that must always hold is checked.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use proptest::prelude::*;
use proptest::sample::Index;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use tandem_core::*;

use crate::desk::{FIRST_ID, add_source, agent, edit, edit_tab, run_tab, source, tally};

// ---------------------------------------------------------------- what is sent

/// A command in which all that depends on the workspace is still open, because ids and revisions are known only when
/// it is sent.
#[derive(Clone, Debug)]
struct Step {
    /// One that was used before, or a new one.
    used_id: Option<Index>,
    /// Anyone, or whoever may send it.
    actor: Option<Actor>,
    /// In milliseconds. A clock can be set back.
    wait: i64,
    what: What,
}

#[derive(Clone, Debug)]
enum What {
    AddSource {
        password: bool,
    },
    SetPassword {
        source: Pick,
    },
    PasswordIs {
        source: Pick,
        now: PasswordState,
    },
    IsSaved {
        source: Pick,
        saved: bool,
    },
    Open {
        source: Pick,
        text: &'static str,
    },
    Edit {
        tab: Pick,
        old: bool,
        edits: Vec<(Index, Index, &'static str)>,
    },
    Run {
        tab: Pick,
        old: bool,
        target: RunTarget,
    },
    Cancel {
        run: Pick,
    },
    LoadMore {
        run: Pick,
    },
    Report {
        run: Pick,
        progress: Progress,
    },
    Finish {
        run: Pick,
        end: RunEnd,
        rows: u64,
    },
    Evict {
        run: Pick,
    },
}

/// The newest run of a tab is where things happen, so it is picked most often.
#[derive(Clone, Debug)]
enum Pick {
    Newest(Index),
    Any(Index),
    Unknown,
}

fn pick() -> impl Strategy<Value = Pick> {
    prop_oneof![
        14 => any::<Index>().prop_map(Pick::Newest),
        4 => any::<Index>().prop_map(Pick::Any),
        1 => Just(Pick::Unknown),
    ]
}

fn words() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec![
        "",
        "SELECT 1;",
        "-- Đối soát\n",
        "-- Đo\u{302}\u{301}i\n",
        "x",
    ])
}

fn old() -> impl Strategy<Value = bool> {
    prop::bool::weighted(0.1)
}

fn progress() -> impl Strategy<Value = Progress> {
    prop_oneof![
        2 => (0..12_usize, 0..12_usize).prop_map(|(a, b)| Progress::Found(TextRange::new(a, b))),
        3 => Just(Progress::Started),
        3 => (0..50_u64).prop_map(|rows| Progress::Rows(tally(rows))),
        4 => (0..50_u64, 0..90_u64).prop_map(|(rows, left)| Progress::Paused {
            tally: tally(rows),
            left: Duration::from_secs(left),
        }),
    ]
}

fn end() -> impl Strategy<Value = RunEnd> {
    prop::sample::select(vec![
        RunEnd::Succeeded(Extent::All),
        RunEnd::Succeeded(Extent::Limit),
        RunEnd::Succeeded(Extent::Memory),
        RunEnd::Failed(RunError::ConnectionLost),
        RunEnd::Failed(RunError::Broken),
        RunEnd::Cancelled(CancelReason::ByHuman),
        RunEnd::Abandoned(Some(CancelReason::ByHuman)),
        RunEnd::Abandoned(None),
    ])
}

fn target() -> impl Strategy<Value = RunTarget> {
    prop_oneof![
        3 => Just(RunTarget::All),
        1 => (0..8_usize).prop_map(RunTarget::AtCursor),
        1 => (0..8_usize, 0..8_usize).prop_map(|(a, b)| RunTarget::Selection(TextRange::new(a, b))),
    ]
}

fn what() -> impl Strategy<Value = What> {
    let password = prop::sample::select(vec![
        PasswordState::NotGiven,
        PasswordState::Saving,
        PasswordState::InKeychain,
        PasswordState::OnlyThisSession,
    ]);
    prop_oneof![
        1 => any::<bool>().prop_map(|password| What::AddSource { password }),
        1 => pick().prop_map(|source| What::SetPassword { source }),
        1 => (pick(), password).prop_map(|(source, now)| What::PasswordIs { source, now }),
        1 => (pick(), any::<bool>()).prop_map(|(source, saved)| What::IsSaved { source, saved }),
        2 => (pick(), words()).prop_map(|(source, text)| What::Open { source, text }),
        4 => (pick(), old(), prop::collection::vec((any::<Index>(), any::<Index>(), words()), 0..3))
            .prop_map(|(tab, old, edits)| What::Edit { tab, old, edits }),
        8 => (pick(), old(), target()).prop_map(|(tab, old, target)| What::Run { tab, old, target }),
        3 => pick().prop_map(|run| What::Cancel { run }),
        4 => pick().prop_map(|run| What::LoadMore { run }),
        10 => (pick(), progress()).prop_map(|(run, progress)| What::Report { run, progress }),
        4 => (pick(), end(), 0..50_u64).prop_map(|(run, end, rows)| What::Finish { run, end, rows }),
        2 => pick().prop_map(|run| What::Evict { run }),
    ]
}

fn step() -> impl Strategy<Value = Step> {
    let actor = prop::sample::select(vec![Actor::Human, agent(), Actor::System]);
    (
        prop::option::weighted(0.05, any::<Index>()),
        prop::option::weighted(0.15, actor),
        prop_oneof![10 => 0..3_000_i64, 1 => 60_000..200_000_i64, 1 => -5_000..0_i64],
        what(),
    )
        .prop_map(|(used_id, actor, wait, what)| Step {
            used_id,
            actor,
            wait,
            what,
        })
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    prop::collection::vec(step(), 1..60)
}

// ---------------------------------------------------------------- who sends it, and what came of it

struct World {
    workspace: Workspace,
    now: i64,
    next: u64,
    /// Ids that created something.
    used: Vec<u64>,
    sources: Vec<SourceId>,
    tabs: Vec<TabId>,
    runs: Vec<RunId>,
    newest: BTreeMap<TabId, RunId>,
    /// What happened at least once, to prove that the steps get everywhere.
    seen: BTreeSet<String>,
}

impl World {
    fn new() -> Self {
        Self {
            workspace: Workspace::new(vec![source(1)]),
            now: 0,
            next: FIRST_ID,
            used: vec![1],
            sources: vec![SourceId::new(1)],
            tabs: vec![],
            runs: vec![],
            newest: BTreeMap::new(),
            seen: BTreeSet::new(),
        }
    }

    fn source(&self, pick: &Pick) -> SourceId {
        match pick {
            Pick::Newest(index) | Pick::Any(index) => *index.get(&self.sources),
            Pick::Unknown => SourceId::new(9_999),
        }
    }

    fn tab(&self, pick: &Pick) -> TabId {
        match pick {
            Pick::Newest(index) | Pick::Any(index) if !self.tabs.is_empty() => {
                *index.get(&self.tabs)
            }
            _ => TabId::new(9_999),
        }
    }

    fn run(&self, pick: &Pick) -> RunId {
        let newest: Vec<_> = self.newest.values().copied().collect();
        match pick {
            Pick::Newest(index) if !newest.is_empty() => *index.get(&newest),
            Pick::Any(index) if !self.runs.is_empty() => *index.get(&self.runs),
            _ => RunId::new(9_999),
        }
    }

    fn revision(&self, tab: TabId, old: bool) -> Revision {
        let now = self
            .workspace
            .tab(tab)
            .map_or(1, |tab| tab.revision.number());
        Revision::new(if old { now - 1 } else { now })
    }

    fn command(&self, what: &What) -> Command {
        match what {
            What::AddSource { password } => add_source(password.then_some("pass")),
            What::SetPassword { source } => Command::SetPassword {
                source: self.source(source),
                password: Secret::new("pass"),
            },
            What::PasswordIs { source, now } => Command::SourceChanged {
                source: self.source(source),
                change: SourceChange::Password(*now),
            },
            What::IsSaved { source, saved } => Command::SourceChanged {
                source: self.source(source),
                change: SourceChange::Saved(*saved),
            },
            What::Open { source, text } => Command::OpenTab {
                source: self.source(source),
                title: None,
                text: (*text).into(),
            },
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
        }
    }

    fn play(&mut self, step: &Step) {
        self.now += step.wait;
        self.next += 1;
        let id = step
            .used_id
            .as_ref()
            .map_or(self.next, |index| *index.get(&self.used));
        let command = self.command(&step.what);
        let actor = step.actor.clone().unwrap_or_else(|| who_usually(&command));
        let at = Timestamp::from_micros(self.now * 1_000);
        let envelope = Envelope::new(CommandId::new(id), actor, at, command);

        let before = self.workspace.clone();
        let result = self.workspace.apply(envelope.clone());
        match &result {
            Ok(applied) => {
                self.seen
                    .insert(format!("{} works", name(&envelope.command)));
                self.remember(id, applied);
                check_sender(&envelope);
                check_what_was_seen(&before, &envelope);
                let after = &self.workspace;
                check_runs(&before, after, &self.runs, &envelope);
                check_events(&before, after, &self.runs, applied);
                check_effects(&before, after, &self.runs, &envelope, applied);
                self.seen.extend(applied.effects.iter().map(work));
            }
            Err(rejection) => {
                let reason = format!("{rejection:?}");
                let reason = reason.split(['(', ' ']).next().unwrap();
                self.seen.insert(reason.to_owned());
                assert!(self.workspace == before, "{reason} changed something");
            }
        }
        self.check_state();
        self.note_transitions(&before);
    }

    fn remember(&mut self, id: u64, applied: &Applied) {
        match applied.reply {
            Reply::SourceAdded(source) => self.sources.push(source),
            Reply::TabOpened { tab, .. } => self.tabs.push(tab),
            Reply::RunStarted(run) => {
                self.runs.push(run);
                let tab = self.workspace.run(run).unwrap().tab;
                self.newest.insert(tab, run);
            }
            Reply::Done | Reply::Edited { .. } => return,
        }
        assert!(!self.used.contains(&id), "{id} created two things");
        self.used.push(id);
    }

    /// What holds at any moment, whatever came before.
    fn check_state(&self) {
        let workspace = &self.workspace;
        assert!(
            workspace
                .sources()
                .map(|source| source.id)
                .eq(self.sources.iter().copied())
        );
        assert!(
            workspace
                .tabs()
                .iter()
                .map(|tab| tab.id)
                .eq(self.tabs.iter().copied())
        );
        for tab in workspace.tabs() {
            assert_eq!(tab.run, self.newest.get(&tab.id).copied());
        }
        for &id in &self.runs {
            let run = workspace.run(id).unwrap();
            let newest = self.newest[&run.tab] == id;
            assert!(
                newest || is_over(run),
                "{id} goes on though nobody can see it"
            );
            assert!(newest || run.evicted, "{id} keeps rows that nobody can see");
            assert_eq!(run.finished_at.is_some(), is_over(run));
            let started = matches!(
                run.state,
                RunState::Running | RunState::Streaming | RunState::Paused { .. }
            );
            assert!(!started || run.started_at.is_some());
        }
    }

    fn note_transitions(&mut self, before: &Workspace) {
        for &id in &self.runs {
            let Some(old) = before.run(id) else { continue };
            let new = self.workspace.run(id).unwrap();
            if old.state != new.state {
                self.seen
                    .insert(format!("{} to {}", stage(&old.state), stage(&new.state)));
            }
        }
    }

    /// Nothing may leave a tab stuck: once the runtime has reported the end, the tab runs again.
    fn check_every_tab_can_run_again(&mut self) {
        for tab in self.tabs.clone() {
            if let Some(&run) = self.newest.get(&tab) {
                let end = RunEnd::Succeeded(Extent::All);
                let tally = Tally::default();
                let result = self.send(Command::RunFinished { run, end, tally });
                assert!(
                    matches!(result, Ok(_) | Err(Rejection::TooLate)),
                    "{result:?}"
                );
            }
            let revision = self.revision(tab, false);
            let result = self.send(run_tab(tab, revision, RunTarget::All));
            assert!(result.is_ok(), "{result:?}");
        }
    }

    fn send(&mut self, command: Command) -> Result<Applied, Rejection> {
        self.next += 1;
        let id = CommandId::new(self.next);
        let at = Timestamp::from_micros(self.now * 1_000);
        self.workspace
            .apply(Envelope::new(id, who_usually(&command), at, command))
    }
}

// ---------------------------------------------------------------- what must hold for each step

fn who_usually(command: &Command) -> Actor {
    match command {
        Command::SourceChanged { .. }
        | Command::RunProgress { .. }
        | Command::RunFinished { .. }
        | Command::ResultEvicted { .. }
        | Command::SessionChanged { .. }
        | Command::CatalogChanged { .. }
        | Command::StorageChanged(_) => Actor::System,
        _ => Actor::Human,
    }
}

fn check_sender(envelope: &Envelope) {
    let usual = who_usually(&envelope.command);
    let opens = matches!(envelope.command, Command::OpenTab { .. });
    assert!(
        envelope.actor == usual || (envelope.actor == agent() && opens),
        "{:?} sent {:?}",
        envelope.actor,
        envelope.command
    );
}

/// Nobody changes, runs or continues something else than what they saw.
fn check_what_was_seen(before: &Workspace, envelope: &Envelope) {
    match &envelope.command {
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
            let in_time = matches!(run.state, RunState::Paused { until } if envelope.at < until);
            assert!(in_time && !run.evicted);
        }
        _ => {}
    }
}

fn is_over(run: &Run) -> bool {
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

fn stage(state: &RunState) -> &'static str {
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
    STAGES
        .iter()
        .position(|stage_| *stage_ == stage(&run.state))
        .unwrap()
}

fn check_runs(before: &Workspace, after: &Workspace, runs: &[RunId], envelope: &Envelope) {
    for &id in runs {
        let (Some(old), Some(new)) = (before.run(id), after.run(id)) else {
            continue;
        };
        // All that was fixed when it was created. The text of the run is that of its revision, whatever the tab says.
        let as_created = |run: &Run| Run {
            statement: None,
            state: RunState::Queued,
            tally: Tally::default(),
            evicted: false,
            started_at: None,
            finished_at: None,
            ..run.clone()
        };
        assert!(
            as_created(old) == as_created(new),
            "{id} is another run now"
        );

        let resumed = matches!(envelope.command, Command::LoadMore { run } if run == id);
        if resumed {
            assert_eq!(
                (stage(&old.state), stage(&new.state)),
                ("Paused", "Streaming")
            );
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
            assert!(
                **new
                    == Run {
                        evicted,
                        ..Run::clone(old)
                    },
                "{id} left its end"
            );
        }
        if let RunState::Cancelling(reason) = old.state {
            assert!(is_over(new) || new.state == RunState::Cancelling(reason));
        }
    }
}

/// The screen hears of everything that changed, and of nothing else.
fn check_events(before: &Workspace, after: &Workspace, runs: &[RunId], applied: &Applied) {
    let mut changes = Vec::new();
    for source in after.sources() {
        match before.source(source.id) {
            None => changes.push(Event::SourceAdded(source.id)),
            Some(old)
                if old != source || before.is_saved(source.id) != after.is_saved(source.id) =>
            {
                changes.push(Event::SourceChanged(source.id));
            }
            Some(_) => {}
        }
    }
    for tab in after.tabs() {
        let (id, revision) = (tab.id, tab.revision);
        match before.tab(id) {
            None => changes.push(Event::TabOpened(id)),
            Some(old) if old.revision != revision => {
                assert_eq!(revision, old.revision.next());
                changes.push(Event::TabEdited { tab: id, revision });
            }
            Some(old) => assert!(old.text == tab.text, "{id} changed in secret"),
        }
    }
    for &run in runs {
        let now = after.run(run).unwrap();
        if before.run(run) != Some(now) {
            changes.push(Event::RunChanged { run, tab: now.tab });
        }
    }
    assert_eq!(
        changes.len(),
        applied.events.len(),
        "{changes:?} {applied:?}"
    );
    for change in changes {
        assert!(applied.events.contains(&change), "{change:?} {applied:?}");
    }
}

/// The runtime gets exactly the work that follows from the change, in an order in which it can be done.
fn check_effects(
    before: &Workspace,
    after: &Workspace,
    runs: &[RunId],
    envelope: &Envelope,
    applied: &Applied,
) {
    let mut work = Vec::new();
    match &envelope.command {
        Command::AddSource { password, .. } => {
            let source = SourceId::from(envelope.id);
            work.push(Effect::SaveSource(after.source(source).unwrap().clone()));
            work.extend(
                password
                    .clone()
                    .map(|password| Effect::SavePassword { source, password }),
            );
        }
        Command::SetPassword { source, password } => work.push(Effect::SavePassword {
            source: *source,
            password: password.clone(),
        }),
        Command::SourceChanged { source, .. }
            if before.source(*source) != after.source(*source) =>
        {
            work.push(Effect::SaveSource(after.source(*source).unwrap().clone()));
        }
        _ => {}
    }
    let reported = envelope.actor == Actor::System;
    for &id in runs {
        let new = after.run(id).unwrap();
        let Some(old) = before.run(id) else {
            work.push(Effect::StartRun {
                run: new.clone(),
                source: after.source(new.source).unwrap().clone(),
            });
            continue;
        };
        if reported {
            continue;
        }
        match (&old.state, &new.state) {
            (RunState::Paused { .. }, RunState::Streaming) => {
                work.push(Effect::ContinueRun { run: id });
            }
            (RunState::Paused { .. }, RunState::Finished(end)) => {
                assert_eq!(*end, RunEnd::Succeeded(Extent::Limit));
                work.push(Effect::EndPause { run: id });
            }
            (old, RunState::Cancelling(reason)) if *old != new.state => {
                work.push(Effect::CancelRun {
                    run: id,
                    reason: *reason,
                });
            }
            (old, new) => assert_eq!(old, new, "the runtime was not told"),
        }
        if new.evicted && !old.evicted {
            work.push(Effect::DropResult { run: id });
        }
    }
    assert_eq!(applied.effects, work);
}

fn name(command: &Command) -> &'static str {
    match command {
        Command::AddSource { .. } => "AddSource",
        Command::SetPassword { .. } => "SetPassword",
        Command::OpenTab { .. } => "OpenTab",
        Command::EditTab { .. } => "EditTab",
        Command::RunTab { .. } => "RunTab",
        Command::CancelRun { .. } => "CancelRun",
        Command::LoadMore { .. } => "LoadMore",
        Command::SourceChanged { .. } => "SourceChanged",
        Command::RunProgress { .. } => "RunProgress",
        Command::RunFinished { .. } => "RunFinished",
        Command::ResultEvicted { .. } => "ResultEvicted",
        Command::SetGroup { .. } => "SetGroup",
        Command::RenameGroup { .. } => "RenameGroup",
        Command::StorePassword { .. } => "StorePassword",
        Command::AnswerPassword { .. } => "AnswerPassword",
        Command::ChangeSource { .. } => "ChangeSource",
        Command::RemoveSource { .. } => "RemoveSource",
        Command::RenameTab { .. } => "RenameTab",
        Command::MoveTab { .. } => "MoveTab",
        Command::DuplicateTab { .. } => "DuplicateTab",
        Command::CloseTab { .. } => "CloseTab",
        Command::ReopenTab { .. } => "ReopenTab",
        Command::SetTabSource { .. } => "SetTabSource",
        Command::EndSession { .. } => "EndSession",
        Command::SetLayout(_) => "SetLayout",
        Command::SessionChanged { .. } => "SessionChanged",
        Command::CatalogChanged { .. } => "CatalogChanged",
        Command::StorageChanged(_) => "StorageChanged",
    }
}

fn work(effect: &Effect) -> String {
    let work = match effect {
        Effect::SaveSource(_) => "SaveSource",
        Effect::SavePassword { .. } => "SavePassword",
        Effect::StartRun { .. } => "StartRun",
        Effect::ContinueRun { .. } => "ContinueRun",
        Effect::EndPause { .. } => "EndPause",
        Effect::CancelRun { .. } => "CancelRun",
        Effect::DropResult { .. } => "DropResult",
        Effect::SaveSources(_) => "SaveSources",
        Effect::StorePassword { .. } => "StorePassword",
        Effect::AnswerPassword { .. } => "AnswerPassword",
        Effect::ForgetPassword { .. } => "ForgetPassword",
        Effect::RemoveSource { .. } => "RemoveSource",
        Effect::EndSession { .. } => "EndSession",
        Effect::SaveWorkspace(_) => "SaveWorkspace",
    };
    format!("{work} for the runtime")
}

// ---------------------------------------------------------------- the tests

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
        "AddSource works",
        "SetPassword works",
        "OpenTab works",
        "EditTab works",
        "RunTab works",
        "CancelRun works",
        "LoadMore works",
        "SourceChanged works",
        "RunProgress works",
        "RunFinished works",
        "ResultEvicted works",
        "NotAllowed",
        "UnknownSource",
        "UnknownTab",
        "UnknownRun",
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
        "SavePassword for the runtime",
        "StartRun for the runtime",
        "ContinueRun for the runtime",
        "EndPause for the runtime",
        "CancelRun for the runtime",
        "DropResult for the runtime",
    ];
    assert_eq!(seen, expected.map(String::from).into());
}
