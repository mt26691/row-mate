//! Forms of sources with something in them that is not saved. Nothing saves them by itself, so they are asked about even
//! if the disk works, and before the texts.

use super::*;
use crate::{
    sidebar,
    tabs::{assert_focus, choose, press_button},
};
use gpui_kit::{MouseButton, test::TestWindowExt};

const NEW: (&str, u64) = ("tab-form", 1);

fn write(opened: &Opened, field: &'static str, text: &str, cx: &mut TestAppContext) {
    click(opened, field, cx);
    press(opened, &["secondary-a"], cx);
    opened.look(cx, |window, cx| window.input(text, cx));
}

fn value(opened: &Opened, field: &'static str, cx: &mut TestAppContext) -> String {
    opened.look(cx, |window, _| {
        window.find(field).value().unwrap_or_default().to_owned()
    })
}

/// A form for a new source in which somebody has typed a host.
fn new_source(opened: &Opened, cx: &mut TestAppContext) {
    click(opened, "sidebar-add", cx);
    write(opened, "form-host", "db.example.com", cx);
}

/// And one for the first source, with another label.
fn changed_source(opened: &Opened, cx: &mut TestAppContext) {
    press_button(opened, sidebar::FIRST, MouseButton::Right, cx);
    choose(opened, "Edit…", cx);
    write(opened, "form-label", "orders-primary", cx);
}

fn says_why(opened: &Opened, cx: &mut TestAppContext) -> String {
    says(opened, "quit-why", cx).unwrap()
}

#[gpui_kit::test]
fn a_form_that_is_not_saved_asks_before_the_app_ends(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    new_source(&opened, cx);
    write(&opened, "form-password", "tr0ub4dor", cx);
    press(&opened, &["ctrl-q"], cx);
    let title = asks(&opened, cx);
    assert_eq!(title.as_deref(), Some("“New source” is not saved"));
    let why = says_why(&opened, cx);
    assert_eq!(why, "If you quit now, what you typed there is lost.");
    assert_eq!(
        says(&opened, "quit-all-the-same", cx).as_deref(),
        Some("Quit without saving")
    );
    assert_eq!(
        says(&opened, "quit-stay", cx).as_deref(),
        Some("Keep editing")
    );
    // Nothing that one waits for.
    assert!(!there(&opened, "quit-try-again", cx));
    assert!(!there(&opened, "quit-then", cx));
    assert_focus(&opened, "quit-stay", cx);

    press(&opened, &["escape"], cx);
    assert_eq!(asks(&opened, cx), None);
    assert_focus(&opened, "form-password", cx);
    assert!(opened.is_open(cx));

    press(&opened, &["ctrl-q"], cx);
    click(&opened, "quit-all-the-same", cx);
    assert!(!opened.is_open(cx), "the disk has all of the texts");
}

#[gpui_kit::test]
fn changes_to_a_source_ask_too_and_their_form_comes_to_the_front(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    changed_source(&opened, cx);
    click(&opened, tab(1), cx);
    press(&opened, &["ctrl-q"], cx);
    let title = asks(&opened, cx);
    let expected = "Your changes to “orders-dev” are not saved";
    assert_eq!(title.as_deref(), Some(expected));
    let why = says_why(&opened, cx);
    let expected = "If you quit now, they are lost. The source stays as it was.";
    assert_eq!(why, expected);
    assert!(there(&opened, "form-label", cx), "it is in front");
    click(&opened, "quit-stay", cx);
    // Where it had been left.
    opened.look(cx, |window, _| assert!(has_focus(window, "form-label")));
    press(&opened, &["end", "x"], cx);
    assert_eq!(value(&opened, "form-label", cx), "orders-primaryx");
}

#[gpui_kit::test]
fn one_question_names_several_forms(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    new_source(&opened, cx);
    changed_source(&opened, cx);
    press_button(&opened, ("source", 2_u64), MouseButton::Right, cx);
    choose(&opened, "Copy…", cx);
    click(&opened, tab(0), cx);
    // An untouched one is not worth a word.
    press(&opened, &["ctrl-q"], cx);
    let title = asks(&opened, cx);
    assert_eq!(title.as_deref(), Some("2 forms are not saved"));
    let why = says_why(&opened, cx);
    let expected = "If you quit now, what you typed in “New source” and “orders-dev” is lost.";
    assert_eq!(why, expected);
    press(&opened, &["escape"], cx);
    assert_eq!(value(&opened, "form-host", cx), "db.example.com");
    assert_focus(&opened, "form-host", cx);

    // The one that somebody sees is the first.
    click(&opened, ("tab-form", 3_u64), cx);
    write(&opened, "form-schema", "sales", cx);
    press(&opened, &["ctrl-q"], cx);
    let why = says_why(&opened, cx);
    let expected =
        "If you quit now, what you typed in “New source”, “New source” and “orders-dev” is lost.";
    assert_eq!(why, expected);
    press(&opened, &["escape"], cx);
    assert_focus(&opened, "form-schema", cx);
}

/// What is asked first is answered and not done yet.
#[gpui_kit::test]
fn nothing_is_given_up_before_the_last_question_is_answered(cx: &mut TestAppContext) {
    let opened = typed_into(&[0], cx);
    new_source(&opened, cx);
    press(&opened, &["ctrl-q"], cx);
    let title = asks(&opened, cx);
    assert_eq!(title.as_deref(), Some("“New source” is not saved"));
    press(&opened, &["shift-tab", "enter"], cx);
    let title = asks(&opened, cx);
    assert_eq!(title.as_deref(), Some("“refunds today” is not saved"));
    assert!(says_why(&opened, cx).starts_with("The disk is full."));
    assert_focus(&opened, "quit-stay", cx);
    assert_eq!(
        says(&opened, "quit-stay", cx).as_deref(),
        Some("Stay in Tandem")
    );
    press(&opened, &["escape"], cx);
    assert_eq!(asks(&opened, cx), None);
    assert_focus(&opened, "form-host", cx);
    assert_eq!(value(&opened, "form-host", cx), "db.example.com");
    assert_eq!(text_of(&opened, 0, cx), "SELECT 1x");

    // And the next time it begins with the first one.
    press(&opened, &["ctrl-q", "shift-tab", "enter"], cx);
    click(&opened, "quit-all-the-same", cx);
    assert!(!opened.is_open(cx));
}

#[gpui_kit::test]
fn with_a_slow_disk_the_first_question_stays_until_the_second_is_there(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.pass(cx, SAVED_AFTER);
    press(&opened, &["ctrl-end", "x"], cx);
    new_source(&opened, cx);
    opened.without_runtime(cx, |cx, opened| {
        press(opened, &["ctrl-q"], cx);
        click(opened, "quit-all-the-same", cx);
        let title = asks(opened, cx);
        assert_eq!(title.as_deref(), Some("“New source” is not saved"));
        cx.executor().advance_clock(Duration::from_millis(301));
        let title = asks(opened, cx);
        assert_eq!(title.as_deref(), Some("Saving “refunds today”…"));
        assert_focus(opened, "quit-stay", cx);
    });
    opened.settle(cx);
    assert!(!opened.is_open(cx), "it was saved after all");
}

/// Two questions about the same form would be one too many.
#[gpui_kit::test]
fn quitting_takes_the_place_of_closing(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    new_source(&opened, cx);
    press(&opened, &["ctrl-w"], cx);
    assert!(there(&opened, "leave-question", cx));
    press(&opened, &["ctrl-q"], cx);
    assert!(asks(&opened, cx).is_some());
    assert!(!there(&opened, "leave-question", cx));
    press(&opened, &["escape"], cx);
    assert!(there(&opened, NEW, cx));
    assert_focus(&opened, "form-host", cx);
}

#[gpui_kit::test]
fn nobody_is_asked_about_a_form_without_anything_in_it(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    click(&opened, "sidebar-add", cx);
    press_button(&opened, sidebar::FIRST, MouseButton::Right, cx);
    choose(&opened, "Edit…", cx);
    press_button(&opened, sidebar::FIRST, MouseButton::Right, cx);
    choose(&opened, "Copy…", cx);
    assert!(opened.wants_to_close(cx));
}

/// From the menu of macOS, which also works while another program is in front or the window is minimised.
#[gpui_kit::test]
fn without_an_active_window_the_window_comes_and_asks(cx: &mut TestAppContext) {
    for with_text in [false, true] {
        let opened = match with_text {
            true => typed_into(&[0], cx),
            false => three().open(cx),
        };
        if !with_text {
            new_source(&opened, cx);
        }
        opened.leave_window(cx);
        assert!(cx.update(|cx| cx.active_window()).is_none());
        cx.update(|cx| cx.dispatch_action(&Quit));
        opened.settle(cx);
        assert!(opened.is_open(cx));
        assert!(asks(&opened, cx).is_some(), "with text: {with_text}");
        let in_front = cx.update(|cx| cx.active_window());
        assert!(in_front.is_some(), "it has come forward");
        press(&opened, &["escape"], cx);
        opened.leave_window(cx);
    }
}
