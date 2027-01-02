//! The door for agents: who gets through, and what the human has decided is on the disk.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use tandem_core::{
    AgentMode, AgentsState, AuditEntry, AuditLog, ClientId, Code, ComesBack, Command, Decision,
    Reason, Reply, Request, ResultCheck, Revision, RunError, RunId, Secret, SourceChange, SourceId,
    StorageState, StoreError, TabId, Timestamp,
};
use tandem_runtime::{
    AgentError, AgentView, Answer, Answers, Call, Content, Count, Flag, Retry, Words, new_token,
};
use tandem_testkit::{FakeConnector, script};
use tokio::runtime::Handle;
use tokio::time::sleep;

use crate::support::{App, FakeStore, Mood};

fn app(store: &Arc<FakeStore>) -> App {
    let fake = FakeConnector::new();
    fake.on("SELECT 1", script().rows(1));
    App::with(Arc::new(fake), store.clone())
}

fn every_call() -> Vec<Call> {
    let source = SourceId::new(1);
    vec![
        Call::WorkspaceContext,
        Call::SourcesList,
        Call::SchemaSearch {
            source,
            text: "orders".into(),
        },
        Call::SchemaDescribe {
            source,
            names: vec!["orders".into()],
        },
        Call::TabRead { tab: TabId::new(2) },
        Call::ResultRead {
            run: RunId::new(3),
            offset: 0,
            rows: None,
            columns: vec![],
        },
    ]
}

async fn refused(view: &AgentView, client: ClientId, why: Reason) {
    let expected = AgentError::from(why);
    for call in every_call() {
        assert_eq!(view.call(client, call).await, Err(expected.clone()));
    }
}

impl App {
    fn connect_agent(&mut self) -> (ClientId, Secret) {
        let (token, hash) = new_token().unwrap();
        let add = Command::AddClient {
            name: "an agent".into(),
            token: hash,
        };
        match self.press(add) {
            Reply::ClientAdded(client) => (client, token),
            other => panic!("{other:?}"),
        }
    }

    fn let_agents_see(&mut self, source: SourceId) {
        self.press(Command::SetAgentMode {
            source,
            mode: AgentMode::Draft,
            for_production: false,
        });
    }
}

#[tokio::test(start_paused = true)]
async fn a_token_is_known_from_the_moment_on_in_which_it_is_made_until_it_is_revoked() {
    let mut app = app(&Arc::default());
    let view = app.runtime().agent_view();
    let (client, token) = app.connect_agent();
    assert_eq!(view.identify(&token), Ok(client));

    let (stranger, _) = new_token().unwrap();
    let unknown: AgentError = Reason::UnknownClient.into();
    assert_eq!(view.identify(&stranger), Err(unknown.clone()));
    assert_eq!(view.identify(&Secret::new("")), Err(unknown.clone()));

    let (new, hash) = new_token().unwrap();
    app.press(Command::ChangeClient {
        client,
        name: "an agent".into(),
        token: Some(hash),
    });
    assert_eq!(view.identify(&token), Err(unknown.clone()));
    assert_eq!(view.identify(&new), Ok(client));

    app.press(Command::ClientRevoked { client });
    assert_eq!(view.identify(&new), Err(unknown));
    refused(&view, client, Reason::UnknownClient).await;
}

/// It must not look as if it worked.
#[tokio::test(start_paused = true)]
async fn nothing_is_answered_before_it_is_built() {
    let mut app = app(&Arc::default());
    let (client, _) = app.connect_agent();
    app.let_agents_see(SourceId::new(1));
    let view = app.runtime().agent_view();
    refused(&view, client, Reason::NotBuilt).await;
}

#[tokio::test(start_paused = true)]
async fn while_agents_are_paused_they_hear_that_and_nothing_else() {
    let mut app = app(&Arc::default());
    let (client, token) = app.connect_agent();
    let view = app.runtime().agent_view();
    app.press(Command::PauseAgents { pause: true });
    assert_eq!(view.identify(&token), Ok(client));
    refused(&view, client, Reason::Paused).await;
    // That agents are paused is nothing for somebody who is none.
    let (stranger, _) = new_token().unwrap();
    let unknown = Reason::UnknownClient;
    assert_eq!(view.identify(&stranger), Err(unknown.clone().into()));
    refused(&view, ClientId::new(77), unknown).await;
    app.press(Command::PauseAgents { pause: false });
    refused(&view, client, Reason::NotBuilt).await;
}

/// Somebody with a good token must not hear that it is a wrong one.
#[tokio::test(start_paused = true)]
async fn without_an_interface_nobody_is_called_a_stranger() {
    let mut app = app(&Arc::default());
    let (client, token) = app.connect_agent();
    let view = app.runtime().agent_view();
    drop(app.runtime.take());
    let error = view.identify(&token).unwrap_err();
    assert_eq!(error.code, Code::SourceUnavailable);
    refused(&view, client, Reason::Stopped).await;

    let parts = tandem_runtime::Parts {
        postgres: Arc::new(FakeConnector::new()),
        store: Arc::new(FakeStore::default()),
        ids: app.ids.clone(),
    };
    let (new, _answers): (_, Answers) = tandem_runtime::Runtime::start(&Handle::current(), parts);
    let error = new.agent_view().identify(&token).unwrap_err();
    assert_eq!(error.code, Code::SourceUnavailable, "before the first one");
}

#[tokio::test(start_paused = true)]
async fn while_the_clients_cannot_be_read_nobody_is_called_a_stranger_either() {
    let store = Arc::new(FakeStore::default());
    let mut first = app(&store);
    let (client, token) = first.connect_agent();
    first.runtime().closer().close().await;
    *store.agents_read.lock().unwrap() = Mood::Refuses;

    let next = app(&store);
    let view = next.runtime().agent_view();
    assert_eq!(view.identify(&token), Err(Reason::Stopped.into()));
    refused(&view, client, Reason::Stopped).await;
}

/// The thread of the interface does nothing here but wait for the other one.
#[test]
fn an_agent_is_answered_while_the_interface_is_busy() {
    let tokio = tokio::runtime::Runtime::new().unwrap();
    let fake = Arc::new(FakeConnector::new());
    let mut app = App::on(tokio.handle(), fake, Arc::default());
    let (client, token) = app.connect_agent();
    let view = app.runtime().agent_view();
    let handle = tokio.handle().clone();
    let other = thread::spawn(move || {
        assert_eq!(view.identify(&token), Ok(client));
        handle.block_on(view.call(client, Call::WorkspaceContext))
    });
    assert_eq!(other.join().unwrap(), Err(Reason::NotBuilt.into()));
}

/// Half a second of pause, as for a text, would be half a second in which a crash brings a revoked agent back.
#[tokio::test(start_paused = true)]
async fn what_is_decided_about_agents_is_saved_at_once() {
    let store = Arc::new(FakeStore::default());
    let mut app = app(&store);
    let (client, _) = app.connect_agent();
    sleep(Duration::from_millis(1)).await;
    let saved = || store.agents.lock().unwrap().clone();
    assert!(saved()[0].clients.contains_key(&client));
    app.press(Command::ClientRevoked { client });
    sleep(Duration::from_millis(1)).await;
    assert!(saved()[1].clients.is_empty());
    assert!(!*store.misled.lock().unwrap());
}

#[tokio::test(start_paused = true)]
async fn agents_are_stopped_while_their_rules_cannot_be_saved_and_go_on_by_themselves() {
    let store = Arc::new(FakeStore::default());
    let mut app = app(&store);
    let (client, token) = app.connect_agent();
    app.listen_for(Duration::from_secs(1)).await;
    store.set_disk(Mood::IsFull);
    app.press(Command::PauseAgents { pause: true });
    app.press(Command::PauseAgents { pause: false });
    app.until(|app| app.workspace.agents_state() != AgentsState::Allowed)
        .await;
    let full = StoreError::DiskFull;
    assert_eq!(app.workspace.agents_state(), AgentsState::Stopped(full));
    let view = app.runtime().agent_view();
    assert_eq!(view.identify(&token), Ok(client));
    refused(&view, client, Reason::Stopped).await;

    store.set_disk(Mood::Works);
    app.until(|app| app.workspace.agents_state() == AgentsState::Allowed)
        .await;
    let saved = store.agents.lock().unwrap().last().cloned().unwrap();
    assert_eq!((saved.clients.len(), saved.paused), (1, false));
    let told = app.heard.iter().filter_map(|(_, command)| match command {
        Command::AgentStorageChanged(state) => Some(*state),
        _ => None,
    });
    let expected = [StorageState::NotSaved(full), StorageState::Works];
    assert_eq!(told.collect::<Vec<_>>(), expected);
}

/// It was true for the workspace, and not for the disk.
#[tokio::test(start_paused = true)]
async fn what_was_revoked_is_named_until_the_disk_has_it() {
    let store = Arc::new(FakeStore::default());
    let mut app = app(&store);
    let (client, _) = app.connect_agent();
    app.listen_for(Duration::from_secs(1)).await;
    store.set_disk(Mood::IsFull);
    app.press(Command::ClientRevoked { client });
    let named = [ComesBack::Client("an agent".into())];
    assert_eq!(app.workspace.comes_back(), named, "nobody has tried it yet");
    app.until(|app| app.workspace.agents_state() != AgentsState::Allowed)
        .await;
    assert_eq!(app.workspace.comes_back(), named);

    // It goes on trying, and the human can ask for it.
    let full = StorageState::NotSaved(StoreError::DiskFull);
    assert_eq!(app.runtime().save_agents_again().await, full);
    store.set_disk(Mood::Works);
    assert_eq!(app.runtime().save_agents_again().await, StorageState::Works);
    app.until(|app| app.workspace.agents_state() == AgentsState::Allowed)
        .await;
    assert!(app.workspace.comes_back().is_empty());
    let commands = || app.heard.iter().map(|(_, command)| command);
    let works = Command::AgentStorageChanged(StorageState::Works);
    let works = commands().rposition(|command| *command == works);
    let saved = commands().rposition(|command| matches!(command, Command::AgentsSaved(_)));
    assert!(saved < works, "nobody hears that it works before it has");
    assert!(!*store.misled.lock().unwrap());
}

/// Nobody is asked about something that the next start would know, or that the disk never had.
#[tokio::test(start_paused = true)]
async fn after_an_error_only_what_is_not_there_is_named() {
    let store = Arc::new(FakeStore::default());
    let mut app = app(&store);
    let (client, _) = app.connect_agent();
    app.listen_for(Duration::from_secs(1)).await;
    let pause = |pause| Command::PauseAgents { pause };
    let stopped = |app: &App| app.workspace.agents_state() != AgentsState::Allowed;

    store.set_disk(Mood::IsFull);
    for paused in [true, false] {
        app.press(pause(paused));
        // It was tried at once, and not with the next try after an error.
        app.listen_for(Duration::from_secs(1)).await;
        assert!(stopped(&app));
        assert_eq!(app.workspace.comes_back().is_empty(), !paused);
        assert!(app.workspace.is_forgotten().is_empty());
    }

    // It says no, and has it all the same.
    store.set_disk(Mood::FailsAfterwards);
    app.press(Command::ClientRevoked { client });
    app.listen_for(Duration::from_secs(1)).await;
    assert!(stopped(&app));
    assert!(app.workspace.comes_back().is_empty());

    // Nobody can look, so it could be anything.
    store.set_disk(Mood::Refuses);
    *store.agents_read.lock().unwrap() = Mood::Refuses;
    app.press(pause(true));
    app.listen_for(Duration::from_secs(6)).await;
    assert_eq!(app.workspace.comes_back(), [ComesBack::AllOfThem]);
    store.set_disk(Mood::Works);
    *store.agents_read.lock().unwrap() = Mood::Works;
    app.until(|app| app.workspace.comes_back().is_empty()).await;
    assert!(!*store.misled.lock().unwrap());
}

/// Whoever quits right after it waits for this answer, and asks if it is a bad one or does not come soon.
#[tokio::test(start_paused = true)]
async fn what_was_decided_before_somebody_asks_is_saved_if_the_answer_is_good() {
    for (mood, answer) in [
        (Mood::Works, StorageState::Works),
        (Mood::IsFull, StorageState::NotSaved(StoreError::DiskFull)),
    ] {
        let store = Arc::new(FakeStore::default());
        let mut app = app(&store);
        let (client, _) = app.connect_agent();
        app.listen_for(Duration::from_secs(1)).await;
        assert!(app.workspace.comes_back().is_empty());
        store.set_disk(mood);
        app.press(Command::ClientRevoked { client });
        assert_eq!(app.runtime().save_agents_again().await, answer);
        let stored = store.agents.lock().unwrap().last().cloned().unwrap();
        let is_saved = answer == StorageState::Works;
        assert_eq!(stored.clients.is_empty(), is_saved);
        // The workspace hears it a moment later.
        app.listen_for(Duration::from_secs(1)).await;
        assert_eq!(app.workspace.comes_back().is_empty(), is_saved);
    }
}

/// While the disk takes its time, the human can change their mind again and again.
#[test]
fn each_state_that_reaches_the_disk_is_told_or_a_later_one_is() {
    let tokio = tokio::runtime::Runtime::new().unwrap();
    let store = Arc::new(FakeStore::default());
    let fake = Arc::new(FakeConnector::new());
    let mut app = App::on(tokio.handle(), fake, store.clone());
    tokio.block_on(async {
        let (client, _) = app.connect_agent();
        for _ in 0..200 {
            app.press(Command::PauseAgents { pause: true });
            app.press(Command::PauseAgents { pause: false });
        }
        app.press(Command::ClientRevoked { client });
        let is_last = |command: &Command| matches!(command, Command::AgentsSaved(saved) if saved.clients.is_empty());
        app.until(|app| app.heard.iter().any(|(_, command)| is_last(command)))
            .await;
    });
    assert!(
        store
            .agents
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .clients
            .is_empty()
    );
}

fn call(client: ClientId, at: i64) -> AuditEntry {
    AuditEntry {
        at: Timestamp::from_micros(at),
        client,
        name: "an agent".into(),
        asked: Request::SourcesList,
        source: None,
        statement: None,
        class: None,
        decision: Decision::Refused(Reason::NotBuilt),
        took: Duration::from_millis(1),
    }
}

#[tokio::test(start_paused = true)]
async fn what_an_agent_did_can_be_read() {
    let store = Arc::new(FakeStore::default());
    let app = app(&store);
    let (one, other) = (ClientId::new(1), ClientId::new(2));
    for (client, at) in [(one, 1), (other, 2), (one, 3), (one, 4)] {
        store.record(&call(client, at)).unwrap();
    }
    let runtime = app.runtime();
    let last = runtime.last_calls(one, 2).await.unwrap();
    assert_eq!(last, [call(one, 4), call(one, 3)]);
    let since = Timestamp::from_micros(3);
    assert_eq!(runtime.calls_since(one, since).await, Ok(2));
    assert_eq!(runtime.calls_since(other, since).await, Ok(0));
    for mood in [Mood::Refuses, Mood::Panics] {
        *store.agents_read.lock().unwrap() = mood;
        let error = Err(StoreError::NotReadable);
        assert_eq!(runtime.last_calls(one, 2).await, error);
        assert_eq!(
            runtime.calls_since(one, since).await,
            Err(StoreError::NotReadable)
        );
    }
}

/// Otherwise the folder of the app stays locked for whoever opens it next.
#[tokio::test(start_paused = true)]
async fn at_the_end_nobody_holds_the_store_any_more() {
    let store = Arc::new(FakeStore::default());
    let app = app(&store);
    let held = Arc::downgrade(&store);
    drop(store);
    let runtime = app.runtime();
    assert_eq!(runtime.last_calls(ClientId::new(1), 2).await, Ok(vec![]));
    runtime.closer().close().await;
    // Lets what has just said that it is over get there.
    sleep(Duration::from_millis(1)).await;
    assert!(held.upgrade().is_none());
    let error = StoreError::NotReadable;
    assert_eq!(runtime.last_calls(ClientId::new(1), 2).await, Err(error));
}

/// The app can end in the same moment.
#[tokio::test(start_paused = true)]
async fn the_last_decision_is_saved_when_the_app_ends() {
    let store = Arc::new(FakeStore::default());
    let mut first = app(&store);
    let (client, token) = first.connect_agent();
    first.runtime().closer().close().await;

    let next = app(&store);
    assert_eq!(next.runtime().agent_view().identify(&token), Ok(client));
    assert_eq!(next.workspace.clients().count(), 1);
}

/// Nobody asked it to, so nobody has to hear of it.
#[tokio::test(start_paused = true)]
async fn without_agents_nothing_is_saved_about_them() {
    let store = Arc::new(FakeStore::default());
    store.set_disk(Mood::Refuses);
    let mut app = app(&store);
    app.listen_for(Duration::from_secs(60)).await;
    sleep(Duration::from_secs(60)).await;
    assert!(store.agent_tries.lock().unwrap().is_empty());
    assert_eq!(app.workspace.agents_state(), AgentsState::Allowed);
}

/// Until T314 and T315. A question that stays open would say "a moment, please" for ever.
#[tokio::test(start_paused = true)]
async fn what_nobody_can_check_yet_is_said_to_have_failed() {
    let mut app = app(&Arc::default());
    let source = SourceId::new(1);
    app.let_agents_see(source);
    app.until(|app| {
        !app.workspace
            .masked_columns(source)
            .unwrap()
            .is_being_read()
    })
    .await;
    let masked = app.workspace.masked_columns(source).unwrap();
    assert!(masked.known().is_none());
    assert!(matches!(masked.error(), Some(RunError::Connect(_))));

    let tab = app.tab("SELECT 1");
    let run = app.run(tab);
    let failed = |app: &App| app.workspace.run(run).unwrap().check == ResultCheck::Failed;
    app.until(failed).await;
    app.until_over(run).await;
    app.press(Command::CheckResult { run });
    assert!(!failed(&app));
    app.until(failed).await;
    let asked = app.heard.iter().filter(|(_, command)| {
        matches!(
            command,
            Command::SourceChanged {
                change: SourceChange::MaskedColumns { .. },
                ..
            }
        )
    });
    assert_eq!(asked.count(), 1);
}

/// Whatever a value has in it, it stays one text.
#[test]
fn an_answer_is_json_in_the_order_in_which_it_was_written() {
    let odd: &'static str = "\"}],\n\u{0}\u{2028}\\ é";
    let answer = Answer::new([
        ("status", "ready".into()),
        ("run", RunId::new(u64::MAX).into()),
        ("rows", vec![vec![odd, ""], vec![]].into()),
        ("count", Count::from(Revision::new(u64::MAX)).into()),
        ("note", None::<Words>.into()),
        (
            "more",
            Content::object([("a", Flag::Yes.into()), (odd, Count::of(&[()]).into())]),
        ),
        ("none", Content::object([])),
    ]);
    let json: serde_json::Value = serde_json::from_str(answer.as_json()).unwrap();
    let expected = serde_json::json!({
        "status": "ready",
        "run": format!("run_{}", u64::MAX),
        "rows": [[odd, ""], []],
        "count": u64::MAX,
        "note": null,
        "more": { "a": true, odd: 1 },
        "none": {},
    });
    assert_eq!(json, expected);
    let place = |key: &str| answer.as_json().find(key).unwrap();
    assert!(place("status") < place("rows") && place("rows") < place("note"));
    assert!(!format!("{answer:?}").contains("ready"));
}

#[test]
fn an_error_has_the_form_of_the_protocol() {
    let error = AgentError::from(Reason::BeingChecked);
    assert_eq!(error.retry, Retry::Now);
    let json = serde_json::to_value(&error).unwrap();
    assert_eq!(json["code"], "not_checked_yet");
    assert_eq!(json["retry"], "now");
    assert!(json["message"].is_string() && json["hint"].is_string());
    let json = serde_json::to_value(AgentError::from(Reason::Stopped)).unwrap();
    assert_eq!(json["retry"], "after_change");
}
