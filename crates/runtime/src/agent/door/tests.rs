//! Each step of the door, with work that does what the test wants. What the real work gives is in `tests/runtime/agents`.

mod written;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, mpsc};
use std::thread;

use tandem_core::{
    Actor, AgentMode, AuditLog, ClientId, Code, Command, Effect, Environment, FoundColumns,
    MaskList, PasswordChange, PasswordState, PostgresConfig, Reply, RunId, RunLimits, RunTarget,
    Source, SourceChange, SourceConfig, SourceId, StorageState, StoreError, Stored, StoredAgents,
    TabId, Timestamp, TlsMode, Workspace,
};
use tandem_policy::Gate;
use tokio::task::{JoinHandle, yield_now};
use tokio::time::advance;

use super::super::answer::{Draft, Flag};
use super::super::limits::{A_MINUTE, AT_ONCE};
use super::super::new_token;
use super::*;
use crate::agent::journal::AGAIN;
use crate::{Catalogs, Ids};

/// Agents see this one.
const OPEN: SourceId = SourceId::new(1);
/// And this one is off.
const OFF: SourceId = SourceId::new(2);

const SECOND: Duration = Duration::from_secs(1);

/// What the log does next.
#[derive(Default)]
enum Mood {
    #[default]
    Works,
    Fails,
    /// Says that somebody stands here, and waits until the other end is dropped.
    Waits(mpsc::Receiver<()>),
}

#[derive(Default)]
struct Log {
    calls: Mutex<Vec<AuditEntry>>,
    ends: Mutex<Vec<(CallId, Conclusion)>>,
    record: Mutex<Mood>,
    conclude: Mutex<Mood>,
    tries: AtomicUsize,
    waiting: AtomicUsize,
}

impl Log {
    fn act(&self, mood: &Mutex<Mood>) -> Result<(), StoreError> {
        self.tries.fetch_add(1, Ordering::SeqCst);
        let now = std::mem::take(&mut *mood.lock().unwrap());
        match now {
            Mood::Works => Ok(()),
            Mood::Fails => {
                *mood.lock().unwrap() = Mood::Fails;
                Err(StoreError::DiskFull)
            }
            Mood::Waits(other) => {
                self.waiting.fetch_add(1, Ordering::SeqCst);
                let _ = other.recv();
                self.waiting.fetch_sub(1, Ordering::SeqCst);
                Ok(())
            }
        }
    }

    fn hold(mood: &Mutex<Mood>) -> mpsc::Sender<()> {
        let (open, waits) = mpsc::channel();
        *mood.lock().unwrap() = Mood::Waits(waits);
        open
    }

    async fn reached(&self) {
        until(|| self.waiting.load(Ordering::SeqCst) > 0).await;
    }

    /// What holds for each call, the oldest first.
    fn decisions(&self) -> Vec<Decision> {
        let calls = self.calls.lock().unwrap();
        let ends = self.ends.lock().unwrap();
        let calls = calls.iter().enumerate().map(|(number, entry)| {
            let of_this = |(call, _): &&(CallId, Conclusion)| call.number() == number as u64;
            let end = ends.iter().rfind(of_this);
            end.map_or(&entry.decision, |(_, end)| &end.decision)
                .clone()
        });
        calls.collect()
    }
}

impl AuditLog for Log {
    fn record(&self, entry: &AuditEntry) -> Result<CallId, StoreError> {
        self.act(&self.record)?;
        let mut calls = self.calls.lock().unwrap();
        calls.push(entry.clone());
        Ok(CallId::new(calls.len() as u64 - 1))
    }

    fn conclude(&self, call: CallId, end: &Conclusion) -> Result<(), StoreError> {
        self.act(&self.conclude)?;
        self.ends.lock().unwrap().push((call, end.clone()));
        Ok(())
    }

    fn last_calls(&self, _: ClientId, _: usize) -> Result<Vec<AuditEntry>, StoreError> {
        Err(StoreError::NotBuilt)
    }

    fn calls_since(&self, _: ClientId, _: Timestamp) -> Result<u64, StoreError> {
        Err(StoreError::NotBuilt)
    }
}

/// Lets others go on until this is so. The clock stands still while a thread is at work.
async fn until(is_so: impl Fn() -> bool) {
    let began = std::time::Instant::now();
    while !is_so() {
        assert!(began.elapsed() < SECOND * 60, "it never comes to that");
        yield_now().await;
    }
}

struct House {
    workspace: Workspace,
    ids: Ids,
    shared: watch::Sender<Shared>,
    door: Arc<Door>,
    log: Arc<Log>,
    token: Secret,
    visitor: Visitor,
    /// How often the work was begun.
    begun: Arc<AtomicUsize>,
    /// Somebody answers when the workspace asks for the masked columns.
    finds: bool,
    _closing: watch::Sender<bool>,
}

fn source(id: SourceId) -> Source {
    Source {
        id,
        name: format!("source number {id}").into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(PostgresConfig {
            host: "localhost".into(),
            port: 5432,
            database: "test".into(),
            role: "test".into(),
            schema: None,
            tls: TlsMode::Off,
            authority: None,
            instance: None,
        }),
        password: PasswordState::NotGiven,
        group: None,
    }
}

fn yes() -> Result<Done, Reason> {
    let mut draft = Draft::new();
    draft.put("answer", Flag::Yes);
    draft.finish()
}

impl House {
    fn new(work: impl Fn(&Ground) -> Result<Done, Reason> + Send + Sync + 'static) -> Self {
        Self::doing(move |ground, _, _| work(ground))
    }

    /// The work also hears for whom it is, and when it has to end.
    fn doing(
        work: impl Fn(&Ground, &Visitor, Instant) -> Result<Done, Reason> + Send + Sync + 'static,
    ) -> Self {
        Self::with(StoredAgents::default(), work)
    }

    fn with(
        agents: StoredAgents,
        work: impl Fn(&Ground, &Visitor, Instant) -> Result<Done, Reason> + Send + Sync + 'static,
    ) -> Self {
        let begun = Arc::new(AtomicUsize::new(0));
        let counted = begun.clone();
        let work = move |ground: &Ground, visitor: &Visitor, _: &Call, until: Instant| {
            counted.fetch_add(1, Ordering::SeqCst);
            work(ground, visitor, until)
        };
        let (shared, seen) = watch::channel(None);
        let log = Arc::new(Log::default());
        let as_log: Arc<dyn AuditLog> = log.clone();
        let journal = Journal::new(Arc::downgrade(&as_log));
        let on = Handle::current();
        let (closing, closed) = watch::channel(false);
        on.spawn(journal.clone().keep_trying(closed));
        let door = Door::new(on, seen, journal, Seen::default(), Box::new(work));
        let mut house = Self {
            workspace: Workspace::new(Stored {
                sources: vec![source(OPEN), source(OFF)].into(),
                agents: Ok(agents),
                ..Stored::default()
            }),
            ids: Ids::unsaved(),
            shared,
            door: Arc::new(door),
            log,
            token: Secret::new(""),
            visitor: Visitor {
                client: ClientId::new(0),
                token: token::hash(&Secret::new("")),
            },
            begun,
            finds: true,
            _closing: closing,
        };
        let (token, hash) = new_token().unwrap();
        house.press(Command::AddClient {
            name: "an agent".into(),
            token: hash,
        });
        house.mode(OPEN, AgentMode::Draft);
        house.visitor = house.door.identify(&token).unwrap();
        house.token = token;
        house
    }

    fn press(&mut self, command: Command) -> Reply {
        self.apply(Actor::Human, command)
    }

    fn apply(&mut self, actor: Actor, command: Command) -> Reply {
        let envelope = self.ids.envelope(actor, command);
        let applied = self.workspace.apply(envelope, &Gate).unwrap();
        for effect in applied.effects {
            let Effect::FindMasked { source, order } = effect else {
                continue;
            };
            if !self.finds {
                continue;
            }
            let list = MaskList {
                at: Timestamp::from_micros(0),
                masked: Vec::new(),
                tables: [].into(),
            };
            let change = SourceChange::MaskedColumns {
                order: order.number,
                found: Ok(FoundColumns::new(&order, list)),
            };
            let source = source.id;
            self.apply(Actor::System, Command::SourceChanged { source, change });
        }
        let snapshot = self.workspace.snapshot();
        self.shared.send_replace(Some(Arc::new(snapshot)));
        applied.reply
    }

    fn mode(&mut self, source: SourceId, mode: AgentMode) {
        self.press(Command::SetAgentMode {
            source,
            mode,
            for_production: false,
        });
    }

    fn pause(&mut self, pause: bool) {
        self.press(Command::PauseAgents { pause });
    }

    fn another_agent(&mut self) -> Visitor {
        let (token, hash) = new_token().unwrap();
        self.press(Command::AddClient {
            name: "another agent".into(),
            token: hash,
        });
        self.door.identify(&token).unwrap()
    }

    fn tab(&mut self, source: SourceId, text: &str) -> TabId {
        let open = Command::OpenTab {
            source,
            title: None,
            text: text.into(),
        };
        match self.press(open) {
            Reply::TabOpened { tab, .. } => tab,
            other => panic!("{other:?}"),
        }
    }

    fn run(&mut self, tab: TabId) -> RunId {
        let run = Command::RunTab {
            tab,
            revision: self.workspace.tab(tab).unwrap().revision,
            target: RunTarget::All,
            limits: RunLimits::default(),
            reason: None,
        };
        match self.press(run) {
            Reply::RunStarted(run) => run,
            other => panic!("{other:?}"),
        }
    }

    fn call(&self, call: Call) -> JoinHandle<Result<Answer, AgentError>> {
        self.call_by(self.visitor, call)
    }

    fn call_by(&self, visitor: Visitor, call: Call) -> JoinHandle<Result<Answer, AgentError>> {
        tokio::spawn(self.door.clone().pass(visitor, call))
    }

    async fn gets(&self, call: Call) -> Result<String, Code> {
        let answer = self.call(call).await.unwrap();
        answer
            .map(|answer| answer.as_json().to_owned())
            .map_err(|error| error.code)
    }

    fn begun(&self) -> usize {
        self.begun.load(Ordering::SeqCst)
    }
}

fn search(source: SourceId) -> Call {
    Call::SchemaSearch {
        source,
        text: "orders".into(),
    }
}

fn too_long() -> Call {
    Call::SchemaSearch {
        source: SourceId::new(77),
        text: "x".repeat(MOST_TEXT + 1).into(),
    }
}

fn refused(why: Reason) -> Decision {
    Decision::Refused(why)
}

const YES: &str = r#"{"answer":true}"#;

/// Everything is wrong at first, and is put right from the front to the back. So no two steps can change places.
#[tokio::test(start_paused = true)]
async fn the_steps_come_in_their_order() {
    let mut house = House::new(|_| yes());
    for _ in 0..A_MINUTE {
        house.gets(Call::SourcesList).await.unwrap();
    }
    let done = house.begun();
    house.pause(true);
    let known = house.visitor;
    house.visitor.token = token::hash(&Secret::new("another"));
    assert_eq!(house.gets(too_long()).await, Err(Code::NotAllowed));
    house.visitor = known;
    assert_eq!(house.gets(too_long()).await, Err(Code::PausedByHuman));
    house.pause(false);
    assert_eq!(house.gets(too_long()).await, Err(Code::RateLimited));
    advance(SECOND * 61).await;
    assert_eq!(house.gets(too_long()).await, Err(Code::NotAllowed));
    *house.log.conclude.lock().unwrap() = Mood::Fails;
    assert_eq!(house.gets(search(OFF)).await, Err(Code::NotFound));
    assert_eq!(house.begun(), done, "for none of them");

    *house.log.record.lock().unwrap() = Mood::Fails;
    let stopped = Err(Code::SourceUnavailable);
    assert_eq!(house.gets(search(OPEN)).await, stopped);
    assert_eq!(house.begun(), done, "and not without the log");
    *house.log.record.lock().unwrap() = Mood::Works;
    assert_eq!(house.door.journal.try_again().await, StorageState::Works);
    assert_eq!(house.gets(search(OPEN)).await, stopped);
    assert_eq!(house.begun(), done + 1, "it was done, and kept back");
    *house.log.conclude.lock().unwrap() = Mood::Works;
    assert_eq!(house.door.journal.try_again().await, StorageState::Works);
    assert_eq!(house.gets(search(OPEN)).await, Ok(YES.into()));

    let all = house.log.decisions();
    let [.., over, too_much, no_such, stopped, kept_back, allowed] = &all[..] else {
        panic!("{all:?}");
    };
    // One entry for the call that came while agents were paused and the one after that.
    assert_eq!(*over, refused(Reason::TooManyCalls { times: 2 }));
    assert_eq!(*too_much, refused(Reason::AsksTooMuch));
    assert_eq!(*no_such, refused(Reason::NoSuchThing));
    assert_eq!(*stopped, refused(Reason::Stopped));
    assert_eq!(*kept_back, Decision::NotAnswered);
    assert!(matches!(allowed, Decision::Allowed { .. }));
    assert_eq!(all.len(), A_MINUTE + 6, "and nothing of the stranger");
}

#[tokio::test(start_paused = true)]
async fn a_source_that_is_off_answers_like_one_that_never_was() {
    let house = House::new(|_| yes());
    let off = house.call(search(OFF)).await.unwrap().unwrap_err();
    let never = house.call(search(SourceId::new(77))).await.unwrap();
    assert_eq!(off, never.unwrap_err());
    let off = house.call(Call::TabRead {
        tab: TabId::new(77),
        from: 0,
    });
    assert_eq!(off.await.unwrap().unwrap_err().code, Code::NotFound);
}

#[tokio::test(start_paused = true)]
async fn a_call_is_in_the_log_before_its_work_begins_and_its_end_before_the_answer_leaves() {
    let house = House::new(|_| yes());
    let open = Log::hold(&house.log.record);
    let mut answer = house.call(search(OPEN));
    house.log.reached().await;
    assert_eq!(house.begun(), 0);
    let close = Log::hold(&house.log.conclude);
    drop(open);
    until(|| house.begun() == 1).await;
    assert_eq!(house.log.decisions(), [Decision::NotAnswered]);
    house.log.reached().await;
    for _ in 0..100 {
        yield_now().await;
    }
    assert!(!answer.is_finished());
    drop(close);
    assert!((&mut answer).await.unwrap().is_ok());
    let decisions = house.log.decisions();
    let [Decision::Allowed { by, .. }] = &decisions[..] else {
        panic!("{decisions:?}");
    };
    assert_eq!(*by, DecidedBy::Rules);
}

/// What the human does while an agent waits, and what the agent hears.
type Change = (fn(&mut House), Code);

const CHANGES: [Change; 5] = [
    (
        |house| {
            let client = house.visitor.client;
            house.press(Command::ClientRevoked { client });
        },
        Code::NotAllowed,
    ),
    (
        |house| {
            house.press(Command::ChangeClient {
                client: house.visitor.client,
                name: "an agent".into(),
                token: Some(new_token().unwrap().1),
            });
        },
        Code::NotAllowed,
    ),
    (|house| house.pause(true), Code::PausedByHuman),
    (|house| house.mode(OPEN, AgentMode::Off), Code::NotFound),
    (
        |house| {
            house.shared.send_replace(None);
        },
        Code::SourceUnavailable,
    ),
];

/// At once, and not when the work is done. What it finds out afterwards goes nowhere.
#[tokio::test(start_paused = true)]
async fn what_the_human_closes_in_the_middle_of_work_stays_closed() {
    for (change, code) in CHANGES {
        let (finish, waits) = mpsc::channel::<()>();
        let waits = Mutex::new(waits);
        let mut house = House::new(move |_| {
            let _ = waits.lock().unwrap().recv();
            yes()
        });
        let answer = house.call(search(OPEN));
        until(|| house.begun() == 1).await;
        change(&mut house);
        let error = answer.await.unwrap().unwrap_err();
        assert_eq!(error.code, code);
        drop(finish);
        let decisions = house.log.decisions();
        assert!(
            matches!(decisions[..], [Decision::Refused(_)]),
            "{decisions:?}"
        );
    }
}

/// The disk can take its time with either of them.
#[tokio::test(start_paused = true)]
async fn what_the_human_closes_while_the_log_is_written_stays_closed() {
    for (change, code) in CHANGES {
        for before_the_work in [true, false] {
            let mut house = House::new(|_| yes());
            let log = house.log.clone();
            let mood = match before_the_work {
                true => &log.record,
                false => &log.conclude,
            };
            let open = Log::hold(mood);
            let answer = house.call(search(OPEN));
            log.reached().await;
            change(&mut house);
            drop(open);
            let error = answer.await.unwrap().unwrap_err();
            assert_eq!(error.code, code);
            assert_eq!(house.begun(), usize::from(!before_the_work));
            // The last word counts, and it is not "allowed".
            let decisions = log.decisions();
            assert!(
                matches!(decisions[..], [Decision::Refused(_)]),
                "{decisions:?}"
            );
        }
    }
}

fn shares(ground: &Ground) -> Result<Done, Reason> {
    let mut draft = Draft::new();
    let is_shared = ground.snapshot.sources()[0].shares_work();
    draft.put("shared", if is_shared { Flag::Yes } else { Flag::No });
    draft.finish()
}

#[tokio::test(start_paused = true)]
async fn an_answer_is_made_again_when_its_rules_change() {
    for before_the_work in [true, false] {
        let mut house = House::new(shares);
        let log = house.log.clone();
        let mood = match before_the_work {
            true => &log.record,
            false => &log.conclude,
        };
        let open = Log::hold(mood);
        let answer = house.call(Call::WorkspaceContext);
        log.reached().await;
        house.press(Command::SetSharing {
            source: OPEN,
            shares_work: false,
        });
        drop(open);
        let answer = answer.await.unwrap().unwrap();
        assert_eq!(answer.as_json(), r#"{"shared":false}"#);
    }
}

/// What the log is asked for at two places, and the human can do something while either of them waits.
async fn while_it_waits(
    house: &mut House,
    before_the_work: bool,
    call: Call,
    change: impl FnOnce(&mut House),
) -> Result<String, Code> {
    let log = house.log.clone();
    let mood = match before_the_work {
        true => &log.record,
        false => &log.conclude,
    };
    let open = Log::hold(mood);
    let answer = house.call(call);
    log.reached().await;
    change(house);
    drop(open);
    let answer = answer.await.unwrap();
    answer
        .map(|answer| answer.as_json().to_owned())
        .map_err(|error| error.code)
}

fn the_tabs(ground: &Ground, visitor: &Visitor, _: Instant) -> Result<Done, Reason> {
    let mut draft = Draft::new();
    let tabs: Vec<_> = ground.snapshot.tabs(visitor.client).collect();
    draft.list("tabs", &tabs, |tab| tab.id.into(), "");
    draft.finish()
}

/// Its name and what was selected in it would leave with the others.
#[tokio::test(start_paused = true)]
async fn a_tab_that_the_human_takes_away_meanwhile_is_not_in_the_answer() {
    let take_away: [fn(&mut House, TabId); 2] = [
        |house, tab| {
            house.press(Command::CloseTab { tab });
        },
        |house, tab| {
            house.press(Command::SetTabSource { tab, source: OFF });
        },
    ];
    for change in take_away {
        for before_the_work in [true, false] {
            let mut house = House::doing(the_tabs);
            let stays = house.tab(OPEN, "SELECT 1");
            let goes = house.tab(OPEN, "SELECT 2");
            let all = house.gets(Call::WorkspaceContext).await.unwrap();
            assert!(all.contains(&goes.to_string()), "{all}");
            let change = |house: &mut House| change(house, goes);
            let call = Call::WorkspaceContext;
            let answer = while_it_waits(&mut house, before_the_work, call, change).await;
            assert_eq!(answer, Ok(format!(r#"{{"tabs":["{stays}"]}}"#)));
        }
    }
}

/// Its text and the names in it were masked by the words of the other source.
#[tokio::test(start_paused = true)]
async fn a_tab_that_goes_to_another_source_meanwhile_is_looked_at_again() {
    let mut house = House::doing(the_tabs);
    house.mode(OFF, AgentMode::Draft);
    let tab = house.tab(OPEN, "SELECT 1");
    let change = |house: &mut House| {
        house.press(Command::SetTabSource { tab, source: OFF });
    };
    let answer = while_it_waits(&mut house, false, Call::WorkspaceContext, change).await;
    assert_eq!(answer, Ok(format!(r#"{{"tabs":["{tab}"]}}"#)));
    assert_eq!(house.begun(), 2);
}

/// The human works all the time, and that must not hold up an answer that shows nothing it should not.
#[tokio::test(start_paused = true)]
async fn typing_and_opening_a_tab_do_not_hold_up_an_answer() {
    let mut house = House::doing(the_tabs);
    let tab = house.tab(OPEN, "SELECT 1");
    let change = |house: &mut House| {
        house.tab(OPEN, "SELECT 2");
        house.press(Command::RenameTab {
            tab,
            title: Some("another name".into()),
        });
    };
    let answer = while_it_waits(&mut house, false, Call::WorkspaceContext, change).await;
    assert_eq!(answer, Ok(format!(r#"{{"tabs":["{tab}"]}}"#)));
    assert_eq!(house.begun(), 1);
}

/// What was masked with the old list, and what was made for the source as it was, does not leave.
#[tokio::test(start_paused = true)]
async fn an_answer_is_made_again_when_its_source_or_its_masked_columns_are_others() {
    let changes: [fn(&mut House); 2] = [
        |house| {
            house.press(Command::FindMasked { source: OPEN });
        },
        |house| {
            let source = house.workspace.source(OPEN).unwrap().clone();
            house.press(Command::ChangeSource {
                source: OPEN,
                name: "another name".into(),
                environment: source.environment,
                config: source.config.clone(),
                password: PasswordChange::Keep,
            });
        },
    ];
    for change in changes {
        let mut house = House::new(|_| yes());
        let answer = while_it_waits(&mut house, false, search(OPEN), change).await;
        assert_eq!((answer, house.begun()), (Ok(YES.into()), 2));
    }
}

#[tokio::test(start_paused = true)]
async fn before_the_masked_columns_are_known_nothing_is_looked_for() {
    let mut house = House::new(|_| yes());
    house.mode(OPEN, AgentMode::Off);
    house.finds = false;
    house.mode(OPEN, AgentMode::Draft);
    let describe = Call::SchemaDescribe {
        source: OPEN,
        names: vec!["orders".into()],
    };
    for call in [search(OPEN), describe] {
        let not_known = Err(AgentError::from(Reason::ColumnsNotKnown).code);
        assert_eq!(house.gets(call).await, not_known);
    }
    assert_eq!(house.begun(), 0);
    let decisions = house.log.decisions();
    assert_eq!(
        decisions,
        [
            refused(Reason::ColumnsNotKnown),
            refused(Reason::ColumnsNotKnown)
        ]
    );
    house.finds = true;
    house.press(Command::FindMasked { source: OPEN });
    assert_eq!(house.gets(search(OPEN)).await, Ok(YES.into()));
}

#[tokio::test(start_paused = true)]
async fn nobody_makes_an_answer_again_for_ever() {
    let mut house = House::new(|_| yes());
    let log = house.log.clone();
    let mut open = Log::hold(&log.conclude);
    let answer = house.call(Call::WorkspaceContext);
    for turn in 0..TRIES {
        log.reached().await;
        house.press(Command::SetSharing {
            source: OPEN,
            shares_work: turn % 2 == 1,
        });
        let next = Log::hold(&log.conclude);
        drop(std::mem::replace(&mut open, next));
        until(|| log.ends.lock().unwrap().len() > turn).await;
    }
    drop(open);
    assert_eq!(answer.await.unwrap().unwrap_err().code, Code::Timeout);
    assert_eq!(house.begun(), TRIES);
    assert_eq!(log.decisions(), [refused(Reason::TookTooLong)]);
}

/// The log says that nobody knows what was done.
#[tokio::test(start_paused = true)]
async fn a_fault_of_ours_is_said_to_be_one() {
    let house = House::new(|_| panic!("as the test asked"));
    let error = house.call(search(OPEN)).await.unwrap().unwrap_err();
    assert_eq!(error, Reason::Broken.into());
    assert_eq!(house.log.decisions(), [Decision::NotAnswered]);
}

/// The first call that begins waits until the test lets go of the other end, and all others are done at once.
fn the_first_hangs() -> (House, mpsc::Sender<()>) {
    let (finish, waits) = mpsc::channel::<()>();
    let waits = Mutex::new(Some(waits));
    let house = House::new(move |_| {
        let waits = waits.lock().unwrap().take();
        if let Some(waits) = waits {
            let _ = waits.recv();
        }
        yes()
    });
    (house, finish)
}

/// Lets time go by until all of them have their answers. Slowly, because what the calls write down in between has a limit
/// too, and a thread that needs real time.
async fn until_finished(calls: &[JoinHandle<Result<Answer, AgentError>>]) {
    while !calls.iter().all(JoinHandle::is_finished) {
        advance(SECOND / 100).await;
        thread::sleep(SECOND / 1_000);
    }
}

/// A call that gave up still has its thread until the work is over.
#[tokio::test(start_paused = true)]
async fn work_that_hangs_takes_one_thread_however_often_its_agent_calls() {
    let (mut house, finish) = the_first_hangs();
    let other = house.another_agent();
    let calls: Vec<_> = (0..AT_ONCE).map(|_| house.call(search(OPEN))).collect();
    until(|| house.begun() == 1).await;
    let answer = house.call_by(other, search(OPEN)).await.unwrap().unwrap();
    assert_eq!(answer.as_json(), YES, "another agent does not notice");
    assert_eq!(house.begun(), 2);

    let began = Instant::now();
    until_finished(&calls).await;
    assert!(began.elapsed() < DEADLINE + SECOND);
    for call in calls {
        assert_eq!(call.await.unwrap().unwrap_err().code, Code::Timeout);
    }
    // Hours later the thread is still taken, and it is still the thread of this one.
    advance(SECOND * 3_600).await;
    let late = [house.call(search(OPEN))];
    until_finished(&late).await;
    for call in late {
        assert_eq!(call.await.unwrap().unwrap_err().code, Code::Timeout);
    }
    assert_eq!(house.begun(), 2);
    drop(finish);
    assert_eq!(house.gets(search(OPEN)).await, Ok(YES.into()));
}

#[tokio::test(start_paused = true)]
async fn all_agents_together_take_no_more_than_two_threads() {
    let (finish, waits) = mpsc::channel::<()>();
    let waits = Mutex::new(Some(waits));
    let hang = Arc::new(Mutex::new(()));
    let held = hang.clone();
    let mut house = House::new(move |_| {
        // The first one waits for the test, and the second one for the first.
        let _one_after_the_other = held.lock();
        if let Some(waits) = waits.lock().unwrap().take() {
            let _ = waits.recv();
        }
        yes()
    });
    let agents: Vec<_> = (0..2 * AT_WORK).map(|_| house.another_agent()).collect();
    let agents = agents.into_iter();
    let calls: Vec<_> = agents
        .map(|agent| house.call_by(agent, search(OPEN)))
        .collect();
    until(|| house.begun() == AT_WORK).await;
    until_finished(&calls).await;
    for call in calls {
        assert_eq!(call.await.unwrap().unwrap_err().code, Code::Timeout);
    }
    assert_eq!(house.begun(), AT_WORK);
    drop(finish);
    assert_eq!(house.gets(search(OPEN)).await, Ok(YES.into()));
}

/// Half of what there is would look like all of it.
#[tokio::test]
async fn a_search_that_runs_out_of_time_finds_nothing_and_says_so() {
    let house = House::new(|_| yes());
    let snapshot = house.workspace.snapshot();
    let source = snapshot.source(OPEN).unwrap();
    let (work, _) = tokio::sync::mpsc::unbounded_channel();
    let catalogs = Catalogs::new(&Handle::current(), work);
    let look = |until| catalogs.search_for_agent(source, "o", until).err();
    assert_eq!(look(Instant::now()), Some(Reason::TookTooLong));
    assert_eq!(look(Instant::now() + DEADLINE), None);
}

/// It is the same moment, also for a call that had to wait for its turn.
#[tokio::test(start_paused = true)]
async fn work_hears_when_nobody_waits_for_it_any_more() {
    let moments = Arc::new(Mutex::new(Vec::new()));
    let (finish, waits) = mpsc::channel::<()>();
    let (waits, kept) = (Mutex::new(Some(waits)), moments.clone());
    let house = House::doing(move |_, _, until| {
        kept.lock().unwrap().push(until);
        if let Some(waits) = waits.lock().unwrap().take() {
            let _ = waits.recv();
        }
        yes()
    });
    let began = Instant::now();
    let nobody_asks = house.shared.receiver_count();
    let calls = [house.call(search(OPEN)), house.call(search(OPEN))];
    // Each of them listens for changes from the moment on that counts here.
    until(|| house.shared.receiver_count() == nobody_asks + 2).await;
    until(|| house.begun() == 1).await;
    advance(SECOND).await;
    drop(finish);
    for call in calls {
        call.await.unwrap().unwrap();
    }
    assert_eq!(*moments.lock().unwrap(), [began + DEADLINE; 2]);
}

/// Otherwise an agent that hangs up could have any number of calls at work.
#[tokio::test(start_paused = true)]
async fn whoever_hangs_up_still_has_its_calls() {
    let house = House::new(|_| yes());
    let view = crate::agent::AgentView(house.door.clone());
    let open = Log::hold(&house.log.record);
    for _ in 0..AT_ONCE {
        let call = view.call(&house.visitor, search(OPEN));
        tokio::select! {
            biased;
            _ = call => panic!("nobody has written it down"),
            () = yield_now() => {}
        }
    }
    house.log.reached().await;
    let one_more = house.call(search(OPEN));
    for _ in 0..10 {
        yield_now().await;
    }
    // It has been refused by now, and waits for its turn to be written down.
    drop(open);
    let error = one_more.await.unwrap().unwrap_err();
    assert_eq!(error.code, Code::RateLimited);
    until(|| house.log.ends.lock().unwrap().len() == AT_ONCE).await;
    assert_eq!(house.gets(search(OPEN)).await, Ok(YES.into()));
}

/// A thousand a second would fill the disk, and hide everything else in the list that the human reads.
#[tokio::test(start_paused = true)]
async fn calls_that_are_refused_for_their_number_have_one_entry_in_a_minute() {
    for paused in [false, true] {
        let mut house = House::new(|_| yes());
        house.pause(paused);
        let code = match paused {
            true => Code::PausedByHuman,
            false => Code::RateLimited,
        };
        for _ in 0..A_MINUTE {
            let _ = house.gets(Call::SourcesList).await;
        }
        let tries = house.log.tries.load(Ordering::SeqCst);
        for _ in 0..1_000 {
            assert_eq!(house.gets(Call::SourcesList).await, Err(code));
        }
        let decisions = house.log.decisions();
        assert_eq!(decisions.len(), A_MINUTE + 1);
        assert_eq!(
            decisions[A_MINUTE],
            refused(Reason::TooManyCalls { times: 1 })
        );
        advance(SECOND * 60).await;
        until(|| house.log.decisions() != decisions).await;
        let now = house.log.decisions();
        assert_eq!(
            now[A_MINUTE],
            refused(Reason::TooManyCalls { times: 1_000 })
        );
        assert_eq!(house.log.tries.load(Ordering::SeqCst), tries + 2);
    }
}

#[tokio::test(start_paused = true)]
async fn whoever_calls_too_often_hears_how_long_to_wait() {
    let house = House::new(|_| yes());
    for _ in 0..A_MINUTE {
        house.gets(Call::SourcesList).await.unwrap();
    }
    advance(SECOND * 18).await;
    let error = house.call(Call::SourcesList).await.unwrap().unwrap_err();
    assert_eq!(error.hint.as_str(), "Try again in 42 seconds.");
    advance(SECOND * 42).await;
    assert_eq!(house.gets(Call::SourcesList).await, Ok(YES.into()));
}

/// An agent that goes on calling makes it no worse for a disk in trouble.
#[tokio::test(start_paused = true)]
async fn a_log_that_takes_nothing_is_asked_seldom_and_agents_go_on_by_themselves() {
    let house = House::new(|_| yes());
    let mut state = house.door.journal.state();
    *house.log.record.lock().unwrap() = Mood::Fails;
    let stopped = Err(Code::SourceUnavailable);
    for _ in 0..50 {
        assert_eq!(house.gets(search(OPEN)).await, stopped);
    }
    assert_eq!(house.log.tries.load(Ordering::SeqCst), 1);
    let full = StorageState::NotSaved(StoreError::DiskFull);
    assert_eq!(*state.borrow_and_update(), full);
    sleep_until(Instant::now() + AGAIN * 3 + SECOND).await;
    assert_eq!(house.log.tries.load(Ordering::SeqCst), 4);
    assert_eq!(*state.borrow_and_update(), full);
    assert_eq!(house.begun(), 0);

    *house.log.record.lock().unwrap() = Mood::Works;
    state
        .wait_for(|state| *state == StorageState::Works)
        .await
        .unwrap();
    assert_eq!(house.log.decisions(), [refused(Reason::Stopped)]);
    assert_eq!(house.gets(search(OPEN)).await, Ok(YES.into()));
}

/// It may come back hours later, and what it was told first must not stand there as if the answer had left.
#[tokio::test(start_paused = true)]
async fn a_disk_that_hangs_keeps_the_answer_back_and_says_so_in_the_end() {
    let house = House::new(|_| yes());
    let open = Log::hold(&house.log.conclude);
    let answer = house.call(search(OPEN));
    house.log.reached().await;
    advance(SECOND * 5).await;
    let error = answer.await.unwrap().unwrap_err();
    assert_eq!(error.code, Code::SourceUnavailable);
    let broken = StorageState::NotSaved(StoreError::NotWritable);
    assert_eq!(*house.door.journal.state().borrow(), broken);
    assert_eq!(house.log.decisions(), [Decision::NotAnswered]);
    drop(open);
    let mut state = house.door.journal.state();
    state
        .wait_for(|state| *state == StorageState::Works)
        .await
        .unwrap();
    assert_eq!(house.log.decisions(), [Decision::NotAnswered]);
    assert_eq!(
        house.log.ends.lock().unwrap().len(),
        2,
        "the late one, and the truth"
    );
}

#[tokio::test(start_paused = true)]
async fn after_the_end_nobody_writes_any_more() {
    let house = House::new(|_| yes());
    house.door.journal.close().await;
    assert_eq!(house.gets(search(OPEN)).await, Err(Code::SourceUnavailable));
    assert_eq!(house.log.tries.load(Ordering::SeqCst), 0);
}

/// Of what was asked, the log keeps as much as it does of a call that is fine.
#[tokio::test(start_paused = true)]
async fn a_call_that_asks_too_much_does_not_fill_the_log() {
    let house = House::new(|_| yes());
    let many = |many: usize, text: &str| Call::SchemaDescribe {
        source: OPEN,
        names: vec![text.into(); many],
    };
    assert_eq!(house.gets(many(MOST_NAMES, "orders")).await, Ok(YES.into()));
    for call in [
        many(MOST_NAMES + 1, ""),
        many(MOST_NAMES, &"ế".repeat(100)),
        many(1, &"ế".repeat(100_000)),
        // Six times as long in the log.
        many(MOST_NAMES, &"\u{1}".repeat(7)),
        many(1, &"\u{1}\"".repeat(MOST_TEXT / 3)),
        too_long(),
    ] {
        assert_eq!(house.gets(call).await, Err(Code::NotAllowed));
    }
    for entry in &*house.log.calls.lock().unwrap() {
        let length = serde_json::to_string(&entry.asked).unwrap().len();
        let most = MOST_TEXT + 3 * MOST_NAMES + 100;
        assert!(length <= most, "{length}");
    }
}
