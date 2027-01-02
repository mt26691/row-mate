//! S0: one window, which has nothing in it yet.

use crate::app::{App, new_home};
use serde_json::Value;
use std::{fs, path::Path};

/// Read now and not when the app was built, so a token that does not reach the screen is noticed.
pub fn tokens() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/tokens.json");
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
#[ignore = "run scripts/prove.sh S0"]
fn the_window_has_the_colors_of_the_tokens_in_both_themes_and_sizes() {
    let mut app = App::start();
    let tokens = tokens();

    for (width, height) in [(1440, 900), (1240, 680)] {
        app.drive(&format!("resize {width} {height}"));
        for theme in ["light", "dark"] {
            app.drive(&format!("appearance {theme}"));
            let picture = app.photograph(&format!("start-{width}-{theme}"));
            assert_eq!((picture.width, picture.height), (width, height));

            let color = |name: &str| tokens["color"][name][theme].as_str().unwrap().to_owned();
            assert_eq!(
                picture.at(width / 2, 20),
                color("chrome"),
                "title bar, {theme}"
            );
            assert_eq!(
                picture.at(width / 2, 39),
                color("line"),
                "below the title bar, {theme}"
            );
            let areas = [
                ("sidebar", 128, height / 2, "chrome"),
                ("below the tabs", width - 1, height / 2, "canvas"),
                ("status bar", width / 2, height - 1, "chrome"),
            ];
            for (area, x, y, name) in areas {
                assert_eq!(picture.at(x, y), color(name), "{area}, {theme}");
            }
            let title = app.find("id:start-title");
            assert!(
                picture.has(&color("text"), &title["bounds"]),
                "title, {theme}"
            );
            let note = app.find("id:start-note");
            assert!(
                picture.has(&color("text-2"), &note["bounds"]),
                "note, {theme}"
            );
        }
    }
}

#[test]
#[ignore = "run scripts/prove.sh S0"]
fn the_key_for_quit_ends_it_and_the_log_tells_what_happened() {
    let mut app = App::start();
    // The display has a window before the app knows it, and on a busy machine the key would come in between.
    app.wait_for_log("window open");
    app.press("ctrl+q");
    assert!(app.end().success(), "{}", app.stderr());

    let log = app.log();
    assert!(log.contains("tandem_desktop: start"), "{log}");
    // Once started, `log` and `tracing` of every crate arrive here. Nothing but ours and the kit's may be in the file.
    for line in log.lines() {
        let from = line.split_whitespace().nth(2).unwrap();
        assert!(
            from.starts_with("tandem") || from.starts_with("gpui") || from.starts_with("wgpu"),
            "{line}"
        );
    }
}

#[test]
#[ignore = "run scripts/prove.sh S0"]
fn without_a_display_it_says_so_and_ends() {
    let binary = Path::new(env!("CARGO_BIN_EXE_tandem-desktop"));
    let mut app = App::spawn(&new_home(), binary, |command| {
        command.env_remove("DISPLAY");
    });
    assert_eq!(app.end().code(), Some(1));
    assert!(app.stderr().contains("needs a display"), "{}", app.stderr());
}
