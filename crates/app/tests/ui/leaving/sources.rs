//! Sources that the disk does not have. Somebody has typed them, so they are asked about like a text.

use super::{AGAIN, SAVED_AFTER, asks, type_into, typed_into};
use crate::{
    sidebar::FIRST,
    support::{Given, Opened, config},
    tabs::{choose, click, press, press_button, says, tab, there, three},
};
use gpui_kit::{MouseButton, TestAppContext, test::TestWindowExt};
use std::time::Duration;
use tandem_core::{Command, Environment, GroupName, PasswordState, Secret, SourceConfig, SourceId};

const NEW: &str = "billing-new";
/// Longer than anybody waits for the question.
const ASKED_AFTER: Duration = Duration::from_millis(301);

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
    opened.store.sources_gate.close_after(0);
    opened.without_runtime(cx, |cx, opened| {
        add(opened, cx);
        press(opened, &["ctrl-q"], cx);
        cx.executor().advance_clock(ASKED_AFTER);
        assert!(asks(opened, cx).is_some());
        opened.begin(12);
        assert!(opened.is_open(cx));
        opened.store.sources_gate.open();
        opened.until(cx, "the end", |cx| !opened.is_open(cx));
    });
    assert!(is_on_disk(&opened, cx));
}

fn on_the_button(opened: &Opened, cx: &mut TestAppContext) -> String {
    says(opened, "quit-try-again", cx).unwrap()
}

/// Everything that can happen without that any time passes.
fn go_on(opened: &Opened, cx: &mut TestAppContext) {
    for _ in 0..20 {
        opened.begin(12);
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Nobody can begin another try before this one ends. But "Trying…" on a button for minutes would be a lie too.
#[gpui_kit::test]
fn a_source_that_hangs_is_tried_no_longer_than_a_text(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.pass(cx, SAVED_AFTER);
    opened.store.sources_gate.close_after(0);
    opened.without_runtime(cx, |cx, opened| {
        add(opened, cx);
        press(opened, &["ctrl-q"], cx);
        cx.executor().advance_clock(ASKED_AFTER);
        // The disk has long answered about the tabs.
        go_on(opened, cx);
        assert_eq!(on_the_button(opened, cx), "Trying…");
        let title = asks(opened, cx);
        assert_eq!(title.as_deref(), Some("Saving “billing-new”…"));
        cx.executor().advance_clock(AGAIN);
        opened.until(cx, "the end of the try", |cx| {
            on_the_button(opened, cx) == "Try saving again"
        });
        let title = asks(opened, cx);
        assert_eq!(title.as_deref(), Some("“billing-new” is not saved"));
        let why = says_why(opened, cx);
        assert!(why.starts_with("The disk takes its time."), "{why}");
        let saves = opened.store.tab_saves();
        go_on(opened, cx);
        assert_eq!(opened.store.tab_saves(), saves, "nobody tries on and on");

        click(opened, "quit-try-again", cx);
        opened.until(cx, "an answer to the next try", |cx| {
            let title = asks(opened, cx);
            title.as_deref() == Some("“billing-new” is still not saved")
        });
        assert_eq!(on_the_button(opened, cx), "Try saving again");
        opened.store.sources_gate.open();
        opened.until(cx, "the end", |cx| !opened.is_open(cx));
    });
    assert!(is_on_disk(&opened, cx));
}

fn put_into(group: &str, sources: &[SourceId]) -> Command {
    Command::SetGroup {
        sources: sources.to_vec(),
        group: GroupName::new(group).ok(),
    }
}

/// Also of a source that this version cannot read: a newer one would bring back the group that somebody gave up.
#[gpui_kit::test]
fn a_group_that_the_disk_refused_asks(cx: &mut TestAppContext) {
    let (readable, unreadable) = (SourceId::new(1), SourceId::new(2));
    for (sources, title) in [
        (&[readable][..], "“orders-dev” is not saved"),
        (&[unreadable], "“from tomorrow” is not saved"),
        (
            &[readable, unreadable],
            "“orders-dev” and 1 more are not saved",
        ),
    ] {
        let given = Given::new()
            .source("orders-dev")
            .unreadable("from tomorrow", None)
            .tab(1, "payments", "SELECT 1");
        let opened = given.open(cx);
        opened.pass(cx, SAVED_AFTER);
        opened.store.fill_disk(true);
        opened.send(cx, put_into("payments", sources)).unwrap();
        press(&opened, &["ctrl-q"], cx);
        assert_eq!(asks(&opened, cx).as_deref(), Some(title));
        opened.store.fill_disk(false);
        opened.pass(cx, AGAIN);
        assert!(!opened.is_open(cx), "{title}");
        for source in sources {
            let group = opened.store.saved_group(*source);
            assert_eq!(group, GroupName::new("payments").ok(), "{title}");
        }
    }
}

const PASSWORD: &str = "pa55-of-nobody";

/// With a password, as its form sends it.
fn add_with_password() -> Command {
    Command::AddSource {
        name: NEW.into(),
        environment: Environment::Local,
        config: SourceConfig::Postgres(config("localhost")),
        password: Some(Secret::new(PASSWORD)),
        group: None,
    }
}

fn password_is(opened: &Opened, cx: &mut TestAppContext) -> PasswordState {
    let id = id(opened, NEW, cx);
    let desk = &opened.desk;
    desk.read_with(cx, |desk, _| desk.workspace().source(id).unwrap().password)
}

/// What "Try saving again" does for the sources.
fn save_again(opened: &Opened, cx: &mut TestAppContext) {
    opened
        .desk
        .update(cx, |desk, cx| desk.save_sources_again(cx));
    opened.settle(cx);
}

/// Somebody has typed it once, for the keychain.
#[gpui_kit::test]
fn the_password_of_a_refused_source_is_stored_when_there_is_room(cx: &mut TestAppContext) {
    let opened = full(cx);
    opened.send(cx, add_with_password()).unwrap();
    opened.settle(cx);
    assert_eq!(password_is(&opened, cx), PasswordState::OnlyThisSession);
    opened.store.fill_disk(false);
    save_again(&opened, cx);
    assert_eq!(password_is(&opened, cx), PasswordState::InKeychain);
    let id = id(&opened, NEW, cx);
    assert!(opened.store.has_password(id, PASSWORD));
    let saved = opened.store.saved_source(id).unwrap();
    assert_eq!(saved.password, PasswordState::InKeychain);
}

/// The window waits a moment for it: later, nobody would write down that the keychain has it.
#[gpui_kit::test]
fn quitting_takes_the_password_along(cx: &mut TestAppContext) {
    let opened = full(cx);
    opened.send(cx, add_with_password()).unwrap();
    press(&opened, &["ctrl-q"], cx);
    assert!(asks(&opened, cx).is_some());
    opened.store.fill_disk(false);
    opened.without_runtime(cx, |cx, opened| {
        cx.executor().advance_clock(AGAIN);
        // One step after the other, so that the window is asked at every one of them.
        opened.until(cx, "the end", |cx| !opened.is_open(cx));
        assert_eq!(password_is(opened, cx), PasswordState::InKeychain);
    });
    let id = id(&opened, NEW, cx);
    assert!(opened.store.has_password(id, PASSWORD));
}

/// The keychain may be asking the human, who wants to quit.
#[gpui_kit::test]
fn quitting_waits_for_no_slow_keychain(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.pass(cx, SAVED_AFTER);
    opened.without_runtime(cx, |cx, opened| {
        opened.send(cx, add_with_password()).unwrap();
        let id = id(opened, NEW, cx);
        opened.store.keychain_gate.close_after(0);
        opened.until(cx, "saving", |cx| {
            let desk = &opened.desk;
            let is_busy = desk.read_with(cx, |desk, _| desk.is_saving_sources());
            opened.store.saved_source(id).is_some() && !is_busy
        });
        press(opened, &["ctrl-q"], cx);
        assert!(opened.is_open(cx), "the keychain usually answers sooner");
        cx.executor().advance_clock(ASKED_AFTER);
        assert!(!opened.is_open(cx));
        opened.store.keychain_gate.open();
    });
}

/// Or the human gets the question of the keychain once more after each trouble with the disk.
#[gpui_kit::test]
fn a_keychain_that_has_refused_is_not_asked_again(cx: &mut TestAppContext) {
    let opened = full(cx);
    opened.send(cx, add_with_password()).unwrap();
    opened.settle(cx);
    opened.store.lock_keychain(true);
    opened.store.fill_disk(false);
    save_again(&opened, cx);
    assert_eq!(password_is(&opened, cx), PasswordState::OnlyThisSession);

    opened.store.lock_keychain(false);
    opened.store.fill_disk(true);
    let id = id(&opened, NEW, cx);
    opened.send(cx, put_into("payments", &[id])).unwrap();
    opened.settle(cx);
    opened.store.fill_disk(false);
    save_again(&opened, cx);
    assert!(opened.store.saved_group(id).is_some());
    assert!(!opened.store.has_any_password(id));
    let waits = opened
        .desk
        .read_with(cx, |desk, _| desk.is_storing_passwords());
    assert!(!waits, "quitting would wait for nothing");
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
