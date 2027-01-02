//! Closing the tab of a form in which something would be lost: with the key, the × and a middle click.

use super::{
    address::draft, choose, config, fill, filled, form, is_anywhere, paste, says, sources, tab_to,
    value,
};
use crate::{
    sidebar::FIRST,
    support::{Given, Opened, has_focus},
    tabs::{self, assert_focus, press_button, tab, there},
};
use gpui_kit::{MouseButton, TestAppContext, test::TestWindowExt};
use tandem_core::{Command, Environment, GroupName, SourceId};

const PASSWORD: &str = "pa55-of-nobody";
const FORM: (&str, u64) = ("tab-form", 1);
const CROSS: (&str, u64) = ("tab-form-close", 1);

fn given() -> Given {
    Given::new()
        .source("billing-replica")
        .password(PASSWORD)
        .tab(1, "payments", "SELECT 2")
}

/// A form for the first source: to change or to copy it.
fn of_first(what: &str, given: Given, cx: &mut TestAppContext) -> Opened {
    let opened = given.open(cx);
    press_button(&opened, FIRST, MouseButton::Right, cx);
    tabs::choose(&opened, what, cx);
    opened
}

/// The title of the question, and what it says.
fn asks(opened: &Opened, cx: &mut TestAppContext) -> Option<(String, String)> {
    let title = says(opened, cx, "leave-question")?;
    Some((title, says(opened, cx, "leave-why").unwrap()))
}

fn two(title: &str, what: &str) -> Option<(String, String)> {
    Some((title.to_owned(), what.to_owned()))
}

/// It is there only while the mouse is on the tab.
fn press_cross(opened: &Opened, cx: &mut TestAppContext) {
    opened.look(cx, |window, cx| window.hover(FORM, cx));
    opened.look(cx, |window, cx| window.click(CROSS, cx));
}

fn is_there(opened: &Opened, cx: &mut TestAppContext) -> bool {
    there(opened, FORM, cx)
}

#[gpui_kit::test]
fn a_form_in_which_nobody_did_anything_closes_at_once(cx: &mut TestAppContext) {
    for what in ["New", "Copy…", "Edit…"] {
        for how in ["key", "cross", "middle"] {
            let opened = match what {
                "New" => form(given(), cx),
                _ => of_first(what, given(), cx),
            };
            // Somebody has walked through it, and has taken back what they wrote.
            opened.press("tab", cx);
            let before = value(&opened, cx, "form-database");
            fill(&opened, cx, "form-database", "other");
            fill(&opened, cx, "form-database", &before);
            assert!(is_there(&opened, cx));
            match how {
                "key" => opened.press("secondary-w", cx),
                "cross" => press_cross(&opened, cx),
                _ => press_button(&opened, FORM, MouseButton::Middle, cx),
            }
            assert!(!is_there(&opened, cx), "{what} {how}");
            assert_focus(&opened, "editor", cx);
        }
    }
}

#[gpui_kit::test]
fn a_new_source_that_is_not_saved_asks_however_it_is_closed(cx: &mut TestAppContext) {
    let keys = match cfg!(target_os = "macos") {
        true => "⇧⌘T",
        false => "Ctrl+Shift+T",
    };
    let what = format!(
        "This source is not saved. What you typed is lost, and {keys} does not bring it back."
    );
    let asked = two("Close “New source”?", &what);
    let opened = form(given(), cx);
    fill(&opened, cx, "form-host", "db.example.com");
    for way in ["key", "cross", "middle"] {
        match way {
            "key" => opened.press("secondary-w", cx),
            "cross" => press_cross(&opened, cx),
            _ => press_button(&opened, FORM, MouseButton::Middle, cx),
        }
        assert_eq!(asks(&opened, cx), asked, "{way}");
        assert_focus(&opened, "leave-keep", cx);
        assert!(!there(&opened, "question-environment", cx));
        // Once more is no answer.
        opened.press("secondary-w", cx);
        assert_eq!(asks(&opened, cx), asked);
        assert_focus(&opened, "leave-keep", cx);
        opened.press("escape", cx);
        assert_eq!(asks(&opened, cx), None);
        assert_focus(&opened, "form-host", cx);
    }
    tabs::press(&opened, &["x"], cx);
    assert!(value(&opened, cx, "form-host").ends_with('x'));

    opened.press("secondary-w", cx);
    opened.click("leave-keep", cx);
    assert_focus(&opened, "form-host", cx);
    opened.press("secondary-w", cx);
    opened.click("leave-without-saving", cx);
    assert!(!is_there(&opened, cx));
    assert_focus(&opened, "editor", cx);
    assert_eq!(sources(&opened, cx).len(), 1, "nothing was saved");
}

#[gpui_kit::test]
fn changes_to_a_source_ask_and_the_source_stays_as_it_was(cx: &mut TestAppContext) {
    let what = "Your changes are not saved and are lost. The source stays as it was.";
    let opened = of_first("Edit…", given(), cx);
    fill(&opened, cx, "form-label", "billing-primary");
    opened.press("secondary-w", cx);
    // The name that the source has, as in its tab.
    assert_eq!(asks(&opened, cx), two("Close “billing-replica”?", what));
    opened.press("shift-tab enter", cx);
    assert!(!is_there(&opened, cx));
    assert_eq!(**sources(&opened, cx)[0].name, *"billing-replica");
}

/// Not only what was typed.
#[gpui_kit::test]
fn everything_that_was_done_in_the_form_counts(cx: &mut TestAppContext) {
    let address = "postgres://tester@db.example.com/orders";
    type Act = fn(&Opened, &mut TestAppContext);
    let acts: [(&str, Act); 7] = [
        ("label", |opened, cx| fill(opened, cx, "form-label", "mine")),
        ("password", |opened, cx| {
            fill(opened, cx, "form-password", "tr0ub4dor");
        }),
        ("environment", |opened, cx| {
            choose(opened, cx, Environment::Staging);
        }),
        ("group", |opened, cx| fill(opened, cx, "group", "prod")),
        ("a group that cannot be", |opened, cx| {
            fill(opened, cx, "group", &"x".repeat(200));
        }),
        ("tls", |opened, cx| {
            opened.look(cx, |window, cx| tab_to("form-tls", window, cx));
            opened.press("enter down enter", cx);
        }),
        ("address", |opened, cx| {
            paste(
                opened,
                cx,
                "form-address",
                "postgres://tester@db.example.com/orders",
            );
        }),
    ];
    for what in ["New", "Copy…", "Edit…"] {
        for (name, act) in &acts {
            let given = given();
            let found = draft(config("db.example.com"), None);
            given.connector.on_address(address, found);
            let opened = match what {
                "New" => form(given, cx),
                _ => of_first(what, given, cx),
            };
            act(&opened, cx);
            opened.press("secondary-w", cx);
            assert!(asks(&opened, cx).is_some(), "{what}: {name}");
            assert!(!is_anywhere("tr0ub4dor", &opened, cx));
        }
    }

    let opened = of_first("Edit…", given(), cx);
    opened.click("form-forget", cx);
    opened.press("secondary-w", cx);
    assert!(asks(&opened, cx).is_some(), "the password is forgotten");
}

#[gpui_kit::test]
fn the_button_that_says_so_asks_nothing(cx: &mut TestAppContext) {
    let opened = filled(given(), cx);
    let label = says(&opened, cx, "form-close");
    assert_eq!(label.as_deref(), Some("Close without saving"));
    opened.click("form-close", cx);
    assert!(!is_there(&opened, cx));
}

#[gpui_kit::test]
fn what_is_saved_is_not_lost(cx: &mut TestAppContext) {
    let opened = filled(given(), cx);
    opened.store.fill_disk(true);
    opened.click("form-save", cx);
    opened.settle(cx);
    let told = says(&opened, cx, "form-added").unwrap();
    assert!(told.contains("could not be written"), "{told}");
    opened.press("secondary-w", cx);
    assert!(!is_there(&opened, cx), "the form holds nothing of it");
    assert_eq!(sources(&opened, cx).len(), 2);
}

/// The person sees what the question is about before they answer.
#[gpui_kit::test]
fn a_form_that_is_not_on_top_comes_there_to_ask(cx: &mut TestAppContext) {
    let opened = form(given(), cx);
    fill(&opened, cx, "form-host", "db.example.com");
    opened.click(tab(0), cx);
    assert_focus(&opened, "editor", cx);
    press_button(&opened, FORM, MouseButton::Middle, cx);
    assert!(asks(&opened, cx).is_some());
    assert_focus(&opened, "leave-keep", cx);

    // It covers its tab and nothing else.
    opened.click(tab(0), cx);
    tabs::press(&opened, &["ctrl-end", "1"], cx);
    assert_eq!(tabs::text_of(&opened, 0, cx), "SELECT 21");
    assert_eq!(asks(&opened, cx), None);
    opened.click(FORM, cx);
    assert!(asks(&opened, cx).is_some(), "nobody has answered");
    opened.press("escape", cx);
    opened.look(cx, |window, _| assert!(has_focus(window, "form-host")));
}

#[gpui_kit::test]
fn with_the_keys_of_the_bar_the_focus_stays_in_the_bar(cx: &mut TestAppContext) {
    let opened = form(given(), cx);
    fill(&opened, cx, "form-host", "db.example.com");
    let in_bar =
        |cx: &mut TestAppContext| opened.look(cx, |window, _| window.find(CROSS).visible());
    let mut steps = 0;
    while !in_bar(cx) {
        opened.press("shift-tab", cx);
        steps += 1;
        assert!(steps < 40, "it is not on the way");
    }
    opened.press("secondary-w", cx);
    assert!(asks(&opened, cx).is_some());
    opened.press("shift-tab enter", cx);
    assert!(!is_there(&opened, cx));
    opened.look(cx, |window, _| {
        assert!(window.find(("tab-close", 1001_u64)).visible());
    });
}

#[gpui_kit::test]
fn a_question_that_comes_later_takes_its_place(cx: &mut TestAppContext) {
    let opened = of_first("Edit…", given(), cx);
    fill(&opened, cx, "form-label", "billing-primary");
    opened.press("secondary-w", cx);
    press_button(&opened, FIRST, MouseButton::Right, cx);
    tabs::choose(&opened, "Remove…", cx);
    assert!(there(&opened, "remove-question", cx));
    assert_eq!(asks(&opened, cx), None);
    opened.press("escape", cx);
    assert!(is_there(&opened, cx));

    // The source goes, and its form and the question with it.
    opened.press("secondary-w", cx);
    assert!(asks(&opened, cx).is_some());
    let gone = Command::RemoveSource {
        source: SourceId::new(1),
        leave_password: false,
    };
    opened.send(cx, gone).unwrap();
    opened.settle(cx);
    assert!(!is_there(&opened, cx));
    assert_focus(&opened, "editor", cx);
}

/// Somebody else moves the source to another group while the question stands.
#[gpui_kit::test]
fn a_change_from_elsewhere_answers_nothing(cx: &mut TestAppContext) {
    let opened = of_first("Edit…", given(), cx);
    fill(&opened, cx, "form-label", "billing-primary");
    opened.press("secondary-w", cx);
    let group = Command::SetGroup {
        sources: vec![SourceId::new(1)],
        group: Some(GroupName::new("prod").unwrap()),
    };
    opened.send(cx, group).unwrap();
    assert!(asks(&opened, cx).is_some());
    assert_focus(&opened, "leave-keep", cx);
}
