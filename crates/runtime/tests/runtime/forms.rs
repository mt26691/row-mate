use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use tandem_core::{ConnectCause, Secret, SourceConfig, TextRange};
use tandem_runtime::{
    AddressError, FoundSource, FoundSources, IgnoredFile, IgnoredWhy, SourceDraft, statement_at,
};
use tandem_testkit::{FakeConnector, connect_error, script};
use tokio::time::{Instant, sleep};

use crate::odd::{Odd, Way};
use crate::support::{App, MARKER, config};

fn draft() -> SourceDraft {
    SourceDraft {
        config: config(),
        password: Some(Secret::new("x")),
    }
}

fn odd(way: Way) -> (Odd, App) {
    let odd = Odd::new(&FakeConnector::new(), way);
    let app = App::with(Arc::new(odd.clone()), Arc::default());
    (odd, app)
}

#[tokio::test(start_paused = true)]
async fn an_address_becomes_a_draft() {
    let fake = FakeConnector::new();
    fake.on_address("postgres://tester@localhost/test", draft());
    let app = App::new(&fake);
    let read = app
        .runtime()
        .read_address("postgres://tester@localhost/test");
    assert_eq!(read.await, Ok(draft()));
    let read = app.runtime().read_address("http://example.com");
    assert_eq!(read.await, Err(AddressError::NotUnderstood));
}

#[tokio::test(start_paused = true)]
async fn sources_of_other_programs_are_found() {
    let found = FoundSources {
        sources: vec![FoundSource {
            name: "localhost / test".into(),
            place: "~/.pgpass".into(),
            draft: draft(),
        }],
        ignored: vec![IgnoredFile {
            path: "/home/user/.pg_service.conf".into(),
            why: IgnoredWhy::NotReadable,
        }],
    };
    let fake = FakeConnector::new();
    fake.set_found(found.clone());
    let app = App::new(&fake);
    assert_eq!(app.runtime().find_sources().await, found);
}

#[tokio::test(start_paused = true)]
async fn a_connection_is_tested_and_nothing_else_changes() {
    let fake = FakeConnector::new();
    fake.demand_password("right");
    fake.on_connect(script().wait(Duration::from_secs(2)));
    let app = App::new(&fake);
    let test = |password| app.runtime().test_source(config(), password);
    let report = test(Some(Secret::new("right"))).await.unwrap();
    assert_eq!(report.took.as_secs(), 2);
    for password in [None, Some(Secret::new("wrong"))] {
        let error = test(password).await.unwrap_err();
        assert_eq!(error, connect_error(ConnectCause::WrongPassword));
    }
    assert_eq!(fake.connections(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_form_that_is_closed_gives_its_question_up() {
    let (odd, app) = odd(Way::HangsInEveryForm);
    let at_work = || odd.at_work.load(Ordering::SeqCst);
    let (test, find) = (
        app.runtime().test_source(config(), None),
        app.runtime().find_sources(),
    );
    sleep(Duration::from_secs(1)).await;
    assert_eq!(at_work(), 2);
    drop((test, find));
    sleep(Duration::from_secs(1)).await;
    assert_eq!(at_work(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_form_never_waits_for_ever() {
    let (_, app) = odd(Way::HangsInEveryForm);
    let start = Instant::now();
    let error = app.runtime().test_source(config(), None).await.unwrap_err();
    assert_eq!(error.cause, ConnectCause::Other);
    assert_eq!(start.elapsed().as_secs(), 60);
    assert!(app.runtime().find_sources().await.sources.is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_connector_that_panics_answers_the_form_with_an_error() {
    let (_, app) = odd(Way::PanicsInEveryForm);
    let tested = app.runtime().test_source(config(), None).await;
    let error = tested.unwrap_err();
    assert_eq!(error.cause, ConnectCause::Other);
    assert!(!error.message.contains(MARKER), "{}", error.message);
    let read = app.runtime().read_address("postgres://localhost").await;
    assert_eq!(read, Err(AddressError::NotUnderstood));
    assert!(app.runtime().find_sources().await.sources.is_empty());
}

#[test]
fn a_form_gets_an_answer_even_if_the_threads_end() {
    let tokio = tokio::runtime::Runtime::new().unwrap();
    let odd = Odd::new(&FakeConnector::new(), Way::HangsInEveryForm);
    let app = App::on(tokio.handle(), Arc::new(odd), Arc::default());
    let test = app.runtime().test_source(config(), None);
    drop(tokio);
    let other = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    assert!(other.block_on(test).is_err());
}

#[tokio::test(start_paused = true)]
async fn the_editor_learns_where_the_statements_are() {
    let app = App::new(&FakeConnector::new());
    let text = "SELECT 'ế';\nSELECT 2";
    let found = app.runtime().statements(&config(), &text.into()).await;
    assert_eq!(found.len(), 2);
    let second = statement_at(&found, 15).unwrap();
    assert_eq!(second.range, TextRange::new(14, 22));
    assert!(app.runtime().capabilities(&config()).cancel.is_some());
}

#[tokio::test(start_paused = true)]
async fn a_broken_language_gives_the_editor_nothing_that_could_hurt_it() {
    for way in [Way::PanicsInSplit, Way::SplitsOutsideOfTheText] {
        let (_, app) = odd(way);
        let SourceConfig::Postgres(_) = config() else {
            panic!("not PostgreSQL")
        };
        let found = app.runtime().statements(&config(), &"SELECT 1".into());
        assert_eq!(found.await, []);
    }
}
