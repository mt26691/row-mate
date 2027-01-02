//! Quitting while something would be lost: texts, sources and decisions about agents that the disk does not have, the
//! forms of sources, and sources that are just being removed.

mod agents;
mod forms;
mod newest;
mod removal;
mod sources;

use crate::{
    support::{Given, Opened, has_focus},
    tabs::{FIRST, click, press, says, tab, text_of, there, three},
};
use gpui_kit::{Role, TestAppContext, Window, component::WindowExt, test::TestQueryExt};
use std::time::Duration;
use tandem_app::{commands::window::Quit, strings::storage as text};
use tandem_core::{Command, SetAside, SourceId, TabId};

const SAVED_AFTER: Duration = Duration::from_millis(600);
/// The runtime tries again so long after an error.
const AGAIN: Duration = Duration::from_secs(5);

/// Something was typed into each of these tabs, and the disk refused it.
fn typed_into(tabs: &[u64], cx: &mut TestAppContext) -> Opened {
    let opened = three().open(cx);
    opened.pass(cx, SAVED_AFTER);
    opened.store.fill_disk(true);
    type_into(&opened, tabs, cx);
    opened.pass(cx, SAVED_AFTER);
    opened
}

fn type_into(opened: &Opened, tabs: &[u64], cx: &mut TestAppContext) {
    for at in tabs {
        click(opened, tab(*at), cx);
        press(opened, &["ctrl-end", "x"], cx);
    }
}

fn asks(opened: &Opened, cx: &mut TestAppContext) -> Option<String> {
    says(opened, "quit-question", cx)
}

#[gpui_kit::test]
fn quitting_names_the_tabs_that_are_not_on_the_disk(cx: &mut TestAppContext) {
    let opened = typed_into(&[1], cx);
    press(&opened, &["ctrl-q"], cx);
    let one = asks(&opened, cx);
    assert_eq!(one.as_deref(), Some("“failed captures” is not saved"));
    let why = says(&opened, "quit-why", cx);
    let expected = "The disk is full. If you quit now, what you typed there last is lost.";
    assert_eq!(why.as_deref(), Some(expected));
    let lose = says(&opened, "quit-all-the-same", cx);
    assert_eq!(lose.as_deref(), Some("Quit without saving"));
    opened.look(cx, |window, _| {
        assert!(has_focus(window, "quit-stay"), "the safe answer is first");
    });

    press(&opened, &["escape"], cx);
    type_into(&opened, &[0, 2, 1], cx);
    press(&opened, &["ctrl-q"], cx);
    let three = asks(&opened, cx);
    let expected = "“failed captures” and 2 more are not saved";
    assert_eq!(three.as_deref(), Some(expected), "the one on top is first");
    let lose = says(&opened, "quit-all-the-same", cx);
    assert_eq!(lose.as_deref(), Some("Quit without saving"));
}

#[gpui_kit::test]
fn a_name_and_a_closed_tab_are_named_and_twins_are_told_apart(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.pass(cx, SAVED_AFTER);
    opened.store.fill_disk(true);
    let rename = |at: u64, name: &str| Command::RenameTab {
        tab: TabId::new(1001 + at),
        title: Some(name.into()),
    };
    opened.send(cx, rename(2, "refunds today")).unwrap();
    press(&opened, &["ctrl-q"], cx);
    let twin = asks(&opened, cx);
    let expected = "“refunds today” on billing-dev is not saved";
    assert_eq!(twin.as_deref(), Some(expected));
    press(&opened, &["escape"], cx);

    opened.send(cx, rename(2, "daily totals")).unwrap();
    type_into(&opened, &[1], cx);
    press(&opened, &["ctrl-w"], cx);
    press(&opened, &["ctrl-q"], cx);
    let closed = asks(&opened, cx);
    let expected = "“failed captures”, which you closed, is not saved";
    assert_eq!(closed.as_deref(), Some(expected));
}

/// Half a second passes before the disk is asked, so nobody knows yet that it refuses.
#[gpui_kit::test]
fn what_was_typed_a_moment_ago_is_tried_first(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.pass(cx, SAVED_AFTER);
    opened.store.fill_disk(true);
    press(&opened, &["ctrl-end", "x"], cx);
    assert!(!there(&opened, "storage", cx));
    press(&opened, &["ctrl-q"], cx);
    let asked = asks(&opened, cx);
    assert_eq!(asked.as_deref(), Some("“refunds today” is not saved"));
    press(&opened, &["escape"], cx);

    opened.store.fill_disk(false);
    press(&opened, &["y", "ctrl-q"], cx);
    assert!(!opened.is_open(cx), "and with a good disk nobody is asked");
    let saved = opened.store.saved().unwrap();
    assert_eq!(saved.tabs[0].text.to_string(), "SELECT 1xy");
}

#[gpui_kit::test]
fn nobody_is_asked_if_no_text_would_be_lost(cx: &mut TestAppContext) {
    let opened = typed_into(&[], cx);
    // Another tab on top, another caret and another width are not on the disk.
    click(&opened, tab(2), cx);
    press(&opened, &["ctrl-end", "ctrl-b"], cx);
    // Nor is a tab without a text.
    press(&opened, &["ctrl-t"], cx);
    opened.pass(cx, SAVED_AFTER);
    assert!(there(&opened, "storage", cx), "the disk is full");
    // Typed and taken back.
    click(&opened, tab(0), cx);
    press(&opened, &["ctrl-end", "x", "backspace"], cx);
    assert!(opened.wants_to_close(cx));
    press(&opened, &["ctrl-q"], cx);
    assert!(!opened.is_open(cx));

    let opened = three().open(cx);
    press(&opened, &["ctrl-end", "x"], cx);
    opened.pass(cx, SAVED_AFTER);
    opened.store.fill_disk(true);
    assert!(opened.wants_to_close(cx), "it is on the disk");

    assert!(Given::new().open(cx).wants_to_close(cx));
}

/// The file was damaged, so it has nothing of what is typed now.
#[gpui_kit::test]
fn what_could_not_be_read_does_not_count_as_saved(cx: &mut TestAppContext) {
    let file = SetAside {
        path: "/home/tester/tandem-damaged-1.db".into(),
        last_written: None,
    };
    let given = Given::new().source("orders-dev").set_aside(file);
    given.store.fill_disk(true);
    let opened = given.open(cx);
    let new = Command::OpenTab {
        source: SourceId::new(1),
        title: None,
        text: "SELECT 1".into(),
    };
    opened.send(cx, new).unwrap();
    assert!(!opened.wants_to_close(cx));
    let asked = asks(&opened, cx);
    assert_eq!(asked.as_deref(), Some("“orders-dev” is not saved"));
}

#[gpui_kit::test]
fn whoever_stays_goes_on_where_they_were(cx: &mut TestAppContext) {
    let opened = typed_into(&[0], cx);
    press(&opened, &["ctrl-q"], cx);
    let tabs = |cx: &mut TestAppContext| {
        let workspace = |desk: &tandem_app::desk::Desk| desk.workspace().tabs().to_vec();
        opened.desk.read_with(cx, |desk, _| workspace(desk))
    };
    let before = tabs(cx);
    press(&opened, &["ctrl-w", "ctrl-t", "x", "ctrl-1", "ctrl-q"], cx);
    assert_eq!(tabs(cx), before, "no key gets to what lies below");
    for _ in 0..5 {
        press(&opened, &["tab"], cx);
        opened.look(cx, |window, _| {
            let in_here = ["quit-stay", "quit-all-the-same", "quit-try-again"];
            assert!(in_here.iter().any(|id| has_focus(window, *id)));
        });
    }
    press(&opened, &["escape"], cx);
    assert_eq!(asks(&opened, cx), None);
    press(&opened, &["y"], cx);
    assert_eq!(text_of(&opened, 0, cx), "SELECT 1xy");

    press(&opened, &["ctrl-q"], cx);
    click(&opened, "quit-stay", cx);
    assert_eq!(asks(&opened, cx), None);
    assert!(opened.look(cx, |window, cx| window.has_focused_input(cx)));
    opened.store.fill_disk(false);
    opened.pass(cx, AGAIN);
    assert!(opened.is_open(cx), "the answer was to stay");
}

#[gpui_kit::test]
fn no_menu_lies_above_the_question(cx: &mut TestAppContext) {
    let opened = typed_into(&[0], cx);
    press(&opened, &["ctrl-1", "shift-f10"], cx);
    let entries = |cx: &mut TestAppContext| {
        let all = |window: &mut Window| window.find_all_by_role(Role::MenuItem).len();
        opened.look(cx, |window, _| all(window))
    };
    assert!(entries(cx) > 0);
    press(&opened, &["ctrl-q"], cx);
    assert!(asks(&opened, cx).is_some());
    assert_eq!(entries(cx), 0);
    press(&opened, &["escape"], cx);
    opened.look(cx, |window, _| {
        assert!(has_focus(window, "sources"), "who had it before the menu");
    });
}

#[gpui_kit::test]
fn every_way_out_asks(cx: &mut TestAppContext) {
    let opened = typed_into(&[0], cx);
    // Twice is no answer.
    for _ in 0..2 {
        assert!(!opened.wants_to_close(cx));
        assert!(asks(&opened, cx).is_some());
    }
    press(&opened, &["escape"], cx);
    opened.draw_own_buttons(cx);
    click(&opened, "close", cx);
    assert!(asks(&opened, cx).is_some(), "the button in the title bar");
    press(&opened, &["escape"], cx);

    // The menu of macOS, while another program is in front.
    opened.leave_window(cx);
    cx.update(|cx| cx.dispatch_action(&Quit));
    opened.settle(cx);
    assert!(opened.is_open(cx));
    assert!(asks(&opened, cx).is_some());
    click(&opened, "quit-all-the-same", cx);
    assert!(!opened.is_open(cx));
    let saved = opened.store.saved().unwrap_or_default();
    let mut texts = saved.tabs.iter().map(|tab| tab.text.to_string());
    assert!(
        texts.all(|text| !text.ends_with('x')),
        "it was lost, as said"
    );
}

#[gpui_kit::test]
fn trying_again_quits_if_it_helps_and_says_so_if_not(cx: &mut TestAppContext) {
    let opened = typed_into(&[0, 1], cx);
    press(&opened, &["ctrl-q"], cx);
    click(&opened, "quit-try-again", cx);
    let still = asks(&opened, cx);
    let expected = "“failed captures” and 1 more are still not saved";
    assert_eq!(still.as_deref(), Some(expected));

    opened.store.fill_disk(false);
    click(&opened, "quit-try-again", cx);
    assert!(!opened.is_open(cx));
    let saved = opened.store.saved().unwrap();
    assert_eq!(saved.tabs[1].text.to_string(), "SELECT 2x");
}

#[gpui_kit::test]
fn the_app_quits_by_itself_as_soon_as_everything_is_saved(cx: &mut TestAppContext) {
    let opened = typed_into(&[0], cx);
    press(&opened, &["ctrl-q"], cx);
    let then = says(&opened, "quit-then", cx);
    assert_eq!(then.as_deref(), Some(text::GOES_BY_ITSELF));
    opened.store.fill_disk(false);
    opened.pass(cx, AGAIN);
    assert!(!opened.is_open(cx));
    let saved = opened.store.saved().unwrap();
    assert_eq!(saved.tabs[0].text.to_string(), "SELECT 1x");
}

/// On a disk that hangs, the answer can come after minutes or never.
#[gpui_kit::test]
fn who_stays_while_the_disk_hangs_can_ask_again_and_nothing_closes_later(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.pass(cx, SAVED_AFTER);
    press(&opened, &["ctrl-end", "x"], cx);
    opened.without_runtime(cx, |cx, opened| {
        press(opened, &["ctrl-q"], cx);
        cx.executor().advance_clock(Duration::from_millis(301));
        for _ in 0..3 {
            let asked = asks(opened, cx);
            assert_eq!(asked.as_deref(), Some("Saving “refunds today”…"));
            press(opened, &["escape"], cx);
            assert_eq!(asks(opened, cx), None);
            press(opened, &["ctrl-q"], cx);
        }
        press(opened, &["escape"], cx);
        // Before anything was asked the wish to quit still holds, and the question comes in its time.
        cx.executor().advance_clock(Duration::from_secs(60));
        assert_eq!(asks(opened, cx), None);
    });
    opened.settle(cx);
    assert!(opened.is_open(cx), "the last answer was to stay");
    press(&opened, &["y"], cx);
    assert_eq!(text_of(&opened, 0, cx), "SELECT 1xy");
}

/// The button in the line over the tabs has asked the disk, and it has not answered.
#[gpui_kit::test]
fn quitting_while_somebody_tries_again_asks_in_time_too(cx: &mut TestAppContext) {
    let opened = typed_into(&[0], cx);
    opened.store.fill_disk(false);
    opened.without_runtime(cx, |cx, opened| {
        click(opened, "storage-again", cx);
        press(opened, &["ctrl-q"], cx);
        assert_eq!(asks(opened, cx), None, "the disk usually answers sooner");
        cx.executor().advance_clock(Duration::from_millis(301));
        assert!(asks(opened, cx).is_some());
        press(opened, &["escape"], cx);
    });
    opened.settle(cx);
    assert!(opened.is_open(cx));
}

#[gpui_kit::test]
fn a_slow_disk_is_said_and_can_be_left_alone(cx: &mut TestAppContext) {
    let opened = three().open(cx);
    opened.pass(cx, SAVED_AFTER);
    press(&opened, &["ctrl-end", "x"], cx);
    opened.without_runtime(cx, |cx, opened| {
        press(opened, &["ctrl-q"], cx);
        assert_eq!(asks(opened, cx), None, "it usually answers sooner");
        cx.executor().advance_clock(Duration::from_millis(301));
        let asked = asks(opened, cx);
        assert_eq!(asked.as_deref(), Some("Saving “refunds today”…"));
        let why = says(opened, "quit-why", cx).unwrap();
        assert!(why.starts_with(text::DISK_IS_SLOW), "{why}");
        press(opened, &["escape"], cx);
        assert_eq!(asks(opened, cx), None);
    });
    opened.settle(cx);
    assert!(opened.is_open(cx), "the answer was to stay");
    assert!(there(&opened, FIRST, cx));

    press(&opened, &["y"], cx);
    opened.without_runtime(cx, |cx, opened| {
        press(opened, &["ctrl-q"], cx);
        cx.executor().advance_clock(Duration::from_millis(301));
        assert!(asks(opened, cx).is_some());
    });
    opened.settle(cx);
    assert!(!opened.is_open(cx));
}
