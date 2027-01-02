//! What PostgreSQL itself has in every database: one quiet row at the end of a source, and a filter that looks in there
//! only if somebody means it.

use super::*;
use crate::tabs::text_of;

const SYSTEM: &str = "1//system";
const ACTIVITY: &str = "1/pg_catalog/table/pg_stat_activity";
const ONLY_FOLDED: &str = "> System schemas";

fn view(schema: &str, name: &str) -> Relation {
    Relation {
        kind: RelationKind::View,
        ..table(schema, name, &[("datid", "oid"), ("pid", "int4")])
    }
}

fn function(name: &str, arguments: &str) -> Function {
    Function {
        name: name.into(),
        arguments: arguments.into(),
        returns: None,
        comment: None,
        extension: None,
    }
}

fn information_schema() -> Schema {
    Schema {
        relations: relations([
            table("information_schema", "sql_features", &[]),
            view("information_schema", "table_constraints"),
        ]),
        ..Schema::new("information_schema")
    }
}

fn pg_catalog() -> Schema {
    Schema {
        relations: relations([
            with_rows(415, table("pg_catalog", "pg_class", &[("relname", "name")])),
            view("pg_catalog", "pg_stat_activity"),
        ]),
        functions: Ok(vec![
            function("pg_sleep", "double precision"),
            function("record_out", "record"),
        ]),
        ..Schema::new("pg_catalog")
    }
}

/// These schemas, `audit`, and what every server has. Nobody may look into `pg_toast`, although it is listed.
fn with(own: Vec<Schema>) -> Given {
    with_closed(own, "")
}

/// Somebody has taken this one of the server away from everybody.
fn with_closed(own: Vec<Schema>, closed: &str) -> Given {
    let given = Given::new().source("orders-dev");
    let mut list = with_audit();
    let audit = list.schemas.pop();
    let no_access = audit.as_ref().and_then(|audit| audit.no_access.clone());
    list = schema_list(&own);
    list.schemas.extend(audit);
    for (name, tables) in [
        ("information_schema", 1),
        ("pg_catalog", 1),
        ("pg_toast", 40),
    ] {
        list.schemas.push(SchemaInfo {
            name: name.into(),
            is_system: true,
            tables: Some(tables),
            comment: None,
            no_access: no_access.clone().filter(|_| name == closed),
        });
    }
    let system = [information_schema(), pg_catalog()];
    given
        .connector
        .set_catalog(list, own.into_iter().chain(system).collect());
    given
}

fn usual() -> Given {
    with(vec![public(), billing()])
}

/// A table whose name begins like those of PostgreSQL.
fn of_a_person() -> Schema {
    let tables = ["notes", "pg_notes"].map(|name| table("public", name, &[]));
    Schema {
        relations: relations(tables),
        ..Schema::new("public")
    }
}

fn unfold(opened: &Opened, all: &[&str], cx: &mut TestAppContext) {
    for row in all {
        click(opened, arrow(row), cx);
    }
}

fn typed(opened: &Opened, text: &str, cx: &mut TestAppContext) {
    opened.pass(cx, TOLD);
    for letter in text.chars() {
        opened.look(cx, |window, cx| window.input(&letter.to_string(), cx));
    }
}

fn read(opened: &Opened) -> Vec<CatalogScope> {
    opened.connector.catalogs()
}

#[gpui_kit::test]
fn they_are_one_folded_row_at_the_end_and_cost_nothing(cx: &mut TestAppContext) {
    let opened = usual().open(cx);
    unfold(&opened, &["1"], cx);
    assert_eq!(
        rows(&opened, cx),
        [
            "v orders-dev",
            "> public, schema, 2 tables",
            "> billing, schema, 1 table",
            "audit, schema, no access",
            ONLY_FOLDED,
        ]
    );
    assert_eq!(told(&opened, cx), "orders-dev, 3 schemas", "of the person");

    unfold(&opened, &[SYSTEM], cx);
    assert_eq!(
        rows(&opened, cx)[4..],
        [
            "v System schemas",
            "> information_schema, schema, 1 table",
            "> pg_catalog, schema, 1 table",
        ],
        "nobody may look into pg_toast"
    );
    assert_eq!(read(&opened), [CatalogScope::Schemas], "nothing new");
    unfold(&opened, &["1/pg_catalog"], cx);
    assert_eq!(read(&opened)[1..], [of("pg_catalog")], "and not the other");
}

#[gpui_kit::test]
fn a_view_of_postgresql_is_opened_and_copied_with_the_keys_alone(cx: &mut TestAppContext) {
    let opened = usual().open(cx);
    press(&opened, &["ctrl-1", "right", "end", "right", "right"], cx);
    press(&opened, &["down", "right", "right", "down", "right"], cx);
    assert_eq!(
        rows(&opened, cx)[7..],
        [
            "> pg_class, table, about 415 rows",
            "v Views, 1",
            "> pg_stat_activity, view",
            "> Functions, 2",
        ]
    );
    press(&opened, &["right"], cx);
    assert_on(&opened, ACTIVITY, cx);
    press(&opened, &["ctrl-c"], cx);
    assert_eq!(copied(cx).as_deref(), Some("pg_catalog.pg_stat_activity"));
    press(&opened, &["enter"], cx);
    let text = "SELECT * FROM pg_catalog.pg_stat_activity;";
    assert_eq!(text_of(&opened, 0, cx), text);
    assert_eq!(opened.connector.statements(), [text.trim_end_matches(';')]);
}

#[gpui_kit::test]
fn the_tooltip_says_whose_they_are_and_names_them(cx: &mut TestAppContext) {
    let opened = usual().tab(1, "orders", "SELECT 1").open(cx);
    unfold(&opened, &["1"], cx);
    assert_eq!(
        tip(&opened, SYSTEM, cx).as_deref(),
        Some("Belongs to PostgreSQL itself:\ninformation_schema, pg_catalog")
    );
}

#[gpui_kit::test]
fn whoever_goes_back_up_finds_the_row_folded_as_he_leaves_it(cx: &mut TestAppContext) {
    let opened = usual().open(cx);
    unfold(&opened, &["1", SYSTEM, "1/pg_catalog"], cx);
    click(&opened, "1/pg_catalog/table/pg_class", cx);
    press(&opened, &["left", "left", "left"], cx);
    assert_on(&opened, SYSTEM, cx);
    press(&opened, &["left"], cx);
    assert_eq!(rows(&opened, cx).last().unwrap(), ONLY_FOLDED);
    // Words of ours, so there is no name.
    press(&opened, &["ctrl-c"], cx);
    assert_eq!(copied(cx), None);
    press(&opened, &["enter"], cx);
    assert!(there(&opened, "1/pg_catalog", cx));
}

#[gpui_kit::test]
fn one_that_cannot_be_read_says_so_in_there(cx: &mut TestAppContext) {
    let given = usual();
    given.connector.on_catalog(
        of("pg_catalog"),
        script().fail(database_error("XX000", "broken")),
    );
    let opened = given.open(cx);
    unfold(&opened, &["1", SYSTEM, "1/pg_catalog"], cx);
    assert_eq!(
        rows(&opened, cx)[6..],
        [
            "v pg_catalog, schema",
            "pg_catalog could not be read. broken"
        ]
    );
    opened.connector.on_catalog(of("pg_catalog"), script());
    click(&opened, "1/pg_catalog/message/0", cx);
    assert!(there(&opened, "1/pg_catalog/table/pg_class", cx));
}

// ------------------------------------------------------------ the filter

/// All of it was read, and the row is folded again.
fn all_read(given: Given, cx: &mut TestAppContext) -> Opened {
    let opened = given.open(cx);
    unfold(&opened, &["1", SYSTEM, "1/pg_catalog"], cx);
    unfold(&opened, &["1/information_schema", SYSTEM], cx);
    unfold(&opened, &["1/public", "1/billing"], cx);
    opened
}

#[gpui_kit::test]
fn a_filter_looks_in_there_only_if_the_row_is_open(cx: &mut TestAppContext) {
    let opened = all_read(usual(), cx);
    typed(&opened, "ord", cx);
    let own = [
        "v orders-dev",
        "v public, schema, 3 found",
        "> orders, table, about 8.4 million rows",
        "> open_orders, view",
        "order_state, type",
    ];
    assert_eq!(rows(&opened, cx), own);
    opened.pass(cx, Duration::from_secs(1));
    assert_eq!(told(&opened, cx), "3 found");

    press(&opened, &["escape"], cx);
    unfold(&opened, &[SYSTEM], cx);
    typed(&opened, "ord", cx);
    let all = rows(&opened, cx);
    assert_eq!(all[..5], own);
    assert_eq!(
        all[5..],
        [
            "v System schemas, 1 found",
            "v pg_catalog, schema, 1 found",
            "record_out, function, takes record",
        ],
        "behind everything else"
    );
    click(&opened, arrow(SYSTEM), cx);
    assert_eq!(rows(&opened, cx)[5..], ["> System schemas, 1 found"]);
}

#[gpui_kit::test]
fn a_filter_looks_in_there_if_nothing_else_has_that_name(cx: &mut TestAppContext) {
    let opened = all_read(usual(), cx);
    typed(&opened, "constraints", cx);
    assert_eq!(
        rows(&opened, cx),
        [
            "v orders-dev",
            "v System schemas, 1 found",
            "v information_schema, schema, 1 found",
            "> table_constraints, view",
        ]
    );
    let foot = says(&opened, "schema-foot", cx).unwrap();
    assert!(foot.starts_with("Schema read "), "{foot}");

    // Who has gone there stays there.
    press(&opened, &["down", "escape"], cx);
    let row = "1/information_schema/table/table_constraints";
    assert_on(&opened, row, cx);
}

#[gpui_kit::test]
fn a_filter_looks_in_there_for_a_name_that_begins_like_theirs(cx: &mut TestAppContext) {
    let opened = all_read(with(vec![of_a_person(), billing()]), cx);
    typed(&opened, "pg", cx);
    assert_eq!(rows(&opened, cx).len(), 3, "so far only pg_notes");
    typed(&opened, "_", cx);
    assert_eq!(
        rows(&opened, cx),
        [
            "v orders-dev",
            "v public, schema, 1 found",
            "> pg_notes, table",
            "v System schemas, 3 found",
            "v pg_catalog, schema, 3 found",
            "> pg_class, table, about 415 rows",
            "> pg_stat_activity, view",
            "pg_sleep, function, takes double precision",
        ]
    );
}

/// Otherwise it would stand below every filter.
#[gpui_kit::test]
fn what_was_not_read_in_there_is_named_only_if_it_is_meant(cx: &mut TestAppContext) {
    let opened = with(vec![of_a_person(), billing()]).open(cx);
    unfold(&opened, &["1", "1/public", "1/billing"], cx);
    typed(&opened, "notes", cx);
    let foot = says(&opened, "schema-foot", cx).unwrap();
    assert!(foot.starts_with("Schema read "), "{foot}");

    press(&opened, &["escape"], cx);
    typed(&opened, "pg_", cx);
    assert!(there(&opened, "1/public/table/pg_notes", cx));
    assert_eq!(
        says(&opened, "schema-foot", cx).as_deref(),
        Some("The system schemas are not read yet, so nothing of them is here.")
    );
    assert_eq!(
        says(&opened, "schema-foot/0", cx).as_deref(),
        Some("Read them too")
    );
    click(&opened, "schema-foot/0", cx);
    assert!(there(&opened, ACTIVITY, cx));
    assert_eq!(
        read(&opened)[3..],
        [of("information_schema"), of("pg_catalog")],
        "and not pg_toast"
    );
}

/// Its row says so, but that one is not there as long as something is filtered.
#[gpui_kit::test]
fn one_that_is_closed_is_named_only_if_it_is_meant(cx: &mut TestAppContext) {
    let opened = with_closed(vec![of_a_person(), billing()], "information_schema").open(cx);
    unfold(&opened, &["1", "1/public", "1/billing"], cx);
    unfold(&opened, &[SYSTEM, "1/pg_catalog"], cx);
    typed(&opened, "information_", cx);
    let all = rows(&opened, cx);
    assert!(
        all[1].ends_with("In orders-dev your role may not look into information_schema"),
        "{all:?}"
    );
    assert!(!there(&opened, "nothing-found/1", cx), "nobody can read it");
    for text in ["pg_", "notes", "nowhere"] {
        press(&opened, &["escape"], cx);
        typed(&opened, text, cx);
        let (all, foot) = (rows(&opened, cx), says(&opened, "schema-foot", cx));
        assert!(!format!("{all:?} {foot:?}").contains("your role"), "{text}");
    }
}

#[gpui_kit::test]
fn beside_what_was_found_a_closed_one_is_named_too(cx: &mut TestAppContext) {
    let opened = with_closed(vec![of_a_person(), billing()], "pg_catalog").open(cx);
    unfold(&opened, &["1", "1/public", "1/billing"], cx);
    unfold(&opened, &[SYSTEM, "1/information_schema"], cx);
    typed(&opened, "pg_", cx);
    assert!(there(&opened, "1/public/table/pg_notes", cx));
    let foot = says(&opened, "schema-foot", cx).unwrap();
    assert!(
        foot.starts_with(
            "In orders-dev your role may not look into pg_catalog, so nothing of it is here. Schema read "
        ),
        "{foot}"
    );
    assert_eq!(
        says(&opened, "schema-foot/0", cx).as_deref(),
        Some("Read again")
    );
}

/// "Nothing else" is only true when one's own are read.
#[gpui_kit::test]
fn if_nothing_is_found_the_own_schemas_are_read_first(cx: &mut TestAppContext) {
    let opened = usual().open(cx);
    unfold(&opened, &["1", "1/public"], cx);
    typed(&opened, "sleep", cx);
    let all = rows(&opened, cx);
    assert!(all[1].ends_with("billing is not read yet"), "{all:?}");
    assert!(!there(&opened, "nothing-found/2", cx));

    click(&opened, "nothing-found/1", cx);
    let all = rows(&opened, cx);
    assert!(
        all[1].starts_with("Nothing is called “sleep”")
            && all[1].ends_with("The system schemas are not read yet"),
        "{all:?}"
    );
    assert_eq!(
        says(&opened, "nothing-found/1", cx).as_deref(),
        Some("Read them too")
    );
    click(&opened, "nothing-found/1", cx);
    assert_eq!(
        rows(&opened, cx)[1..],
        [
            "v System schemas, 1 found",
            "v pg_catalog, schema, 1 found",
            "pg_sleep, function, takes double precision",
        ]
    );
}

#[gpui_kit::test]
fn if_only_one_of_them_was_read_the_other_is_named(cx: &mut TestAppContext) {
    let opened = usual().open(cx);
    unfold(&opened, &["1", "1/public", "1/billing"], cx);
    unfold(&opened, &[SYSTEM, "1/pg_catalog"], cx);
    typed(&opened, "pg_", cx);
    assert!(there(&opened, ACTIVITY, cx));
    assert_eq!(
        says(&opened, "schema-foot", cx).as_deref(),
        Some("information_schema is not read yet, so nothing of it is here.")
    );
    assert_eq!(
        says(&opened, "schema-foot/0", cx).as_deref(),
        Some("Read information_schema too")
    );
}

/// The first hit is what Enter opens, and it would go as soon as the own schema is there.
#[gpui_kit::test]
fn while_the_own_schemas_are_read_nobody_says_that_nothing_else_has_the_name(
    cx: &mut TestAppContext,
) {
    let (given, tables) = (usual(), Gate::new());
    given
        .connector
        .on_catalog(of("billing"), script().hold(&tables));
    let opened = given.open(cx);
    unfold(&opened, &["1", SYSTEM, "1/pg_catalog", SYSTEM], cx);
    unfold(&opened, &["1/public", "1/billing"], cx);
    typed(&opened, "sleep", cx);
    let all = rows(&opened, cx);
    assert!(
        all[1].ends_with("The schema is being read, so more may be found in a moment"),
        "{all:?}"
    );
    tables.open();
    assert!(there(
        &opened,
        "1/pg_catalog/function/pg_sleep/double precision",
        cx
    ));
}

/// The open row of one source says nothing about another one.
#[gpui_kit::test]
fn each_source_has_its_own_row(cx: &mut TestAppContext) {
    let given = usual().source("billing-dev");
    let opened = given.open(cx);
    for source in ["1", "2"] {
        let system = format!("{source}//system");
        let (catalog, public) = (format!("{source}/pg_catalog"), format!("{source}/public"));
        unfold(&opened, &[source, &system, &catalog, &public], cx);
    }
    unfold(&opened, &[SYSTEM], cx);
    typed(&opened, "ord", cx);
    assert!(!there(&opened, SYSTEM, cx));
    assert!(there(&opened, "2//system", cx));
}
