//! The question for a password: when it is asked, what each answer does, and where the focus is.

mod kept;
mod two_sides;

use crate::{
    editor::{able, sent, shows},
    support::{Given, Opened, has_focus},
    tabs::{assert_focus, says, tab},
};
use gpui_kit::{
    ClipboardItem, Role, TestAppContext,
    test::{TestQueryExt, TestWindowExt},
};
use tandem_core::{ConnectCause, ConnectError, Environment, PasswordState, SourceId, TabId};
use tandem_testkit::{Gate, script};

const SOURCE: SourceId = SourceId::new(1);
const PASSWORD: &str = "pa55-of-nobody";
const RUN: &str = "secondary-enter";

/// `prod-primary` wants a password that nobody has, and two tabs are open there.
fn given() -> Given {
    let given = Given::new()
        .source_of("prod-primary", Environment::Production)
        .tab(1, "check order 8841", "SELECT 1")
        .tab(1, "payments", "SELECT 2");
    given.connector.demand_password(PASSWORD);
    given
}

/// Run was pressed in the first tab, and the question is there.
fn asked(given: Given, cx: &mut TestAppContext) -> Opened {
    let opened = given.open(cx);
    opened.press(RUN, cx);
    opened.settle(cx);
    opened
}

fn type_in(text: &str, opened: &Opened, cx: &mut TestAppContext) {
    opened.look(cx, |window, cx| window.input(text, cx));
}

/// With Tab or Shift+Tab, and fails if that leads nowhere near.
fn go_to(id: &'static str, key: &str, opened: &Opened, cx: &mut TestAppContext) {
    opened.look(cx, |window, cx| {
        for _ in 0..40 {
            window.press(key, cx);
            assert!(window.focused(cx).is_some(), "the focus is lost");
            if has_focus(window, id) {
                return;
            }
        }
        panic!("no way to {id}");
    });
}

fn is_asked(opened: &Opened, cx: &mut TestAppContext) -> bool {
    opened.look(cx, |window, _| {
        window.try_find("password-question").is_some()
    })
}

fn in_the_field(opened: &Opened, cx: &mut TestAppContext) -> bool {
    opened.look(cx, |window, _| has_focus(window, "password"))
}

fn state(opened: &Opened, cx: &mut TestAppContext) -> PasswordState {
    opened.desk.read_with(cx, |desk, _| {
        desk.workspace().source(SOURCE).unwrap().password
    })
}

#[gpui_kit::test]
fn a_run_without_a_password_asks_for_it_in_its_tab(cx: &mut TestAppContext) {
    let opened = asked(given(), cx);
    opened.look(cx, |window, _| {
        let question = window.find("password-question");
        assert_eq!(question.role(), Some(Role::Dialog));
        assert_eq!(question.label(), Some("Password for prod-primary"));
        assert_eq!(
            window.find("question-environment").label(),
            Some("Production")
        );
        assert_eq!(
            window.find("password-why").label(),
            Some("PostgreSQL asks for the password of tester. Tandem has none.")
        );
        assert!(has_focus(window, "password"));
        assert_eq!(
            window.find(("password-keep", 0usize)).selected(),
            Some(true),
            "the keychain is the default"
        );
    });
    // Behind it nothing is said that the question does not say, and below it is the line of a run that waits.
    for id in ["run-state", "run-more", "run-cancel", "run-password"] {
        assert!(says(&opened, id, cx).is_none(), "{id}");
    }
    opened.look(cx, |window, _| {
        assert_eq!(
            window.find(("status", 0usize)).label(),
            Some("Not connected")
        );
        assert_eq!(
            window.find(("status", 1usize)).label(),
            Some("Waiting for the password")
        );
    });
    assert!(sent(&opened).is_empty());
}

#[gpui_kit::test]
fn the_right_password_runs_the_statement_and_goes_to_the_keychain(cx: &mut TestAppContext) {
    let opened = asked(given(), cx);
    type_in(PASSWORD, &opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    assert!(!is_asked(&opened, cx));
    assert_eq!(sent(&opened), ["SELECT 1"]);
    assert_eq!(state(&opened, cx), PasswordState::InKeychain);
    assert!(opened.store.has_password(SOURCE, PASSWORD));
    // The next key goes to the text again.
    assert_focus(&opened, "editor", cx);
    assert!(says(&opened, "unstored", cx).is_none());
}

#[gpui_kit::test]
fn a_password_until_you_quit_never_reaches_the_keychain(cx: &mut TestAppContext) {
    let opened = asked(given(), cx);
    opened.click(("password-keep", 1usize), cx);
    opened.look(cx, |window, cx| {
        // A press on the choice does not take the focus from the field, or gives it back with one key.
        window.click("password", cx);
        window.input(PASSWORD, cx);
    });
    opened.click("password-connect", cx);
    assert!(!is_asked(&opened, cx));
    assert_eq!(sent(&opened), ["SELECT 1"]);
    assert_eq!(state(&opened, cx), PasswordState::OnlyThisSessionByChoice);
    assert!(!opened.store.has_any_password(SOURCE));
    assert!(says(&opened, "unstored", cx).is_none());
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn the_keyboard_alone_is_enough(cx: &mut TestAppContext) {
    let opened = asked(given(), cx);
    type_in(PASSWORD, &opened, cx);
    opened.look(cx, |window, cx| {
        window.press("tab", cx);
        window.press("right", cx);
        window.press("tab", cx);
        assert!(has_focus(window, "password-connect"));
        window.press("tab", cx);
        assert!(has_focus(window, "password-leave"));
        // It goes round, and never into the tab below.
        window.press("tab", cx);
        assert!(has_focus(window, "password"));
        window.press("shift-tab", cx);
        window.press("shift-tab", cx);
        window.press("enter", cx);
    });
    opened.settle(cx);
    assert_eq!(state(&opened, cx), PasswordState::OnlyThisSessionByChoice);
    assert_eq!(sent(&opened), ["SELECT 1"]);
}

#[gpui_kit::test]
fn a_wrong_password_is_asked_again_and_never_stored(cx: &mut TestAppContext) {
    let opened = asked(given(), cx);
    type_in("a typing error", &opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    let refused = "PostgreSQL refused this password for tester. Type it again. If the role is wrong, change it in \
                   the source settings.";
    assert_eq!(says(&opened, "password-note", cx).as_deref(), Some(refused));
    opened.look(cx, |window, _| {
        assert_eq!(window.find("password-note").role(), Some(Role::Alert));
        let named = format!("Password. {refused}");
        assert_eq!(window.find("password").label(), Some(named.as_str()));
        assert!(
            window.try_find("password-why").is_none(),
            "it says more than that"
        );
        assert!(has_focus(window, "password"));
    });
    assert!(!opened.store.has_any_password(SOURCE));
    assert!(sent(&opened).is_empty());
    // It is selected, so what is typed now takes its place.
    type_in(PASSWORD, &opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    assert_eq!(sent(&opened), ["SELECT 1"]);
    assert!(opened.store.has_password(SOURCE, PASSWORD));
}

#[gpui_kit::test]
fn an_empty_field_is_no_answer(cx: &mut TestAppContext) {
    let opened = asked(given(), cx);
    let connections = opened.connector.connections();
    for by_key in [true, false] {
        match by_key {
            true => opened.press("enter", cx),
            false => opened.click("password-connect", cx),
        }
        assert_eq!(
            says(&opened, "password-note", cx).as_deref(),
            Some("Type the password first.")
        );
        assert!(in_the_field(&opened, cx));
        type_in("x", &opened, cx);
        assert!(says(&opened, "password-note", cx).is_none());
        opened.press("backspace", cx);
    }
    assert_eq!(opened.connector.connections(), connections);
}

#[gpui_kit::test]
fn a_password_that_tandem_had_is_not_called_the_one_you_typed(cx: &mut TestAppContext) {
    let kept = Given::new()
        .source("prod-primary")
        .password("the one of last year")
        .tab(1, "check order 8841", "SELECT 1");
    kept.connector.demand_password(PASSWORD);
    let opened = asked(kept, cx);
    assert_eq!(
        says(&opened, "password-note", cx).as_deref(),
        Some(
            "PostgreSQL refused the password that Tandem has for tester. It may have been changed. Type the new one."
        )
    );
    assert!(in_the_field(&opened, cx));
    type_in(PASSWORD, &opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    assert!(
        opened.store.has_password(SOURCE, PASSWORD),
        "it replaces the old one"
    );

    // The connector found it in the file, and the server did not take it.
    let in_file = given();
    in_file.connector.on_connect(script().fail(ConnectError {
        message: "password authentication failed for user \"tester\"".into(),
        code: Some("28P01".into()),
        cause: ConnectCause::WrongPassword,
    }));
    let opened = asked(in_file, cx);
    let note = says(&opened, "password-note", cx).unwrap();
    assert!(
        note.starts_with("PostgreSQL refused the password in ~/.pgpass for tester."),
        "{note}"
    );
    // Our words say the same as the server's.
    assert!(says(&opened, "form-server", cx).is_none());
}

/// The server can refuse for another reason than the password, and the connector can have something to add.
#[gpui_kit::test]
fn what_the_server_and_the_connector_add_is_there_too(cx: &mut TestAppContext) {
    let refuses = given();
    refuses.connector.on_connect(script().fail(ConnectError {
        message: "role \"tester\" is not permitted to log in".into(),
        code: Some("28000".into()),
        cause: ConnectCause::WrongPassword,
    }));
    let opened = asked(refuses, cx);
    assert_eq!(
        says(&opened, "form-server", cx).as_deref(),
        Some("28000: role \"tester\" is not permitted to log in")
    );

    let ignored = given();
    ignored.connector.on_connect(script().fail(ConnectError {
        message: "The server asks for a password, and there is none. ~/.pgpass was not used, because it cannot be \
                  read."
            .into(),
        code: None,
        cause: ConnectCause::WrongPassword,
    }));
    let opened = asked(ignored, cx);
    assert_eq!(
        says(&opened, "password-more", cx).as_deref(),
        Some("~/.pgpass was not used, because it cannot be read.")
    );
}

/// Of a source whose password is in a keychain that is locked.
fn locked(cx: &mut TestAppContext) -> Opened {
    let given = Given::new().source("prod-primary").password(PASSWORD).tab(
        1,
        "check order 8841",
        "SELECT 1",
    );
    given.connector.demand_password(PASSWORD);
    given.store.lock_keychain(true);
    asked(given, cx)
}

#[gpui_kit::test]
fn a_keychain_that_does_not_hand_it_over_can_be_asked_again(cx: &mut TestAppContext) {
    let opened = locked(cx);
    let who = match cfg!(target_os = "macos") {
        true => "macOS",
        false => "The system",
    };
    let why = format!(
        "{who} did not let Tandem use the keychain, where this password is. Type it here, or ask the keychain again."
    );
    assert_eq!(says(&opened, "password-why", cx), Some(why));
    assert!(in_the_field(&opened, cx));
    opened.look(cx, |window, _| {
        let session = window.find(("password-keep", 1usize));
        assert_eq!(session.selected(), Some(true), "it would be refused again");
    });
    opened.click("password-keychain", cx);
    assert!(is_asked(&opened, cx), "it is still locked");
    opened.store.lock_keychain(false);
    opened.click("password-keychain", cx);
    assert!(!is_asked(&opened, cx));
    assert_eq!(sent(&opened), ["SELECT 1"]);
    assert_focus(&opened, "editor", cx);

    let opened = locked(cx);
    type_in(PASSWORD, &opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    assert_eq!(sent(&opened), ["SELECT 1"]);
    assert!(
        says(&opened, "unstored", cx).is_none(),
        "nobody wanted it there"
    );
}

#[gpui_kit::test]
fn who_does_not_connect_can_still_enter_the_password_later(cx: &mut TestAppContext) {
    for how in ["esc in the field", "esc on a button", "the button"] {
        let opened = asked(given(), cx);
        type_in("half a passw", &opened, cx);
        match how {
            "esc in the field" => opened.press("escape", cx),
            "esc on a button" => opened.press("tab tab escape", cx),
            _ => opened.click("password-leave", cx),
        }
        opened.settle(cx);
        assert!(!is_asked(&opened, cx), "{how}");
        shows(
            &opened,
            "Not connected",
            "prod-primary needs a password. The statement was not sent.",
            cx,
        );
        assert_eq!(
            says(&opened, ("status", 0usize), cx).as_deref(),
            Some("Not connected")
        );
        assert_focus(&opened, "editor", cx);
        opened.click("run-password", cx);
        assert!(in_the_field(&opened, cx), "{how}");
        opened.look(cx, |window, _| {
            assert_ne!(window.find("password").value(), Some("half a passw"));
        });
        type_in(PASSWORD, &opened, cx);
        opened.press("enter", cx);
        opened.settle(cx);
        assert_eq!(sent(&opened), ["SELECT 1"], "{how}");
    }
}

#[gpui_kit::test]
fn other_tabs_wait_for_the_same_question_and_lead_to_it(cx: &mut TestAppContext) {
    let opened = asked(given(), cx);
    opened.click(tab(1), cx);
    assert!(!is_asked(&opened, cx), "it covers only its own tab");
    assert_focus(&opened, "editor", cx);
    opened.press(RUN, cx);
    opened.settle(cx);
    assert!(!is_asked(&opened, cx));
    assert_focus(&opened, "editor", cx);
    shows(
        &opened,
        "Waiting for the password of prod-primary",
        "The question is in “check order 8841”. This runs as soon as you have answered it.",
        cx,
    );
    assert_eq!(
        able(&opened, cx),
        (false, true),
        "it can be cancelled above the text"
    );
    assert!(says(&opened, "run-cancel", cx).is_none());
    // By the mouse, and the keys follow.
    opened.click("run-password", cx);
    assert_focus(&opened, "password", cx);
    // By the keyboard.
    opened.click(tab(1), cx);
    opened.press("f6", cx);
    go_to("run-password", "tab", &opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    assert!(in_the_field(&opened, cx));
    type_in(PASSWORD, &opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    let mut sent = sent(&opened);
    sent.sort();
    assert_eq!(sent, ["SELECT 1", "SELECT 2"], "one answer is for both");
}

#[gpui_kit::test]
fn a_question_moves_on_when_its_tab_is_closed(cx: &mut TestAppContext) {
    let opened = asked(given(), cx);
    opened.click(tab(1), cx);
    opened.press(RUN, cx);
    opened.settle(cx);
    opened.click(tab(0), cx);
    type_in("pa55", &opened, cx);
    opened.press("secondary-w", cx);
    opened.settle(cx);
    assert!(is_asked(&opened, cx), "the other tab still waits");
    assert!(in_the_field(&opened, cx));
    type_in("-of-nobody", &opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    assert_eq!(
        sent(&opened),
        ["SELECT 2"],
        "and nothing of what was typed is lost"
    );
}

#[gpui_kit::test]
fn while_the_server_looks_at_it_one_can_still_leave(cx: &mut TestAppContext) {
    let gate = Gate::new();
    let held = given();
    let opened = asked(held, cx);
    opened.connector.on_connect(script().hold(&gate));
    type_in(PASSWORD, &opened, cx);
    opened.press("enter", cx);
    opened.look(cx, |window, _| {
        let connect = window.find("password-connect");
        assert_eq!(connect.label(), Some("Connecting…"));
        assert_eq!(connect.disabled(), Some(true));
        assert!(has_focus(window, "password"));
    });
    // Nothing more can be typed, and a second Enter is no second answer.
    type_in("x", &opened, cx);
    opened.press("enter", cx);
    // The other tab says what is so.
    opened.click(tab(1), cx);
    opened.press(RUN, cx);
    opened.settle(cx);
    shows(
        &opened,
        "Waiting for a connection",
        "You have answered for prod-primary. This runs as soon as Tandem is connected.",
        cx,
    );
    opened.click(tab(0), cx);
    opened.press("escape", cx);
    opened.settle(cx);
    assert!(!is_asked(&opened, cx));
    shows(
        &opened,
        "Cancelled",
        "The statement was not sent to prod-primary.",
        cx,
    );
    assert_focus(&opened, "editor", cx);
    gate.open();
    opened.settle(cx);
    assert!(sent(&opened).is_empty());
    assert!(!opened.store.has_any_password(SOURCE));
}

#[gpui_kit::test]
fn a_keychain_that_does_not_take_it_is_told_and_asked_again(cx: &mut TestAppContext) {
    let opened = asked(given(), cx);
    opened.store.lock_keychain(true);
    type_in(PASSWORD, &opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    assert_eq!(sent(&opened), ["SELECT 1"], "it works all the same");
    let who = match cfg!(target_os = "macos") {
        true => "macOS",
        false => "The system",
    };
    let words = format!(
        "Connected, but the password was not stored. {who} did not let Tandem use the keychain. Tandem keeps it until \
         you quit."
    );
    assert_eq!(says(&opened, "line-says", cx), Some(words));
    assert_focus(&opened, "editor", cx);
    // Only where it was typed.
    opened.click(tab(1), cx);
    assert!(says(&opened, "unstored", cx).is_none());
    opened.click(tab(0), cx);
    // Still locked, and the button keeps the focus.
    opened.press("secondary-1", cx);
    go_to("unstored-again", "tab", &opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    assert_focus(&opened, "unstored-again", cx);
    opened.store.lock_keychain(false);
    opened.press("enter", cx);
    opened.settle(cx);
    assert!(says(&opened, "unstored", cx).is_none());
    assert!(opened.store.has_password(SOURCE, PASSWORD));
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn the_line_about_the_keychain_can_be_hidden(cx: &mut TestAppContext) {
    let opened = asked(given(), cx);
    opened.store.lock_keychain(true);
    type_in(PASSWORD, &opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    opened.press("secondary-1", cx);
    go_to("unstored-hide", "tab", &opened, cx);
    opened.press("enter", cx);
    assert!(says(&opened, "unstored", cx).is_none());
    assert_focus(&opened, "editor", cx);
}

#[gpui_kit::test]
fn a_question_takes_the_focus_only_where_the_person_is(cx: &mut TestAppContext) {
    // It comes while the person is in another tab.
    let gate = Gate::new();
    let held = given();
    held.connector.on_connect(script().hold(&gate));
    let opened = held.open(cx);
    opened.press(RUN, cx);
    opened.click(tab(1), cx);
    gate.open();
    opened.settle(cx);
    assert_focus(&opened, "editor", cx);
    type_in("x", &opened, cx);
    opened.desk.read_with(cx, |desk, _| {
        let text = &desk.workspace().tab(TabId::new(1002)).unwrap().text;
        assert!(text.to_string().contains('x'));
    });
    // Coming back, the next key is for the question.
    opened.click(tab(0), cx);
    assert!(in_the_field(&opened, cx));

    // It comes while the person gives the tab a name.
    let gate = Gate::new();
    let held = given();
    held.connector.on_connect(script().hold(&gate));
    let opened = held.open(cx);
    opened.press(RUN, cx);
    opened.look(cx, |window, cx| window.double_click(tab(0), cx));
    assert_focus(&opened, "tab-name", cx);
    gate.open();
    opened.settle(cx);
    assert!(is_asked(&opened, cx));
    assert_focus(&opened, "tab-name", cx);
    opened.press("enter", cx);
    opened.settle(cx);
    assert!(
        in_the_field(&opened, cx),
        "what is below cannot have it back"
    );
}

#[gpui_kit::test]
fn nobody_gets_into_the_tab_below(cx: &mut TestAppContext) {
    let opened = asked(given(), cx);
    opened.look(cx, |window, cx| {
        // Where the text is, and where Run is.
        window.click("editor", cx);
        window.click("editor-run", cx);
        window.click("editor-source", cx);
    });
    assert!(in_the_field(&opened, cx));
    // On the words of the card.
    for words in ["question-title", "password-why"] {
        opened.click(words, cx);
        assert!(in_the_field(&opened, cx), "{words}");
    }
    type_in("x", &opened, cx);
    opened.desk.read_with(cx, |desk, _| {
        let text = &desk.workspace().tab(TabId::new(1001)).unwrap().text;
        assert_eq!(text.to_string(), "SELECT 1");
    });
    // From the sidebar with Tab.
    opened.click(("source", 1u64), cx);
    opened.look(cx, |window, cx| {
        window.press("secondary-1", cx);
        for _ in 0..8 {
            window.press("tab", cx);
            assert!(!has_focus(window, "editor"));
            assert!(window.focused(cx).is_some());
        }
    });
}

/// Neither on the screen nor for a screen reader, nor in what a fault of ours could print.
#[gpui_kit::test]
fn the_password_is_nowhere_but_where_it_belongs(cx: &mut TestAppContext) {
    let opened = asked(given(), cx);
    opened.store.lock_keychain(true);
    let nowhere = |opened: &Opened, cx: &mut TestAppContext| {
        opened.look(cx, |window, _| {
            for element in window.elements() {
                assert!(
                    !format!("{element:?}").contains("pa55"),
                    "{:?}",
                    element.path()
                );
                let told = [element.label(), element.value(), element.description()];
                assert!(!told.into_iter().flatten().any(|told| told.contains("pa55")));
            }
        });
        opened.desk.read_with(cx, |desk, _| {
            let source = desk.workspace().source(SOURCE);
            let question = desk.workspace().password_question(SOURCE);
            assert!(!format!("{source:?} {question:?}").contains("pa55"));
        });
    };
    // With the end of its line, as it is copied from a file.
    cx.write_to_clipboard(ClipboardItem::new_string(format!("{PASSWORD}-old\n")));
    opened.press("secondary-v", cx);
    nowhere(&opened, cx);
    opened.press("enter", cx);
    opened.settle(cx);
    nowhere(&opened, cx);
    cx.write_to_clipboard(ClipboardItem::new_string(format!("{PASSWORD}\n")));
    opened.press("secondary-v", cx);
    // Nobody can copy it out of the field again.
    opened.press("secondary-a secondary-c", cx);
    let copied = cx.read_from_clipboard().and_then(|copied| copied.text());
    assert_eq!(copied, Some(format!("{PASSWORD}\n")));
    opened.press("enter", cx);
    opened.settle(cx);
    assert_eq!(sent(&opened), ["SELECT 1"]);
    nowhere(&opened, cx);
}

/// Everything can be reached in the smallest window too, and the answers are always there.
#[gpui_kit::test]
fn it_fits_into_a_low_window(cx: &mut TestAppContext) {
    let opened = locked(cx);
    opened.resize(cx, 900., 420.);
    opened.look(cx, |window, _| {
        let around = window.find("question-veil").bounds();
        for id in [
            "password-connect",
            "password-keychain",
            "password-leave",
            "question-title",
        ] {
            let inside = window.find(id).bounds();
            assert_eq!(around.intersect(&inside), inside, "{id}");
        }
    });
}
