//! An address that is pasted or typed into the form.

use super::{
    commit, config, environment, fill, focused, form, is_anywhere, marked, paste, says, sources,
    value,
};
use crate::support::{Given, Opened, has_focus};
use gpui_kit::{TestAppContext, test::TestWindowExt};
use std::time::Duration;
use tandem_app::sources::READING_ENDS_AFTER;
use tandem_core::{PostgresConfig, Secret, SourceConfig, TlsMode};
use tandem_runtime::SourceDraft;

const PASSWORD: &str = "tr0ub4dor";
const ADDRESS: &str = "postgres://tester:tr0ub4dor@db.example.com:6432/orders?options=x";

pub fn draft(config: PostgresConfig, password: Option<&str>) -> SourceDraft {
    SourceDraft {
        config: SourceConfig::Postgres(config),
        password: password.map(Secret::new),
    }
}

fn given() -> Given {
    let given = Given::new();
    let named = PostgresConfig {
        port: 6432,
        schema: Some("sales".into()),
        ..config("db.example.com")
    };
    given
        .connector
        .on_address(ADDRESS, draft(named, Some(PASSWORD)));
    given
}

/// Whether the password field holds something. Nothing tells what.
fn has_password(opened: &Opened, cx: &mut TestAppContext) -> bool {
    says(opened, cx, "form-password-place").is_some()
}

#[gpui_kit::test]
fn a_pasted_address_fills_the_form_and_its_password_is_seen_nowhere(cx: &mut TestAppContext) {
    let opened = form(given(), cx);
    paste(&opened, cx, "form-address", ADDRESS);
    for (field, expected) in [
        ("form-label", "db.example.com / orders"),
        ("form-host", "db.example.com"),
        ("form-port", "6432"),
        ("form-database", "orders"),
        ("form-schema", "sales"),
        ("form-role", "tester"),
    ] {
        assert_eq!(value(&opened, cx, field), expected);
    }
    let shown = value(&opened, cx, "form-address");
    assert!(
        shown.starts_with("postgres://tester:••••@db.example.com:6432/orders"),
        "{shown}"
    );
    assert!(has_password(&opened, cx));
    let note = says(&opened, cx, "form-address-note").unwrap();
    assert!(note.contains("not kept in the URL"), "{note}");
    assert!(!is_anywhere(PASSWORD, &opened, cx));

    for field in ["form-address", "form-label", "form-host", "form-password"] {
        opened.look(cx, |window, cx| {
            window.click(field, cx);
            window.press("secondary-z", cx);
            window.press("secondary-z", cx);
        });
        assert!(!is_anywhere(PASSWORD, &opened, cx), "{field}");
    }
    assert_eq!(value(&opened, cx, "form-host"), "db.example.com");
    super::choose(&opened, cx, tandem_core::Environment::Staging);
    opened.look(cx, |window, cx| window.click("form-save", cx));
    opened.settle(cx);
    let id = sources(&opened, cx)[0].id;
    let stored = tandem_core::SourceStore::password(&opened.store, id).unwrap();
    assert_eq!(stored.unwrap().expose(), PASSWORD);
}

/// Somebody who pastes in front of what stands there, or into the middle of it.
#[gpui_kit::test]
fn a_paste_into_an_address_that_is_half_there_is_read_as_a_whole(cx: &mut TestAppContext) {
    let opened = form(given(), cx);
    fill(&opened, cx, "form-address", "postgres://tester:");
    opened.look(cx, |window, cx| window.press("end", cx));
    let rest = ADDRESS.trim_start_matches("postgres://tester:");
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(rest.into()));
    opened.look(cx, |window, cx| window.press("secondary-v", cx));
    assert_eq!(value(&opened, cx, "form-host"), "db.example.com");
    assert!(!is_anywhere(PASSWORD, &opened, cx));
}

#[gpui_kit::test]
fn an_address_that_cannot_be_used_says_why_and_shows_no_password(cx: &mut TestAppContext) {
    for (address, kept) in [
        (
            "postgres://tester:tr0ub4dor@db.example.com",
            "postgres://tester:••••@db.example.com",
        ),
        (
            "mysql://tester@db.example.com",
            "mysql://tester@db.example.com",
        ),
        ("host=db.example.com password=tr0ub4dor", ""),
        ("postgres://tester:tr0ub4dor", ""),
        ("tr0ub4dor", ""),
        ("postgres://db.example.com/orders?password=tr0ub4dor", ""),
    ] {
        let opened = form(Given::new(), cx);
        paste(&opened, cx, "form-address", address);
        assert_eq!(marked(&opened, cx), ["address"], "{address}");
        let note = says(&opened, cx, "form-address-note").unwrap();
        assert!(
            note.starts_with("Tandem cannot use this address."),
            "{note}"
        );
        assert!(!is_anywhere(PASSWORD, &opened, cx), "{address}");
        assert_eq!(value(&opened, cx, "form-address"), kept);
        opened.look(cx, |window, cx| {
            window.click("form-address", cx);
            window.press("secondary-z", cx);
        });
        assert!(!is_anywhere(PASSWORD, &opened, cx), "{address}");
        cx.quit();
    }
}

#[gpui_kit::test]
fn a_typed_address_is_read_with_enter_and_when_it_is_left(cx: &mut TestAppContext) {
    for key in ["enter", "tab"] {
        let given = given();
        given.connector.on_address(
            "postgres://db.example.com",
            draft(config("db.example.com"), None),
        );
        let opened = form(given, cx);
        opened.look(cx, |window, cx| {
            window.click("form-address", cx);
            commit("postgres://db.example.com", window, cx);
        });
        assert_eq!(
            value(&opened, cx, "form-host"),
            "",
            "it is still being typed"
        );
        opened.look(cx, |window, cx| window.press(key, cx));
        assert_eq!(value(&opened, cx, "form-host"), "db.example.com", "{key}");
        cx.quit();
    }
}

/// A press on a button does not take the focus from the field, so nothing has read it yet.
#[gpui_kit::test]
fn a_typed_address_is_read_before_anything_is_done_with_the_form(cx: &mut TestAppContext) {
    for button in ["form-save", "form-test"] {
        let opened = form(given(), cx);
        fill(&opened, cx, "form-address", ADDRESS);
        opened.look(cx, |window, cx| window.click(button, cx));
        assert_eq!(value(&opened, cx, "form-host"), "db.example.com");
        assert_eq!(marked(&opened, cx), [""; 0], "{button}");
        assert!(sources(&opened, cx).is_empty());
        cx.quit();
    }
}

#[gpui_kit::test]
fn what_an_address_does_not_name_is_left_as_the_human_typed_it(cx: &mut TestAppContext) {
    let given = Given::new();
    let bare = PostgresConfig {
        role: String::new(),
        database: String::new(),
        ..config("prod-1.example.com")
    };
    given
        .connector
        .on_address("postgres://prod-1.example.com", draft(bare, None));
    let opened = form(given, cx);
    fill(&opened, cx, "form-role", "linh");
    fill(&opened, cx, "form-database", "x");
    fill(&opened, cx, "form-label", "Đơn hàng");
    fill(&opened, cx, "form-password", PASSWORD);
    paste(&opened, cx, "form-address", "postgres://prod-1.example.com");
    assert_eq!(value(&opened, cx, "form-role"), "linh");
    assert_eq!(value(&opened, cx, "form-label"), "Đơn hàng");
    fill(&opened, cx, "form-label", "");
    paste(&opened, cx, "form-address", "postgres://prod-1.example.com");
    assert_eq!(value(&opened, cx, "form-label"), "prod-1.example.com / x");
    assert_eq!(environment(&opened, cx), Some(3), "the host says prod");
    assert!(
        has_password(&opened, cx),
        "it was typed before there was a host"
    );
}

/// Otherwise the password of one server would be sent to another one.
#[gpui_kit::test]
fn the_password_of_one_address_does_not_stay_for_the_next(cx: &mut TestAppContext) {
    let given = given();
    let next = "postgres://db2.example.com";
    given
        .connector
        .on_address(next, draft(config("db2.example.com"), None));
    let opened = form(given, cx);
    paste(&opened, cx, "form-address", ADDRESS);
    assert!(has_password(&opened, cx));
    paste(&opened, cx, "form-address", next);
    assert_eq!(value(&opened, cx, "form-host"), "db2.example.com");
    assert!(!has_password(&opened, cx));
}

/// The dots stand for the password that is in its field already.
#[gpui_kit::test]
fn correcting_the_shown_address_keeps_the_password(cx: &mut TestAppContext) {
    let given = given();
    let opened = form(given, cx);
    paste(&opened, cx, "form-address", ADDRESS);
    let shown = value(&opened, cx, "form-address");
    let corrected = shown.replace("••••", "").replace("tester:@", "tester@");
    let corrected = corrected.replace("orders", "billing");
    let billing = PostgresConfig {
        database: "billing".into(),
        ..config("db.example.com")
    };
    opened
        .connector
        .on_address(&corrected, draft(billing, None));
    opened.look(cx, |window, cx| {
        window.click("form-address", cx);
        window.press("secondary-a", cx);
        commit(&shown.replace("orders", "billing"), window, cx);
        window.press("enter", cx);
    });
    assert_eq!(value(&opened, cx, "form-database"), "billing");
    assert!(has_password(&opened, cx));
    assert!(value(&opened, cx, "form-address").contains(":••••@"));
}

#[gpui_kit::test]
fn what_an_address_demands_of_tls_counts(cx: &mut TestAppContext) {
    let given = Given::new();
    let authority = Some("/srv/certificates/root.crt".into());
    let asked = PostgresConfig {
        tls: TlsMode::VerifyAuthority,
        authority,
        ..config("db.example.com")
    };
    given
        .connector
        .on_address("postgres://a", draft(asked, None));
    let opened = form(given, cx);
    paste(&opened, cx, "form-address", "postgres://a");
    assert_eq!(
        says(&opened, cx, "form-tls").unwrap(),
        "TLS: Verify certificate"
    );
    assert!(says(&opened, cx, "form-authority").is_some());
    fill(&opened, cx, "form-host", "localhost");
    assert_eq!(
        says(&opened, cx, "form-tls").unwrap(),
        "TLS: Verify certificate",
        "a typed host does not take it back"
    );
}

/// Passwords are copied with the end of their line more often than not.
#[gpui_kit::test]
fn the_end_of_the_line_is_not_part_of_a_pasted_password(cx: &mut TestAppContext) {
    let opened = super::filled(Given::new(), cx);
    paste(&opened, cx, "form-password", "tr0ub4dor \r\n");
    opened.look(cx, |window, cx| {
        let typed = focused(window, cx).read(cx).value();
        assert_eq!(typed, "tr0ub4dor ");
    });
}

#[gpui_kit::test]
fn an_address_on_a_disk_that_does_not_answer_ends_by_itself(cx: &mut TestAppContext) {
    let opened = form(given(), cx);
    // Nothing of the runtime runs between these two, as if its thread were stuck.
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(ADDRESS.into()));
    opened.look(cx, |window, cx| window.click("form-address", cx));
    opened.without_runtime(cx, |cx, window| {
        window.look(cx, |window, cx| window.press("secondary-v", cx));
        cx.executor().advance_clock(Duration::from_millis(1));
        assert_eq!(
            window.look(cx, |window, _| window
                .find("form-address-note")
                .label()
                .unwrap()
                .to_owned()),
            "Reading the address"
        );
        cx.executor().advance_clock(READING_ENDS_AFTER);
        cx.run_until_parked();
    });
    let note = says(&opened, cx, "form-address-note").unwrap();
    assert!(note.contains("could not be read in time"), "{note}");
    assert!(!is_anywhere(PASSWORD, &opened, cx));
    opened.look(cx, |window, _| assert!(has_focus(window, "form-address")));
}
