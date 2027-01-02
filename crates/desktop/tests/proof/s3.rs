//! S3: an agent connects and sees what the person sees, masked.
//!
//! Every test is named after the feature in `knowledge/FEATURES.md` whose check it is.

use crate::app::{App, data, new_home};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};
use tandem_store::Store;
use tandem_testkit::core::{
    AgentMode, AgentStore, Environment, GivenFor, PasswordState, PostgresConfig, Source,
    SourceConfig, SourceId, SourcePolicy, SourceStore, StoredAgents, TlsMode,
};

const SOURCE: SourceId = SourceId::new(1);

/// What a person leaves behind who lets agents see a staging server.
fn home_with_a_source_in_draft() -> PathBuf {
    let source = Source {
        id: SOURCE,
        name: "orders-staging".into(),
        environment: Environment::Staging,
        config: SourceConfig::Postgres(PostgresConfig {
            host: "localhost".to_owned(),
            port: 5432,
            database: "orders".to_owned(),
            role: "tester".to_owned(),
            schema: None,
            tls: TlsMode::Off,
            authority: None,
            instance: None,
        }),
        password: PasswordState::NotGiven,
        group: None,
    };
    let policy = SourcePolicy {
        given_for: Some(GivenFor::of(&source)),
        mode: AgentMode::Draft,
        ..SourcePolicy::at_first()
    };
    let agents = StoredAgents {
        policies: BTreeMap::from([(SOURCE, policy.into())]),
        ..StoredAgents::default()
    };
    let home = new_home();
    let store = Store::open(&data(&home)).unwrap();
    store.save_source(&source).unwrap();
    store.save_agents(&agents, None).unwrap();
    home
}

#[test]
#[ignore = "run scripts/prove.sh S3"]
fn app_5_what_is_closed_to_agents_and_not_saved_is_said_and_asked_about() {
    const LINE: &str = "id:storage-says";
    let home = home_with_a_source_in_draft();
    let mut app = App::start_on_a_weak_disk(&home);
    app.until("role:treeitem within=sidebar");
    assert!(!app.is_there(LINE), "nothing is wrong yet");

    // A server that turns out to be production is closed to agents at once.
    app.drive("key secondary-1");
    app.look();
    app.drive("key shift-f10");
    app.until("role:menuitem label:Edit…");
    app.drive("click role:menuitem label:Edit…");
    app.until("id:form-unchanged");
    app.look();
    // Only now: the limit also stops the memory that the window is drawn into, and a start dies of that.
    app.break_disk(true);
    app.drive("click id:form-environment-3");
    app.drive("click id:form-save");
    let said = app.until_says(LINE, "Agents see less of orders-staging");
    assert!(said.contains("could not be saved"), "{said}");
    println!("{said}");
    app.photograph("app-5-agents-not-saved-light");
    app.drive("appearance dark");
    app.photograph("app-5-agents-not-saved-dark");

    app.press("alt+F4");
    // The other one is the source itself.
    app.until_says(
        "id:quit-question",
        "What you decided about “orders-staging” and 1 more are not saved",
    );
    println!("{}", app.until_says("id:quit-decided-0", "orders-staging"));
    app.photograph("app-5-quit-dark");
    app.drive("appearance light");
    app.photograph("app-5-quit-light");
    app.drive("click id:quit-stay");
    assert!(!app.is_there("id:quit-question"));

    app.break_disk(false);
    app.drive("click id:storage-again");
    let started = Instant::now();
    while app.is_there(LINE) {
        assert!(started.elapsed() < Duration::from_secs(20), "it stays");
        thread::sleep(Duration::from_millis(5));
    }
    // Now there is nothing to ask.
    app.press("alt+F4");
    assert!(app.end().success());
    let agents = Store::open(&data(&home)).unwrap().agents().unwrap();
    assert_eq!(agents.policies[&SOURCE].mode, AgentMode::Off);
}
