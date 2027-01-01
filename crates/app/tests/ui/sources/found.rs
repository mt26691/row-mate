//! Sources that other programs on this computer know.

use super::{config, form, says, value};
use crate::support::{Given, has_focus};
use gpui_kit::{
    Role, TestAppContext,
    test::{TestQueryExt, TestWindowExt},
};
use tandem_core::{PostgresConfig, SourceConfig};
use tandem_runtime::{FoundSource, FoundSources, IgnoredFile, IgnoredWhy, SourceDraft};

fn found(name: &str, config: PostgresConfig) -> FoundSource {
    FoundSource {
        name: name.into(),
        place: "~/.pgpass".into(),
        draft: SourceDraft {
            config: SourceConfig::Postgres(config),
            password: None,
        },
    }
}

fn given() -> Given {
    let given = Given::new();
    given.connector.set_found(FoundSources {
        sources: vec![
            found(
                "replica-1.example.com / orders",
                config("replica-1.example.com"),
            ),
            found(
                "localhost / every database",
                PostgresConfig {
                    database: String::new(),
                    ..config("localhost")
                },
            ),
        ],
        ignored: vec![IgnoredFile {
            path: "/home/linh/.pg_service.conf".into(),
            why: IgnoredWhy::OthersCanRead,
        }],
    });
    given
}

#[gpui_kit::test]
fn the_start_screen_offers_them_and_connects_to_none(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    opened.look(cx, |window, cx| {
        let first = window.find(("start-found", 0usize));
        assert_eq!(first.label(), Some("replica-1.example.com / orders"));
        assert!(first.visible());
        let add = window.find(("start-add", 0usize));
        assert_eq!(add.role(), Some(Role::Button));
        assert_eq!(add.label(), Some("Add replica-1.example.com / orders"));
        window.click(("start-add", 0usize), cx);
    });
    assert_eq!(value(&opened, cx, "form-host"), "replica-1.example.com");
    assert_eq!(
        value(&opened, cx, "form-label"),
        "replica-1.example.com / orders"
    );
    assert!(super::sources(&opened, cx).is_empty(), "the human saves it");
    assert_eq!(opened.connector.connections(), 0);
    opened.look(cx, |window, _| assert!(has_focus(window, "form-label")));
}

#[gpui_kit::test]
fn a_file_that_others_can_read_is_named_with_the_way_out(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    let told = opened.look(cx, |window, _| {
        window
            .find(("start-ignored", 0usize))
            .label()
            .unwrap()
            .to_owned()
    });
    assert!(
        told.contains("/home/linh/.pg_service.conf was not used"),
        "{told}"
    );
    assert!(
        told.contains("chmod 600 /home/linh/.pg_service.conf"),
        "{told}"
    );
    opened.look(cx, |window, cx| window.click("sidebar-add", cx));
    let told = opened.look(cx, |window, _| {
        window
            .find(("form-ignored", 0usize))
            .label()
            .unwrap()
            .to_owned()
    });
    assert!(
        told.contains("/home/linh/.pg_service.conf was not used"),
        "{told}"
    );
}

#[gpui_kit::test]
fn the_form_offers_them_and_goes_to_what_is_missing(cx: &mut TestAppContext) {
    let opened = form(given(), cx);
    opened.look(cx, |window, cx| window.click("form-found", cx));
    opened.look(cx, |window, cx| {
        let items = window.find_all_by_role(Role::MenuItem);
        let names: Vec<_> = items.iter().filter_map(|item| item.label()).collect();
        assert_eq!(
            names,
            [
                "replica-1.example.com / orders, PostgreSQL, from ~/.pgpass",
                "localhost / every database, PostgreSQL, from ~/.pgpass",
                "Fills the form. Passwords in ~/.pgpass stay there.",
            ]
        );
        window.press("down", cx);
        window.press("down", cx);
        window.press("enter", cx);
    });
    assert_eq!(value(&opened, cx, "form-host"), "localhost");
    opened.look(cx, |window, _| {
        assert!(has_focus(window, "form-database"), "the file names none");
    });
}

#[gpui_kit::test]
fn when_there_is_none_both_say_so(cx: &mut TestAppContext) {
    let opened = Given::new().open(cx);
    let note = says(&opened, cx, "start-note").unwrap();
    assert!(note.contains("name none that Tandem can use"), "{note}");
    opened.look(cx, |window, cx| window.click("start-enter", cx));
    opened.look(cx, |window, cx| window.click("form-found", cx));
    opened.look(cx, |window, _| {
        let none = window.find_all_by_role(Role::MenuItem);
        assert_eq!(none.len(), 1);
        assert_eq!(
            none[0].label(),
            Some("~/.pgpass and ~/.pg_service.conf name no source")
        );
        assert_eq!(none[0].disabled(), Some(true));
    });
}

/// The file can have been written a moment ago, in another window.
#[gpui_kit::test]
fn a_new_form_looks_again(cx: &mut TestAppContext) {
    let opened = Given::new().open(cx);
    opened.settle(cx);
    opened.connector.set_found(FoundSources {
        sources: vec![found("localhost / orders", config("localhost"))],
        ignored: Vec::new(),
    });
    opened.look(cx, |window, cx| window.click("sidebar-add", cx));
    opened.look(cx, |window, cx| window.click("form-found", cx));
    opened.look(cx, |window, _| {
        let items = window.find_all_by_role(Role::MenuItem);
        assert!(items[0].label().unwrap().starts_with("localhost / orders"));
    });
}

#[gpui_kit::test]
fn a_label_that_is_taken_gets_a_number(cx: &mut TestAppContext) {
    let mut given = given();
    given = given.source("localhost / every database");
    let opened = form(given, cx);
    opened.look(cx, |window, cx| window.click("form-found", cx));
    opened.look(cx, |window, cx| {
        window.press("down", cx);
        window.press("down", cx);
        window.press("enter", cx);
    });
    assert_eq!(
        value(&opened, cx, "form-label"),
        "localhost / every database 2"
    );
}

#[gpui_kit::test]
fn what_cannot_be_seen_in_a_name_is_written_out(cx: &mut TestAppContext) {
    let given = Given::new();
    given.connector.set_found(FoundSources {
        sources: vec![found("a\u{202e}b\u{1b} / orders", config("localhost"))],
        ignored: Vec::new(),
    });
    let opened = given.open(cx);
    opened.look(cx, |window, _| {
        let first = window.find(("start-found", 0usize));
        assert_eq!(first.label(), Some("aU+202EbU+001B / orders"));
    });
}

#[gpui_kit::test]
fn of_very_many_the_first_are_listed_and_the_rest_is_counted(cx: &mut TestAppContext) {
    let given = Given::new();
    let sources = (0..1_234).map(|at| found(&format!("db-{at} / orders"), config("localhost")));
    given.connector.set_found(FoundSources {
        sources: sources.collect(),
        ignored: Vec::new(),
    });
    let opened = given.open(cx);
    opened.look(cx, |window, _| {
        let told = window.find(("start-ignored", 0usize));
        let told = told.label().unwrap();
        assert!(told.contains("first 200 of 1,234 sources"), "{told}");
        assert!(window.try_find(("start-found", 200usize)).is_none());
    });
}
