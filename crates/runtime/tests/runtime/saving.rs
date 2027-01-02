//! Tabs are on the disk half a second after a key, and the human knows when they are not.

use std::sync::Arc;
use std::time::Duration;

use tandem_core::{
    Command, Effect, GroupName, NoRun, PasswordState, Revision, Side, Source, SourceChange,
    SourceId, StorageState, StoreError, StoredSources, StoredWorkspace, Tab, TabId, Unreadable,
    UnreadableSource,
};
use tandem_testkit::{FakeConnector, Watch, script};
use tokio::time::{Instant, sleep, timeout};

use crate::support::{App, FakeStore, Lock, Mood, stored};

const FULL: StorageState = StorageState::NotSaved(StoreError::DiskFull);
const NOT_WRITABLE: StorageState = StorageState::NotSaved(StoreError::NotWritable);

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

pub fn typed(text: &str) -> Effect {
    let tab = Tab {
        id: TabId::new(7),
        source: SourceId::new(1),
        title: None,
        from_text: None,
        side: Side::Left,
        text: text.into(),
        revision: Revision::FIRST,
        run: None,
        no_run: NoRun::Never,
        opened_by: None,
    };
    Effect::SaveWorkspace(Arc::new(StoredWorkspace {
        tabs: vec![tab.into()],
        ..StoredWorkspace::default()
    }))
}

fn app(store: &Arc<FakeStore>) -> App {
    App::with(Arc::new(FakeConnector::new()), store.clone())
}

impl App {
    fn types(&mut self, text: &str) {
        self.runtime.as_mut().unwrap().carry_out(vec![typed(text)]);
    }

    /// What was told about the disk until now.
    async fn storage(&mut self) -> Vec<StorageState> {
        while let Ok(Some(_)) = timeout(Duration::ZERO, self.hear()).await {}
        let told = self.heard.iter().filter_map(|(_, command)| match command {
            Command::StorageChanged(state) => Some(*state),
            _ => None,
        });
        told.collect()
    }
}

impl FakeStore {
    /// The texts that were saved, and how long after `start`.
    fn texts(&self, start: Instant) -> Vec<(u64, String)> {
        assert!(!*self.misled.lock().unwrap());
        let saves = self.saves.lock().unwrap();
        let text = |saved: &StoredWorkspace| saved.tabs[0].text.to_string();
        saves
            .iter()
            .map(|(at, saved)| ((*at - start).as_millis() as u64, text(saved)))
            .collect()
    }

    fn last_text(&self) -> String {
        let saves = self.saves.lock().unwrap();
        saves.last().unwrap().1.tabs[0].text.to_string()
    }
}

#[tokio::test(start_paused = true)]
async fn half_a_second_after_a_key_everything_typed_is_saved_once() {
    let store = Arc::default();
    let mut app = app(&store);
    // The start asks the disk once, and would take the first key along.
    sleep(ms(1)).await;
    let start = Instant::now();
    for text in ["S", "SE", "SEL"] {
        app.types(text);
        sleep(ms(100)).await;
    }
    sleep(ms(5_000)).await;
    assert_eq!(store.texts(start), [(500, "SEL".to_owned())]);

    app.types("SELE");
    sleep(ms(499)).await;
    assert_eq!(store.texts(start).len(), 1);
    sleep(ms(2)).await;
    assert_eq!(store.last_text(), "SELE");
    assert_eq!(app.storage().await, [], "nothing is wrong");
}

/// Counted from the last key, this would be saved after ten seconds.
#[tokio::test(start_paused = true)]
async fn somebody_who_never_stops_typing_is_saved_too() {
    let store = Arc::default();
    let mut app = app(&store);
    let start = Instant::now();
    let keys = 100;
    for key in 0..keys {
        app.types(&key.to_string());
        sleep(ms(100)).await;
    }
    sleep(ms(600)).await;
    let texts = store.texts(start);
    let mut next = 0;
    for (at, text) in &texts {
        // The first key that the save before had not seen.
        assert!(*at <= next * 100 + 500, "{texts:?}");
        next = text.parse::<u64>().unwrap() + 1;
    }
    assert_eq!(next, keys, "the last key is missing: {texts:?}");
    assert!(texts.len() <= 21, "not one save for each key: {texts:?}");
}

/// Never two at once, and what came in between is saved as one.
#[tokio::test(start_paused = true)]
async fn while_one_save_takes_long_only_the_newest_state_waits() {
    let store = Arc::new(FakeStore::default());
    let mut app = app(&store);
    sleep(ms(1)).await;
    let lock = Arc::new(Lock::default());
    store.set_disk(Mood::WaitsFor(lock.clone()));
    app.types("first");
    // No longer, because a thread that waits holds the clock of the test.
    sleep(ms(500)).await;
    lock.reached().await;
    for key in 0..50 {
        app.types(&format!("key {key}"));
    }
    store.set_disk(Mood::Works);
    lock.open();
    sleep(ms(600)).await;
    let texts: Vec<_> = store.texts(Instant::now() - ms(10_000));
    let texts: Vec<_> = texts.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(texts, ["first", "key 49"]);
}

#[tokio::test(start_paused = true)]
async fn trouble_is_told_once_and_so_is_its_end_each_time() {
    let store = Arc::new(FakeStore::default());
    let mut app = app(&store);
    let mut expected = Vec::new();
    for round in 0..3 {
        for (mood, told) in [(Mood::IsFull, FULL), (Mood::Refuses, NOT_WRITABLE)] {
            store.set_disk(mood);
            for key in 0..30 {
                app.types(&format!("{round} {key}"));
                sleep(ms(1_000)).await;
            }
            expected.push(told);
            assert_eq!(app.storage().await, expected);
        }
        // Nobody types or asks any more, and still it is saved when that is possible again.
        store.set_disk(Mood::Works);
        sleep(ms(5_001)).await;
        expected.push(StorageState::Works);
        assert_eq!(app.storage().await, expected);
        assert_eq!(store.last_text(), format!("{round} 29"));
    }
}

#[tokio::test(start_paused = true)]
async fn after_an_error_it_tries_again_every_five_seconds() {
    let store = Arc::new(FakeStore::default());
    store.set_disk(Mood::Refuses);
    let mut app = app(&store);
    app.types("x");
    sleep(ms(60_000)).await;
    let tries = store.tries.lock().unwrap().len();
    assert!((12..=14).contains(&tries), "{tries} in a minute");
}

/// Otherwise somebody could work for an hour before the first change shows that nothing is kept.
#[tokio::test(start_paused = true)]
async fn a_disk_that_cannot_be_written_is_known_before_the_first_key() {
    let store = Arc::new(FakeStore::default());
    store.set_disk(Mood::Refuses);
    let mut app = app(&store);
    sleep(ms(1)).await;
    assert_eq!(app.storage().await, [NOT_WRITABLE]);
    store.set_disk(Mood::Works);
    sleep(ms(5_001)).await;
    assert_eq!(app.storage().await, [NOT_WRITABLE, StorageState::Works]);
    assert_eq!(store.saves.lock().unwrap().len(), 0, "nothing to save");
}

#[tokio::test(start_paused = true)]
async fn the_human_can_ask_for_another_try_and_hears_what_came_of_it() {
    let store = Arc::new(FakeStore::default());
    let mut app = app(&store);
    let again = app.runtime().save_again().await;
    assert_eq!(again, StorageState::Works, "with nothing to save");

    store.set_disk(Mood::IsFull);
    app.types("typed");
    sleep(ms(1_000)).await;
    let asked = Instant::now();
    for _ in 0..3 {
        assert_eq!(app.runtime().save_again().await, FULL);
    }
    // Two at once, and one that nobody waits for.
    drop(app.runtime().save_again());
    store.set_disk(Mood::Works);
    let both = [app.runtime().save_again(), app.runtime().save_again()];
    for again in both {
        assert_eq!(again.await, StorageState::Works);
    }
    assert_eq!(asked.elapsed(), Duration::ZERO, "it does not wait its turn");
    assert_eq!(store.last_text(), "typed");
    assert_eq!(app.storage().await, [FULL, StorageState::Works]);

    // Nothing is left behind from the error.
    app.types("more");
    sleep(ms(501)).await;
    assert_eq!(store.last_text(), "more");
}

/// The interface names the tabs that are not in it before the human quits, so it must not say more than the disk has.
#[tokio::test(start_paused = true)]
async fn only_what_the_disk_took_counts_as_saved() {
    let store = Arc::new(FakeStore::default());
    let mut app = app(&store);
    let saved = |app: &App| {
        let saved = app.runtime().saved_tabs();
        saved.map(|saved| saved.tabs[0].text.to_string())
    };
    sleep(ms(1)).await;
    assert_eq!(saved(&app), None, "the start only asks the disk");
    app.types("first");
    sleep(ms(499)).await;
    assert_eq!(saved(&app), None);
    sleep(ms(2)).await;
    assert_eq!(saved(&app).as_deref(), Some("first"));

    store.set_disk(Mood::IsFull);
    app.types("second");
    sleep(ms(7_000)).await;
    assert_eq!(app.runtime().save_again().await, FULL);
    assert_eq!(saved(&app).as_deref(), Some("first"));

    store.set_disk(Mood::Works);
    assert_eq!(app.runtime().save_again().await, StorageState::Works);
    let now = saved(&app);
    assert_eq!(now.as_deref(), Some("second"), "as soon as it says so");
}

#[tokio::test]
async fn a_store_that_panics_is_trouble_like_any_other() {
    let store = Arc::new(FakeStore::default());
    store.set_disk(Mood::Panics);
    let mut app = app(&store);
    app.types("typed");
    assert_eq!(app.runtime().save_again().await, NOT_WRITABLE);
    store.set_disk(Mood::Works);
    assert_eq!(app.runtime().save_again().await, StorageState::Works);
    assert_eq!(store.last_text(), "typed");
}

/// Also when the test fails. Otherwise it would never end, because tokio waits for the thread that stands there.
struct OpenInTheEnd(Arc<Lock>);

impl Drop for OpenInTheEnd {
    fn drop(&mut self) {
        self.0.open();
    }
}

/// A network disk can do that. In real time, because a thread that waits holds the clock of the test.
#[tokio::test]
async fn a_disk_that_does_not_answer_is_told_and_holds_up_nobody() {
    let store = Arc::new(FakeStore::default());
    let lock = Arc::new(Lock::default());
    let _open = OpenInTheEnd(lock.clone());
    store.set_disk(Mood::WaitsFor(lock.clone()));
    let mut app = app(&store);
    app.types("typed");
    let start = Instant::now();
    let again = timeout(ms(20_000), app.runtime().save_again()).await;
    assert_eq!(again, Ok(NOT_WRITABLE));
    assert!(start.elapsed() > ms(4_000) && start.elapsed() < ms(8_000));
    assert_eq!(app.storage().await, [NOT_WRITABLE]);

    // The interface never waits, however much comes.
    let watch = Watch::start();
    for key in 0..10_000 {
        app.types(&format!("key {key}"));
    }
    let took = watch.elapsed();
    assert!(took < ms(1_000), "{took:?}");
    let (start, watch) = (Instant::now(), Watch::start());
    assert_eq!(app.runtime().save_again().await, NOT_WRITABLE);
    assert!(watch.elapsed() < ms(1_000), "there is nothing to wait for");

    store.set_disk(Mood::Works);
    lock.open();
    while app.runtime().save_again().await != StorageState::Works {
        assert!(start.elapsed() < ms(4_000), "only the next try would help");
    }
    assert_eq!(store.last_text(), "key 9999");
    assert_eq!(app.storage().await, [NOT_WRITABLE, StorageState::Works]);
}

/// No second try can begin before the first one ends. Whoever asks for it meanwhile is told what is known when patience
/// ends, and not when the disk answers, which can be never.
#[tokio::test]
async fn who_asks_for_a_try_while_one_hangs_gets_an_answer_too() {
    let store = Arc::new(FakeStore::default());
    let mut app = app(&store);
    assert_eq!(app.runtime().save_again().await, StorageState::Works);
    let lock = Arc::new(Lock::default());
    let _open = OpenInTheEnd(lock.clone());
    store.set_disk(Mood::WaitsFor(lock.clone()));
    app.types("typed");
    let start = Instant::now();
    lock.reached().await;
    for _ in 0..2 {
        let both = [app.runtime().save_again(), app.runtime().save_again()];
        for again in both {
            assert_eq!(timeout(ms(20_000), again).await, Ok(NOT_WRITABLE));
        }
    }
    assert!(start.elapsed() < ms(8_000), "{:?}", start.elapsed());

    store.set_disk(Mood::Works);
    lock.open();
    while app.runtime().save_again().await != StorageState::Works {
        assert!(start.elapsed() < ms(12_000), "the disk works again");
    }
    assert_eq!(store.last_text(), "typed");
}

/// Then the file does not hold what it held after the last save that worked, and only who reads it again knows that.
#[tokio::test(start_paused = true)]
async fn an_error_after_the_text_was_written_does_not_stay_for_ever() {
    let store = Arc::new(FakeStore::default());
    let mut app = app(&store);
    app.types("first");
    sleep(ms(501)).await;
    store.set_disk(Mood::FailsAfterwards);
    app.types("second");
    sleep(ms(501)).await;
    assert_eq!(app.storage().await, [NOT_WRITABLE]);
    assert_eq!(store.last_text(), "second", "it got there");
    store.set_disk(Mood::Works);
    app.types("third");
    assert_eq!(app.runtime().save_again().await, StorageState::Works);
    assert_eq!(store.last_text(), "third");
    assert!(!*store.misled.lock().unwrap());
}

#[derive(Clone, Copy, Debug)]
enum End {
    Close,
    Drop,
}

/// At once, and before anything that can take all of the time that the end has.
#[tokio::test(start_paused = true)]
async fn the_last_state_is_saved_when_the_app_ends() {
    for end in [End::Close, End::Drop] {
        for moment in [0, 1, 499, 500, 501, 700] {
            for disk in [Mood::Works, Mood::IsFull] {
                let case = format!("{end:?} after {moment} ms");
                let store = Arc::new(FakeStore::default());
                let fake = FakeConnector::new();
                fake.on("SELECT 1", script().deaf().wait(ms(60_000)));
                let mut app = App::with(Arc::new(fake), store.clone());
                let tab = app.tab("SELECT 1");
                app.run(tab);
                store.set_disk(disk);
                app.types("first");
                sleep(ms(300)).await;
                app.types("last");
                sleep(ms(moment)).await;
                store.set_disk(Mood::Works);
                let ended = Instant::now();
                let runtime = app.runtime.take().unwrap();
                let closer = runtime.closer();
                match end {
                    End::Close => drop(closer.close()),
                    End::Drop => drop(runtime),
                }
                let mut closed = closer.close();
                while store.saves.lock().unwrap().is_empty() || store.last_text() != "last" {
                    let over = timeout(ms(1), &mut closed).await;
                    assert!(over.is_err(), "{case}: closed without the last state");
                }
                assert!(ended.elapsed() < ms(10), "{case}: {:?}", ended.elapsed());
                let took = closed.await;
                assert_eq!(took, (), "{case}");
            }
        }
    }
}

/// The program has to end, also if the last state cannot be saved.
#[tokio::test(start_paused = true)]
async fn a_disk_that_does_not_work_does_not_hold_up_the_end() {
    for disk in [Mood::IsFull, Mood::Panics] {
        let store = Arc::new(FakeStore::default());
        store.set_disk(disk);
        let mut app = app(&store);
        app.types("typed");
        sleep(ms(700)).await;
        let start = Instant::now();
        app.runtime().closer().close().await;
        assert!(start.elapsed() < ms(100), "{:?}", start.elapsed());
        let again = app.runtime().save_again().await;
        assert_eq!(again, NOT_WRITABLE, "nobody saves any more");
    }
}

/// So many answers wait that no more fit, as when a window hangs or is gone already.
#[tokio::test(start_paused = true)]
async fn an_interface_that_does_not_listen_keeps_no_text_from_the_disk() {
    let store = Arc::new(FakeStore::default());
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(1));
    let mut app = App::with(Arc::new(fake), store.clone());
    for _ in 0..200 {
        let tab = app.tab("SELECT 1");
        app.run(tab);
    }
    store.set_disk(Mood::IsFull);
    app.types("first");
    sleep(ms(1_000)).await;
    store.set_disk(Mood::Works);
    app.types("second");
    sleep(ms(5_000)).await;
    assert_eq!(store.last_text(), "second");
    app.types("last");
    drop(app.runtime().closer().close());
    sleep(ms(1)).await;
    assert_eq!(store.last_text(), "last");
}

/// Keys, trouble, questions and the end at any moment: the last text is there, and what was told is true.
#[tokio::test(start_paused = true)]
async fn whatever_happens_the_last_text_is_saved_and_the_human_knows_the_truth() {
    let mut dice = 7_u64;
    let mut roll = |sides: u64| {
        // The constants are those of MMIX.
        dice = dice
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (dice >> 33) % sides
    };
    for round in 0..200 {
        let store = Arc::new(FakeStore::default());
        let mut app = app(&store);
        let mut last = String::new();
        for step in 0..roll(40) {
            match roll(8) {
                0 => store.set_disk(Mood::IsFull),
                1 => store.set_disk(Mood::Refuses),
                2 | 3 => store.set_disk(Mood::Works),
                4 => drop(app.runtime().save_again()),
                _ => {
                    last = format!("{round} {step}");
                    app.types(&last);
                }
            }
            sleep(ms([0, 1, 200, 499, 500, 3_000, 6_000][roll(7) as usize])).await;
        }
        let works = matches!(*store.disk.lock().unwrap(), Mood::Works);
        if roll(2) == 0 {
            sleep(ms(10_000)).await;
            let told = app.storage().await;
            let told = told.last().copied().unwrap_or_default();
            // While nobody types, nothing is at risk, and a disk that broke since then is nobody's trouble yet.
            let safe = last.is_empty() || {
                let saves = store.saves.lock().unwrap();
                saves
                    .last()
                    .is_some_and(|(_, saved)| saved.tabs[0].text == last.as_str().into())
            };
            assert!(safe || told != StorageState::Works, "{round}: {told:?}");
            assert!(!works || told == StorageState::Works, "{round}: {told:?}");
        } else {
            app.runtime().closer().close().await;
        }
        if works && !last.is_empty() {
            assert_eq!(store.last_text(), last, "{round}");
        }
        assert!(!*store.misled.lock().unwrap(), "{round}");
    }
}

fn in_group(number: u64, name: &str) -> Source {
    Source {
        group: Some(GroupName::new(name).unwrap()),
        ..stored(number, PasswordState::NotGiven)
    }
}

/// For groups. The order matters: the last state of a source has to win.
#[tokio::test(start_paused = true)]
async fn several_sources_are_saved_in_one_step_and_each_has_its_answer() {
    for (disk, saved) in [
        (Mood::Works, true),
        (Mood::Refuses, false),
        (Mood::Panics, false),
    ] {
        let store = Arc::new(FakeStore::holding(stored(1, PasswordState::NotGiven)));
        let mut app = app(&store);
        sleep(ms(1)).await;
        store.set_disk(disk);
        let unreadable = UnreadableSource {
            id: SourceId::new(9),
            name: "newer".into(),
            environment: None,
            group: None,
            why: Unreadable::Config,
        };
        let several = StoredSources {
            readable: vec![in_group(1, "test"), in_group(2, "test")],
            unreadable: vec![unreadable],
        };
        app.runtime.as_mut().unwrap().carry_out(vec![
            Effect::SaveSource(in_group(1, "first").into()),
            Effect::SaveSources(several),
            Effect::SaveSource(in_group(2, "last").into()),
        ]);
        sleep(ms(1)).await;
        app.storage().await;
        let answers: Vec<_> = app
            .heard
            .iter()
            .filter_map(|(_, command)| match command {
                Command::SourceChanged {
                    source,
                    change: SourceChange::Saved(saved),
                } => Some((source.number(), *saved)),
                _ => None,
            })
            .collect();
        assert_eq!(answers, [1, 1, 2, 9, 2].map(|id| (id, saved)));
        let group = |id| store.stored(SourceId::new(id)).and_then(|it| it.group);
        let expected = |name: &str| saved.then(|| GroupName::new(name).unwrap());
        assert_eq!((group(1), group(2)), (expected("test"), expected("last")));
    }
}
