//! The window around all screens: commands, theme, size.

use crate::support::Given;
use gpui_kit::{
    TestAppContext,
    component::{ActiveTheme, Theme, ThemeMode},
};
use tandem_app::{
    commands::{self, tabs, window},
    shell,
    theme::{
        self,
        tokens::{DARK, LIGHT},
    },
};

#[gpui_kit::test]
fn every_command_of_the_window_is_handled_wherever_the_focus_starts(cx: &mut TestAppContext) {
    for given in [Given::new(), Given::new().source("orders-dev")] {
        let opened = given.open(cx);
        opened.look(cx, |window, cx| {
            assert!(window.focused(cx).is_some(), "without focus no key arrives");
            let all = commands::all().filter(|command| command.context == window::CONTEXT);
            // That key opens the menu of what has the focus, and this has none.
            for command in all.filter(|command| command.id != tabs::MENU.id) {
                let action = (command.action)();
                assert!(window.is_action_available(&*action, cx), "{}", command.id);
            }
        });
    }
}

#[gpui_kit::test]
fn the_kit_and_our_screens_change_theme_together(cx: &mut TestAppContext) {
    let opened = Given::new().open(cx);
    for (mode, palette) in [(ThemeMode::Dark, &DARK), (ThemeMode::Light, &LIGHT)] {
        cx.update(|cx| Theme::change(mode, None, cx));
        opened.look(cx, |_, cx| {
            assert_eq!(theme::palette(cx), palette);
            let kit = cx.theme();
            assert_eq!(kit.background, palette.canvas.into());
            assert_eq!(kit.ring, palette.human.into());
            assert_eq!(kit.blue, palette.human.into());
            assert_eq!(kit.selection, palette.human_tint.into());
            assert_eq!(kit.radius, theme::tokens::radius::CONTROL);
        });
    }
}

#[gpui_kit::test]
fn the_window_has_its_name_and_smallest_size(cx: &mut TestAppContext) {
    cx.update(|cx| {
        tandem_app::init(cx).unwrap();
        let options = shell::window_options(None, cx);
        assert_eq!(options.window_min_size, Some(shell::SMALLEST));
        assert_eq!(options.titlebar.unwrap().title.unwrap(), "Tandem");
    });
}
