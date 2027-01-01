//! The window around all screens: commands, theme, size.

use crate::support::Given;
use gpui_kit::{
    AppContext, TestAppContext,
    component::{ActiveTheme, Theme, ThemeMode},
    test::TestWindowExt,
};
use tandem_app::{
    commands,
    shell::{self, Shell},
    strings,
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
            for command in commands::all().filter(|c| c.context == commands::window::CONTEXT) {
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
        let options = shell::window_options(cx);
        assert_eq!(options.window_min_size, Some(shell::SMALLEST));
        assert_eq!(options.titlebar.unwrap().title.unwrap(), "Tandem");
    });
}

#[gpui_kit::test]
fn a_window_without_a_desk_says_that_it_cannot_add_a_source(cx: &mut TestAppContext) {
    cx.update(tandem_app::init).unwrap();
    let window = cx.update(|cx| {
        gpui_kit::open_window(shell::window_options(cx), cx, |window, cx| {
            Shell::open(None, window, cx)
        })
    });
    cx.run_until_parked();
    let (window, _) = cx.foreground_executor().block_test(window).unwrap();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("start-note").label(),
            Some(strings::start::CANNOT_ADD_YET)
        );
        assert!(window.try_find("sidebar").is_none());
    })
    .unwrap();
}
