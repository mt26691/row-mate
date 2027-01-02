use crate::support::{Given, Opened};
use gpui_kit::{Role, TestAppContext, test::TestWindowExt};
use std::time::{Duration, SystemTime};
use tandem_app::strings::{self, storage};
use tandem_core::SetAside;

#[gpui_kit::test]
fn without_a_source_it_says_how_to_get_one(cx: &mut TestAppContext) {
    let opened = Given::new().open(cx);
    opened.look(cx, |window, _| {
        let title = window.find("start-title");
        assert_eq!(title.role(), Some(Role::Heading));
        assert_eq!(title.label(), Some(strings::start::ADD_TO_START));
        assert!(title.visible());
        assert!(window.find("start-note").visible());
        let enter = window.find("start-enter");
        assert_eq!(enter.role(), Some(Role::Button));
        assert!(enter.visible());
    });
}

fn after_damage(last_written: Option<Duration>) -> Given {
    Given::new().set_aside(SetAside {
        path: "/home/user/data/damaged-2027-01-01-1053.db".into(),
        last_written: last_written.map(|ago| (SystemTime::now() - ago).into()),
    })
}

fn label(opened: &Opened, id: &'static str, cx: &mut TestAppContext) -> Option<String> {
    opened.look(cx, |window, _| {
        let found = window.try_find(id)?;
        assert!(found.visible(), "{id}");
        Some(found.label()?.to_owned())
    })
}

#[gpui_kit::test]
fn a_damaged_file_is_named_above_the_start(cx: &mut TestAppContext) {
    let opened = after_damage(Some(Duration::from_secs(9 * 60))).open(cx);
    let says = |id, cx: &mut TestAppContext| label(&opened, id, cx).unwrap();
    assert_eq!(says("set-aside", cx), storage::DAMAGED);
    assert_eq!(says("set-aside-what", cx), storage::DAMAGED_THEN);
    let path = "/home/user/data/damaged-2027-01-01-1053.db";
    assert!(path.ends_with(says("set-aside-path", cx).trim_start_matches('~')));
    assert_eq!(says("set-aside-written", cx), "9 min ago");
    assert_eq!(says("set-aside-then", cx), storage::ADD_AGAIN);
    assert_eq!(says("start-title", cx), strings::start::ADD_TO_START);
    opened.look(cx, |window, cx| {
        assert!(window.find("set-aside-show").visible());
        window.click("set-aside-copy", cx);
        let copied = cx.read_from_clipboard().and_then(|copied| copied.text());
        assert_eq!(copied.as_deref(), Some(path), "the whole path");
        // The way on is the same as ever.
        window.click("start-enter", cx);
    });
    opened.look(cx, |window, _| {
        assert!(window.find("form-address").visible());
        assert!(window.try_find("set-aside").is_none());
    });
}

/// The disk does not always know when.
#[gpui_kit::test]
fn a_damaged_file_without_a_date_has_no_line_about_it(cx: &mut TestAppContext) {
    let opened = after_damage(None).open(cx);
    assert!(label(&opened, "set-aside-path", cx).is_some());
    assert_eq!(label(&opened, "set-aside-written", cx), None);
}

#[gpui_kit::test]
fn a_start_without_damage_says_nothing_about_it(cx: &mut TestAppContext) {
    let opened = Given::new().open(cx);
    assert_eq!(label(&opened, "set-aside", cx), None);
}
