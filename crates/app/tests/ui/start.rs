use crate::support;
use gpui_kit::{
    Role, TestAppContext,
    component::{ActiveTheme, Theme, ThemeMode},
    test::{TestQueryExt, TestWindowExt},
};
use tandem_app::{
    commands, shell, strings,
    theme::{
        self,
        tokens::{DARK, LIGHT},
    },
};

#[gpui_kit::test]
fn the_start_screen_says_there_is_no_source_and_offers_nothing_it_cannot_do(
    cx: &mut TestAppContext,
) {
    let window = support::open(cx);
    window.look(cx, |window, _| {
        let title = window.find("start-title");
        assert_eq!(title.role(), Some(Role::Heading));
        assert_eq!(title.label(), Some(strings::start::NO_SOURCE));
        assert!(title.visible());
        assert!(window.find("start-note").visible());
        assert!(window.find_all_by_role(Role::Button).is_empty());
    });
}

#[gpui_kit::test]
fn every_command_of_the_window_is_handled(cx: &mut TestAppContext) {
    let window = support::open(cx);
    window.look(cx, |window, cx| {
        assert!(window.focused(cx).is_some(), "without focus no key arrives");
        for command in commands::all().filter(|c| c.context == commands::window::CONTEXT) {
            let action = (command.action)();
            assert!(window.is_action_available(&*action, cx), "{}", command.id);
        }
    });
}

#[gpui_kit::test]
fn the_kit_and_our_screens_change_theme_together(cx: &mut TestAppContext) {
    let window = support::open(cx);
    for (mode, palette) in [(ThemeMode::Dark, &DARK), (ThemeMode::Light, &LIGHT)] {
        cx.update(|cx| Theme::change(mode, None, cx));
        window.look(cx, |_, cx| {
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
