use crate::support::{Given, Opened, has_focus};
use gpui_kit::{
    Role, TestAppContext, Window,
    test::{TestQueryExt, TestWindowExt},
};
use tandem_core::{Command, SourceId};

const FIRST: (&str, u64) = ("source", 1);
const SECOND: (&str, u64) = ("source", 2);

/// The names in the bar, and which one is on top.
fn bar(opened: &Opened, cx: &mut TestAppContext) -> (Vec<String>, Option<usize>) {
    opened.look(cx, |window, _| bar_of(window))
}

fn bar_of(window: &Window) -> (Vec<String>, Option<usize>) {
    let tabs = window.find_all_by_role(Role::Tab);
    let names = tabs.iter().map(|tab| tab.label().unwrap().to_owned());
    let on_top = tabs.iter().position(|tab| tab.selected() == Some(true));
    (names.collect(), on_top)
}

#[gpui_kit::test]
fn without_a_tab_there_is_only_the_start(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    opened.look(cx, |window, cx| {
        // No tab says on which source a new one would open.
        assert!(window.try_find("tabs-new").is_none());
        window.press("secondary-t", cx);
    });
    assert_eq!(bar(&opened, cx), (vec!["Start".into()], Some(0)));
    opened.look(cx, |window, cx| window.click(FIRST, cx));
    assert_eq!(bar(&opened, cx), (vec!["orders-dev".into()], Some(0)));
}

#[gpui_kit::test]
fn a_new_tab_opens_on_the_source_of_the_one_on_top(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .source("billing-dev")
        .open(cx);
    opened.look(cx, |window, cx| window.click(FIRST, cx));
    opened.look(cx, |window, cx| window.click(SECOND, cx));
    opened.look(cx, |window, cx| window.press("secondary-t", cx));
    opened.look(cx, |window, cx| {
        let new = window.find("tabs-new");
        assert_eq!(
            (new.role(), new.label()),
            (Some(Role::Button), Some("New tab"))
        );
        window.click("tabs-new", cx);
    });
    let names = [
        "orders-dev",
        "billing-dev",
        "billing-dev 2",
        "billing-dev 3",
    ];
    assert_eq!(bar(&opened, cx), (names.map(Into::into).to_vec(), Some(3)));
}

#[gpui_kit::test]
fn tabs_are_switched_with_the_mouse_and_the_keyboard(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .source("billing-dev")
        .open(cx);
    opened.look(cx, |window, cx| window.click(FIRST, cx));
    opened.look(cx, |window, cx| window.click(SECOND, cx));
    let first = opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().tabs()[0].id);
    opened.look(cx, |window, cx| window.click(("tab", first.number()), cx));
    assert_eq!(bar(&opened, cx).1, Some(0));
    for (key, on_top) in [("ctrl-tab", 1), ("ctrl-tab", 0), ("ctrl-shift-tab", 1)] {
        opened.look(cx, |window, cx| window.press(key, cx));
        assert_eq!(bar(&opened, cx).1, Some(on_top), "{key}");
        opened.look(cx, |window, _| {
            assert!(has_focus(window, "editor"), "the cursor goes along");
        });
    }
}

/// An agent does that from slice S4 on.
#[gpui_kit::test]
fn a_tab_that_somebody_else_opens_stays_behind_the_one_on_top(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    opened.look(cx, |window, cx| window.click(FIRST, cx));
    let tab = Command::OpenTab {
        source: SourceId::new(1),
        title: Some("Đối soát hoàn tiền".into()),
        text: "".into(),
    };
    opened.send(cx, tab).unwrap();
    let names = ["orders-dev", "Đối soát hoàn tiền"];
    assert_eq!(bar(&opened, cx), (names.map(Into::into).to_vec(), Some(0)));
    opened.look(cx, |window, _| assert!(has_focus(window, "editor")));
}

/// Otherwise the next key is written into the statement.
#[gpui_kit::test]
fn a_tab_comes_back_with_the_focus_where_it_was(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    opened.look(cx, |window, cx| window.click(FIRST, cx));
    opened.look(cx, |window, cx| window.input("SELECT 1", cx));
    opened.look(cx, |window, cx| window.press("secondary-enter", cx));
    opened.settle(cx);
    opened.look(cx, |window, cx| window.press("f6", cx));
    opened.look(cx, |window, cx| {
        assert!(!has_focus(window, "editor"), "it is in the rows");
        window.press("secondary-t", cx);
    });
    opened.look(cx, |window, cx| {
        assert!(has_focus(window, "editor"), "a new tab is for writing");
        window.press("ctrl-shift-tab", cx);
    });
    opened.look(cx, |window, cx| window.press("x", cx));
    opened.look(cx, |window, cx| {
        assert!(!has_focus(window, "editor"), "it is in the rows again");
        let text = opened.desk.read(cx).workspace().tabs()[0].text.to_string();
        assert_eq!(text, "SELECT 1");
        window.press("f6", cx);
    });
    for key in ["ctrl-tab", "ctrl-tab"] {
        opened.look(cx, |window, cx| window.press(key, cx));
    }
    opened.look(cx, |window, _| {
        assert!(has_focus(window, "editor"), "and the text after the text");
    });
}
