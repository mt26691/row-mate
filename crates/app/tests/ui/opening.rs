//! The window before the data is there, and without it.

use crate::support::{Given, has_focus, open_window};
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Role, TestAppContext, Window, test::TestWindowExt,
};
use std::{collections::BTreeSet, future::pending};
use tandem_app::{
    commands::window::Quit,
    desk::{NoWiring, Trouble},
    shell::SAYS_SO_AFTER,
    strings::{self, trouble as text},
};
use tokio::sync::oneshot;

const ALL: [Trouble; 9] = [
    Trouble::InUse,
    Trouble::Newer,
    Trouble::Damaged,
    Trouble::NotUpgraded,
    Trouble::NotPrivate,
    Trouble::NotReadable,
    Trouble::NotWritable,
    Trouble::NoFolder,
    Trouble::Broken,
];

fn look<R>(
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
    look: impl FnOnce(&mut Window, &mut App) -> R,
) -> R {
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        look(window, cx)
    })
    .unwrap()
}

#[gpui_kit::test]
fn a_slow_disk_holds_up_no_window_and_is_named_after_a_moment(cx: &mut TestAppContext) {
    let (window, _) = open_window(pending(), cx);
    look(window, cx, |window, cx| {
        assert!(
            window.try_find("start-title").is_none(),
            "nobody can read that fast"
        );
        assert!(
            window.is_action_available(&Quit, cx),
            "it can be closed by key"
        );
    });
    cx.executor().advance_clock(SAYS_SO_AFTER);
    look(window, cx, |window, cx| {
        assert_eq!(window.find("start-title").label(), Some(text::WAITING));
        assert!(
            window.try_find("sidebar").is_none(),
            "an empty list looks like lost sources"
        );
        assert!(window.is_action_available(&Quit, cx));
    });
}

#[gpui_kit::test]
fn what_comes_late_fills_the_window_and_takes_the_focus(cx: &mut TestAppContext) {
    let (wiring, _tokio) = Given::new().source("orders-dev").wiring();
    let (arrives, disk) = oneshot::channel();
    let opening = async move {
        disk.await.unwrap();
        Ok(wiring)
    };
    let (window, _) = open_window(opening, cx);
    cx.executor().advance_clock(SAYS_SO_AFTER);
    look(window, cx, |window, _| {
        assert!(window.try_find("sidebar").is_none())
    });
    arrives.send(()).unwrap();
    look(window, cx, |window, cx| {
        assert!(window.find("sidebar").visible());
        assert_eq!(
            window.find("start-title").label(),
            Some(strings::tabs::NONE_OPEN)
        );
        assert!(window.focused(cx).is_some(), "without focus no key arrives");
    });
}

#[gpui_kit::test]
fn each_trouble_says_what_to_do_and_shows_no_empty_list(cx: &mut TestAppContext) {
    let (mut titles, mut notes) = (BTreeSet::new(), BTreeSet::new());
    for trouble in ALL {
        let why = NoWiring {
            trouble,
            folder: Some("/home/linh/tandem".into()),
        };
        let (window, _) = open_window(async { Err(why) }, cx);
        look(window, cx, |window, cx| {
            let title = window.find("start-title");
            assert_eq!(title.role(), Some(Role::Heading));
            titles.insert(title.label().unwrap().to_owned());
            notes.insert(window.find("start-note").label().unwrap().to_owned());
            for missing in ["sidebar", "start-enter", "status"] {
                assert!(window.try_find(missing).is_none(), "{trouble:?}: {missing}");
            }
            assert!(window.is_action_available(&Quit, cx));
            assert!(has_focus(window, "trouble-quit"), "{trouble:?}");
        });
    }
    assert_eq!((titles.len(), notes.len()), (ALL.len(), ALL.len()));
}

#[gpui_kit::test]
fn the_folder_is_shown_only_where_something_has_to_be_done_there(cx: &mut TestAppContext) {
    let folder = "/home/linh/tandem";
    for (trouble, shown) in [(Trouble::Damaged, true), (Trouble::InUse, false)] {
        let why = NoWiring {
            trouble,
            folder: Some(folder.into()),
        };
        let (window, _) = open_window(async { Err(why) }, cx);
        look(window, cx, |window, cx| {
            let label = window.try_find("trouble-folder");
            assert_eq!(label.is_some(), shown, "{trouble:?}");
            if let Some(label) = label {
                assert_eq!(label.label(), Some(folder));
                window.click("trouble-copy", cx);
            }
        });
    }
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some(folder));
}
