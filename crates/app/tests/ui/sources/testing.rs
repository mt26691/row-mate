//! The test of a connection, as the human sees it.

use super::{choose, config, fill, filled, form, marked, paste, says};
use crate::support::{Given, Opened, has_focus};
use gpui_kit::{Role, TestAppContext, test::TestWindowExt};
use std::time::Duration;
use tandem_app::sources::TEST_ENDS_AFTER;
use tandem_core::{CloudRefusal, ConnectCause, ConnectError, Environment, TlsMode};
use tandem_runtime::{
    BigQueryReport, DatabaseReport, Findings, SourceDraft, SourceReport, TlsReport,
};
use tandem_testkit::{Gate, connect_error, script};

fn test(opened: &Opened, cx: &mut TestAppContext) {
    opened.look(cx, |window, cx| window.click("form-test", cx));
}

/// What the server says in every failure here. The human has to see it in its own words.
const SAID: &str = "Lỗi từ máy chủ: không được";

fn fails_with(cause: ConnectCause) -> Given {
    let given = Given::new();
    given.connector.on_connect(script().fail(ConnectError {
        message: SAID.into(),
        code: Some("XX000".into()),
        cause,
    }));
    given
}

/// A server of a database that the test got to.
fn found(report: DatabaseReport) -> SourceReport {
    SourceReport {
        took: Duration::ZERO,
        found: Findings::Database(report),
    }
}

fn report() -> DatabaseReport {
    DatabaseReport {
        server: "PostgreSQL 16.4".into(),
        tls: Some(TlsReport {
            version: "TLS 1.3".into(),
            verified: true,
        }),
        role: "linh_ro".into(),
        readable_tables: 18,
        writable_tables: 0,
    }
}

#[gpui_kit::test]
fn each_failure_marks_its_field_with_words_of_its_own(cx: &mut TestAppContext) {
    let cases = [
        (
            ConnectCause::UnknownHost,
            "host",
            "No server has this name.",
        ),
        (ConnectCause::ClosedPort, "port", "on port 5432"),
        (
            ConnectCause::UntrustedCertificate,
            "tls",
            "does not trust the server’s certificate.",
        ),
        (
            ConnectCause::BadCertificate,
            "tls",
            "certificate is not valid.",
        ),
        (
            ConnectCause::WrongPassword,
            "password",
            "refused this password for tester",
        ),
        (
            ConnectCause::UnknownDatabase,
            "database",
            "no database “orders”",
        ),
        (ConnectCause::NoFreeSlot, "host", "no free connection"),
    ];
    for (cause, field, words) in cases {
        let opened = filled(fails_with(cause), cx);
        fill(&opened, cx, "form-password", "x");
        test(&opened, cx);
        assert_eq!(marked(&opened, cx), [field], "{words}");
        opened.look(cx, |window, _| {
            let note = window.find(gpui_kit::ElementId::Name(
                format!("form-{field}-note").into(),
            ));
            assert!(note.visible());
            let note = note.label().unwrap().to_owned();
            assert!(note.contains(words), "{note}");
            if field == "tls" {
                assert!(note.contains(SAID), "the connector explains it: {note}");
            } else {
                let said = window.find("form-server");
                assert!(said.visible());
                assert_eq!(said.label(), Some(&*format!("XX000: {SAID}")));
            }
            assert_eq!(window.find("form-test").label(), Some("Test again"));
            if field != "tls" {
                let id = gpui_kit::ElementId::Name(format!("form-{field}").into());
                assert!(has_focus(window, id), "{field} can be corrected at once");
            }
        });
        let is_said_apart = says(&opened, cx, "form-server").is_some();
        assert_eq!(is_said_apart, field != "tls", "nothing is said twice");
        cx.quit();
    }
}

#[gpui_kit::test]
fn without_a_password_the_server_did_not_refuse_one(cx: &mut TestAppContext) {
    let opened = filled(fails_with(ConnectCause::WrongPassword), cx);
    test(&opened, cx);
    let note = says(&opened, cx, "form-password-note").unwrap();
    assert!(note.contains("did not let tester in"), "{note}");
}

#[gpui_kit::test]
fn every_other_failure_is_told_in_the_words_of_the_server(cx: &mut TestAppContext) {
    for cause in [
        ConnectCause::Other,
        ConnectCause::NoAnswer,
        ConnectCause::Cloud(CloudRefusal::LoginExpired),
    ] {
        let opened = filled(fails_with(cause), cx);
        test(&opened, cx);
        assert!(marked(&opened, cx).is_empty(), "nobody knows which field");
        opened.look(cx, |window, _| {
            let failed = window.find("form-failed");
            assert_eq!(failed.role(), Some(Role::Alert));
            assert!(failed.label().unwrap().contains("could not connect"));
            assert!(window.find("form-server").label().unwrap().contains(SAID));
        });
        cx.quit();
    }
}

#[gpui_kit::test]
fn a_success_says_what_was_reached_and_what_the_role_may_do(cx: &mut TestAppContext) {
    let given = Given::new();
    given.connector.set_report(found(report()));
    given
        .connector
        .on_connect(script().wait(Duration::from_millis(42)));
    let opened = filled(given, cx);
    test(&opened, cx);
    opened.pass(cx, Duration::from_millis(42));
    assert_eq!(
        says(&opened, cx, "form-connected").unwrap(),
        "Connected in 42 ms. PostgreSQL 16.4, TLS 1.3, certificate verified."
    );
    assert_eq!(
        says(&opened, cx, "form-rights").unwrap(),
        "Your role linh_ro can read 18 tables and write to none."
    );
    assert!(
        super::sources(&opened, cx).is_empty(),
        "a test saves nothing"
    );
}

#[gpui_kit::test]
fn a_connection_that_is_not_safe_is_not_called_so(cx: &mut TestAppContext) {
    let tls = TlsReport {
        version: "TLS 1.2".into(),
        verified: false,
    };
    for (tls, words) in [
        (Some(tls), "TLS 1.2, certificate not checked"),
        (None, "not encrypted"),
    ] {
        let given = Given::new();
        given
            .connector
            .set_report(found(DatabaseReport { tls, ..report() }));
        let opened = filled(given, cx);
        test(&opened, cx);
        let connected = says(&opened, cx, "form-connected").unwrap();
        assert!(connected.contains(words), "{connected}");
        cx.quit();
    }
}

#[gpui_kit::test]
fn a_test_needs_an_address_and_no_label(cx: &mut TestAppContext) {
    let opened = form(Given::new(), cx);
    test(&opened, cx);
    assert_eq!(marked(&opened, cx), ["host", "database", "role"]);
    opened.look(cx, |window, _| assert!(has_focus(window, "form-host")));
    for field in ["form-host", "form-database", "form-role"] {
        fill(&opened, cx, field, "x");
    }
    test(&opened, cx);
    assert!(says(&opened, cx, "form-connected").is_some());
}

#[gpui_kit::test]
fn a_test_that_nobody_answers_ends_by_itself(cx: &mut TestAppContext) {
    for silence in [script().hang(), script().panic()] {
        let given = Given::new();
        given.connector.on_connect(silence);
        let opened = filled(given, cx);
        test(&opened, cx);
        for _ in 0..3 {
            opened.pass(cx, Duration::from_secs(1));
        }
        opened.pass(cx, TEST_ENDS_AFTER);
        for _ in 0..TEST_ENDS_AFTER.as_secs() {
            opened.pass(cx, Duration::from_secs(1));
        }
        assert!(says(&opened, cx, "form-testing").is_none());
        assert!(says(&opened, cx, "form-failed").is_some());
        assert_eq!(says(&opened, cx, "form-test").unwrap(), "Test again");
        cx.quit();
    }
}

#[gpui_kit::test]
fn a_test_says_that_it_runs_and_can_be_given_up(cx: &mut TestAppContext) {
    let given = Given::new();
    let gate = Gate::new();
    given.connector.on_connect(script().hold(&gate));
    let opened = filled(given, cx);
    opened.look(cx, |window, cx| {
        super::tab_to("form-test", window, cx);
        window.press("enter", cx);
    });
    assert_eq!(
        says(&opened, cx, "form-testing").unwrap(),
        "Testing the connection"
    );
    opened.pass(cx, Duration::from_secs(1));
    opened.pass(cx, Duration::from_secs(1));
    assert_eq!(
        says(&opened, cx, "form-testing").unwrap(),
        "Testing the connection, 2 s"
    );
    opened.look(cx, |window, cx| {
        let stop = window.find("form-test");
        assert_eq!(stop.label(), Some("Stop testing"));
        assert_eq!(stop.focused(), Some(true), "the same key stops it");
        window.press("enter", cx);
    });
    gate.open();
    assert!(says(&opened, cx, "form-testing").is_none());
    assert!(says(&opened, cx, "form-connected").is_none());
    assert!(says(&opened, cx, "form-failed").is_none());
    assert_eq!(says(&opened, cx, "form-test").unwrap(), "Test connection");
}

#[gpui_kit::test]
fn a_change_of_any_field_takes_the_old_result_away(cx: &mut TestAppContext) {
    let given = Given::new();
    let address = "postgres://other@db2.example.com/orders";
    given.connector.on_address(
        address,
        SourceDraft {
            config: tandem_core::SourceConfig::Postgres(config("db2.example.com")),
            password: None,
        },
    );
    let opened = filled(given, cx);
    let after = |cx: &mut TestAppContext, what: &str, change: &dyn Fn(&mut TestAppContext)| {
        test(&opened, cx);
        assert!(says(&opened, cx, "form-connected").is_some(), "{what}");
        change(cx);
        assert!(says(&opened, cx, "form-connected").is_none(), "{what}");
    };
    for (field, text) in [
        ("form-label", "other"),
        ("form-host", "db3.example.com"),
        ("form-host", "db4 "),
        ("form-port", "5433"),
        ("form-database", "other"),
        ("form-schema", "other"),
        ("form-role", "other"),
        ("form-password", "other"),
    ] {
        after(cx, field, &|cx| fill(&opened, cx, field, text));
    }
    after(cx, "the environment", &|cx| {
        choose(&opened, cx, Environment::Staging)
    });
    after(cx, "an address", &|cx| {
        paste(&opened, cx, "form-address", address)
    });
    after(cx, "the TLS mode", &|cx| {
        opened.look(cx, |window, cx| window.click("form-tls", cx));
        opened.look(cx, |window, cx| window.press("up", cx));
        opened.look(cx, |window, cx| window.press("enter", cx));
    });
}

#[gpui_kit::test]
fn an_answer_about_what_stood_there_before_is_not_shown(cx: &mut TestAppContext) {
    let given = Given::new();
    let gate = Gate::new();
    given.connector.on_connect(script().hold(&gate));
    let opened = filled(given, cx);
    test(&opened, cx);
    fill(&opened, cx, "form-host", "db2.example.com");
    assert!(says(&opened, cx, "form-testing").is_none());
    gate.open();
    assert!(says(&opened, cx, "form-connected").is_none());
}

/// The human may have gone on in the meantime, and would write into the wrong field.
#[gpui_kit::test]
fn a_failure_does_not_take_the_cursor_from_another_field(cx: &mut TestAppContext) {
    let given = Given::new();
    let gate = Gate::new();
    let refused = connect_error(ConnectCause::WrongPassword);
    given
        .connector
        .on_connect(script().hold(&gate).fail(refused));
    let opened = filled(given, cx);
    test(&opened, cx);
    opened.look(cx, |window, cx| window.click("form-schema", cx));
    gate.open();
    assert_eq!(marked(&opened, cx), ["password"]);
    opened.look(cx, |window, _| assert!(has_focus(window, "form-schema")));
}

#[gpui_kit::test]
fn a_certificate_file_is_no_remedy_for_a_bad_certificate(cx: &mut TestAppContext) {
    let opened = filled(fails_with(ConnectCause::BadCertificate), cx);
    test(&opened, cx);
    assert_eq!(marked(&opened, cx), ["tls"]);
    assert!(says(&opened, cx, "form-certificate").is_none());
}

#[gpui_kit::test]
fn an_unknown_authority_can_be_trusted_by_its_file(cx: &mut TestAppContext) {
    let opened = filled(fails_with(ConnectCause::UntrustedCertificate), cx);
    assert!(says(&opened, cx, "form-certificate").is_none());
    test(&opened, cx);
    opened.look(cx, |window, cx| window.click("form-certificate", cx));
    cx.simulate_path_prompt_response(|_| None);
    assert_eq!(marked(&opened, cx), ["tls"], "the dialog was only closed");
    opened.look(cx, |window, cx| window.click("form-certificate", cx));
    let file = std::path::PathBuf::from("/srv/certificates/root.crt");
    let chosen = file.clone();
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && !options.multiple);
        Some(vec![chosen])
    });
    assert!(marked(&opened, cx).is_empty());
    assert_eq!(
        says(&opened, cx, "form-authority").unwrap(),
        "Trusts only the authority in /srv/certificates/root.crt"
    );
    opened.look(cx, |window, cx| {
        assert!(
            has_focus(window, "form-test"),
            "testing again is the next step"
        );
        window.click("form-save", cx);
    });
    let stored = super::sources(&opened, cx).remove(0);
    let tandem_core::SourceConfig::Postgres(stored) = &stored.config else {
        panic!("not PostgreSQL")
    };
    assert_eq!(stored.authority, Some(file));
    assert_eq!(stored.tls, TlsMode::VerifyFull);
}

#[gpui_kit::test]
fn a_source_can_be_saved_after_a_failed_test_and_while_one_runs(cx: &mut TestAppContext) {
    for connecting in [
        script().fail(connect_error(ConnectCause::UnknownHost)),
        script().hang(),
    ] {
        let given = Given::new();
        given.connector.on_connect(connecting);
        let opened = filled(given, cx);
        test(&opened, cx);
        opened.look(cx, |window, cx| window.click("form-save", cx));
        assert_eq!(super::sources(&opened, cx).len(), 1);
        cx.quit();
    }
}

/// The runtime asks the connector that belongs to the source, so this is a fault of ours. It must not look like success.
#[gpui_kit::test]
fn the_answer_of_another_kind_of_server_is_no_success(cx: &mut TestAppContext) {
    let given = Given::new();
    given.connector.set_report(SourceReport {
        took: Duration::ZERO,
        found: Findings::BigQuery(BigQueryReport {
            datasets: Ok(3),
            queries: Ok(()),
        }),
    });
    let opened = filled(given, cx);
    test(&opened, cx);
    assert_eq!(says(&opened, cx, "form-connected"), None);
    let failed = says(&opened, cx, "form-server").unwrap();
    assert!(failed.contains("no PostgreSQL server"), "{failed}");
}
