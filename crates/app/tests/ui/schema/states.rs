//! Loading, empty, partial, failed, no access, not connected, waiting for a password and lost: each looks different.

use super::*;
use tandem_core::{Command, PasswordAnswer, SourceId};

const TRY_AGAIN: &str = "1/message/0";

fn answer(opened: &Opened, answer: PasswordAnswer, cx: &mut TestAppContext) {
    let source = SourceId::new(1);
    let command = Command::AnswerPassword { source, answer };
    opened.send(cx, command).unwrap();
}

/// As when a run finds out that a name is missing.
fn read_elsewhere(opened: &Opened, schema: &str, cx: &mut TestAppContext) {
    opened.desk.read_with(cx, |desk, _| {
        let source = desk.workspace().sources().next().unwrap();
        desk.runtime().catalogs().read_again(source, of(schema));
    });
}

#[gpui_kit::test]
fn nothing_connects_until_somebody_opens_a_source(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    assert_eq!(
        says(&opened, "schema-foot", cx).as_deref(),
        Some("Nothing connects until you open a source here or run a statement.")
    );
    assert_eq!(opened.connector.connections(), 0);
    click(&opened, arrow("1"), cx);
    assert!(!there(&opened, "schema-foot", cx));
    assert_eq!(opened.connector.catalogs(), [CatalogScope::Schemas]);
}

/// It would say so beside a question for the password, and later beside rows.
#[gpui_kit::test]
fn a_run_connects_and_then_nobody_says_that_nothing_does(cx: &mut TestAppContext) {
    let given = shop().tab(1, "orders", "SELECT 1");
    given.connector.demand_password("right");
    let opened = given.open(cx);
    assert!(there(&opened, "schema-foot", cx));
    opened.click("editor-run", cx);
    assert!(there(&opened, "password-question", cx));
    assert!(!there(&opened, "schema-foot", cx));
}

#[gpui_kit::test]
fn while_it_is_read_it_says_what_it_reads_and_then_what_came(cx: &mut TestAppContext) {
    let (given, list, tables) = (shop(), Gate::new(), Gate::new());
    given
        .connector
        .on_catalog(CatalogScope::Schemas, script().hold(&list));
    given
        .connector
        .on_catalog(of("public"), script().rows(1).hold(&tables));
    let opened = given.open(cx);
    click(&opened, arrow("1"), cx);
    assert_eq!(
        rows(&opened, cx),
        ["v orders-dev, reading", "Reading the schemas…"]
    );
    assert_eq!(told(&opened, cx), "Reading the schemas of orders-dev");

    list.open();
    assert_eq!(rows(&opened, cx)[0], "v orders-dev");
    assert_eq!(told(&opened, cx), "orders-dev, 3 schemas");

    click(&opened, arrow(PUBLIC), cx);
    assert_eq!(told(&opened, cx), "Reading public");
    assert_eq!(
        rows(&opened, cx)[1..4],
        [
            "v public, schema, 1 so far",
            "> orders, table, about 8.4 million rows",
            "> billing, schema, 1 table",
        ],
        "what is there can be used"
    );
    assert!(there(&opened, "reading", cx));
    tables.open();
    assert_eq!(rows(&opened, cx)[1], "v public, schema, 2 tables");
    assert_eq!(told(&opened, cx), "public, 2 tables");
    assert!(!there(&opened, "reading", cx));
}

#[gpui_kit::test]
fn what_nobody_asked_for_here_is_not_told(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    click(&opened, arrow("1"), cx);
    let before = told(&opened, cx);
    read_elsewhere(&opened, "billing", cx);
    assert_eq!(told(&opened, cx), before);
    assert_eq!(opened.connector.catalogs().len(), 2);
}

#[gpui_kit::test]
fn a_database_without_tables_says_so(cx: &mut TestAppContext) {
    let given = Given::new().source("orders-dev");
    let empty = Schema {
        relations: Vec::new(),
        functions: Ok(Vec::new()),
        types: Ok(Vec::new()),
        ..public()
    };
    given
        .connector
        .set_catalog(schema_list(std::slice::from_ref(&empty)), vec![empty]);
    let opened = given.open(cx);
    click(&opened, arrow("1"), cx);
    let all = rows(&opened, cx);
    assert!(
        all.iter()
            .any(|row| row.starts_with("This database has no tables yet")),
        "{all:?}"
    );
    click(&opened, arrow(PUBLIC), cx);
    let all = rows(&opened, cx);
    assert!(
        all.contains(&"No tables in this schema.".to_owned()),
        "{all:?}"
    );
}

/// The server's own words stand there, and trying again keeps the person in the tree.
#[gpui_kit::test]
fn a_list_that_could_not_be_read_says_why_and_can_be_tried_again(cx: &mut TestAppContext) {
    let given = shop();
    let error = database_error("57014", "canceling statement due to statement timeout");
    given
        .connector
        .on_catalog(CatalogScope::Schemas, script().fail(error));
    let opened = given.open(cx);
    press(&opened, &["ctrl-1", "right"], cx);
    let all = rows(&opened, cx);
    assert_eq!(all[0], "v orders-dev, could not be read");
    assert!(
        all[1].starts_with("The schema could not be read")
            && all[1].contains("canceling statement due to statement timeout"),
        "{all:?}"
    );
    assert_eq!(told(&opened, cx), "The schema could not be read");

    opened.connector.on_catalog(CatalogScope::Schemas, script());
    press(&opened, &["tab"], cx);
    opened.look(cx, |window, _| assert!(has_focus(window, TRY_AGAIN)));
    press(&opened, &["enter"], cx);
    assert_eq!(rows(&opened, cx).len(), 4);
    assert_eq!(told(&opened, cx), "orders-dev, 3 schemas");
    assert_on(&opened, SOURCE, cx);
}

#[gpui_kit::test]
fn enter_on_a_message_does_what_its_button_does(cx: &mut TestAppContext) {
    let given = shop();
    given.connector.on_catalog(
        of("billing"),
        script().fail(database_error("42501", "permission denied for table t")),
    );
    let opened = given.open(cx);
    click(&opened, arrow("1"), cx);
    click(&opened, arrow("1/billing"), cx);
    let all = rows(&opened, cx);
    assert!(all[3].starts_with("billing could not be read"), "{all:?}");
    assert_eq!(told(&opened, cx), "billing could not be read");
    opened.connector.on_catalog(of("billing"), script());
    press(&opened, &["down", "enter"], cx);
    assert_eq!(
        rows(&opened, cx)[2..4],
        ["v billing, schema, 1 table", "> invoices, table"]
    );
}

/// One piece fails, and all the others are there.
#[gpui_kit::test]
fn functions_that_could_not_be_read_do_not_take_the_tables_away(cx: &mut TestAppContext) {
    let given = shop();
    let error = database_error("XX000", "cache lookup failed");
    let broken = Schema {
        functions: Err(error.into()),
        ..public()
    };
    given
        .connector
        .set_catalog(schema_list(std::slice::from_ref(&broken)), vec![broken]);
    let opened = given.open(cx);
    unfold_public(&opened, cx);
    let all = rows(&opened, cx);
    assert!(all.contains(&"v Functions, not read".to_owned()), "{all:?}");
    assert!(all.iter().any(|row| row.starts_with("> orders, table")));
    assert!(all.iter().any(|row| row.starts_with("> Types")));
    let says = all.iter().find(|row| row.contains("cache lookup failed"));
    assert!(says.unwrap().starts_with("The functions could not be read"));
}

#[gpui_kit::test]
fn a_closed_schema_says_who_can_open_it_and_how(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    click(&opened, arrow("1"), cx);
    assert!(!there(&opened, "schema-foot", cx));
    click(&opened, "1/audit", cx);
    assert_eq!(
        says(&opened, "schema-foot", cx).as_deref(),
        Some(
            "linh_ro may not look into audit. Ask the owner, dba, for this: \
             GRANT USAGE ON SCHEMA audit TO linh_ro;"
        )
    );
    press(&opened, &["tab", "enter"], cx);
    assert_eq!(
        copied(cx).as_deref(),
        Some("GRANT USAGE ON SCHEMA audit TO linh_ro;")
    );
    assert_eq!(
        says(&opened, "schema-foot/0", cx).as_deref(),
        Some("Copied")
    );
    opened.pass(cx, Duration::from_secs(3));
    assert_eq!(says(&opened, "schema-foot/0", cx).as_deref(), Some("Copy"));
    opened.look(cx, |window, _| assert!(has_focus(window, "schema-foot/0")));
}

#[gpui_kit::test]
fn a_question_for_a_password_waits_in_its_row(cx: &mut TestAppContext) {
    let given = shop();
    given.connector.demand_password("right");
    let opened = given.open(cx);
    press(&opened, &["ctrl-1", "right"], cx);
    assert_eq!(
        rows(&opened, cx),
        [
            "v orders-dev, waits for its password",
            "Waiting for the password…"
        ]
    );
    answer(&opened, PasswordAnswer::DoNotConnect, cx);
    let all = rows(&opened, cx);
    assert_eq!(all[0], "v orders-dev");
    assert!(all[1].starts_with("Not connected"), "{all:?}");

    press(&opened, &["ctrl-1", "end", "enter"], cx);
    assert_eq!(rows(&opened, cx)[0], "v orders-dev, waits for its password");
}

#[gpui_kit::test]
fn what_was_read_stays_when_the_connection_is_gone(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    opened.connector.lose_connections();
    opened
        .connector
        .on_connect(script().fail(connect_error(ConnectCause::ClosedPort)));
    click(&opened, PUBLIC, cx);
    press(&opened, &["shift-f10", "up", "enter"], cx);
    let all = rows(&opened, cx);
    assert_eq!(all[0], "v orders-dev, connection lost");
    assert!(
        all.iter().any(|row| row.contains("orders, table")),
        "{all:?}"
    );
    let foot = says(&opened, "schema-foot", cx).unwrap();
    assert!(
        foot.starts_with("Connection to orders-dev lost. This schema was read "),
        "{foot}"
    );
    opened.connector.on_connect(script());
    click(&opened, "schema-foot/0", cx);
    assert_eq!(rows(&opened, cx)[0], "v orders-dev");
    assert!(!there(&opened, "schema-foot", cx));
    opened.look(cx, |window, _| assert!(has_focus(window, "sources")));
}

#[gpui_kit::test]
fn reading_again_keeps_what_is_there(cx: &mut TestAppContext) {
    let opened = shop().open(cx);
    unfold_public(&opened, cx);
    let gate = Gate::new();
    opened
        .connector
        .on_catalog(of("public"), script().hold(&gate));
    press(&opened, &["shift-f10", "up", "enter"], cx);
    let all = rows(&opened, cx);
    assert_eq!(all[1], "v public, schema, 2 tables", "{all:?}");
    assert!(there(&opened, "reading", cx));
    assert!(there(&opened, ORDERS, cx));
    gate.open();
    assert!(!there(&opened, "reading", cx));
}
