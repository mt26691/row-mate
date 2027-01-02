//! What agents get for a call that comes through, and that it has nothing in it which the human has not shared.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tandem_core::{
    AgentMode, AuditEntry, Code, Command, Decision, Environment, PasswordChange, PasswordState,
    PostgresConfig, Reason, RunId, Selection, SourceConfig, SourceId, TabId, TextRange,
};
use tandem_runtime::{AgentError, Call, CatalogScope, Visitor};
use tandem_testkit::connector_api::{
    Function, Partition, Partitions, RelationRef, Schema, TypeKind, UserType,
};
use tandem_testkit::{FakeConnector, schema_list, script, table};

use tokio::time::sleep;

use crate::support::{App, FakeStore, MARKER, config, let_see, stored};

const ONE: SourceId = SourceId::new(1);
/// Agents may not know of it, and everything in it is called like the marker.
const OFF: SourceId = SourceId::new(2);
const NEVER: u64 = 4_000_000;

/// The promise of `MCP.md`.
const MOST: usize = 16 * 1024;

impl App {
    pub async fn ask(&self, visitor: &Visitor, call: Call) -> Result<Value, AgentError> {
        let answer = self.runtime().agent_view().call(visitor, call).await?;
        let length = answer.as_json().len();
        assert!(length <= MOST, "{length}");
        Ok(serde_json::from_str(answer.as_json()).unwrap())
    }

    async fn log(&self, visitor: &Visitor) -> Vec<AuditEntry> {
        let log = self.runtime().last_calls(visitor.client(), 1_000).await;
        log.unwrap()
    }
}

fn read(tab: TabId) -> Call {
    Call::TabRead { tab, from: 0 }
}

fn search(source: SourceId, text: &str) -> Call {
    Call::SchemaSearch {
        source,
        text: text.into(),
    }
}

/// With a source that agents see, and one that they do not.
fn house() -> (App, FakeConnector) {
    let fake = FakeConnector::new();
    fake.on_any(|_| Some(script().rows(3)));
    let mut off = stored(OFF.number(), PasswordState::NotGiven);
    off.name = MARKER.into();
    let store = FakeStore::holding(stored(ONE.number(), PasswordState::NotGiven));
    store.sources.lock().unwrap().insert(OFF, off);
    let mut app = App::with(Arc::new(fake.clone()), Arc::new(store));
    app.show(ONE);
    (app, fake)
}

#[tokio::test(start_paused = true)]
async fn an_agent_sees_what_the_human_sees() {
    let (mut app, _) = house();
    let me = app.visitor();
    let first = app.tab("SELECT 1");
    app.press(Command::RenameTab {
        tab: first,
        title: Some("orders".into()),
    });
    let run = app.run(first);
    app.until_over(run).await;
    let second = app.tab("SELECT 'ế' -- a note");
    app.press(Command::SelectionChanged {
        tab: second,
        selection: Selection::Text {
            revision: app.workspace.tab(second).unwrap().revision,
            range: Some(TextRange::new(7, 12)),
        },
    });

    let sources = app.ask(&me, Call::SourcesList).await.unwrap();
    let expected = json!({ "sources": [{
        "untrusted": true,
        "id": "source_1",
        "kind": "postgres",
        "name": "stored",
        "environment": "local",
        "mode": "draft",
        "human_shares_their_work": true,
        "is_ready": true,
    }]});
    assert_eq!(sources, expected);

    let mut context = app.ask(&me, Call::WorkspaceContext).await.unwrap();
    let mut read = app.ask(&me, read(first)).await.unwrap();
    for latest in [
        &mut context["tabs"][1]["latest_run"],
        &mut read["latest_run"],
    ] {
        assert!(latest["took_ms"].take().is_u64());
    }
    let latest = json!({
        "id": run.to_string(),
        "state": "succeeded",
        "started_by": "human",
        "revision": 1,
        "rows_loaded": 3,
        "took_ms": null,
    });
    let expected = json!({
        "in_front": [second.to_string()],
        "hidden_by_the_human": [],
        "tabs": [
            {
                "untrusted": true,
                "id": second.to_string(),
                "source": "source_1",
                "title": null,
                "in_front": true,
                "revision": 1,
                "characters": 20,
                "selected_text": "'ế'",
                "latest_run": null,
            },
            {
                "untrusted": true,
                "id": first.to_string(),
                "source": "source_1",
                "title": "orders",
                "in_front": false,
                "revision": 1,
                "characters": 8,
                "selected_text": null,
                "latest_run": latest,
            },
        ],
    });
    assert_eq!(context, expected);
    let expected = json!({
        "untrusted": true,
        "tab": first.to_string(),
        "source": "source_1",
        "title": "orders",
        "revision": 1,
        "opened_by_you": false,
        "latest_run": latest,
        "characters": 8,
        "from": 0,
        "text": "SELECT 1",
    });
    assert_eq!(read, expected);
}

/// Neither its name nor a number of anything in it, and no answer that sounds different.
#[tokio::test(start_paused = true)]
async fn a_source_that_is_off_shows_in_nothing() {
    let (mut app, _) = house();
    let me = app.visitor();
    let shown = app.tab("SELECT 1");
    let hidden = app.tab_of(OFF, MARKER);
    let run = app.run(hidden);
    app.until_over(run).await;
    for call in [Call::SourcesList, Call::WorkspaceContext, read(shown)] {
        let answer = app.ask(&me, call).await.unwrap().to_string();
        for word in [
            MARKER,
            &OFF.to_string(),
            &hidden.to_string(),
            &run.to_string(),
        ] {
            assert!(!answer.contains(&format!("{word}\"")), "{word} in {answer}");
        }
    }
    let result = |run| Call::ResultRead {
        run,
        offset: 0,
        rows: None,
        columns: Vec::new(),
    };
    let describe = |source| Call::SchemaDescribe {
        source,
        names: vec!["orders".into()],
    };
    let asks = async |app: &App, source, tab, run| {
        let mut heard = Vec::new();
        for call in [
            search(source, "a"),
            describe(source),
            read(tab),
            result(run),
        ] {
            heard.push(app.ask(&me, call).await.unwrap_err());
        }
        heard
    };
    let never = asks(
        &app,
        SourceId::new(NEVER),
        TabId::new(NEVER),
        RunId::new(NEVER),
    )
    .await;
    assert!(never.iter().all(|error| error.code == Code::NotFound));
    assert_eq!(asks(&app, OFF, hidden, run).await, never);
    // The human can read in the log what it was about.
    assert!(
        app.log(&me).await[..2]
            .iter()
            .all(|entry| entry.source.is_none())
    );

    app.show(OFF);
    assert!(app.ask(&me, read(hidden)).await.is_ok());
    let back = Command::SetAgentMode {
        source: OFF,
        mode: AgentMode::Off,
        for_production: false,
    };
    app.press(back);
    assert_eq!(asks(&app, OFF, hidden, run).await, never);
}

fn shop(comment: &str) -> Schema {
    let mut orders = table("public", "orders", &[("id", "bigint"), ("email", "text")]);
    orders.comment = Some(comment.into());
    orders.columns.as_mut().unwrap()[1].comment = Some(comment.into());
    let mut schema = Schema::new("public");
    schema.relations = vec![Arc::new(orders)];
    schema
}

async fn read_catalog(app: &mut App, fake: &FakeConnector, schemas: Vec<Schema>) {
    fake.set_catalog(schema_list(&schemas), schemas.clone());
    let source = app.workspace.source(ONE).unwrap().clone();
    let catalogs = app.runtime().catalogs().clone();
    catalogs.read_again(&source, CatalogScope::Schemas);
    for schema in &schemas {
        catalogs.read_again(&source, CatalogScope::Schema(schema.name.clone()));
    }
    app.listen_for(Duration::from_secs(60)).await;
}

#[tokio::test(start_paused = true)]
async fn a_search_finds_tables_and_columns_and_says_where_it_did_not_look() {
    let (mut app, fake) = house();
    let me = app.visitor();
    let nothing = app.ask(&me, search(ONE, "orders")).await.unwrap();
    assert_eq!(nothing["found"], json!([]));
    assert!(
        nothing["nothing_read"]
            .as_str()
            .unwrap()
            .contains("not read it yet")
    );

    read_catalog(&mut app, &fake, vec![shop("What people buy")]).await;
    let found = app.ask(&me, search(ONE, "orders.em")).await.unwrap();
    let expected = json!({
        "source": "source_1",
        "nothing_read": null,
        "found": [{
            "untrusted": true,
            "kind": "column",
            "schema": "public",
            "of": "orders",
            "name": "email",
            "type": "text",
            "comment": "What people buy",
        }],
        "schemas_not_searched": [],
    });
    assert_eq!(found, expected);
    let found = app.ask(&me, search(ONE, "ORDERS")).await.unwrap();
    assert_eq!(found["found"][0]["kind"], "table");
}

/// Everything that has a name is called like this, and something harmless stands before and after it.
fn called(secret: &str) -> Vec<Schema> {
    let mut all = ["kunden", secret, "orders", "parts"].map(|name| {
        let mut one = table("public", name, &[("id", "bigint"), (secret, "text")]);
        one.partitions = (name == "parts").then(|| Partitions {
            by: Vec::new(),
            all: vec![Partition {
                relation: RelationRef {
                    number: None,
                    schema: Some("public".into()),
                    name: secret.into(),
                },
                bound: "DEFAULT".into(),
                rows: None,
                partitions: None,
            }],
        });
        one
    });
    all.sort_by(|one, other| one.relation.name.cmp(&other.relation.name));
    let mut public = Schema::new("public");
    public.relations = all.into_iter().map(Arc::new).collect();
    public.functions = Ok(vec![Function {
        name: secret.into(),
        arguments: String::new(),
        returns: None,
        comment: None,
        extension: None,
    }]);
    public.types = Ok(vec![UserType {
        name: secret.into(),
        kind: TypeKind::Enum,
        comment: None,
        extension: None,
    }]);
    let mut theirs = Schema::new(secret);
    theirs.relations = vec![Arc::new(table(secret, "things", &[("id", "bigint")]))];
    vec![public, theirs]
}

/// Otherwise an agent could ask for it, one letter after the other, and see in how much is found whether it is right.
#[tokio::test(start_paused = true)]
async fn what_is_masked_in_a_name_changes_nothing_about_what_is_found() {
    let secrets = ["anna@example.com", "zoe@example.org"];
    let mut heard = Vec::new();
    for secret in secrets {
        let (mut app, fake) = house();
        let me = app.visitor();
        read_catalog(&mut app, &fake, called(secret)).await;
        let pieces = secrets.iter().flat_map(|one| {
            let begins = (1..=one.len()).map(|end| one[..end].to_owned());
            begins.chain((0..one.len()).map(|start| one[start..].to_owned()))
        });
        let others =
            ["", "kund", "masked", "[masked", "things", "id", "orders.id"].map(str::to_owned);
        let pieces: Vec<_> = pieces.chain(others).collect();
        let mut answers = Vec::new();
        for (number, piece) in pieces.into_iter().enumerate() {
            if number % 40 == 39 {
                sleep(Duration::from_secs(61)).await;
            }
            for text in [
                piece.clone(),
                format!("{piece}.things"),
                format!("parts.{piece}"),
            ] {
                let found = app.ask(&me, search(ONE, &text)).await;
                let found = found.unwrap_or_else(|error| panic!("{text}: {error:?}"));
                assert!(!found.to_string().contains("example"), "{text}: {found}");
                answers.push((text, found));
            }
        }
        heard.push(answers);
    }
    let [anna, zoe] = &heard[..] else {
        panic!("there are two");
    };
    for ((text, one), (_, other)) in anna.iter().zip(zoe) {
        assert_eq!(one, other, "{text}");
    }
    let found = |text: &str| {
        let (_, found) = anna.iter().find(|(one, _)| one == text).unwrap();
        found["found"].as_array().unwrap().len()
    };
    assert_eq!((found("kund"), found("example.com")), (1, 0));
    assert!(found("masked") > 5, "it finds what it can read");
}

/// Their order goes by the names too.
#[tokio::test(start_paused = true)]
async fn the_place_of_a_schema_that_was_not_read_says_nothing_about_its_name() {
    let mut heard = Vec::new();
    for secret in ["anna@example.com", "zoe@example.org"] {
        let (mut app, fake) = house();
        let me = app.visitor();
        let mut names = ["kunden", secret, "parts"];
        names.sort_unstable();
        fake.set_catalog(schema_list(&names.map(Schema::new)), Vec::new());
        let source = app.workspace.source(ONE).unwrap().clone();
        let catalogs = app.runtime().catalogs().clone();
        catalogs.open(&source, CatalogScope::Schemas);
        app.listen_for(Duration::from_secs(60)).await;
        heard.push(app.ask(&me, search(ONE, "orders")).await.unwrap());
    }
    let closed = heard[0]["schemas_not_searched"].as_array().unwrap();
    assert_eq!(closed.len(), 3, "{closed:?}");
    assert_eq!(heard[0], heard[1]);
}

/// Each word costs a look at every name.
#[tokio::test(start_paused = true)]
async fn ten_words_count_and_the_answer_says_that_there_were_more() {
    let (mut app, fake) = house();
    let me = app.visitor();
    read_catalog(&mut app, &fake, vec![shop("")]).await;
    let words = ["o", "r", "d", "e", "rs", "or", "rd", "de", "er", "ord"].join(" ");
    for (text, left_out) in [
        (words.clone(), None),
        (format!("{words} O \"ORD\" r {words}"), None),
        (format!("{words} zq hunter zq"), Some(2)),
    ] {
        let found = app.ask(&me, search(ONE, &text)).await.unwrap();
        assert_eq!(found["found"][0]["name"], "orders", "{text}");
        let missing = left_out.map(|count| {
            json!([{
                "what": "words of the text",
                "count": count,
                "how": "Only the first ten count. Search for fewer words.",
            }])
        });
        assert_eq!(found.get("left_out"), missing.as_ref(), "{text}");
    }
}

/// The catalog hears of a new address a moment later than agents can.
#[tokio::test(start_paused = true)]
async fn nothing_of_the_old_database_is_found_at_a_new_address() {
    let (mut app, fake) = house();
    let me = app.visitor();
    read_catalog(&mut app, &fake, vec![shop("")]).await;
    let SourceConfig::Postgres(before) = config() else {
        panic!("not PostgreSQL")
    };
    let _not_yet = app.decide(Command::ChangeSource {
        source: ONE,
        name: "stored".into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(PostgresConfig {
            host: "db.example.com".into(),
            ..before
        }),
        password: PasswordChange::Keep,
    });
    let _not_yet = app.decide(let_see(ONE));
    let found = app.ask(&me, search(ONE, "orders")).await.unwrap();
    assert_eq!(found["found"], json!([]));
}

/// Names and comments are the work of somebody, and can hold what a row holds. They are masked as a whole, and only then
/// does somebody leave out the rest.
#[tokio::test(start_paused = true)]
async fn a_comment_with_a_secret_is_masked_wherever_it_is_cut() {
    let (mut app, fake) = house();
    let me = app.visitor();
    for before in (150..=205).step_by(5) {
        let text = format!(
            "{} to anna@example.com, password=hunter2zq",
            "x".repeat(before)
        );
        read_catalog(&mut app, &fake, vec![shop(&text)]).await;
        let found = app.ask(&me, search(ONE, "orders")).await.unwrap();
        let comment = &found["found"][0]["comment"];
        let beginning = comment["beginning"].as_str().or(comment.as_str()).unwrap();
        assert!(beginning.starts_with("xxx"), "{comment}");
        let found = found.to_string();
        assert!(
            !found.contains("anna") && !found.contains("hunter2"),
            "{before}: {found}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_long_text_comes_in_parts_and_is_whole_in_the_end() {
    let (mut app, _) = house();
    let me = app.visitor();
    let text: String = (0..3_000)
        .map(|line| format!("SELECT \"{line}\", 'ế'\n"))
        .collect();
    let tab = app.tab(&text);
    let (mut whole, mut from, mut parts) = (String::new(), 0, 0);
    loop {
        let part = app.ask(&me, Call::TabRead { tab, from }).await.unwrap();
        whole += part["text"].as_str().unwrap();
        parts += 1;
        let Some(next) = part["next"].as_u64() else {
            break;
        };
        assert_eq!(part["left_out"][0]["what"], "characters of the text");
        from = next.try_into().unwrap();
    }
    assert!(whole == text);
    assert!(parts <= 6, "{parts}");
}

/// However much there is, it stays below the limit, and says what is missing.
#[tokio::test(start_paused = true)]
async fn an_answer_about_very_much_stays_short() {
    let (mut app, fake) = house();
    let me = app.visitor();
    let long = "ế\"\n".repeat(50_000);
    for _ in 0..300 {
        let tab = app.tab(&long);
        app.press(Command::RenameTab {
            tab,
            title: Some(long.as_str().into()),
        });
        app.press(Command::SelectionChanged {
            tab,
            selection: Selection::Text {
                revision: app.workspace.tab(tab).unwrap().revision,
                range: Some(TextRange::new(0, long.len())),
            },
        });
    }
    let context = app.ask(&me, Call::WorkspaceContext).await.unwrap();
    let shown = context["tabs"].as_array().unwrap().len();
    assert!(shown > 0);
    let missing = &context["left_out"][0];
    assert_eq!(missing["what"], "tabs");
    assert_eq!(missing["count"], 300 - shown);

    let mut schema = Schema::new("public");
    let many = (0..2_000).map(|n| Arc::new(table("public", &format!("orders_{n}"), &[])));
    schema.relations = many.collect();
    read_catalog(&mut app, &fake, vec![schema]).await;
    let found = app.ask(&me, search(ONE, "orders")).await.unwrap();
    let shown = found["found"].as_array().unwrap().len();
    assert_eq!(found["left_out"][0]["count"], 2_000 - shown);
}

/// With the number of what has left, and without a word of it.
#[tokio::test(start_paused = true)]
async fn the_log_says_what_an_agent_got() {
    let (mut app, _) = house();
    let me = app.visitor();
    let tab = app.tab("SELECT 1");
    app.ask(&me, Call::WorkspaceContext).await.unwrap();
    app.ask(&me, read(tab)).await.unwrap();
    app.ask(&me, search(OFF, "orders")).await.unwrap_err();
    let describe = Call::SchemaDescribe {
        source: ONE,
        names: vec!["orders".into()],
    };
    let error = app.ask(&me, describe).await.unwrap_err();
    assert_eq!(
        error,
        Reason::NotBuilt.into(),
        "it must not look as if it worked"
    );
    let log = app.log(&me).await;
    let tools: Vec<_> = log.iter().map(|entry| entry.asked.tool()).collect();
    assert_eq!(
        tools,
        [
            "schema_describe",
            "schema_search",
            "tab_read",
            "workspace_context"
        ]
    );
    assert_eq!(log[0].decision, Decision::Refused(Reason::NotBuilt));
    assert_eq!(log[1].decision, Decision::Refused(Reason::NoSuchThing));
    assert_eq!(log[1].source, Some(OFF), "the human knows which one it was");
    for entry in &log[2..] {
        let Decision::Allowed { sent, .. } = &entry.decision else {
            panic!("{entry:?}");
        };
        assert_eq!((sent.things, sent.rows), (1, 0));
    }
}
