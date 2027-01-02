//! What nobody can cause from outside yet: the runtime asks for a password because it wants to read a schema.
//! Everything else is tested in `tests/ui`.

use crate::support::{Given, Opened, has_focus};
use gpui_kit::{TestAppContext, test::TestWindowExt};
use tandem_core::{Command, ConnectCause, PasswordNeed, PasswordQuestion, SourceChange, SourceId};
use tandem_testkit::connect_error;

const SOURCE: SourceId = SourceId::new(1);

fn asks(question: bool, opened: &Opened, cx: &mut TestAppContext) {
    let question = question.then(|| PasswordQuestion {
        why: PasswordNeed::Missing(connect_error(ConnectCause::WrongPassword)),
        run: None,
        answered: false,
    });
    let command = Command::SourceChanged {
        source: SOURCE,
        change: SourceChange::Question(question),
    };
    opened
        .desk
        .update(cx, |desk, cx| desk.hear(command, cx))
        .unwrap();
    opened.settle(cx);
}

fn is_asked(opened: &Opened, cx: &mut TestAppContext) -> bool {
    opened.look(cx, |window, _| {
        window.try_find("password-question").is_some()
    })
}

#[gpui_kit::test]
fn a_schema_asks_over_the_tab_that_is_on_top_and_stays_there(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .tab(1, "first", "SELECT 1")
        .tab(1, "second", "SELECT 2")
        .open(cx);
    asks(true, &opened, cx);
    opened.look(cx, |window, _| {
        let connect = window.find("password-connect");
        assert_eq!(connect.label(), Some("Connect and read the schema"));
        assert!(has_focus(window, "password"));
    });
    opened.click(("tab", 1002u64), cx);
    assert!(!is_asked(&opened, cx), "the person can go on there");
    opened.click(("tab", 1001u64), cx);
    assert!(is_asked(&opened, cx));
    // Its tab goes, and the question does not.
    opened.press("secondary-w", cx);
    opened.look(cx, |window, _| assert!(has_focus(window, "password")));
    opened.press("escape", cx);
    assert!(!is_asked(&opened, cx));
    opened.look(cx, |window, _| assert!(has_focus(window, "editor")));
}

#[gpui_kit::test]
fn without_a_tab_it_covers_the_place_of_one(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    asks(true, &opened, cx);
    opened.look(cx, |window, _| assert!(has_focus(window, "password")));
    asks(false, &opened, cx);
    assert!(!is_asked(&opened, cx));
    opened.look(cx, |window, cx| {
        assert!(window.focused(cx).is_some(), "the focus is not lost");
        assert!(has_focus(window, "nothing-new"));
    });
}
