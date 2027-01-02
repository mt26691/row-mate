//! The app ends at a bad moment and starts again with what is on the disk, or with an older copy of it. A password goes
//! to nobody but the server that it was typed for.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use proptest::prelude::*;
use proptest::sample::{Index, select};
use tandem_core::{
    AgentStore, AuditEntry, AuditLog, CallId, ClientId, Command, Conclusion, Environment,
    GroupName, KeepPassword, PasswordAnswer, PasswordChange, PasswordState, Removal, Secret,
    Source, SourceConfig, SourceId, SourceStore, StoreError, StoredAgents, StoredSources,
    StoredWorkspace, Timestamp, WorkspaceId, WorkspaceStore,
};
use tandem_policy::Gate;
use tandem_testkit::script;
use tokio::runtime::Handle;

use crate::door::Door;
use crate::support::{App, FakeStore, Lock, Mood, config, stored};

const ID: SourceId = SourceId::new(7);
const HERE: &str = "localhost";
const ELSEWHERE: &str = "db.example.com";
const HOSTS: [&str; 3] = [HERE, ELSEWHERE, "other.example.com"];

/// What each server wants.
fn right(host: &str) -> String {
    format!("for {host}")
}

/// One life of the app. What outlives it is the store below. After its end nothing that it still does counts.
struct Life {
    store: Arc<FakeStore>,
    is_over: AtomicBool,
}

impl Life {
    fn starts(store: &Arc<FakeStore>, door: &Door) -> (Arc<Self>, App) {
        let life = Arc::new(Self {
            store: store.clone(),
            is_over: AtomicBool::new(false),
        });
        let app = App::over(&Handle::current(), Arc::new(door.clone()), life.clone());
        (life, app)
    }

    /// As a crash does it: nobody saves anything once more.
    fn ends(&self, app: App) {
        self.is_over.store(true, Ordering::SeqCst);
        drop(app);
    }

    /// The keychain can ask the human first, and then the app may be gone when the answer comes.
    fn when_asked(&self, mood: &std::sync::Mutex<Mood>) -> Result<(), StoreError> {
        let mood = mood.lock().unwrap().clone();
        if let Mood::WaitsFor(human) = mood {
            human.pass();
        }
        match self.is_over.load(Ordering::SeqCst) {
            true => Err(StoreError::KeychainRefused),
            false => Ok(()),
        }
    }

    fn keychain(&self) -> Result<(), StoreError> {
        self.when_asked(&self.store.keychain)
    }

    fn disk(&self) -> Result<(), StoreError> {
        self.when_asked(&self.store.disk)
    }
}

impl SourceStore for Life {
    fn sources(&self) -> Result<StoredSources, StoreError> {
        self.store.sources()
    }

    fn save_source(&self, source: &Source) -> Result<(), StoreError> {
        self.disk()?;
        self.store.save_source(source)
    }

    fn save_sources(&self, sources: &StoredSources) -> Result<(), StoreError> {
        self.disk()?;
        self.store.save_sources(sources)
    }

    fn save_password(
        &self,
        source: SourceId,
        login: &SourceConfig,
        password: &Secret,
    ) -> Result<(), StoreError> {
        self.keychain()?;
        self.store.save_password(source, login, password)
    }

    fn password(
        &self,
        source: SourceId,
        login: &SourceConfig,
    ) -> Result<Option<Secret>, StoreError> {
        self.keychain()?;
        self.store.password(source, login)
    }

    fn remove_password(&self, source: SourceId) -> Result<(), StoreError> {
        self.keychain()?;
        self.store.remove_password(source)
    }

    fn remove_source(&self, source: SourceId) -> Result<(), StoreError> {
        self.disk()?;
        self.store.remove_source(source)
    }
}

impl AgentStore for Life {
    fn agents(&self) -> Result<StoredAgents, StoreError> {
        self.store.agents()
    }

    fn save_agents(
        &self,
        now: &StoredAgents,
        before: Option<&StoredAgents>,
    ) -> Result<(), StoreError> {
        self.disk()?;
        self.store.save_agents(now, before)
    }
}

/// No agent calls in these tests.
impl AuditLog for Life {
    fn record(&self, _: &AuditEntry) -> Result<CallId, StoreError> {
        Err(StoreError::NotBuilt)
    }

    fn conclude(&self, _: CallId, _: &Conclusion) -> Result<(), StoreError> {
        Err(StoreError::NotBuilt)
    }

    fn last_calls(&self, _: ClientId, _: usize) -> Result<Vec<AuditEntry>, StoreError> {
        Err(StoreError::NotBuilt)
    }

    fn calls_since(&self, _: ClientId, _: Timestamp) -> Result<u64, StoreError> {
        Err(StoreError::NotBuilt)
    }
}

impl WorkspaceStore for Life {
    fn workspace(&self, id: WorkspaceId) -> Result<Option<StoredWorkspace>, StoreError> {
        self.store.workspace(id)
    }

    fn save_workspace(
        &self,
        now: &StoredWorkspace,
        before: Option<&StoredWorkspace>,
    ) -> Result<(), StoreError> {
        self.disk()?;
        self.store.save_workspace(now, before)
    }
}

/// A source on this computer whose password is in the keychain.
fn world() -> (Door, Arc<FakeStore>) {
    let door = Door::default();
    for host in HOSTS {
        door.demand(host, &right(host));
    }
    door.fake.on("SELECT 1", script().rows(1));
    let store = Arc::new(FakeStore::holding(stored(7, PasswordState::InKeychain)));
    store.put_password(ID, &right(HERE));
    (door, store)
}

fn to(host: &str, password: PasswordChange) -> Command {
    let SourceConfig::Postgres(mut config) = config() else {
        panic!("not PostgreSQL")
    };
    config.host = host.into();
    Command::ChangeSource {
        source: ID,
        name: "stored".into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(config),
        password,
    }
}

fn new(host: &str) -> PasswordChange {
    PasswordChange::New(Secret::new(right(host)))
}

fn keep(host: &str) -> PasswordAnswer {
    PasswordAnswer::Use {
        password: Secret::new(right(host)),
        keep: KeepPassword::InKeychain,
    }
}

fn asks(store: &FakeStore) -> Arc<Lock> {
    let human = Arc::new(Lock::default());
    store.set_keychain(Mood::WaitsFor(human.clone()));
    human
}

/// Every password says for whom it is.
fn nobody_else_got_one(door: &Door) {
    for came in door.came() {
        let password = came.password.unwrap_or_else(|| right(&came.host));
        let is_his = password.starts_with(&right(&came.host));
        assert!(is_his, "{} got the one {password}", came.host);
    }
}

const A_WHILE: Duration = Duration::from_millis(50);

/// The keychain works again, and the source is used once. Returns whether the human was asked.
async fn use_it_after_the_start(door: &Door, store: &Arc<FakeStore>) -> (Arc<Life>, App, bool) {
    store.set_keychain(Mood::Works);
    let (life, mut app) = Life::starts(store, door);
    let tab = app.tab_of(ID, "SELECT 1");
    let run = app.run(tab);
    app.until(|app| app.end(run).is_some() || app.workspace.password_question(ID).is_some())
        .await;
    nobody_else_got_one(door);
    let asked = app.workspace.password_question(ID).is_some();
    (life, app, asked)
}

#[tokio::test(start_paused = true)]
async fn a_new_host_never_gets_the_old_password_if_the_app_ends_while_the_keychain_asks() {
    let (door, store) = world();
    let human = asks(&store);
    let (life, mut app) = Life::starts(&store, &door);
    app.press(to(ELSEWHERE, new(ELSEWHERE)));
    app.listen_really(A_WHILE).await;
    life.ends(app);
    human.open();
    assert_eq!(store.stored_password(ID), Some(Secret::new(right(HERE))));
    let (_, mut app, asked) = use_it_after_the_start(&door, &store).await;
    assert!(asked);

    // Once. What is typed now takes the place of the old one, and the next start uses it.
    app.answer(ID, keep(ELSEWHERE));
    app.until(|app| app.password(ID) == PasswordState::InKeychain)
        .await;
    app.listen_really(A_WHILE).await;
    assert_eq!(
        store.stored_password(ID),
        Some(Secret::new(right(ELSEWHERE)))
    );
    drop(app);
    let (.., asked) = use_it_after_the_start(&door, &store).await;
    assert!(!asked);
}

#[tokio::test(start_paused = true)]
async fn the_same_if_the_old_password_stayed_and_the_new_one_was_typed_in_the_question() {
    let (door, store) = world();
    store.set_keychain(Mood::Refuses);
    let (life, mut app) = Life::starts(&store, &door);
    app.press(to(ELSEWHERE, PasswordChange::Keep));
    app.until(|app| app.workspace.has_left_password(ID)).await;
    let tab = app.tab_of(ID, "SELECT 1");
    let run = app.run(tab);
    app.until_asked(ID).await;
    let human = asks(&store);
    app.answer(ID, keep(ELSEWHERE));
    app.until_over(run).await;
    app.listen_really(A_WHILE).await;
    assert_eq!(
        store.stored(ID).unwrap().password,
        PasswordState::Saving,
        "the disk knows that it is on its way"
    );
    life.ends(app);
    human.open();
    let (.., asked) = use_it_after_the_start(&door, &store).await;
    assert!(asked);
}

#[tokio::test(start_paused = true)]
async fn the_same_if_the_app_ends_in_order_and_does_not_wait_for_the_keychain() {
    let (door, store) = world();
    let human = asks(&store);
    let (life, mut app) = Life::starts(&store, &door);
    app.press(to(ELSEWHERE, new(ELSEWHERE)));
    app.listen_really(A_WHILE).await;
    let closing = app.runtime().closer().close();
    app.listen_really(A_WHILE).await;
    life.ends(app);
    human.open();
    let (.., asked) = use_it_after_the_start(&door, &store).await;
    assert!(asked);
    drop(closing);
}

/// What a version before this one has written, for a new source or a copy as well as for a changed one.
#[tokio::test(start_paused = true)]
async fn a_password_that_was_on_its_way_is_not_looked_for_after_the_start() {
    let (door, store) = world();
    store.sources.lock().unwrap().get_mut(&ID).unwrap().password = PasswordState::Saving;
    let (.., asked) = use_it_after_the_start(&door, &store).await;
    assert!(asked);
    assert_eq!(*store.asked.lock().unwrap(), 0);
}

#[tokio::test(start_paused = true)]
async fn what_stayed_in_the_keychain_after_such_an_end_goes_with_the_source() {
    let (door, store) = world();
    store.sources.lock().unwrap().get_mut(&ID).unwrap().password = PasswordState::Saving;
    let (_, mut app) = Life::starts(&store, &door);
    app.press(Command::RemoveSource {
        source: ID,
        leave_password: false,
    });
    app.until(|app| app.workspace.source(ID).is_none()).await;
    assert_eq!(store.stored_password(ID), None);
}

/// A backup, a copied folder, or what an update has kept. The old file says that the keychain has the password.
#[tokio::test(start_paused = true)]
async fn an_older_copy_of_the_file_gives_the_old_host_no_newer_password() {
    let (door, store) = world();
    let mut copy = store.sources.lock().unwrap().clone();
    let (life, mut app) = Life::starts(&store, &door);
    app.press(to(ELSEWHERE, new(ELSEWHERE)));
    app.until(|app| app.password(ID) == PasswordState::InKeychain)
        .await;
    app.listen_really(A_WHILE).await;
    life.ends(app);

    // And the newer file comes back after that, and so on.
    for host in [HERE, ELSEWHERE, HERE] {
        std::mem::swap(&mut *store.sources.lock().unwrap(), &mut copy);
        let source = store.stored(ID).unwrap();
        assert_eq!(source.password, PasswordState::InKeychain);
        assert!(!store.stored_password(ID).unwrap().expose().contains(host));
        let (life, mut app, asked) = use_it_after_the_start(&door, &store).await;
        assert!(asked);
        assert_eq!(app.password(ID), PasswordState::NotGiven);

        // Once. What is typed now takes the place of the other one.
        app.answer(ID, keep(host));
        app.until(|app| app.password(ID) == PasswordState::InKeychain)
            .await;
        app.listen_really(A_WHILE).await;
        life.ends(app);
        let (life, app, asked) = use_it_after_the_start(&door, &store).await;
        assert!(!asked);
        life.ends(app);
    }
}

/// Only the disk knows where it leads.
#[tokio::test(start_paused = true)]
async fn a_password_for_a_source_that_nobody_has_used_yet_is_there_after_the_start() {
    let (door, store) = world();
    store.sources.lock().unwrap().get_mut(&ID).unwrap().password = PasswordState::NotGiven;
    store.passwords.lock().unwrap().clear();
    let (life, mut app) = Life::starts(&store, &door);
    app.press(Command::SetPassword {
        source: ID,
        password: Secret::new(right(HERE)),
    });
    app.until(|app| app.password(ID) == PasswordState::InKeychain)
        .await;
    app.listen_really(A_WHILE).await;
    life.ends(app);
    let (.., asked) = use_it_after_the_start(&door, &store).await;
    assert!(!asked);
}

// ------------------------------------------------------------ in any order

#[derive(Clone, Debug)]
enum Step {
    Change(&'static str, Then),
    Rename,
    Group,
    Run,
    Answer {
        right: bool,
        keep: KeepPassword,
    },
    AskAgain,
    DoNotConnect,
    StoreAgain,
    Type,
    Test(&'static str),
    Keychain(Does),
    Disk(Does),
    /// Lets happen what happens in this many milliseconds.
    Listen(u64),
    End {
        /// Which of the files that there ever were is there at the next start, if it is not the last one.
        older: Option<Index>,
        /// Before anything else can happen.
        is_used: bool,
    },
}

#[derive(Clone, Copy, Debug)]
enum Then {
    Keep,
    Forget,
    New,
}

#[derive(Clone, Copy, Debug)]
enum Does {
    Works,
    Refuses,
    Asks,
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let does = || select(vec![Does::Works, Does::Refuses, Does::Asks]);
    let then = select(vec![Then::Keep, Then::Forget, Then::New, Then::New]);
    let keep = select(vec![
        KeepPassword::InKeychain,
        KeepPassword::InKeychain,
        KeepPassword::ThisSession,
    ]);
    let step = prop_oneof![
        5 => (select(HOSTS.to_vec()), then).prop_map(|(host, then)| Step::Change(host, then)),
        1 => Just(Step::Rename),
        1 => Just(Step::Group),
        4 => Just(Step::Run),
        4 => (prop::bool::weighted(0.8), keep).prop_map(|(right, keep)| Step::Answer { right, keep }),
        1 => Just(Step::AskAgain),
        1 => Just(Step::DoNotConnect),
        2 => Just(Step::StoreAgain),
        1 => Just(Step::Type),
        2 => select(HOSTS.to_vec()).prop_map(Step::Test),
        4 => does().prop_map(Step::Keychain),
        2 => does().prop_map(Step::Disk),
        6 => (0..3_u64).prop_map(Step::Listen),
        3 => (any::<Option<Index>>(), prop::bool::weighted(0.8))
            .prop_map(|(older, is_used)| Step::End { older, is_used }),
    ];
    prop::collection::vec(step, 1..30)
}

/// Those who are asked by the keychain or keep the disk waiting. They answer when something else is wanted of them.
#[derive(Default)]
struct Waiting(Vec<Arc<Lock>>);

impl Waiting {
    fn let_go(&mut self) {
        self.0.drain(..).for_each(|lock| lock.open());
    }

    fn mood(&mut self, does: Does) -> Mood {
        match does {
            Does::Works => Mood::Works,
            Does::Refuses => Mood::Refuses,
            Does::Asks => {
                let lock = Arc::new(Lock::default());
                self.0.push(lock.clone());
                Mood::WaitsFor(lock)
            }
        }
    }
}

struct World {
    door: Door,
    store: Arc<FakeStore>,
    /// Each state that the file with the sources had between two steps.
    files: Vec<BTreeMap<SourceId, Source>>,
    life: Arc<Life>,
    app: App,
    keychain: Waiting,
    disk: Waiting,
}

impl World {
    fn new() -> Self {
        let (door, store) = world();
        let (life, app) = Life::starts(&store, &door);
        let first = store.sources.lock().unwrap().clone();
        Self {
            door,
            files: vec![first],
            store,
            life,
            app,
            keychain: Waiting::default(),
            disk: Waiting::default(),
        }
    }

    fn host(&self) -> String {
        let SourceConfig::Postgres(config) = &self.app.workspace.source(ID).unwrap().config else {
            panic!("not PostgreSQL")
        };
        config.host.clone()
    }

    /// Something that is too late changes nothing.
    fn press(&mut self, command: Command) {
        let envelope = self.app.ids.envelope(tandem_core::Actor::Human, command);
        if let Ok(applied) = self.app.workspace.apply(envelope, &Gate) {
            self.app
                .runtime
                .as_mut()
                .unwrap()
                .carry_out(applied.effects);
        }
    }

    fn answer(&mut self, answer: PasswordAnswer) {
        self.press(Command::AnswerPassword { source: ID, answer });
    }

    async fn play(&mut self, step: &Step) {
        match step {
            Step::Change(host, then) => self.press(to(
                host,
                match then {
                    Then::Keep => PasswordChange::Keep,
                    Then::Forget => PasswordChange::Forget,
                    Then::New => new(host),
                },
            )),
            Step::Rename => {
                let Source { config, .. } = Source::clone(self.app.workspace.source(ID).unwrap());
                self.press(Command::ChangeSource {
                    source: ID,
                    name: "another".into(),
                    environment: Environment::Local,
                    config,
                    password: PasswordChange::Keep,
                });
            }
            Step::Group => self.press(Command::SetGroup {
                sources: vec![ID],
                group: GroupName::new("prod").ok(),
            }),
            Step::Run => {
                let tab = self.app.tab_of(ID, "SELECT 1");
                self.app.run(tab);
            }
            Step::Answer {
                right: is_right,
                keep,
            } => {
                let wrong = if *is_right { "" } else { ", but wrong" };
                let password = Secret::new(right(&self.host()) + wrong);
                let keep = *keep;
                self.answer(PasswordAnswer::Use { password, keep });
            }
            Step::AskAgain => self.answer(PasswordAnswer::AskKeychainAgain),
            Step::DoNotConnect => self.answer(PasswordAnswer::DoNotConnect),
            Step::StoreAgain => self.press(Command::StorePassword { source: ID }),
            Step::Type => self.press(Command::SetPassword {
                source: ID,
                password: Secret::new(right(&self.host())),
            }),
            Step::Test(host) => {
                let of = self.app.workspace.source(ID).unwrap().clone();
                let SourceConfig::Postgres(mut config) = of.config.clone() else {
                    panic!("not PostgreSQL")
                };
                config.host = (*host).into();
                let to = SourceConfig::Postgres(config);
                // It goes on without anybody who waits for it.
                drop(self.app.runtime().test_change(of, to));
            }
            Step::Keychain(does) => {
                self.keychain.let_go();
                let mood = self.keychain.mood(*does);
                self.store.set_keychain(mood);
            }
            Step::Disk(does) => {
                self.disk.let_go();
                let mood = self.disk.mood(*does);
                self.store.set_disk(mood);
            }
            Step::Listen(time) => self.app.listen_really(Duration::from_millis(*time)).await,
            Step::End { older, is_used } => {
                self.end_and_start(older.as_ref()).await;
                if *is_used {
                    self.use_it().await;
                }
            }
        }
        let now = self.store.sources.lock().unwrap().clone();
        if self.files.last() != Some(&now) {
            self.files.push(now);
        }
    }

    async fn end_and_start(&mut self, older: Option<&Index>) {
        // From here on the old one writes nothing.
        self.life.is_over.store(true, Ordering::SeqCst);
        if let Some(older) = older {
            *self.store.sources.lock().unwrap() = older.get(&self.files).clone();
        }
        let (life, app) = Life::starts(&self.store, &self.door);
        let old = std::mem::replace(&mut self.app, app);
        std::mem::replace(&mut self.life, life).ends(old);
        self.keychain.let_go();
        self.disk.let_go();
        self.store.set_keychain(Mood::Works);
        self.store.set_disk(Mood::Works);
    }

    /// Until the server has answered or the human is asked.
    async fn use_it(&mut self) {
        let tab = self.app.tab_of(ID, "SELECT 1");
        let run = self.app.run(tab);
        self.app
            .until(|app| app.end(run).is_some() || app.workspace.password_question(ID).is_some())
            .await;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(150))]

    #[test]
    fn no_server_gets_a_password_that_was_typed_for_another(steps in steps(), older in any::<Index>()) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .start_paused(true)
            .build()
            .unwrap();
        runtime.block_on(async {
            let mut world = World::new();
            for step in &steps {
                world.play(step).await;
                nobody_else_got_one(&world.door);
            }
            for older in [None, Some(&older)] {
                world.end_and_start(older).await;
                world.use_it().await;
                nobody_else_got_one(&world.door);
            }

            // Whatever stayed in the keychain, it goes with the source.
            world.press(Command::RemoveSource { source: ID, leave_password: false });
            let app = &mut world.app;
            app.until(|app| app.workspace.removal(ID) != Some(Removal::UnderWay)).await;
            assert!(app.workspace.source(ID).is_none());
            assert_eq!(world.store.stored_password(ID), None);
        });
    }
}
