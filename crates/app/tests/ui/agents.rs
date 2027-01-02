//! How agents are, in the title bar, and the way from there to the page on which one is connected. That page, and what
//! happens when an agent calls, is tested in `src/agents/tests.rs`.

use crate::support::{Given, Opened, has_focus};
use gpui_kit::{TestAppContext, test::TestWindowExt};
use tandem_app::strings::agents as text;

const STATE: &str = "agents-state";

fn says(opened: &Opened, id: &'static str, cx: &mut TestAppContext) -> Option<String> {
    opened.look(cx, |window, _| {
        Some(window.try_find(id)?.label()?.to_owned())
    })
}

#[gpui_kit::test]
fn as_long_as_no_agent_can_call_nothing_offers_to_connect_one(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").open(cx);
    assert_eq!(says(&opened, STATE, cx), None);
}

#[gpui_kit::test]
fn the_title_bar_leads_to_the_page(cx: &mut TestAppContext) {
    let opened = Given::new().source("orders-dev").listens(7433).open(cx);
    assert_eq!(says(&opened, STATE, cx).as_deref(), Some(text::NONE));
    opened.click(STATE, cx);
    assert_eq!(
        says(&opened, "agents-title", cx).as_deref(),
        Some(text::CONNECT)
    );
}

#[gpui_kit::test]
fn agents_that_have_no_way_to_call_any_more_are_told_about(cx: &mut TestAppContext) {
    let given = Given::new().source("orders-dev").agents(&["Claude Code"]);
    let opened = given.open(cx);
    assert_eq!(
        says(&opened, STATE, cx).as_deref(),
        Some(text::CANNOT_CONNECT)
    );
    opened.click(STATE, cx);
    let (what, then) = text::no_way();
    let expected = format!("{what} {then}");
    assert_eq!(says(&opened, "agents-in-the-way", cx), Some(expected));
    assert_eq!(says(&opened, "agents-copy", cx), None);
    assert_eq!(says(&opened, "agents-name", cx), None);
    opened.press("tab", cx);
    opened.look(cx, |window, _| {
        assert!(has_focus(window, ("agents-turn", 1_u64)))
    });
}

#[gpui_kit::test]
fn the_name_of_an_agent_cannot_turn_what_stands_beside_it(cx: &mut TestAppContext) {
    let given = Given::new().agents(&["Claude\u{202e}\nCode"]).listens(7433);
    let opened = given.open(cx);
    let says = says(&opened, STATE, cx).unwrap();
    assert!(
        says.contains("U+202E") && !says.contains(['\u{202e}', '\n']),
        "{says}"
    );
}
