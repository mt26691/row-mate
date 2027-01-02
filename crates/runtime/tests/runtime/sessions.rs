//! A connection that nobody wants any more goes, and the interface always knows whether there is one (SRC-2, TAB-2).

use std::sync::Arc;
use std::time::Duration;

use tandem_connector_api::Connector;
use tandem_core::{
    CancelReason, Command, Environment, Extent, PasswordChange, PasswordState, Progress, RunEnd,
    RunError, RunId, RunState, Secret, SessionState, SourceConfig, SourceId, TabId,
};
use tandem_testkit::{FakeConnector, script};
use tokio::sync::Semaphore;
use tokio::time::Instant;

use crate::odd::{Odd, Way};
use crate::support::{App, FakeStore, Lock, config, stored};

const ALL: RunEnd = RunEnd::Succeeded(Extent::All);
const SECOND: Duration = Duration::from_secs(1);

fn world() -> (FakeConnector, App) {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(1));
    fake.on("SELECT 2", script().rows(1).wait(60 * SECOND).rows(1));
    fake.on("SELECT 3", script().rows(25_000));
    let app = app(Arc::new(fake.clone()));
    (fake, app)
}

/// With two sources.
fn app(connector: Arc<dyn Connector>) -> App {
    let store = FakeStore::holding(stored(1, PasswordState::NotGiven));
    let other = stored(2, PasswordState::NotGiven);
    store.sources.lock().unwrap().insert(other.id, other);
    App::with(connector, Arc::new(store))
}

fn change(config: SourceConfig, password: PasswordChange) -> Command {
    Command::ChangeSource {
        source: SourceId::new(1),
        name: "stored".into(),
        environment: Environment::Local,
        config,
        password,
    }
}

impl App {
    /// What was told about the connection of this tab, in this order, and without what was no news.
    fn told(&self, of: TabId) -> Vec<bool> {
        let told = self.heard.iter().filter_map(|(_, heard)| match heard {
            Command::SessionChanged { tab, open } if *tab == of => Some(*open),
            _ => None,
        });
        let mut told: Vec<_> = told.collect();
        told.dedup();
        told
    }

    async fn ran(&mut self, text: &str) -> TabId {
        let tab = self.tab(text);
        let run = self.run(tab);
        assert_eq!(self.until_over(run).await, ALL);
        tab
    }

    /// There is a connection for each tab that says so, and no other.
    fn says_the_truth(&self, fake: &FakeConnector) {
        let tabs = self.workspace.tabs().iter();
        let with = tabs.filter(|tab| self.workspace.session(tab.id).is_some());
        assert_eq!(with.count(), fake.open_sessions(), "{:#?}", self.heard);
    }
}

fn elsewhere(tab: TabId) -> Command {
    let source = SourceId::new(2);
    Command::SetTabSource { tab, source }
}

/// The three ways to let go of a connection.
fn ways() -> [fn(TabId) -> Command; 3] {
    [
        |tab| Command::CloseTab { tab },
        elsewhere,
        |tab| Command::EndSession { tab },
    ]
}

#[tokio::test(start_paused = true)]
async fn a_tab_that_is_done_leaves_no_connection() {
    for way in ways() {
        let (fake, mut app) = world();
        let (tab, other) = (app.ran("SELECT 1").await, app.ran("SELECT 1").await);
        assert_eq!(app.told(tab), [true]);
        assert_eq!(app.workspace.session(tab), Some(SessionState::Current));
        app.press(way(tab));
        app.until(|app| app.told(tab) == [true, false]).await;
        assert_eq!(fake.open_sessions(), 1, "the other tab keeps its own");
        assert_eq!(app.workspace.session(tab), None);
        assert_eq!(app.told(other), [true]);
        app.says_the_truth(&fake);
    }
}

#[tokio::test(start_paused = true)]
async fn a_connection_goes_at_once_with_the_run_that_uses_it() {
    for way in [ways()[0], ways()[1]] {
        for text in ["SELECT 2", "SELECT 3"] {
            let (fake, mut app) = world();
            let tab = app.tab(text);
            let run = app.run(tab);
            let at_work = |app: &App| {
                let state = &app.workspace.run(run).unwrap().state;
                matches!(state, RunState::Streaming | RunState::Paused { .. })
            };
            app.until(at_work).await;
            app.listen_for(SECOND).await;
            app.press(way(tab));
            let start = Instant::now();
            app.until(|app| app.told(tab) == [true, false]).await;
            assert!(start.elapsed() < SECOND);
            assert_eq!(fake.open_sessions(), 0);
            app.until_over(run).await;
        }
    }
}

/// "A run that is still on it ends first."
#[tokio::test(start_paused = true)]
async fn ending_a_connection_cancels_nothing() {
    let (fake, mut app) = world();
    let tab = app.tab("SELECT 2");
    let run = app.run(tab);
    app.until_state(run, RunState::Streaming).await;
    app.press(Command::EndSession { tab });
    app.listen_for(SECOND).await;
    assert_eq!((app.told(tab), fake.open_sessions()), (vec![true], 1));
    assert_eq!(app.until_over(run).await, ALL);
    app.until(|app| app.told(tab) == [true, false]).await;
    assert_eq!(fake.open_sessions(), 0);

    let again = app.run(tab);
    app.until_state(again, RunState::Streaming).await;
    assert_eq!(app.told(tab), [true, false, true]);
    assert_eq!(app.workspace.session(tab), Some(SessionState::Current));
}

/// The human closes the tab while it connects, or while it waits for a password.
#[tokio::test(start_paused = true)]
async fn a_connection_that_comes_too_late_does_not_stay() {
    for way in [ways()[0], ways()[1]] {
        let (fake, mut app) = world();
        fake.on_connect(script().wait(SECOND));
        let tab = app.tab("SELECT 1");
        let run = app.run(tab);
        app.listen_for(SECOND / 2).await;
        app.press(way(tab));
        app.until_over(run).await;
        app.listen_for(10 * SECOND).await;
        assert_eq!(app.told(tab), [false], "asked for, and there is none");
        assert_eq!(fake.open_sessions(), 0);
    }
    let (fake, mut app) = world();
    fake.on_connect(script().wait(SECOND));
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    app.press(Command::EndSession { tab });
    assert_eq!(app.until_over(run).await, ALL, "the human wants the rows");
    app.until(|app| app.told(tab).ends_with(&[true, false]))
        .await;
    assert_eq!(fake.open_sessions(), 0);
}

/// The run is not even at the door yet, and whoever closes finds nothing to close.
#[tokio::test(start_paused = true)]
async fn a_connection_that_was_ended_before_it_was_opened_goes_after_its_run() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(1));
    let splitting = Arc::new(Lock::default());
    let way = Way::BlocksInSplit(splitting.clone());
    let mut app = app(Arc::new(Odd::new(&fake, way)));
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    splitting.reached().await;
    app.press(Command::EndSession { tab });
    while app.told(tab) != [false] {
        app.listen_really(Duration::from_millis(1)).await;
    }
    splitting.open();
    assert_eq!(app.until_over(run).await, ALL);
    app.until(|app| app.told(tab) == [false, true, false]).await;
    assert_eq!(fake.open_sessions(), 0);
}

/// Otherwise a connection stays for up to 5 seconds, for a next statement that never comes.
#[tokio::test(start_paused = true)]
async fn a_closed_tab_does_not_wait_for_a_late_cancel() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(1).wait(60 * SECOND));
    let never = Arc::new(Semaphore::new(0));
    let way = Way::CancelsLate(never);
    let mut app = app(Arc::new(Odd::new(&fake, way)));
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    app.until_state(run, RunState::Streaming).await;
    app.press(Command::CloseTab { tab });
    let start = Instant::now();
    app.until_over(run).await;
    app.until(|app| app.told(tab) == [true, false]).await;
    assert!(start.elapsed() < SECOND, "{:?}", start.elapsed());
    assert_eq!(fake.open_sessions(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_lost_or_given_up_connection_is_told() {
    let (fake, mut app) = world();
    let tab = app.tab("SELECT 2");
    let run = app.run(tab);
    app.until_state(run, RunState::Streaming).await;
    fake.lose_connections();
    let end = app.until_over(run).await;
    assert_eq!(end, RunEnd::Failed(RunError::ConnectionLost));
    app.until(|app| app.told(tab) == [true, false]).await;

    fake.on("SELECT 4", script().rows(1).hang());
    let tab = app.tab("SELECT 4");
    let run = app.run(tab);
    app.until_state(run, RunState::Streaming).await;
    app.cancel(run);
    let end = app.until_over(run).await;
    assert_eq!(end, RunEnd::Abandoned(Some(CancelReason::ByHuman)));
    app.until(|app| app.told(tab) == [true, false]).await;
    assert_eq!(fake.open_sessions(), 0);
}

/// Its tab would say that nothing is connected while rows arrive.
#[tokio::test(start_paused = true)]
async fn a_connection_is_told_before_its_run_begins() {
    let (_, mut app) = world();
    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    app.until_over(run).await;
    let position = |wanted: &dyn Fn(&Command) -> bool| {
        let mut heard = app.heard.iter();
        heard.position(|(_, command)| wanted(command)).unwrap()
    };
    let told = position(&|heard| matches!(heard, Command::SessionChanged { .. }));
    let started = position(&|heard| {
        let progress = Progress::Started;
        *heard == Command::RunProgress { run, progress }
    });
    assert!(told < started);
}

/// "2 tabs are still connected the old way." The next run is not, and the tab says so at every moment.
#[tokio::test(start_paused = true)]
async fn after_a_change_the_next_run_opens_another_connection() {
    let SourceConfig::Postgres(mut database) = config() else {
        panic!("not PostgreSQL")
    };
    database.database = "other".into();
    let new = PasswordChange::New(Secret::new("new"));
    for command in [
        change(SourceConfig::Postgres(database), PasswordChange::Keep),
        change(config(), new),
        change(config(), PasswordChange::Forget),
    ] {
        let (fake, mut app) = world();
        let tab = app.ran("SELECT 1").await;
        app.press(command);
        assert_eq!(app.workspace.session(tab), Some(SessionState::Outdated));
        app.listen_for(SECOND).await;
        assert_eq!(fake.open_sessions(), 1, "the human can still decide");
        let run = app.run(tab);
        assert_eq!(app.until_over(run).await, ALL);
        app.listen_for(SECOND).await;
        assert_eq!(app.workspace.session(tab), Some(SessionState::Current));
        assert_eq!((fake.connections(), fake.open_sessions()), (2, 1));
        assert!(app.told(tab).starts_with(&[true, false]));

        let run = app.run(tab);
        app.until_over(run).await;
        assert_eq!(fake.connections(), 2, "and that one stays");
    }
    // A name changes nothing.
    let (fake, mut app) = world();
    let tab = app.ran("SELECT 1").await;
    app.press(change(config(), PasswordChange::Keep));
    let run = app.run(tab);
    app.until_over(run).await;
    assert_eq!(fake.connections(), 1);
}

/// With threads that are really beside each other, because only there one can be faster than it should be.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_told_about_a_connection_is_true_at_that_moment() {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(1));
    // After a fault of a connector, nobody uses its connection again.
    fake.on("SELECT 2", script().rows(1).panic());
    let mut app = app(Arc::new(Odd::new(&fake, Way::ClosesSlowly)));
    for number in 1..=60 {
        let tab = app.tab(["SELECT 1", "SELECT 2"][number % 2]);
        let run = app.run(tab);
        // One way or the other: while it connects, while it runs, and later.
        if number % 3 > 0 {
            if number % 2 > 0 {
                app.until(|app| app.told(tab) == [true, false]).await;
                assert_eq!(fake.open_sessions(), 0, "by itself");
            }
            app.until_over(run).await;
        }
        let heard = app.heard.len();
        app.press(Command::EndSession { tab });
        let gone = app.until(|app| {
            // The last thing that was told, and not one from before.
            let mut told = app.heard[heard..].iter().rev();
            let last = told.find_map(|(_, told)| match told {
                Command::SessionChanged { tab: of, open } if *of == tab => Some(*open),
                _ => None,
            });
            last == Some(false) && app.end(run).is_some()
        });
        let gone = tokio::time::timeout(10 * SECOND, gone).await;
        gone.expect("it is told within moments");
        assert_eq!(fake.open_sessions(), 0);
        app.press(Command::CloseTab { tab });
    }
}

#[tokio::test(start_paused = true)]
async fn a_reopened_tab_gets_a_connection_of_its_own() {
    let (fake, mut app) = world();
    let tab = app.ran("SELECT 1").await;
    app.press(Command::CloseTab { tab });
    app.press(Command::ReopenTab { tab });
    let run = app.run(tab);
    assert_eq!(app.until_over(run).await, ALL);
    app.listen_for(SECOND).await;
    assert_eq!((fake.connections(), fake.open_sessions()), (2, 1));
    assert_eq!(app.workspace.session(tab), Some(SessionState::Current));
}

/// Numbers that are the same in each run, and look like chance.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: u64) -> u64 {
        // As in `xorshift64`.
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }
}

/// Whatever the human does in whatever order, once it is quiet the tabs say what the server says.
#[tokio::test(start_paused = true)]
async fn what_a_tab_says_about_its_connection_is_true() {
    for seed in 1..=60 {
        let mut dice = Dice(seed);
        let (fake, mut app) = world();
        fake.on_connect(script().wait(Duration::from_millis(20)));
        fake.on("SELECT 4", script().rows(1).lose_connection());
        fake.on("SELECT 5", script().deaf().wait(10 * SECOND));
        let mut tabs: Vec<TabId> = (1..=5)
            .map(|number| app.tab(&format!("SELECT {number}")))
            .collect();
        let mut ports = 5432..;
        for step in 0..120 {
            let tab = tabs[dice.below(tabs.len() as u64) as usize];
            let source = app.workspace.tab(tab).unwrap().source;
            match dice.below(12) {
                0..6 => {
                    try_to_run(&mut app, tab);
                }
                6 => {
                    app.press(Command::EndSession { tab });
                }
                7 => {
                    app.press(Command::CloseTab { tab });
                    if dice.below(2) == 0 {
                        app.press(Command::ReopenTab { tab });
                    } else {
                        let text = format!("SELECT {}", 1 + dice.below(5));
                        tabs.retain(|one| *one != tab);
                        tabs.push(app.tab(&text));
                    }
                }
                8 => {
                    let source = SourceId::new(3 - source.number());
                    app.press(Command::SetTabSource { tab, source });
                }
                9 => {
                    let SourceConfig::Postgres(mut config) = config() else {
                        panic!("not PostgreSQL")
                    };
                    config.port = ports.next().unwrap();
                    let config = SourceConfig::Postgres(config);
                    app.press(change(config, PasswordChange::Keep));
                }
                10 => {
                    if let Some(run) = app.workspace.tab(tab).unwrap().run
                        && app.end(run).is_none()
                    {
                        app.cancel(run);
                    }
                }
                _ => {}
            }
            if dice.below(3) == 0 {
                let time = [0, 1, 25, 700, 6_000][dice.below(5) as usize];
                app.listen_for(Duration::from_millis(time)).await;
            }
            if step % 40 == 39 {
                app.listen_for(200 * SECOND).await;
                app.says_the_truth(&fake);
            }
        }
    }
}

/// Not while it runs.
fn try_to_run(app: &mut App, tab: TabId) -> Option<RunId> {
    let before = app.workspace.tab(tab).unwrap().run;
    let is_free = before.is_none_or(|run| {
        let state = &app.workspace.run(run).unwrap().state;
        matches!(state, RunState::Finished(_) | RunState::Paused { .. })
    });
    is_free.then(|| app.run(tab))
}
