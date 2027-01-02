//! A name that does not exist: the schema is read again, and what it knows stands below the server's words.

use super::{by, told};
use crate::{
    editor::{a_tab_with, press},
    support::Opened,
};
use gpui_kit::{ElementId, TestAppContext, test::TestWindowExt};
use std::{sync::Arc, time::Duration};
use tandem_core::{DatabaseCause, DatabaseError};
use tandem_runtime::{CatalogScope, Function, Schema};
use tandem_testkit::{Gate, schema_list, script, table};

/// The catalog is told at most 30 times a second.
const TOLD: Duration = Duration::from_millis(50);

fn schema(name: &str, tables: &[&str]) -> Schema {
    let tables = tables
        .iter()
        .map(|one| Arc::new(table(name, one, &[("id", "int8")])));
    Schema {
        relations: tables.collect(),
        ..Schema::new(name)
    }
}

fn with_function(name: &str, schema: Schema) -> Schema {
    let function = Function {
        name: name.into(),
        arguments: "order_id bigint".into(),
        returns: None,
        comment: None,
        extension: None,
    };
    Schema {
        functions: Ok(vec![function]),
        ..schema
    }
}

/// `public` and `billing` are read, and then `text` fails at `at` with this code.
fn fails(text: &str, at: Option<&str>, code: &str, cx: &mut TestAppContext) -> Opened {
    fails_beside(&["public"], [], text, at, code, cx)
}

/// These schemas are read too. Those of PostgreSQL stand in their own row.
fn fails_beside<const MORE: usize>(
    path: &[&str],
    more: [Schema; MORE],
    text: &str,
    at: Option<&str>,
    code: &str,
    cx: &mut TestAppContext,
) -> Opened {
    let public = with_function("refund", schema("public", &["orders"]));
    let billing = schema("billing", &["Settled", "settlements"]);
    let opened = a_tab_with(text, cx);
    let all: Vec<_> = [public, billing].into_iter().chain(more).collect();
    let mut list = schema_list(&all);
    for schema in &mut list.schemas {
        schema.is_system = ["information_schema", "pg_catalog"].contains(&&*schema.name);
    }
    list.path = path.iter().map(|one| (*one).to_owned()).collect();
    let has_system = list.schemas.iter().any(|schema| schema.is_system);
    let names = all.iter().map(|schema| format!("1/{}", schema.name));
    let source = ["1".to_owned()].into_iter();
    let system = has_system.then(|| "1//system".to_owned());
    let rows: Vec<_> = source.chain(system).chain(names).collect();
    opened.connector.set_catalog(list, all);
    for row in rows {
        let arrow = ElementId::Name(format!("arrow/{row}").into());
        opened.click(arrow, cx);
        opened.pass(cx, TOLD);
    }
    let error = DatabaseError {
        position: at.map(|at| text.find(at).unwrap()),
        ..by(DatabaseCause::DoesNotExist, code, "it does not exist")
    };
    opened.connector.on(text, script().fail(error));
    opened.look(cx, |window, cx| window.click("editor", cx));
    press(&opened, &["secondary-enter"], cx);
    opened.pass(cx, TOLD);
    assert!(told(&opened, cx).is_some(), "the run has failed");
    opened
}

/// What stands below the words of the server.
fn found(opened: &Opened, cx: &mut TestAppContext) -> Option<String> {
    opened.pass(cx, TOLD);
    label(opened, "error-found", cx)
}

fn label(opened: &Opened, id: &'static str, cx: &mut TestAppContext) -> Option<String> {
    opened.look(cx, |window, _| {
        Some(window.try_find(id)?.label()?.to_owned())
    })
}

#[gpui_kit::test]
fn a_table_that_is_nowhere_was_looked_for_again(cx: &mut TestAppContext) {
    let opened = fails("SELECT * FROM order_notes", Some("order_n"), "42P01", cx);
    assert_eq!(
        found(&opened, cx).as_deref(),
        Some(
            "Tandem has read the schema again. public does not have an order_notes now. \
             The name may belong to another schema or source."
        )
    );
}

#[gpui_kit::test]
fn a_table_of_another_schema_is_named_as_it_has_to_be_written(cx: &mut TestAppContext) {
    for (text, at, says) in [
        (
            "SELECT * FROM settlements",
            "settle",
            "Tandem has read the schema again. There is a settlements in billing. Write billing.settlements to use it.",
        ),
        (
            "SELECT * FROM public.\"Settled\"",
            "public",
            "Tandem has read the schema again. There is a Settled in billing. Write billing.\"Settled\" to use it.",
        ),
    ] {
        let opened = fails(text, Some(at), "42P01", cx);
        assert_eq!(found(&opened, cx).as_deref(), Some(says));
    }
}

/// Written like that, it would be the next error.
#[gpui_kit::test]
fn only_what_the_error_is_about_is_offered(cx: &mut TestAppContext) {
    for (text, at, code, says) in [
        (
            "SELECT * FROM billing.refund",
            "billing",
            "42P01",
            "billing does not have a refund now.",
        ),
        (
            "SELECT billing.orders(1)",
            "billing",
            "42883",
            "billing does not have an orders now.",
        ),
    ] {
        let opened = fails(text, Some(at), code, cx);
        let says = format!(
            "Tandem has read the schema again. {says} The name may belong to another schema or source."
        );
        assert_eq!(found(&opened, cx), Some(says));
    }
}

#[gpui_kit::test]
fn a_schema_that_does_not_exist_is_named(cx: &mut TestAppContext) {
    let opened = fails("SELECT * FROM biling.x", Some("biling"), "42P01", cx);
    assert_eq!(
        found(&opened, cx).as_deref(),
        Some("Tandem has read the schema again. There is no schema biling now.")
    );
}

#[gpui_kit::test]
fn without_a_place_no_name_is_guessed(cx: &mut TestAppContext) {
    let opened = fails("SELECT total(7)", None, "42P01", cx);
    assert_eq!(
        found(&opened, cx).as_deref(),
        Some(
            "Tandem has read the schema again. The server did not say where in your statement the error is. The name \
             may stand inside a function or a view that it uses."
        )
    );
}

#[gpui_kit::test]
fn a_source_that_was_never_unfolded_is_not_read_for_it(cx: &mut TestAppContext) {
    let opened = a_tab_with("SELECT total(7)", cx);
    let error = by(DatabaseCause::DoesNotExist, "42P01", "it does not exist");
    opened.connector.on("SELECT total(7)", script().fail(error));
    press(&opened, &["secondary-enter"], cx);
    let found = found(&opened, cx);
    assert!(found.is_some_and(|found| found.starts_with("The server did not say where")));
    assert_eq!(opened.connector.catalogs(), []);
}

#[gpui_kit::test]
fn nothing_is_said_about_what_we_do_not_know(cx: &mut TestAppContext) {
    for (text, at, code) in [
        // A column is not looked for.
        ("SELECT amont FROM orders", "amont", "42703"),
        // There is one, but not for a text, and the server has a hint about that.
        ("SELECT refund('a')", "refund", "42883"),
        // It may be one of the server's own, which are not read.
        ("SELECT lower(1)", "lower", "42883"),
    ] {
        let opened = fails(text, Some(at), code, cx);
        assert_eq!(found(&opened, cx), None, "{text}");
    }
}

/// The server looks into `pg_catalog` for every name, whatever its path says. So there is a `lower`, for other types.
#[gpui_kit::test]
fn the_functions_of_the_server_need_no_schema_in_front(cx: &mut TestAppContext) {
    let catalog = with_function("lower", schema("pg_catalog", &["pg_class"]));
    let text = "SELECT lower(1)";
    let opened = fails_beside(&["public"], [catalog], text, Some("lower"), "42883", cx);
    assert_eq!(found(&opened, cx), None);
}

#[gpui_kit::test]
fn a_path_through_the_server_itself_is_not_gone_again(cx: &mut TestAppContext) {
    let catalog = schema("pg_catalog", &["pg_class"]);
    let (path, text) = (["pg_catalog", "public"], "SELECT * FROM order_notes");
    let opened = fails_beside(&path, [catalog], text, Some("order_n"), "42P01", cx);
    assert_eq!(
        found(&opened, cx).as_deref(),
        Some(
            "Tandem has read the schema again. public does not have an order_notes now. \
             The name may belong to another schema or source."
        )
    );
    let public = CatalogScope::Schema("public".into());
    assert_eq!(
        opened.connector.catalogs()[4..],
        [CatalogScope::Schemas, public]
    );
}

/// `columns`, `tables` and `domains` are names that people use too.
#[gpui_kit::test]
fn a_table_of_a_person_is_offered_before_one_of_postgresql(cx: &mut TestAppContext) {
    let all = ["information_schema", "shop"].map(|name| schema(name, &["columns"]));
    let text = "SELECT * FROM columns";
    let opened = fails_beside(&["public"], all, text, Some("columns"), "42P01", cx);
    assert_eq!(
        found(&opened, cx).as_deref(),
        Some(
            "Tandem has read the schema again. There is a columns in shop and information_schema. Write shop.columns \
             to use it."
        )
    );
}

#[gpui_kit::test]
fn it_comes_when_the_schema_has_been_read_and_a_screen_reader_hears_only_that(
    cx: &mut TestAppContext,
) {
    let opened = fails("SELECT * FROM order_notes", Some("order_n"), "42P01", cx);
    let gate = Gate::new();
    let public = CatalogScope::Schema("public".into());
    opened
        .connector
        .on_catalog(public, script().hold(&gate).rows(1));
    press(&opened, &["secondary-enter"], cx);
    opened.pass(cx, TOLD);
    assert_eq!(found(&opened, cx), None, "it is still being read");
    let says = label(&opened, "error-announced", cx).unwrap();
    assert!(says.contains("42P01 it does not exist."), "{says}");
    assert!(!says.contains("Tandem has read"), "{says}");

    gate.open();
    let all = found(&opened, cx);
    assert!(all.is_some_and(|all| all.starts_with("Tandem has read")));
    assert_eq!(
        label(&opened, "error-announced", cx).as_deref(),
        Some(
            "Tandem has read the schema again. public does not have an order_notes now. \
             The name may belong to another schema or source."
        )
    );
}

#[gpui_kit::test]
fn it_goes_when_somebody_has_made_the_table(cx: &mut TestAppContext) {
    let opened = fails("SELECT * FROM order_notes", Some("order_n"), "42P01", cx);
    assert!(found(&opened, cx).is_some());
    let public = schema("public", &["order_notes", "orders"]);
    opened
        .connector
        .set_catalog(schema_list(std::slice::from_ref(&public)), vec![public]);
    opened.look(cx, |_, cx| {
        let desk = opened.desk.read(cx);
        let source = desk.workspace().sources().next().unwrap().clone();
        desk.runtime().catalogs().read_all_again(&source);
    });
    opened.pass(cx, TOLD);
    assert_eq!(found(&opened, cx), None);
}

#[gpui_kit::test]
fn a_schema_that_could_not_be_read_again_says_nothing_about_now(cx: &mut TestAppContext) {
    let opened = fails("SELECT * FROM order_notes", Some("order_n"), "42P01", cx);
    opened.connector.on_catalog(
        CatalogScope::Schema("public".into()),
        script().fail(tandem_testkit::database_error("XX000", "broken")),
    );
    opened.pass(cx, Duration::from_secs(1));
    press(&opened, &["secondary-enter"], cx);
    opened.pass(cx, TOLD);
    assert_eq!(found(&opened, cx), None);
}
