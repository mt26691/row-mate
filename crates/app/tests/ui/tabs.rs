//! The tab bar as a person uses it. Each topic has a file below.

mod bar;
mod life;
mod list;
mod marks;
mod rename;
mod restored;
mod source;
mod split;

use crate::support::{Given, Opened, has_focus};
use gpui_kit::{
    App, ElementId, ElementInputHandler, MouseButton, Pixels, Point, Role, TestAppContext, Window,
    component::WindowExt,
    test::{ClickOptions, TestInput, TestQueryExt, TestWindowExt},
};
use tandem_core::{Command, SourceId};

pub const FIRST: (&str, u64) = ("source", 1);
pub const SECOND: (&str, u64) = ("source", 2);

/// What a screen reader says for each tab, without its source, and which one is on top.
fn bar(opened: &Opened, cx: &mut TestAppContext) -> (Vec<String>, Option<usize>) {
    opened.look(cx, |window, _| bar_of(window))
}

fn bar_of(window: &Window) -> (Vec<String>, Option<usize>) {
    bar_within(window, |_| true)
}

fn bar_within(
    window: &Window,
    here: impl Fn(Point<Pixels>) -> bool,
) -> (Vec<String>, Option<usize>) {
    let mut tabs = window.find_all_by_role(Role::Tab);
    tabs.retain(|tab| here(tab.bounds().center()));
    let names = tabs.iter().map(|tab| {
        let parts: Vec<_> = tab.label().unwrap().split(", ").collect();
        let environments = ["Development", "Staging", "Production"];
        match parts.split_last() {
            Some((last, rest)) if environments.contains(last) => rest[..rest.len() - 1].join(", "),
            _ => parts.join(", "),
        }
    });
    let on_top = tabs.iter().position(|tab| tab.selected() == Some(true));
    (names.collect(), on_top)
}

#[track_caller]
fn assert_bar(
    opened: &Opened,
    names: &[&str],
    on_top: impl Into<Option<usize>>,
    cx: &mut TestAppContext,
) {
    let names = names.iter().map(ToString::to_string).collect();
    assert_eq!(bar(opened, cx), (names, on_top.into()));
}

/// Three tabs from before the start, the first one on top.
pub fn three() -> Given {
    Given::new()
        .source("orders-dev")
        .source("billing-dev")
        .tab(1, "refunds today", "SELECT 1")
        .tab(1, "failed captures", "SELECT 2")
        .tab(2, "daily totals", "SELECT 3")
}

/// The stored tab with this place in [`three`] and its like.
pub const fn tab(at: u64) -> (&'static str, u64) {
    ("tab", 1001 + at)
}

pub fn press(opened: &Opened, keys: &[&str], cx: &mut TestAppContext) {
    for key in keys {
        opened.look(cx, |window, cx| window.press(key, cx));
    }
}

pub fn click(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) {
    opened.look(cx, |window, cx| window.click(id, cx));
}

pub fn press_button(
    opened: &Opened,
    id: impl Into<ElementId>,
    button: MouseButton,
    cx: &mut TestAppContext,
) {
    opened.look(cx, |window, cx| {
        window.click_with_options(id, ClickOptions::new().with_button(button), cx);
    });
}

/// Presses the entry of an open menu that is called so.
#[track_caller]
pub fn choose(opened: &Opened, entry: &str, cx: &mut TestAppContext) {
    opened.look(cx, |window, cx| {
        let entry = window
            .find_all_by_role(Role::MenuItem)
            .into_iter()
            .find(|item| item.label() == Some(entry))
            .unwrap_or_else(|| panic!("the menu has no {entry:?}"));
        press_at(window, entry.bounds().center(), cx);
    });
}

fn press_at(window: &mut Window, at: Point<Pixels>, cx: &mut gpui_kit::App) {
    window.drag(at, at, cx);
}

/// The text of the workspace's tab at this place in the bar.
pub fn text_of(opened: &Opened, at: usize, cx: &mut TestAppContext) -> String {
    opened
        .desk
        .read_with(cx, |desk, _| desk.workspace().tabs()[at].text.to_string())
}

#[track_caller]
pub fn assert_focus(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) {
    let id = id.into();
    opened.look(cx, |window, _| {
        if has_focus(window, id.clone()) {
            return;
        }
        let known = [
            "editor",
            "password",
            "password-connect",
            "run",
            "run-password",
            "results",
            "grid",
        ];
        let mut known = known.into_iter();
        let focused = known.find(|known| {
            // With two sides there are two of each.
            let mut sides = ["side-left", "side-right"].into_iter();
            sides.any(|side| {
                let element = window.try_find(side);
                let element = element.and_then(|_| window.within(side).try_find(*known));
                element.is_some_and(|element| element.focused() == Some(true))
            })
        });
        panic!("{focused:?} has the focus, and not {id:?}");
    });
}

pub fn says(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) -> Option<String> {
    let id = id.into();
    opened.look(cx, |window, _| {
        Some(window.try_find(id)?.label()?.to_owned())
    })
}

pub fn there(opened: &Opened, id: impl Into<ElementId>, cx: &mut TestAppContext) -> bool {
    let id = id.into();
    opened.look(cx, |window, _| window.try_find(id).is_some())
}

/// A tab shows its × while it has the focus and somebody uses the keys.
fn in_bar(opened: &Opened, at: u64, cx: &mut TestAppContext) -> bool {
    opened.look(cx, |window, _| {
        window.find(("tab-close", 1001 + at)).visible()
    })
}

/// Goes with the Tab key until it is there.
#[track_caller]
fn walk_to(
    opened: &Opened,
    there: impl Fn(&Opened, &mut TestAppContext) -> bool,
    cx: &mut TestAppContext,
) {
    // In the text, the Tab key writes one. From the rows it goes through the window.
    press(opened, &["f6"], cx);
    let mut steps = 0;
    while !there(opened, cx) {
        press(opened, &["tab"], cx);
        steps += 1;
        assert!(steps < 40, "it is not on the way");
    }
}

/// The text field that has the focus, as an input method sees it.
fn field<R>(
    window: &mut Window,
    cx: &mut App,
    act: impl FnOnce(&mut TestInput<'_>, &mut App) -> R,
) -> R {
    let input = window.focused_input(cx).unwrap();
    let input = input.as_input().unwrap().clone();
    let handler = ElementInputHandler::new(Default::default(), input);
    act(&mut TestInput::new(handler, window), cx)
}

/// Opens a tab by another way than the bar.
fn open_elsewhere(opened: &Opened, name: &str, cx: &mut TestAppContext) {
    let tab = Command::OpenTab {
        source: SourceId::new(1),
        title: Some(name.into()),
        text: "".into(),
    };
    opened.send(cx, tab).unwrap();
}
