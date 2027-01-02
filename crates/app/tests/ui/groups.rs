//! Sources in groups with names of the person's own (SRC-8). Each way to change them has a file below.

mod choosing;
mod dragging;
mod folding;
mod in_form;
mod whole;

use crate::{
    support::{Given, Opened, has_focus, is_on},
    tabs::{says, there},
};
use gpui_kit::{
    ElementId, Role, TestAppContext,
    test::{ElementSnapshot, TestQueryExt, TestWindowExt},
};
use std::time::Duration;
use tandem_core::{Command, Environment, GroupName, SourceId};

const LOOSE: (&str, u64) = ("source", 1);
const REPLICA: (&str, u64) = ("source", 2);
const STAGING: (&str, u64) = ("source", 3);
const REHEARSAL: (&str, u64) = ("source", 5);
const PROD: &str = "group/prod";
const TEST: &str = "group/test";
const FOOT: &str = "schema-foot";
/// The catalog is told at most 30 times a second.
const TOLD: Duration = Duration::from_millis(50);

/// One source without a group, and two groups whose sources were added in turn.
fn given() -> Given {
    Given::new()
        .source_of("checkout_dev", Environment::Local)
        .source_of("prod-replica", Environment::Production)
        .password("pa55-of-nobody")
        .in_group("prod")
        .source_of("staging-primary", Environment::Staging)
        .password("pa55-of-nobody")
        .in_group("test")
        .source_of("prod-primary", Environment::Production)
        .in_group("prod")
        .source_of("refund-rehearsal", Environment::Production)
        .in_group("test")
}

const ALL: [&str; 7] = [
    "> checkout_dev",
    "v prod, group, 2 sources",
    "> prod-replica, Production",
    "> prod-primary, Production",
    "v test, group, 2 sources",
    "> staging-primary",
    "> refund-rehearsal, Production",
];

/// What a screen reader says for each row, with whether it is unfolded.
fn rows(opened: &Opened, cx: &mut TestAppContext) -> Vec<String> {
    opened.pass(cx, TOLD);
    opened.look(cx, |window, _| {
        let line = |row: &ElementSnapshot| {
            let arrow = match row.expanded() {
                None => "",
                Some(true) => "v ",
                Some(false) => "> ",
            };
            format!("{arrow}{}", row.label().unwrap())
        };
        let rows = window.find_all_by_role(Role::TreeItem);
        rows.iter().map(line).collect()
    })
}

/// Goes to the tree with the key for it, and then to this row with the arrow keys.
#[track_caller]
fn go_to(opened: &Opened, row: impl Into<ElementId>, cx: &mut TestAppContext) {
    let row = row.into();
    // Inside of the sidebar this key would take it away.
    if !opened.look(cx, |window, _| has_focus(window, "sources")) {
        opened.press("secondary-1", cx);
    }
    opened.press("home", cx);
    for _ in 0..12 {
        if opened.look(cx, |window, _| is_on(window, row.clone())) {
            return;
        }
        opened.press("down", cx);
    }
    panic!("no way to {row:?}");
}

#[track_caller]
fn assert_on(opened: &Opened, row: impl Into<ElementId>, cx: &mut TestAppContext) {
    let row = row.into();
    opened.pass(cx, TOLD);
    opened.look(cx, |window, _| {
        let all = window.find_all_by_role(Role::TreeItem);
        let on = all.iter().find(|row| row.selected() == Some(true));
        let on = on.map(|row| row.label().unwrap().to_owned());
        let focus = has_focus(window, "sources");
        assert!(is_on(window, row.clone()), "{row:?}: {on:?}, focus {focus}");
    });
}

fn write(opened: &Opened, text: &str, cx: &mut TestAppContext) {
    opened.press("secondary-a backspace", cx);
    for letter in text.chars() {
        opened.look(cx, |window, cx| window.input(&letter.to_string(), cx));
    }
}

fn told(opened: &Opened, cx: &mut TestAppContext) -> String {
    says(opened, "schema-told", cx).unwrap_or_default()
}

fn foot(opened: &Opened, cx: &mut TestAppContext) -> Option<String> {
    // Before anything was opened the foot says that nothing connects.
    says(opened, FOOT, cx).filter(|says| !says.starts_with("Nothing connects"))
}

fn group_of(opened: &Opened, source: u64, cx: &mut TestAppContext) -> Option<String> {
    opened.desk.read_with(cx, |desk, _| {
        let source = desk.workspace().source(SourceId::new(source)).unwrap();
        source.group.as_ref().map(|group| group.as_str().to_owned())
    })
}

/// The source that was added last, with its group.
fn newest(opened: &Opened, cx: &mut TestAppContext) -> (String, Option<String>) {
    opened.desk.read_with(cx, |desk, _| {
        let source = desk.workspace().sources().last().unwrap();
        let group = source.group.as_ref().map(|group| group.as_str().to_owned());
        ((*source.name).clone(), group)
    })
}

fn folded(opened: &Opened, cx: &mut TestAppContext) -> Vec<String> {
    opened.desk.read_with(cx, |desk, _| {
        let folded = desk.workspace().layout().folded.iter();
        folded.map(|group| group.as_str().to_owned()).collect()
    })
}

/// Somebody has answered the question before it.
fn remove(opened: &Opened, source: u64, cx: &mut TestAppContext) {
    let command = Command::RemoveSource {
        source: SourceId::new(source),
        leave_password: false,
    };
    opened.send(cx, command).unwrap();
}

fn named(group: &str) -> GroupName {
    GroupName::new(group).unwrap()
}

#[gpui_kit::test]
fn sources_without_a_group_come_first_and_then_the_groups_by_name(cx: &mut TestAppContext) {
    let opened = given().open(cx);
    assert_eq!(rows(&opened, cx), ALL);
    opened.look(cx, |window, _| {
        // Production is marked in every group, because only the environment says what Tandem asks.
        assert!(window.find(("source-environment", 5_u64)).visible());
        // A heading is not further left than what is below it: names need the room.
        let [group, source] = [window.find(PROD), window.find(REPLICA)].map(|one| one.bounds());
        assert_eq!(group.left(), source.left());
    });
    // But for the ear it is above them.
    let tree = opened.for_screen_reader(cx);
    let nodes = tree["nodes"].as_object().unwrap();
    let of = |label: &str| {
        let node = nodes.values().find(|node| node["aria"]["label"] == label);
        ["level", "position_in_set", "size_of_set"]
            .map(|what| node.unwrap()["aria"][what].as_u64().unwrap())
    };
    assert_eq!(of("checkout_dev"), [1, 1, 3]);
    assert_eq!(of("test, group, 2 sources"), [1, 3, 3]);
    assert_eq!(of("refund-rehearsal, Production"), [2, 2, 2]);
}

#[gpui_kit::test]
fn who_has_no_group_sees_nothing_of_them(cx: &mut TestAppContext) {
    let opened = Given::new()
        .source("orders-dev")
        .source("billing-dev")
        .open(cx);
    assert_eq!(rows(&opened, cx), ["> orders-dev", "> billing-dev"]);
    opened.look(cx, |window, _| {
        let heights = [LOOSE, REPLICA].map(|row| window.find(row).bounds().size.height);
        assert_eq!(heights, [gpui_kit::px(24.); 2]);
    });
}
