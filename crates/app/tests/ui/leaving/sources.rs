//! Sources that the disk does not have. Somebody has typed them, so they are asked about like a text.

use super::{AGAIN, SAVED_AFTER, asks, type_into, typed_into};
use crate::{
    sidebar::FIRST,
    support::{Given, Opened, config},
    tabs::{choose, click, press, press_button, says, tab, there, three},
};
use gpui_kit::{MouseButton, TestAppContext, test::TestWindowExt};
use std::time::Duration;
use tandem_core::{Command, Environment, PasswordState, SourceConfig, SourceId};

const NEW: &str = "billing-new";

fn write(opened: &Opened, field: &'static str, text: &str, cx: &mut TestAppContext) {
    click(opened, field, cx);
    press(opened, &["secondary-a"], cx);
    opened.look(cx, |window, cx| window.input(text, cx));
}

/// Somebody fills a form and presses Save.
fn add(opened: &Opened, cx: &mut TestAppContext) {
    click(opened, "sidebar-add", cx);
    for (field, text) in [
        ("form-label", NEW),
        ("form-host", "localhost"),
        ("form-database", "billing"),
        ("form-role", "tester"),
    ] {
        write(opened, field, text, cx);
    }
    click(opened, ("form-environment", 0usize), cx);
    click(opened, "form-save", cx);
}

fn full(cx: &mut TestAppContext) -> Opened {
    let opened = three().open(cx);
    opened.pass(cx, SAVED_AFTER);
    opened.store.fill_disk(true);
    opened
}

fn id(opened: &Opened, name: &str, cx: &mut TestAppContext) -> SourceId {
    opened.desk.read_with(cx, |desk, _| {
        let mut sources = desk.workspace().sources();
        sources.find(|one| **one.name == *name).unwrap().id
    })
}

fn is_on_disk(opened: &Opened, cx: &mut TestAppContext) -> bool {
    opened.store.saved_source(id(opened, NEW, cx)).is_some()
}

fn says_why(opened: &Opened, cx: &mut TestAppContext) -> String {
    says(opened, "quit-why", cx).unwrap()
}

#[gpui_kit::test]
fn a_new_source_that_the_disk_refused_asks(cx: &mut TestAppContext) {
    let opened = full(cx);
    add(&opened, cx);
    press(&opened, &["ctrl-q"], cx);
    let title = asks(&opened, cx);
    assert_eq!(title.as_deref(), Some("“billing-new” is not saved"));
    let why = says_why(&opened, cx);
    assert!(
        why.ends_with("If you quit now, what you typed there last is lost."),
        "{why}"
    );
    press(&opened, &["escape"], cx);
    assert!(opened.is_open(cx));

    press(&opened, &["ctrl-q"], cx);
    click(&opened, "quit-try-again", cx);
    let title = asks(&opened, cx);
    assert_eq!(title.as_deref(), Some("“billing-new” is still not saved"));
    opened.store.fill_disk(false);
    click(&opened, "quit-try-again", cx);
    assert!(!opened.is_open(cx));
    assert!(is_on_disk(&opened, cx));
}

/// The form that changes it has nothing unsaved, as far as it knows.
#[gpui_kit::test]
fn a_change_that_the_disk_refused_asks(cx: &mut TestAppContext) {
    let opened = full(cx);
    press_button(&opened, FIRST, MouseButton::Right, cx);
    choose(&opened, "Edit…", cx);
    write(&opened, "form-label", "orders-primary", cx);
    press(&opened, &["enter"], cx);
    press(&opened, &["ctrl-w", "ctrl-q"], cx);
    let title = asks(&opened, cx);
    assert_eq!(title.as_deref(), Some("“orders-primary” is not saved"));
    click(&opened, "quit-all-the-same", cx);
    assert!(!opened.is_open(cx));
}

#[gpui_kit::test]
fn with_room_again_it_is_saved_and_nobody_is_asked(cx: &mut TestAppContext) {
    let opened = full(cx);
    add(&opened, cx);
    opened.store.fill_disk(false);
    press(&opened, &["ctrl-q"], cx);
    assert!(!opened.is_open(cx));
    assert!(is_on_disk(&opened, cx));
}

/// The tabs have had nothing to save all the time, so nobody tries them again either.
#[gpui_kit::test]
fn the_app_quits_by_itself_as_soon_as_the_source_is_saved(cx: &mut TestAppContext) {
    let opened = full(cx);
    add(&opened, cx);
    press(&opened, &["ctrl-q"], cx);
    for _ in 0..2 {
        opened.pass(cx, AGAIN);
        assert!(asks(&opened, cx).is_some(), "it is still full");
    }
    opened.store.fill_disk(false);
    opened.pass(cx, AGAIN);
    assert!(!opened.is_open(cx));
    assert!(is_on_disk(&opened, cx));
}

#[gpui_kit::test]
fn nobody_tries_again_after_the_answer_to_stay(cx: &mut TestAppContext) {
    let opened = full(cx);
    add(&opened, cx);
    press(&opened, &["ctrl-q", "escape"], cx);
    opened.store.fill_disk(false);
    opened.pass(cx, AGAIN * 3);
    assert!(opened.is_open(cx));
    assert_eq!(asks(&opened, cx), None);
}

/// The disk has not answered yet, so the workspace still believes that all is well.
#[gpui_kit::test]
fn quitting_right_after_save_waits_for_the_disk(cx: &mut TestAppContext) {
    for works in [true, false] {
        let opened = three().open(cx);
        opened.pass(cx, SAVED_AFTER);
        opened.store.fill_disk(!works);
        opened.without_runtime(cx, |cx, opened| {
            add(opened, cx);
            press(opened, &["ctrl-q"], cx);
            assert_eq!(asks(opened, cx), None, "the disk usually answers sooner");
            cx.executor().advance_clock(Duration::from_millis(301));
            let title = asks(opened, cx);
            assert_eq!(title.as_deref(), Some("Saving “billing-new”…"));
        });
        opened.settle(cx);
        assert_eq!(opened.is_open(cx), !works);
        assert_eq!(is_on_disk(&opened, cx), works);
        if !works {
            let title = asks(&opened, cx);
            assert_eq!(title.as_deref(), Some("“billing-new” is not saved"));
        }
    }
}

/// The tabs are saved already, and the question stands there because of the source.
#[gpui_kit::test]
fn the_app_quits_when_the_source_is_saved_last(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.pass(cx, SAVED_AFTER);
    opened
        .store
        .take_time_for_sources(Duration::from_millis(50));
    opened.without_runtime(cx, |cx, opened| {
        add(opened, cx);
        press(opened, &["ctrl-q"], cx);
        cx.executor().advance_clock(Duration::from_millis(301));
        assert!(asks(opened, cx).is_some());
    });
    opened.settle(cx);
    assert!(!opened.is_open(cx));
    assert!(is_on_disk(&opened, cx));
}

/// What is in front comes first. Otherwise it is a source, which is more work than a text.
#[gpui_kit::test]
fn sources_and_tabs_are_in_one_question(cx: &mut TestAppContext) {
    let opened = typed_into(&[0, 1], cx);
    add(&opened, cx);
    press(&opened, &["ctrl-q"], cx);
    let title = asks(&opened, cx);
    let expected = "“billing-new” and 2 more are not saved";
    assert_eq!(title.as_deref(), Some(expected));
    press(&opened, &["escape"], cx);
    click(&opened, tab(0), cx);
    press(&opened, &["ctrl-q"], cx);
    let title = asks(&opened, cx);
    let expected = "“refunds today” and 2 more are not saved";
    assert_eq!(title.as_deref(), Some(expected));
    press(&opened, &["escape"], cx);
    type_into(&opened, &[2], cx);
    opened.store.fill_disk(false);
    press(&opened, &["ctrl-q"], cx);
    assert!(!opened.is_open(cx));
    assert!(is_on_disk(&opened, cx));
}

/// "Try saving again" in the line above the tabs means everything.
#[gpui_kit::test]
fn the_line_above_the_tabs_saves_sources_too(cx: &mut TestAppContext) {
    let opened = typed_into(&[0], cx);
    add(&opened, cx);
    opened.store.fill_disk(false);
    click(&opened, "storage-again", cx);
    assert!(!there(&opened, "storage", cx));
    assert!(is_on_disk(&opened, cx));
}

/// Tandem writes down where the password is, and nobody has typed that.
#[gpui_kit::test]
fn what_tandem_notes_about_a_password_is_no_reason_to_ask(cx: &mut TestAppContext) {
    const PASSWORD: &str = "pa55-of-nobody";
    let given = Given::new()
        .source("orders-dev")
        .tab(1, "payments", "SELECT 1");
    given.connector.demand_password(PASSWORD);
    let opened = given.open(cx);
    opened.pass(cx, SAVED_AFTER);
    opened.store.fill_disk(true);
    press(&opened, &["secondary-enter"], cx);
    opened.settle(cx);
    opened.look(cx, |window, cx| window.input(PASSWORD, cx));
    press(&opened, &["enter"], cx);
    opened.settle(cx);
    opened.desk.read_with(cx, |desk, _| {
        let source = desk.workspace().source(SourceId::new(1)).unwrap();
        assert_eq!(source.password, PasswordState::InKeychain);
        assert!(!desk.workspace().is_saved(source.id));
    });
    assert!(opened.wants_to_close(cx));
}

/// Nobody misses what somebody wants to be gone.
#[gpui_kit::test]
fn a_source_that_was_removed_is_not_asked_about(cx: &mut TestAppContext) {
    let opened = full(cx);
    let add = Command::AddSource {
        name: "for a moment".into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(config("localhost")),
        password: None,
        group: None,
    };
    opened.send(cx, add).unwrap();
    opened.settle(cx);
    assert!(!opened.wants_to_close(cx));
    press(&opened, &["escape"], cx);
    opened.store.fill_disk(false);
    let remove = Command::RemoveSource {
        source: id(&opened, "for a moment", cx),
        leave_password: false,
    };
    opened.send(cx, remove).unwrap();
    opened.settle(cx);
    opened.store.fill_disk(true);
    assert!(opened.wants_to_close(cx));
}
